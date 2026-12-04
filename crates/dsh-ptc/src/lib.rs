use dsh_core::{DshError, Result, Tool};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchCall {
    pub tool: String,
    pub args: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchResult {
    pub tool: String,
    pub ok: bool,
    pub output: Value,
}

/// Programmatic Tool Calling (PTC): ejecuta una secuencia de llamadas a herramientas
/// devolviendo los resultados estructurados de cada paso.
pub struct PtcRunner {
    tools: HashMap<String, Arc<dyn Tool>>,
}

impl PtcRunner {
    pub fn new() -> Self {
        Self {
            tools: HashMap::new(),
        }
    }

    pub fn register(&mut self, tool: Arc<dyn Tool>) {
        self.tools.insert(tool.name().to_string(), tool);
    }

    pub async fn run_batch(&self, calls: Vec<BatchCall>, stop_on_error: bool) -> Result<Vec<BatchResult>> {
        let mut results = Vec::with_capacity(calls.len());
        for call in calls {
            let tool = self
                .tools
                .get(&call.tool)
                .ok_or_else(|| DshError::ToolError(format!("Herramienta PTC desconocida: {}", call.tool)))?;
            match tool.execute(call.args).await {
                Ok(output) => results.push(BatchResult {
                    tool: call.tool,
                    ok: true,
                    output,
                }),
                Err(e) => {
                    results.push(BatchResult {
                        tool: call.tool,
                        ok: false,
                        output: Value::String(e.to_string()),
                    });
                    if stop_on_error {
                        break;
                    }
                }
            }
        }
        Ok(results)
    }
}

impl Default for PtcRunner {
    fn default() -> Self {
        Self::new()
    }
}
