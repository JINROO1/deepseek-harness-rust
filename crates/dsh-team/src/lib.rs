use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamMember {
    pub name: String,
    pub role: String,
}

#[derive(Default)]
pub struct AgentTeam {
    pub members: Vec<TeamMember>,
}

impl AgentTeam {
    pub fn add_member(&mut self, name: impl Into<String>, role: impl Into<String>) {
        self.members.push(TeamMember {
            name: name.into(),
            role: role.into(),
        });
    }
}
