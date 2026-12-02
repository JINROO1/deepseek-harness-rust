use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginBundle {
    pub id: String,
    pub version: String,
    pub files: Vec<String>,
}
