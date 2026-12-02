use dsh_core::{DshError, Result};
use std::path::Path;

/// Valida que una ruta esté dentro del workspace permitido (prevención de path traversal).
pub fn ensure_within_workspace(workspace_root: &Path, target: &Path) -> Result<()> {
    let norm_root = workspace_root.canonicalize().unwrap_or_else(|_| workspace_root.to_path_buf());
    let norm_target = target.canonicalize().unwrap_or_else(|_| target.to_path_buf());
    if !norm_target.starts_with(&norm_root) {
        return Err(DshError::ToolError(format!(
            "Access denied outside workspace: {}",
            target.display()
        )));
    }
    Ok(())
}

/// Guardrail básico para bloquear comandos destructivos en el host.
pub fn validate_shell_command(cmd: &str) -> Result<()> {
    let blocked = ["rm -rf /", "mkfs.", ":(){ :|:& };:"];
    for pat in blocked {
        if cmd.contains(pat) {
            return Err(DshError::ToolError(format!("Blocked dangerous command: {pat}")));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_guardrail_blocks_destructive_cmd() {
        assert!(validate_shell_command("rm -rf /").is_err());
        assert!(validate_shell_command("ls -la").is_ok());
    }
}
