use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TodoStatus {
    Pending,
    InProgress,
    Done,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    pub id: Uuid,
    pub title: String,
    pub status: TodoStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentPlan {
    pub goal: String,
    pub items: Vec<TodoItem>,
}

impl AgentPlan {
    pub fn new(goal: impl Into<String>) -> Self {
        Self {
            goal: goal.into(),
            items: Vec::new(),
        }
    }

    pub fn add_item(&mut self, title: impl Into<String>) {
        self.items.push(TodoItem {
            id: Uuid::new_v4(),
            title: title.into(),
            status: TodoStatus::Pending,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_agent_plan() {
        let mut plan = AgentPlan::new("Build Android APK");
        plan.add_item("Compile Rust crates");
        assert_eq!(plan.items.len(), 1);
    }
}
