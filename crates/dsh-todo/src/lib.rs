use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TodoStatus {
    Pending,
    InProgress,
    Done,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    pub id: String,
    pub title: String,
    pub status: TodoStatus,
}

#[derive(Clone, Default)]
pub struct TodoStore {
    items: Arc<Mutex<Vec<TodoItem>>>,
}

impl TodoStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn add(&self, title: impl Into<String>) -> TodoItem {
        let item = TodoItem {
            id: Uuid::new_v4().to_string(),
            title: title.into(),
            status: TodoStatus::Pending,
        };
        self.items.lock().await.push(item.clone());
        item
    }

    pub async fn set_status(&self, id: &str, status: TodoStatus) -> bool {
        let mut guard = self.items.lock().await;
        if let Some(item) = guard.iter_mut().find(|i| i.id == id) {
            item.status = status;
            true
        } else {
            false
        }
    }

    pub async fn list(&self) -> Vec<TodoItem> {
        self.items.lock().await.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn todo_lifecycle() {
        let store = TodoStore::new();
        let item = store.add("Compilar APK").await;
        assert!(store.set_status(&item.id, TodoStatus::Done).await);
        assert_eq!(store.list().await[0].status, TodoStatus::Done);
    }
}
