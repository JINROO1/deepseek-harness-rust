use dsh_core::{Preset, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub model: String,
    pub preset: Preset,
    pub proot_enabled: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            model: "deepseek-chat".to_string(),
            preset: Preset::Standard,
            proot_enabled: true,
        }
    }
}

impl AppSettings {
    pub fn load_or_default(path: impl AsRef<Path>) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let raw = serde_json::to_string_pretty(self)
            .map_err(|e| dsh_core::DshError::Io(std::io::Error::other(e)))?;
        std::fs::write(path, raw)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_settings() {
        let s = AppSettings::default();
        assert_eq!(s.model, "deepseek-chat");
        assert!(s.proot_enabled);
    }
}
