use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcpEnvelope {
    pub id: Uuid,
    pub sender: String,
    pub recipient: String,
    pub payload: String,
}
