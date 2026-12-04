use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountProfile {
    pub id: String,
    pub display_name: String,
    pub email: Option<String>,
}

impl Default for AccountProfile {
    fn default() -> Self {
        Self {
            id: "local".to_string(),
            display_name: "Usuario Local".to_string(),
            email: None,
        }
    }
}
