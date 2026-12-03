use dsh_agent::{Agent, AgentConfig};
use dsh_llm::DeepSeekClient;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentResult {
    pub id: String,
    pub task: String,
    pub output: String,
}

pub async fn run_subagent(
    client: DeepSeekClient,
    config: AgentConfig,
    system_prompt: &str,
    task: &str,
) -> dsh_core::Result<SubagentResult> {
    let mut agent = Agent::new(client, config);
    agent.push_system_message(system_prompt);
    let output = agent.run_turn(task).await?;
    Ok(SubagentResult {
        id: Uuid::new_v4().to_string(),
        task: task.to_string(),
        output,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subagent_result_serializes() {
        let res = SubagentResult {
            id: "1".into(),
            task: "test".into(),
            output: "ok".into(),
        };
        assert!(serde_json::to_string(&res).unwrap().contains("ok"));
    }
}
