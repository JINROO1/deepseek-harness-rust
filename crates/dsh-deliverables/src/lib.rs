use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Deliverable {
    pub title: String,
    pub path: PathBuf,
    pub mime_type: String,
}

impl Deliverable {
    pub fn new(title: impl Into<String>, path: impl Into<PathBuf>, mime_type: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            path: path.into(),
            mime_type: mime_type.into(),
        }
    }
}
