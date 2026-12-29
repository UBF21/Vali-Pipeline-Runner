//! Lo que se guarda de cada corrida.

#[derive(Debug, Clone)]
pub struct RunRecord {
    /// Segundos desde 1970.
    pub started_at: i64,
    pub commit: String,
    pub event: String,
    pub succeeded: bool,
    pub cancelled: bool,
    pub stages: Vec<StageRecord>,
}

#[derive(Debug, Clone)]
pub struct StageRecord {
    pub name: String,
    pub status: String,
    pub millis: i64,
    pub log: String,
    /// Milisegundos desde que empezó la corrida; `None` si no llegó a empezar o es anterior a este dato.
    pub offset_millis: Option<i64>,
    pub depends_on: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RunSummary {
    pub id: i32,
    pub started_at: i64,
    pub commit: String,
    pub event: String,
    pub succeeded: bool,
    pub cancelled: bool,
}

#[derive(Debug, thiserror::Error)]
#[error("historial: {0}")]
pub struct StoreError(pub String);

pub trait RunStore {
    /// Devuelve el número de la corrida.
    fn save(&mut self, record: &RunRecord) -> Result<i32, StoreError>;
    /// De la más reciente a la más antigua.
    fn list(&mut self, only_failed: bool, limit: i64) -> Result<Vec<RunSummary>, StoreError>;
    fn stages(&mut self, run_id: i32) -> Result<Vec<StageRecord>, StoreError>;
}
