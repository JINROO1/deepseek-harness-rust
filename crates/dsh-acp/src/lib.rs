use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcpMessage {
    pub id: Uuid,
    pub from: String,
    pub to: String,
    pub kind: String,
    pub payload: Value,
}

impl AcpMessage {
    pub fn new(
        from: impl Into<String>,
        to: impl Into<String>,
        kind: impl Into<String>,
        payload: Value,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            from: from.into(),
            to: to.into(),
            kind: kind.into(),
            payload,
        }
    }
}
