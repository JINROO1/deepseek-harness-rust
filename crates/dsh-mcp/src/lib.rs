use dsh_core::{DshError, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl JsonRpcRequest {
    pub fn new(id: u64, method: impl Into<String>, params: Option<Value>) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            method: method.into(),
            params,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
}

pub struct McpStdioClient {
    child: tokio::process::Child,
}

impl McpStdioClient {
    pub fn spawn(program: &str, args: &[&str]) -> std::io::Result<Self> {
        let child = tokio::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()?;
        Ok(Self { child })
    }

    pub async fn kill(&mut self) -> std::io::Result<()> {
        self.child.kill().await
    }
}

impl McpStdioClient {
    /// Envía una petición JSON-RPC y devuelve la respuesta correspondiente.
    pub async fn request(
        &mut self,
        method: &str,
        params: Option<Value>,
    ) -> Result<JsonRpcResponse> {
        let req = JsonRpcRequest::new(1, method, params);
        let mut line = serde_json::to_string(&req)
            .map_err(|e| DshError::ToolError(format!("JSON-RPC inválido: {e}")))?;
        line.push('\n');

        let stdin = self
            .child
            .stdin
            .as_mut()
            .ok_or_else(|| DshError::ToolError("stdin del servidor MCP cerrado".into()))?;
        stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|e| DshError::ToolError(format!("Error escribiendo al servidor MCP: {e}")))?;
        stdin
            .flush()
            .await
            .map_err(|e| DshError::ToolError(format!("Error vaciando stdin del servidor MCP: {e}")))?;

        let stdout = self
            .child
            .stdout
            .take()
            .ok_or_else(|| DshError::ToolError("stdout del servidor MCP ya consumido".into()))?;
        let mut reader = BufReader::new(stdout);
        let mut buf = String::new();
        loop {
            buf.clear();
            let read = reader
                .read_line(&mut buf)
                .await
                .map_err(|e| DshError::ToolError(format!("Error leyendo del servidor MCP: {e}")))?;
            if read == 0 {
                return Err(DshError::ToolError(
                    "El servidor MCP cerró la conexión sin responder".into(),
                ));
            }
            let trimmed = buf.trim();
            if trimmed.is_empty() {
                continue;
            }
            // Algunos servidores emiten notificaciones antes de la respuesta: se omiten.
            if let Ok(resp) = serde_json::from_str::<JsonRpcResponse>(trimmed) {
                if resp.id == req.id {
                    return Ok(resp);
                }
            }
        }
    }
}

/// Arranca un servidor MCP por stdio, ejecuta una única petición y lo termina.
pub async fn mcp_request(
    program: &str,
    args: &[String],
    method: &str,
    params: Option<Value>,
) -> Result<Value> {
    let argv: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut client = McpStdioClient::spawn(program, &argv)
        .map_err(|e| DshError::ToolError(format!("No se pudo iniciar {program}: {e}")))?;
    let result = client.request(method, params).await;
    let _ = client.kill().await;
    let resp = result?;
    if let Some(err) = resp.error {
        return Err(DshError::ToolError(format!("Error JSON-RPC: {err}")));
    }
    Ok(resp.result.unwrap_or(Value::Null))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcp_jsonrpc_serialization() {
        let req = JsonRpcRequest::new(1, "tools/list", None);
        let raw = serde_json::to_string(&req).unwrap();
        assert!(raw.contains("\"jsonrpc\":\"2.0\""));
        assert!(raw.contains("\"method\":\"tools/list\""));
    }
}
