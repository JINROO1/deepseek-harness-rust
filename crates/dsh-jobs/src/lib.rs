use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobRecord {
    pub id: Uuid,
    pub name: String,
    pub status: JobStatus,
    pub logs: Vec<String>,
    pub error: Option<String>,
}

#[derive(Clone, Default)]
pub struct JobManager {
    jobs: Arc<Mutex<HashMap<Uuid, JobRecord>>>,
}

impl JobManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn create(&self, name: impl Into<String>) -> Uuid {
        let id = Uuid::new_v4();
        let record = JobRecord {
            id,
            name: name.into(),
            status: JobStatus::Queued,
            logs: Vec::new(),
            error: None,
        };
        self.jobs.lock().await.insert(id, record);
        id
    }

    pub async fn set_status(&self, id: Uuid, status: JobStatus, error: Option<String>) {
        if let Some(job) = self.jobs.lock().await.get_mut(&id) {
            job.status = status;
            job.error = error;
        }
    }

    pub async fn append_log(&self, id: Uuid, line: impl Into<String>) {
        if let Some(job) = self.jobs.lock().await.get_mut(&id) {
            job.logs.push(line.into());
        }
    }

    pub async fn get(&self, id: Uuid) -> Option<JobRecord> {
        self.jobs.lock().await.get(&id).cloned()
    }

    pub async fn list(&self) -> Vec<JobRecord> {
        self.jobs.lock().await.values().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_job_lifecycle() {
        let mgr = JobManager::new();
        let id = mgr.create("rootfs-extract").await;
        mgr.set_status(id, JobStatus::Running, None).await;
        mgr.append_log(id, "Extrayendo...").await;
        mgr.set_status(id, JobStatus::Completed, None).await;

        let job = mgr.get(id).await.unwrap();
        assert_eq!(job.status, JobStatus::Completed);
        assert_eq!(job.logs.len(), 1);
    }
}
