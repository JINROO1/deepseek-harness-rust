use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalConnector {
    pub slug: String,
    pub enabled: bool,
}
