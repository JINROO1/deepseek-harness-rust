use async_trait::async_trait;
use dsh_core::{DshError, Result, Tool};
use serde_json::{json, Value};
use std::path::PathBuf;
use tokio::fs;
use tokio::process::Command;

pub struct ReadFileTool {
    pub workspace_root: PathBuf,
}

#[async_trait]
impl Tool for ReadFileTool {
    fn name(&self) -> &str {
        "read_file"
    }

    fn description(&self) -> &str {
        "Read a UTF-8 text file from the workspace."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" }
            },
            "required": ["path"]
        })
    }

    async fn execute(&self, args: Value) -> Result<Value> {
        let rel = args
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| DshError::ToolError("Missing 'path' argument".into()))?;
        let target = self.workspace_root.join(rel);
        let content = fs::read_to_string(&target).await?;
        Ok(json!({ "content": content }))
    }
}

pub struct ShellTool {
    pub workspace_root: PathBuf,
}

#[async_trait]
impl Tool for ShellTool {
    fn name(&self) -> &str {
        "shell"
    }

    fn description(&self) -> &str {
        "Execute a shell command in the workspace."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "command": { "type": "string" }
            },
            "required": ["command"]
        })
    }

    async fn execute(&self, args: Value) -> Result<Value> {
        let cmd = args
            .get("command")
            .and_then(|v| v.as_str())
            .ok_or_else(|| DshError::ToolError("Missing 'command' argument".into()))?;

        let output = Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .current_dir(&self.workspace_root)
            .output()
            .await?;

        Ok(json!({
            "exit_code": output.status.code(),
            "stdout": String::from_utf8_lossy(&output.stdout),
            "stderr": String::from_utf8_lossy(&output.stderr),
        }))
    }
}

pub struct EditFileTool {
    pub workspace_root: PathBuf,
}

#[async_trait]
impl Tool for EditFileTool {
    fn name(&self) -> &str {
        "edit_file"
    }

    fn description(&self) -> &str {
        "Replace exact `old_text` with `new_text` in a workspace file."
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "old_text": { "type": "string" },
                "new_text": { "type": "string" }
            },
            "required": ["path", "old_text", "new_text"]
        })
    }

    async fn execute(&self, args: Value) -> Result<Value> {
        let rel = args.get("path").and_then(|v| v.as_str()).ok_or_else(|| DshError::ToolError("Missing 'path'".into()))?;
        let old_text = args.get("old_text").and_then(|v| v.as_str()).ok_or_else(|| DshError::ToolError("Missing 'old_text'".into()))?;
        let new_text = args.get("new_text").and_then(|v| v.as_str()).ok_or_else(|| DshError::ToolError("Missing 'new_text'".into()))?;

        let target = self.workspace_root.join(rel);
        let content = fs::read_to_string(&target).await?;
        let count = content.matches(old_text).count();
        if count != 1 {
            return Err(DshError::ToolError(format!("Expected 1 match for old_text, found {count}")));
        }
        let updated = content.replacen(old_text, new_text, 1);
        fs::write(&target, updated).await?;
        Ok(json!({ "status": "ok", "path": rel }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_shell_tool() {
        let tool = ShellTool {
            workspace_root: std::env::temp_dir(),
        };
        let res = tool.execute(json!({ "command": "echo hello_dsh" })).await.unwrap();
        assert_eq!(res["exit_code"], 0);
        assert!(res["stdout"].as_str().unwrap().contains("hello_dsh"));
    }
}
