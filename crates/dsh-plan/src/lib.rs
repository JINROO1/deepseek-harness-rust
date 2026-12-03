use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanStep {
    pub id: String,
    pub title: String,
    pub description: String,
    pub status: StepStatus,
    pub depends_on: Vec<String>,
    pub output: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionPlan {
    pub id: Uuid,
    pub goal: String,
    pub steps: Vec<PlanStep>,
}

impl ExecutionPlan {
    pub fn new(goal: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            goal: goal.into(),
            steps: Vec::new(),
        }
    }

    pub fn add_step(
        &mut self,
        id: impl Into<String>,
        title: impl Into<String>,
        description: impl Into<String>,
        depends_on: Vec<String>,
    ) {
        self.steps.push(PlanStep {
            id: id.into(),
            title: title.into(),
            description: description.into(),
            status: StepStatus::Pending,
            depends_on,
            output: None,
        });
    }

    /// Devuelve el siguiente paso pendiente cuyas dependencias ya estén completadas.
    pub fn next_ready_step(&self) -> Option<&PlanStep> {
        self.steps.iter().find(|step| {
            step.status == StepStatus::Pending
                && step.depends_on.iter().all(|dep| {
                    self.steps
                        .iter()
                        .any(|s| &s.id == dep && s.status == StepStatus::Completed)
                })
        })
    }

    pub fn set_status(&mut self, id: &str, status: StepStatus, output: Option<String>) -> bool {
        if let Some(step) = self.steps.iter_mut().find(|s| s.id == id) {
            step.status = status;
            if output.is_some() {
                step.output = output;
            }
            true
        } else {
            false
        }
    }

    pub fn is_finished(&self) -> bool {
        self.steps
            .iter()
            .all(|s| matches!(s.status, StepStatus::Completed | StepStatus::Failed | StepStatus::Skipped))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plan_dependencies() {
        let mut plan = ExecutionPlan::new("Construir proyecto");
        plan.add_step("1", "Preparar", "Crear estructura", vec![]);
        plan.add_step("2", "Compilar", "Ejecutar cargo build", vec!["1".into()]);

        assert_eq!(plan.next_ready_step().unwrap().id, "1");
        plan.set_status("1", StepStatus::Completed, Some("ok".into()));
        assert_eq!(plan.next_ready_step().unwrap().id, "2");
        plan.set_status("2", StepStatus::Completed, None);
        assert!(plan.is_finished());
    }
}
