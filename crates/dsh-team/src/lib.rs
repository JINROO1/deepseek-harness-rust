use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamMember {
    pub id: String,
    pub role: String,
    pub system_prompt: String,
    pub model: String,
}

#[derive(Debug, Default)]
pub struct AgentTeam {
    members: HashMap<String, TeamMember>,
}

impl AgentTeam {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_member(&mut self, member: TeamMember) {
        self.members.insert(member.id.clone(), member);
    }

    pub fn get(&self, id: &str) -> Option<&TeamMember> {
        self.members.get(id)
    }

    pub fn list(&self) -> Vec<&TeamMember> {
        self.members.values().collect()
    }
}
