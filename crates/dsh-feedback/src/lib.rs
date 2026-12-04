use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rating {
    Positive,
    Negative,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedbackEntry {
    pub id: Uuid,
    pub message_id: Uuid,
    pub rating: Rating,
    pub comment: Option<String>,
}

#[derive(Debug, Default)]
pub struct FeedbackLog {
    entries: Vec<FeedbackEntry>,
}

impl FeedbackLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, message_id: Uuid, rating: Rating, comment: Option<String>) -> Uuid {
        let id = Uuid::new_v4();
        self.entries.push(FeedbackEntry {
            id,
            message_id,
            rating,
            comment,
        });
        id
    }

    pub fn list(&self) -> &[FeedbackEntry] {
        &self.entries
    }
}
