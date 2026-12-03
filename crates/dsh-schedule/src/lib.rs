use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledTask {
    pub id: String,
    pub name: String,
    pub cron_or_interval: String,
    pub command: String,
    pub enabled: bool,
}

#[derive(Clone, Default)]
pub struct ScheduleStore {
    tasks: Arc<Mutex<Vec<ScheduledTask>>>,
}

impl ScheduleStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn add(
        &self,
        name: impl Into<String>,
        cron_or_interval: impl Into<String>,
        command: impl Into<String>,
    ) -> ScheduledTask {
        let task = ScheduledTask {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            cron_or_interval: cron_or_interval.into(),
            command: command.into(),
            enabled: true,
        };
        self.tasks.lock().await.push(task.clone());
        task
    }

    pub async fn list(&self) -> Vec<ScheduledTask> {
        self.tasks.lock().await.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn schedule_add_and_list() {
        let store = ScheduleStore::new();
        store.add("Backup", "0 * * * *", "tar -czf /tmp/b.tgz /root").await;
        assert_eq!(store.list().await.len(), 1);
    }
}
