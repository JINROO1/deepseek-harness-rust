use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalSettings {
    pub default_model: String,
    pub base_url: String,
    pub max_turns: usize,
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            default_model: "deepseek-chat".to_string(),
            base_url: "https://api.deepseek.com/v1".to_string(),
            max_turns: 12,
        }
    }
}

impl GlobalSettings {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
}
