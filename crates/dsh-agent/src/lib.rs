use dsh_core::{Message, Preset, Result, Role, Tool};
use dsh_llm::{ChatRequest, DeepSeekClient};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

pub struct AgentConfig {
    pub model: String,
    pub preset: Preset,
    pub max_turns: usize,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            model: "deepseek-chat".to_string(),
            preset: Preset::Standard,
            max_turns: 12,
        }
    }
}

pub struct Agent {
    client: DeepSeekClient,
    config: AgentConfig,
    tools: HashMap<String, Arc<dyn Tool>>,
    history: Vec<Message>,
}

impl Agent {
    pub fn new(client: DeepSeekClient, config: AgentConfig) -> Self {
        Self {
            client,
            config,
            tools: HashMap::new(),
            history: Vec::new(),
        }
    }

    pub fn register_tool(&mut self, tool: Arc<dyn Tool>) {
        self.tools.insert(tool.name().to_string(), tool);
    }

    pub fn history(&self) -> &[Message] {
        &self.history
    }

    pub fn push_user_message(&mut self, content: impl Into<String>) {
        self.history.push(Message {
            id: Uuid::new_v4(),
            role: Role::User,
            content: content.into(),
            reasoning_content: None,
            tool_calls: None,
            tool_call_id: None,
        });
    }

    /// Inserta un mensaje de sistema (instrucciones iniciales) al principio del historial.
    pub fn push_system_message(&mut self, content: impl Into<String>) {
        self.history.insert(
            0,
            Message {
                id: Uuid::new_v4(),
                role: Role::System,
                content: content.into(),
                reasoning_content: None,
                tool_calls: None,
                tool_call_id: None,
            },
        );
    }

    /// Vacía el historial de la conversación.
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub async fn step(&mut self) -> Result<String> {
        let req = ChatRequest {
            model: self.config.model.clone(),
            messages: self.history.clone(),
            stream: false,
        };
        let resp = self.client.chat(&req).await?;
        let text = resp
            .choices
            .first()
            .and_then(|c| c.message.get("content"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        self.history.push(Message {
            id: Uuid::new_v4(),
            role: Role::Assistant,
            content: text.clone(),
            reasoning_content: None,
            tool_calls: None,
            tool_call_id: None,
        });

        Ok(text)
    }

    /// Execute an iterative tool-calling loop up to `config.max_turns`.
    pub async fn run_tool_call(&mut self, call_id: &str, name: &str, args: serde_json::Value) -> Result<String> {
        let tool = self
            .tools
            .get(name)
            .ok_or_else(|| dsh_core::DshError::ToolError(format!("Unknown tool: {name}")))?
            .clone();

        let output = tool.execute(args).await?;
        let serialized = output.to_string();

        self.history.push(Message {
            id: Uuid::new_v4(),
            role: Role::Tool,
            content: serialized.clone(),
            reasoning_content: None,
            tool_calls: None,
            tool_call_id: Some(call_id.to_string()),
        });

        Ok(serialized)
    }
}

pub struct SubagentRunner {
    client: DeepSeekClient,
}

impl SubagentRunner {
    pub fn new(client: DeepSeekClient) -> Self {
        Self { client }
    }

    pub async fn run_task(&self, prompt: &str, config: AgentConfig) -> Result<String> {
        let mut agent = Agent::new(self.client.clone(), config);
        agent.push_user_message(prompt);
        agent.step().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_agent_history_and_config() {
        let client = DeepSeekClient::new("test-key");
        let mut agent = Agent::new(client, AgentConfig::default());
        agent.push_user_message("Hola");
        assert_eq!(agent.history().len(), 1);
        assert_eq!(agent.history()[0].role, Role::User);
    }
}
