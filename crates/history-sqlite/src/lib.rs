//! Historial de corridas en SQLite (`.vali-pipeline/history.db`).

mod schema;

use std::path::Path;

use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use vali_core::history::{RunRecord, RunStore, RunSummary, StageRecord, StoreError};

use schema::{runs, stages};

const MIGRATIONS: EmbeddedMigrations = embed_migrations!("migrations");
/// Las corridas más viejas se borran: el disco no debe crecer sin límite.
const KEPT_RUNS: i64 = 100;

#[derive(Queryable, Selectable)]
#[diesel(table_name = runs)]
struct RunRow {
    id: i32,
    started_at: i64,
    commit_sha: String,
    event: String,
    succeeded: bool,
    cancelled: bool,
}

impl From<RunRow> for RunSummary {
    fn from(row: RunRow) -> Self {
        Self {
            id: row.id,
            started_at: row.started_at,
            commit: row.commit_sha,
            event: row.event,
            succeeded: row.succeeded,
            cancelled: row.cancelled,
        }
    }
}

#[derive(Insertable)]
#[diesel(table_name = stages)]
struct NewStage<'a> {
    run_id: i32,
    name: &'a str,
    status: &'a str,
    millis: i64,
    log: &'a str,
    offset_millis: Option<i64>,
    /// Un nombre por línea.
    depends_on: String,
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = stages)]
struct StageRow {
    name: String,
    status: String,
    millis: i64,
    log: String,
    offset_millis: Option<i64>,
    depends_on: String,
}

impl From<StageRow> for StageRecord {
    fn from(row: StageRow) -> Self {
        Self {
            name: row.name,
            status: row.status,
            millis: row.millis,
            log: row.log,
            offset_millis: row.offset_millis,
            depends_on: row.depends_on.lines().map(str::to_owned).collect(),
        }
    }
}

pub struct SqliteStore {
    connection: SqliteConnection,
}

fn failed(error: impl std::fmt::Display) -> StoreError {
    StoreError(error.to_string())
}

impl SqliteStore {
    /// Crea la base y aplica las migraciones que falten.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let url = path.to_str().ok_or_else(|| StoreError("la ruta del historial no es UTF-8".into()))?;
        let mut connection = SqliteConnection::establish(url).map_err(failed)?;
        // Dos corridas a la vez esperan en lugar de fallar
        connection.batch_execute("PRAGMA busy_timeout = 5000; PRAGMA foreign_keys = ON;").map_err(failed)?;
        connection.run_pending_migrations(MIGRATIONS).map_err(failed)?;
        Ok(Self { connection })
    }
}

impl RunStore for SqliteStore {
    fn save(&mut self, record: &RunRecord) -> Result<i32, StoreError> {
        self.connection
            .transaction(|connection| {
                let id = diesel::insert_into(runs::table)
                    .values((
                        runs::started_at.eq(record.started_at),
                        runs::commit_sha.eq(&record.commit),
                        runs::event.eq(&record.event),
                        runs::succeeded.eq(record.succeeded),
                        runs::cancelled.eq(record.cancelled),
                    ))
                    .returning(runs::id)
                    .get_result::<i32>(connection)?;
                for stage in &record.stages {
                    insert_stage(connection, id, stage)?;
                }
                let oldest = i64::from(id) - KEPT_RUNS;
                // Los despliegues se quedan: son lo único que dice qué hay puesto en cada ambiente
                let stale = runs::id
                    .le(i32::try_from(oldest).unwrap_or(0))
                    .and(runs::event.not_like("deploy %"))
                    .and(runs::event.not_like("rollback %"));
                diesel::delete(runs::table.filter(stale)).execute(connection)?;
                QueryResult::Ok(id)
            })
            .map_err(failed)
    }

    fn list(&mut self, only_failed: bool, limit: i64) -> Result<Vec<RunSummary>, StoreError> {
        let mut query = runs::table.into_boxed().order(runs::id.desc()).limit(limit);
        if only_failed {
            query = query.filter(runs::succeeded.eq(false));
        }
        let rows = query.select(RunRow::as_select()).load(&mut self.connection).map_err(failed)?;
        Ok(rows.into_iter().map(RunSummary::from).collect())
    }

    fn stages(&mut self, run_id: i32) -> Result<Vec<StageRecord>, StoreError> {
        let rows = stages::table
            .filter(stages::run_id.eq(run_id))
            .order(stages::id)
            .select(StageRow::as_select())
            .load(&mut self.connection)
            .map_err(failed)?;
        Ok(rows.into_iter().map(StageRecord::from).collect())
    }
}

fn insert_stage(connection: &mut SqliteConnection, run_id: i32, stage: &StageRecord) -> QueryResult<usize> {
    let row = NewStage {
        run_id,
        name: &stage.name,
        status: &stage.status,
        millis: stage.millis,
        log: &stage.log,
        offset_millis: stage.offset_millis,
        depends_on: stage.depends_on.join("\n"),
    };
    diesel::insert_into(stages::table).values(row).execute(connection)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(succeeded: bool) -> RunRecord {
        let stage = StageRecord {
            name: "tests".into(),
            status: "correcto".into(),
            millis: 5,
            log: "ok\n".into(),
            offset_millis: Some(1200),
            depends_on: vec!["lint".into(), "tipos".into()],
        };
        RunRecord {
            started_at: 1,
            commit: "abc".into(),
            event: "push".into(),
            succeeded,
            cancelled: false,
            stages: vec![stage],
        }
    }

    #[test]
    fn saves_filters_and_survives_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.db");
        let mut store = SqliteStore::open(&path).unwrap();
        let first = store.save(&record(true)).unwrap();
        let second = store.save(&record(false)).unwrap();
        drop(store);

        let mut store = SqliteStore::open(&path).unwrap();
        let ids = |runs: Vec<RunSummary>| runs.iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(store.list(false, 10).unwrap()), [second, first]);
        assert_eq!(ids(store.list(true, 10).unwrap()), [second]);
        let saved = store.stages(first).unwrap().remove(0);
        assert_eq!(saved.log, "ok\n");
        assert_eq!(saved.offset_millis, Some(1200));
        assert_eq!(saved.depends_on, ["lint", "tipos"]);
        assert!(store.stages(999).unwrap().is_empty());
    }

    #[test]
    fn old_deploys_survive_because_they_say_what_is_in_each_environment() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = SqliteStore::open(&dir.path().join("h.db")).unwrap();
        let deploy = store.save(&RunRecord { event: "deploy dev".into(), ..record(true) }).unwrap();
        for _ in 0..KEPT_RUNS {
            store.save(&record(true)).unwrap();
        }

        assert!(store.list(false, 1000).unwrap().iter().any(|r| r.id == deploy));
    }

    #[test]
    fn keeps_only_the_latest_runs_and_their_stages() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = SqliteStore::open(&dir.path().join("h.db")).unwrap();
        let first = store.save(&record(true)).unwrap();
        for _ in 0..KEPT_RUNS {
            store.save(&record(true)).unwrap();
        }
        assert_eq!(store.list(false, 1000).unwrap().len(), 100);
        assert!(store.stages(first).unwrap().is_empty());
    }
}
