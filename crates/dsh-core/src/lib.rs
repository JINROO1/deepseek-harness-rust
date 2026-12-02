use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum DshError {
    #[error("Tool execution failed: {0}")]
    ToolError(String),
    #[error("LLM error: {0}")]
    LlmError(String),
    #[error("Plugin error: {0}")]
    PluginError(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, DshError>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: Uuid,
    pub role: Role,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    Standard,
    Ptc,
    Minimal,
    Creative,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Optional relative path to the frontend ES module / Web Component bundle
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ui_entry: Option<String>,
    /// Optional backend entrypoint (WASM, JS, or native command)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backend_entry: Option<String>,
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn parameters_schema(&self) -> Value;
    async fn execute(&self, args: Value) -> Result<Value>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plugin_manifest_deserialization() {
        let json = r#"{
            "id": "com.dsh.creator-ui",
            "name": "Creator UI Plugin",
            "version": "0.1.0",
            "description": "Dynamic UI plugin",
            "permissions": ["fs:read"],
            "ui_entry": "dist/index.js"
        }"#;
        let manifest: PluginManifest = serde_json::from_str(json).unwrap();
        assert_eq!(manifest.id, "com.dsh.creator-ui");
        assert_eq!(manifest.ui_entry.as_deref(), Some("dist/index.js"));
    }
}
