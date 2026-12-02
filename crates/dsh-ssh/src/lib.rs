use dsh_core::{DshError, Result};
use serde::{Deserialize, Serialize};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshTarget {
    pub host: String,
    pub user: String,
    pub port: u16,
    pub identity_file: Option<String>,
}

impl SshTarget {
    pub fn new(user: impl Into<String>, host: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            user: user.into(),
            port: 22,
            identity_file: None,
        }
    }

    pub async fn exec(&self, command: &str) -> Result<String> {
        let mut cmd = Command::new("ssh");
        cmd.arg("-p").arg(self.port.to_string());
        cmd.arg("-o").arg("BatchMode=yes");
        if let Some(key) = &self.identity_file {
            cmd.arg("-i").arg(key);
        }
        cmd.arg(format!("{}@{}", self.user, self.host));
        cmd.arg(command);

        let out = cmd
            .output()
            .await
            .map_err(|e| DshError::ToolError(format!("Error ejecutando ssh: {e}")))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(DshError::ToolError(format!("SSH falló: {err}")));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}
