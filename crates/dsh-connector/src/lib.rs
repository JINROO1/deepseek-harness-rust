use async_trait::async_trait;
use dsh_core::{DshError, Result};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

#[async_trait]
pub trait Connector: Send + Sync {
    fn id(&self) -> &str;
    async fn call(&self, action: &str, params: Value) -> Result<Value>;
}

#[derive(Default)]
pub struct ConnectorRegistry {
    connectors: HashMap<String, Arc<dyn Connector>>,
}

impl ConnectorRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, connector: Arc<dyn Connector>) {
        self.connectors.insert(connector.id().to_string(), connector);
    }

    pub async fn dispatch(&self, id: &str, action: &str, params: Value) -> Result<Value> {
        let conn = self
            .connectors
            .get(id)
            .ok_or_else(|| DshError::ToolError(format!("Conector no encontrado: {id}")))?;
        conn.call(action, params).await
    }
}
