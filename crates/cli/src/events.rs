//! La corrida como datos, para la aplicación de escritorio: un objeto JSON por línea.

use serde_json::{Value, json};
use vali_core::plan::ExecutionPlan;
use vali_core::ports::{RunEvent, RunReport, StageStatus};

pub fn plan_json(plan: &ExecutionPlan) -> Value {
    let stages: Vec<Value> = plan.stages.iter().map(|s| json!({"name": s.name, "dependsOn": s.depends_on})).collect();
    let omitted: Vec<Value> = plan.omitted.iter().map(|o| json!({"name": o.stage, "reason": o.reason})).collect();
    json!({"type": "plan", "stages": stages, "omitted": omitted})
}

pub fn event_json(event: &RunEvent) -> Value {
    match event {
        RunEvent::Preparing(message) => json!({"type": "preparing", "message": message}),
        RunEvent::Warning(message) => json!({"type": "warning", "message": message}),
        RunEvent::StageStarted { stage } => json!({"type": "stageStarted", "stage": stage}),
        RunEvent::StepStarted { stage, step } => json!({"type": "stepStarted", "stage": stage, "step": step}),
        RunEvent::Output { stage, line } => json!({"type": "output", "stage": stage, "line": line}),
        RunEvent::StepFinished { stage, step, ok, elapsed } => {
            json!({"type": "stepFinished", "stage": stage, "step": step, "ok": ok, "seconds": elapsed.as_secs_f64()})
        }
        RunEvent::StageProblem { stage, message } => {
            json!({"type": "stageProblem", "stage": stage, "message": message})
        }
        RunEvent::StageFinished { stage, status, elapsed } => {
            let status = status_name(*status);
            json!({"type": "stageFinished", "stage": stage, "status": status, "seconds": elapsed.as_secs_f64()})
        }
    }
}

pub fn finished_json(report: &RunReport) -> Value {
    let result = match (report.cancelled(), report.succeeded()) {
        (true, _) => "cancelled",
        (false, true) => "passed",
        (false, false) => "failed",
    };
    // Los omitidos y cancelados nunca llegan a emitir su fin de stage
    let stages: Vec<Value> =
        report.stages.iter().map(|s| json!({"name": s.name, "status": status_name(s.status)})).collect();
    json!({"type": "finished", "result": result, "stages": stages})
}

fn status_name(status: StageStatus) -> &'static str {
    match status {
        StageStatus::Passed => "passed",
        StageStatus::Reported => "reported",
        StageStatus::Failed => "failed",
        StageStatus::TimedOut => "timedOut",
        StageStatus::Skipped => "skipped",
        StageStatus::Cancelled => "cancelled",
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vali_core::ports::StageReport;
    use vali_core::spec::{Event, PipelineSpec};

    use super::*;

    #[test]
    fn the_plan_carries_the_graph_and_what_is_left_out() {
        let spec = r#"{"schemaVersion":1,"name":"p","triggers":[{"event":"pullRequest"},{"event":"push"}],"stages":[
            {"name":"uno","steps":[{"run":"true"}]},
            {"name":"dos","dependsOn":["uno"],"steps":[{"run":"true"}]},
            {"name":"tres","when":["push"],"steps":[{"run":"true"}]}]}"#;
        let plan = vali_core::plan::compile(&PipelineSpec::from_json(spec).unwrap(), Event::PullRequest).unwrap();

        let value = plan_json(&plan);

        assert_eq!(value["type"], "plan");
        assert_eq!(value["stages"], json!([{"name":"uno","dependsOn":[]},{"name":"dos","dependsOn":["uno"]}]));
        // Lo que es de otro evento no está ni entre los omitidos
        assert_eq!(value["omitted"], json!([]));
    }

    #[test]
    fn each_event_has_its_type_and_fields() {
        let finished = RunEvent::StageFinished {
            stage: "uno".into(),
            status: StageStatus::TimedOut,
            elapsed: Duration::from_millis(1500),
        };
        let output = RunEvent::Output { stage: "uno".into(), line: "hola \"tú\"\n".into() };

        assert_eq!(
            event_json(&finished),
            json!({"type":"stageFinished","stage":"uno","status":"timedOut","seconds":1.5})
        );
        assert_eq!(event_json(&output)["line"], "hola \"tú\"\n");
        // Una sola línea aunque la salida traiga saltos
        assert!(!event_json(&output).to_string().contains('\n'));
    }

    #[test]
    fn the_end_says_how_the_run_went() {
        let report =
            |status| RunReport { stages: vec![StageReport { name: "uno".into(), status, elapsed: Duration::ZERO }] };

        assert_eq!(finished_json(&report(StageStatus::Passed))["result"], "passed");
        assert_eq!(finished_json(&report(StageStatus::Failed))["result"], "failed");
        assert_eq!(finished_json(&report(StageStatus::Cancelled))["result"], "cancelled");
    }
}
