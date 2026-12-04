//! Lista de tareas del agente (equivalente al paquete `todo` de DSH).
//!
//! Cada tarea tiene id estable, título y estado. El almacén es clonable y seguro
//! para usarse desde varias herramientas y comandos Tauri a la vez.

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TodoStatus {
    #[default]
    Pending,
    InProgress,
    Done,
    Blocked,
}

impl TodoStatus {
    /// Interpreta un estado escrito por el modelo (`"done"`, `"in_progress"`, ...).
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "pending" | "pendiente" => Some(Self::Pending),
            "in_progress" | "in-progress" | "doing" | "en_progreso" => Some(Self::InProgress),
            "done" | "completado" | "completed" => Some(Self::Done),
            "blocked" | "bloqueado" => Some(Self::Blocked),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoItem {
    pub id: String,
    pub title: String,
    pub status: TodoStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoSummary {
    pub total: usize,
    pub pending: usize,
    pub in_progress: usize,
    pub done: usize,
    pub blocked: usize,
}

impl TodoSummary {
    pub fn of(items: &[TodoItem]) -> Self {
        let count = |status: TodoStatus| items.iter().filter(|i| i.status == status).count();
        Self {
            total: items.len(),
            pending: count(TodoStatus::Pending),
            in_progress: count(TodoStatus::InProgress),
            done: count(TodoStatus::Done),
            blocked: count(TodoStatus::Blocked),
        }
    }
}

#[derive(Clone, Default)]
pub struct TodoStore {
    items: Arc<Mutex<Vec<TodoItem>>>,
}

impl TodoStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Añade una tarea pendiente y la devuelve.
    pub async fn add(&self, title: impl Into<String>) -> TodoItem {
        let item = TodoItem {
            id: Uuid::new_v4().to_string(),
            title: title.into(),
            status: TodoStatus::Pending,
        };
        self.items.lock().await.push(item.clone());
        item
    }

    /// Reemplaza la lista completa (usado al reanudar una sesión).
    pub async fn replace(&self, items: Vec<TodoItem>) {
        *self.items.lock().await = items;
    }

    /// Cambia el estado de una tarea; devuelve `false` si el id no existe.
    pub async fn set_status(&self, id: &str, status: TodoStatus) -> bool {
        let mut guard = self.items.lock().await;
        match guard.iter_mut().find(|i| i.id == id) {
            Some(item) => {
                item.status = status;
                true
            }
            None => false,
        }
    }

    /// Busca una tarea por título exacto (atajo cómodo para el modelo).
    pub async fn find_by_title(&self, title: &str) -> Option<TodoItem> {
        self.items
            .lock()
            .await
            .iter()
            .find(|i| i.title == title)
            .cloned()
    }

    /// Elimina una tarea; devuelve `true` si existía.
    pub async fn remove(&self, id: &str) -> bool {
        let mut guard = self.items.lock().await;
        let before = guard.len();
        guard.retain(|i| i.id != id);
        guard.len() != before
    }

    /// Vacía la lista.
    pub async fn clear(&self) {
        self.items.lock().await.clear();
    }

    pub async fn list(&self) -> Vec<TodoItem> {
        self.items.lock().await.clone()
    }

    pub async fn summary(&self) -> TodoSummary {
        TodoSummary::of(&self.items.lock().await)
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
        assert_eq!(store.summary().await.done, 1);
    }

    #[tokio::test]
    async fn todo_remove_and_unknown_id() {
        let store = TodoStore::new();
        let item = store.add("Tarea").await;
        assert!(!store.set_status("inexistente", TodoStatus::Done).await);
        assert!(store.remove(&item.id).await);
        assert!(store.list().await.is_empty());
    }

    #[tokio::test]
    async fn todo_status_parse() {
        assert_eq!(TodoStatus::parse("done"), Some(TodoStatus::Done));
        assert_eq!(TodoStatus::parse("en_progreso"), Some(TodoStatus::InProgress));
        assert_eq!(TodoStatus::parse("???"), None);
    }
}
