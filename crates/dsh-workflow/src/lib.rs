use dsh_core::{DshError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

pub type WorkflowFuture<'a> = Pin<Box<dyn Future<Output = Result<String>> + Send + 'a>>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowReport {
    pub name: String,
    pub outputs: HashMap<String, String>,
}

pub struct Workflow {
    name: String,
    steps: Vec<(String, Box<dyn Fn(&HashMap<String, String>) -> WorkflowFuture<'_> + Send + Sync>)>,
}

impl Workflow {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            steps: Vec::new(),
        }
    }

    pub fn add_step<F>(mut self, id: impl Into<String>, f: F) -> Self
    where
        F: Fn(&HashMap<String, String>) -> WorkflowFuture<'_> + Send + Sync + 'static,
    {
        self.steps.push((id.into(), Box::new(f)));
        self
    }

    pub async fn run(&self) -> Result<WorkflowReport> {
        let mut outputs = HashMap::new();
        for (id, step) in &self.steps {
            let res = step(&outputs)
                .await
                .map_err(|e| DshError::ToolError(format!("Workflow '{}' falló en '{id}': {e}", self.name)))?;
            outputs.insert(id.clone(), res);
        }
        Ok(WorkflowReport {
            name: self.name.clone(),
            outputs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_workflow_execution() {
        let wf = Workflow::new("demo")
            .add_step("a", |_| Box::pin(async { Ok("uno".to_string()) }))
            .add_step("b", |ctx| {
                let prev = ctx.get("a").cloned().unwrap_or_default();
                Box::pin(async move { Ok(format!("{prev}-dos")) })
            });
        let report = wf.run().await.unwrap();
        assert_eq!(report.outputs.get("b").unwrap(), "uno-dos");
    }
}
