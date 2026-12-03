//! Subagentes aislados sobre `dsh-agent` (equivalente al paquete `subagent` de DSH).
//!
//! Un subagente reutiliza el bucle agéntico completo de [`dsh_agent::Agent`] pero con
//! su propio historial y su propio límite de turnos, de forma que el agente principal
//! puede delegar una subtarea sin contaminar su contexto.

use dsh_agent::{Agent, AgentConfig, SubagentRunner};
use dsh_llm::DeepSeekClient;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Resultado de una ejecución de subagente.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentResult {
    pub id: String,
    pub task: String,
    pub output: String,
}

impl SubagentResult {
    pub fn new(task: impl Into<String>, output: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            task: task.into(),
            output: output.into(),
        }
    }
}

/// Prompt de sistema por defecto para subagentes.
pub const DEFAULT_SUBAGENT_PROMPT: &str =
    "Eres un subagente de DeepSeek Harness. Resuelve la subtarea delegada de forma concisa y devuelve solo el resultado final.";

/// Ejecuta una subtarea en un subagente aislado y devuelve su resultado.
pub async fn run_subagent(
    client: DeepSeekClient,
    config: AgentConfig,
    system_prompt: &str,
    task: &str,
) -> dsh_core::Result<SubagentResult> {
    let runner = SubagentRunner::new(client);
    let output = runner.run_task(&format!("{system_prompt}\n\nSubtarea:\n{task}"), config).await?;
    Ok(SubagentResult::new(task, output))
}

/// Igual que [`run_subagent`] pero acepta una toolset ya construida, de modo que el
/// subagente puede usar las mismas herramientas que el agente principal.
pub async fn run_subagent_with_tools(
    client: DeepSeekClient,
    config: AgentConfig,
    system_prompt: &str,
    task: &str,
    tools: Vec<std::sync::Arc<dyn dsh_core::Tool>>,
) -> dsh_core::Result<SubagentResult> {
    let mut agent = Agent::new(client, config);
    agent.push_system_message(system_prompt);
    for tool in tools {
        agent.register_tool(tool);
    }
    agent.push_user_message(task);
    let output = agent.run_turn().await?;
    Ok(SubagentResult::new(task, output))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subagent_result_serializes() {
        let res = SubagentResult::new("test", "ok");
        let json = serde_json::to_string(&res).unwrap();
        assert!(json.contains("\"output\":\"ok\""));
        assert!(!res.id.is_empty());
    }
}
