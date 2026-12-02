use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PtcExecution {
    pub script: String,
    pub result: Option<Value>,
}

impl PtcExecution {
    pub fn new(script: impl Into<String>) -> Self {
        Self {
            script: script.into(),
            result: None,
        }
    }
}
