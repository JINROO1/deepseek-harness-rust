use dsh_core::{DshError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageSnapshot {
    pub url: String,
    pub status: u16,
    pub body: String,
}

pub struct BrowserClient {
    http: reqwest::Client,
}

impl BrowserClient {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::new(),
        }
    }

    pub async fn fetch(&self, url: &str) -> Result<PageSnapshot> {
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| DshError::ToolError(format!("Error HTTP: {e}")))?;
        let status = resp.status().as_u16();
        let body = resp
            .text()
            .await
            .map_err(|e| DshError::ToolError(e.to_string()))?;
        Ok(PageSnapshot {
            url: url.to_string(),
            status,
            body,
        })
    }
}

impl Default for BrowserClient {
    fn default() -> Self {
        Self::new()
    }
}
