use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractionPrompt {
    pub id: Uuid,
    pub question: String,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractionResponse {
    pub prompt_id: Uuid,
    pub selected: String,
}

impl InteractionPrompt {
    pub fn new(question: impl Into<String>, options: Vec<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            question: question.into(),
            options,
        }
    }
}
