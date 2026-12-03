use dsh_core::{DshError, Result};
use reqwest::Client;

pub struct WebFetcher {
    client: Client,
}

impl WebFetcher {
    pub fn new() -> Self {
        Self {
            client: Client::new(),
        }
    }

    pub async fn fetch_text(&self, url: &str) -> Result<String> {
        let resp = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|e| DshError::ToolError(e.to_string()))?;
        resp.text()
            .await
            .map_err(|e| DshError::ToolError(e.to_string()))
    }
}

impl Default for WebFetcher {
    fn default() -> Self {
        Self::new()
    }
}
