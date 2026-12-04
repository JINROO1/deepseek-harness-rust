use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LspRequest {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    pub params: Value,
}

impl LspRequest {
    pub fn new(id: u64, method: impl Into<String>, params: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            method: method.into(),
            params,
        }
    }

    /// Codifica la petición con cabecera `Content-Length` según la especificación LSP.
    pub fn encode_frame(&self) -> serde_json::Result<String> {
        let body = serde_json::to_string(self)?;
        Ok(format!("Content-Length: {}\r\n\r\n{}", body.len(), body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lsp_frame() {
        let req = LspRequest::new(1, "initialize", serde_json::json!({}));
        let frame = req.encode_frame().unwrap();
        assert!(frame.starts_with("Content-Length: "));
        assert!(frame.contains("\"method\":\"initialize\""));
    }
}
