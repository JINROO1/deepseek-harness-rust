use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedbackEntry {
    pub message_id: Uuid,
    pub rating: i8,
    pub comment: Option<String>,
}

impl FeedbackEntry {
    pub fn new(message_id: Uuid, rating: i8, comment: Option<String>) -> Self {
        Self {
            message_id,
            rating,
            comment,
        }
    }
}
