use dsh_core::{DshError, Result};
use serde::{Deserialize, Serialize};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshTarget {
    pub host: String,
    pub user: String,
    pub port: u16,
}

impl SshTarget {
    pub async fn exec(&self, remote_cmd: &str) -> Result<String> {
        let dest = format!("{}@{}", self.user, self.host);
        let out = Command::new("ssh")
            .arg("-p")
            .arg(self.port.to_string())
            .arg("-o")
            .arg("BatchMode=yes")
            .arg(&dest)
            .arg(remote_cmd)
            .output()
            .await
            .map_err(DshError::Io)?;

        if !out.status.success() {
            return Err(DshError::ToolError(
                String::from_utf8_lossy(&out.stderr).to_string(),
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }
}
