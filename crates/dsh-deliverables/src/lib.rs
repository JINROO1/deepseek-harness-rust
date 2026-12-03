use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Deliverable {
    pub id: Uuid,
    pub title: String,
    pub path: PathBuf,
    pub mime_type: String,
}

#[derive(Debug, Default)]
pub struct DeliverableRegistry {
    items: Vec<Deliverable>,
}

impl DeliverableRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &mut self,
        title: impl Into<String>,
        path: impl Into<PathBuf>,
        mime_type: impl Into<String>,
    ) -> Uuid {
        let id = Uuid::new_v4();
        self.items.push(Deliverable {
            id,
            title: title.into(),
            path: path.into(),
            mime_type: mime_type.into(),
        });
        id
    }

    pub fn list(&self) -> &[Deliverable] {
        &self.items
    }
}
