use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LspDiagnostic {
    pub file: String,
    pub line: u32,
    pub message: String,
    pub severity: String,
}

pub struct LspClient {
    pub server_cmd: String,
}

impl LspClient {
    pub fn new(server_cmd: impl Into<String>) -> Self {
        Self {
            server_cmd: server_cmd.into(),
        }
    }
}
