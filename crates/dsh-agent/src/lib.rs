use dsh_core::{DshError, Message, Preset, Result, Role, Tool, ToolCall};
use dsh_llm::{ChatRequest, DeepSeekClient, FunctionDefinition, ToolDefinition};
use serde_json::Value;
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

    pub fn client(&self) -> &DeepSeekClient {
        &self.client
    }

    pub fn config(&self) -> &AgentConfig {
        &self.config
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

    /// Añade la respuesta del asistente al historial (usado por rutas con cuerpo JSON propio).
    pub fn push_assistant_message(&mut self, content: impl Into<String>) {
        self.history.push(Message {
            id: Uuid::new_v4(),
            role: Role::Assistant,
            content: content.into(),
            reasoning_content: None,
            tool_calls: None,
            tool_call_id: None,
        });
    }

    /// Inserta un mensaje completo ya construido al final del historial.
    pub fn push_message(&mut self, message: Message) {
        self.history.push(message);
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

    /// Definiciones de herramientas en formato OpenAI (`tools`).
    pub fn tool_definitions(&self) -> Option<Vec<ToolDefinition>> {
        if self.tools.is_empty() {
            return None;
        }
        let defs = self
            .tools
            .values()
            .map(|t| ToolDefinition {
                kind: "function".to_string(),
                function: FunctionDefinition {
                    name: t.name().to_string(),
                    description: t.description().to_string(),
                    parameters: t.parameters_schema(),
                },
            })
            .collect();
        Some(defs)
    }

    /// Ejecuta un único paso hacia el LLM (sin bucle automático de herramientas).
    pub async fn step(&mut self) -> Result<String> {
        let req = ChatRequest {
            model: self.config.model.clone(),
            messages: self.history.clone(),
            stream: false,
            tools: self.tool_definitions(),
        };
        let resp = self.client.chat(&req).await?;
        let text = resp
            .choices
            .first()
            .map(|c| c.content_text())
            .unwrap_or_default();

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

    /// Ejecuta el bucle agéntico completo con tool calling hasta `config.max_turns`.
    pub async fn run_turn(&mut self) -> Result<String> {
        let max_turns = self.config.max_turns.max(1);
        for _ in 0..max_turns {
            let req = ChatRequest {
                model: self.config.model.clone(),
                messages: self.history.clone(),
                stream: false,
                tools: self.tool_definitions(),
            };
            let resp = self.client.chat(&req).await?;
            let choice = resp
                .choices
                .first()
                .ok_or_else(|| DshError::LlmError("La respuesta del modelo no contiene choices".to_string()))?;
            let text = choice.content_text();
            let calls: Vec<ToolCall> = choice.tool_calls();

            self.history.push(Message {
                id: Uuid::new_v4(),
                role: Role::Assistant,
                content: text.clone(),
                reasoning_content: None,
                tool_calls: if calls.is_empty() { None } else { Some(calls.clone()) },
                tool_call_id: None,
            });

            if calls.is_empty() {
                return Ok(text);
            }

            for call in calls {
                let args: Value = call.arguments.clone();
                let tool_output = match self.run_tool_call(&call.id, &call.name, args).await {
                    Ok(out) => out,
                    Err(e) => format!("Error ejecutando {}: {e}", call.name),
                };
                // `run_tool_call` ya añade el mensaje `Role::Tool` al historial.
                let _ = tool_output;
            }
        }
        Err(DshError::LlmError(format!(
            "Se alcanzó el límite máximo de turnos ({max_turns}) sin respuesta final"
        )))
    }

    /// Ejecuta una llamada a herramienta registrada y guarda su resultado en el historial.
    pub async fn run_tool_call(&mut self, call_id: &str, name: &str, args: Value) -> Result<String> {
        let tool = self
            .tools
            .get(name)
            .ok_or_else(|| DshError::ToolError(format!("Unknown tool: {name}")))?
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


impl Agent {
    /// Igual que [`Agent::run_turn`] pero emitiendo cada fragmento de texto por `on_delta`.
    ///
    /// Si el proveedor no soporta streaming de forma correcta, el llamador puede caer
    /// de vuelta a [`Agent::run_turn`].
    pub async fn run_turn_streaming<F>(&mut self, mut on_delta: F) -> Result<String>
    where
        F: FnMut(&str) + Send,
    {
        let max_turns = self.config.max_turns.max(1);
        let mut full_text = String::new();
        for _ in 0..max_turns {
            let req = ChatRequest {
                model: self.config.model.clone(),
                messages: self.history.clone(),
                stream: true,
                tools: self.tool_definitions(),
            };
            let turn = self
                .client
                .chat_stream_turn(&req, &mut on_delta)
                .await?;
            let text = turn.text;
            let calls = turn.tool_calls;

            if !text.is_empty() {
                full_text.push_str(&text);
            }

            self.history.push(Message {
                id: Uuid::new_v4(),
                role: Role::Assistant,
                content: text.clone(),
                reasoning_content: None,
                tool_calls: if calls.is_empty() {
                    None
                } else {
                    Some(calls.clone())
                },
                tool_call_id: None,
            });

            if calls.is_empty() {
                return Ok(text);
            }

            for call in calls {
                if let Err(e) = self.run_tool_call(&call.id, &call.name, call.arguments).await {
                    self.history.push(Message {
                        id: Uuid::new_v4(),
                        role: Role::Tool,
                        content: format!("Error ejecutando {}: {e}", call.name),
                        reasoning_content: None,
                        tool_calls: None,
                        tool_call_id: Some(call.id.clone()),
                    });
                }
            }
        }
        Err(DshError::LlmError(format!(
            "Se alcanzó el límite máximo de turnos ({max_turns}) sin respuesta final"
        )))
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
        agent.run_turn().await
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
