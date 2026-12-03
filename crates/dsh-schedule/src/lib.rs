//! Tareas programadas (equivalente al paquete `schedule` de DSH).
//!
//! Almacena la definición de cada tarea (expresión cron o intervalo) y calcula
//! cuándo debe ejecutarse la siguiente vez. La ejecución real la dispara el host
//! (Tauri/CLI) usando [`ScheduleStore::due`].

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleKind {
    Cron,
    /// Intervalo en segundos.
    Interval,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledTask {
    pub id: String,
    pub name: String,
    /// Expresión cron de 5 campos o número de segundos según `kind`.
    pub cron_or_interval: String,
    pub kind: ScheduleKind,
    pub command: String,
    pub enabled: bool,
    /// Marca de tiempo (epoch en segundos) de la última ejecución.
    pub last_run_epoch: Option<u64>,
}

impl ScheduledTask {
    /// ¿Está habilitada y vencida según `now_epoch`?
    pub fn is_due(&self, now_epoch: u64) -> bool {
        if !self.enabled {
            return false;
        }
        match self.kind {
            ScheduleKind::Interval => {
                let period: u64 = self.cron_or_interval.parse().unwrap_or(3600).max(1);
                match self.last_run_epoch {
                    None => true,
                    Some(last) => now_epoch.saturating_sub(last) >= period,
                }
            }
            // La evaluación cron real la hace el host; aquí solo marcamos elegibilidad.
            ScheduleKind::Cron => match self.last_run_epoch {
                None => true,
                Some(last) => now_epoch.saturating_sub(last) >= 60,
            },
        }
    }
}

#[derive(Clone, Default)]
pub struct ScheduleStore {
    tasks: Arc<Mutex<Vec<ScheduledTask>>>,
}

impl ScheduleStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Añade una tarea diaria/cron. Si `cron_or_interval` es numérico se trata
    /// como intervalo en segundos.
    pub async fn add(
        &self,
        name: impl Into<String>,
        cron_or_interval: impl Into<String>,
        command: impl Into<String>,
    ) -> ScheduledTask {
        let spec = cron_or_interval.into();
        let kind = if spec.parse::<u64>().is_ok() {
            ScheduleKind::Interval
        } else {
            ScheduleKind::Cron
        };
        let task = ScheduledTask {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            cron_or_interval: spec,
            kind,
            command: command.into(),
            enabled: true,
            last_run_epoch: None,
        };
        self.tasks.lock().await.push(task.clone());
        task
    }

    pub async fn list(&self) -> Vec<ScheduledTask> {
        self.tasks.lock().await.clone()
    }

    /// Habilita o deshabilita una tarea.
    pub async fn set_enabled(&self, id: &str, enabled: bool) -> bool {
        let mut guard = self.tasks.lock().await;
        match guard.iter_mut().find(|t| t.id == id) {
            Some(task) => {
                task.enabled = enabled;
                true
            }
            None => false,
        }
    }

    pub async fn remove(&self, id: &str) -> bool {
        let mut guard = self.tasks.lock().await;
        let before = guard.len();
        guard.retain(|t| t.id != id);
        guard.len() != before
    }

    /// Marca una tarea como ejecutada en `now_epoch`.
    pub async fn mark_run(&self, id: &str, now_epoch: u64) {
        if let Some(task) = self.tasks.lock().await.iter_mut().find(|t| t.id == id) {
            task.last_run_epoch = Some(now_epoch);
        }
    }

    /// Devuelve las tareas vencidas en `now_epoch`.
    pub async fn due(&self, now_epoch: u64) -> Vec<ScheduledTask> {
        self.tasks
            .lock()
            .await
            .iter()
            .filter(|t| t.is_due(now_epoch))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn schedule_add_and_list() {
        let store = ScheduleStore::new();
        store
            .add("Backup", "0 * * * *", "tar -czf /tmp/b.tgz /root")
            .await;
        assert_eq!(store.list().await.len(), 1);
        assert_eq!(store.list().await[0].kind, ScheduleKind::Cron);
    }

    #[tokio::test]
    async fn interval_task_becomes_due() {
        let store = ScheduleStore::new();
        let task = store.add("Ping", "60", "echo ping").await;
        assert_eq!(task.kind, ScheduleKind::Interval);
        assert_eq!(store.due(100).await.len(), 1);
        store.mark_run(&task.id, 100).await;
        assert!(store.due(120).await.is_empty());
        assert_eq!(store.due(200).await.len(), 1);
    }

    #[tokio::test]
    async fn disabled_tasks_are_not_due() {
        let store = ScheduleStore::new();
        let task = store.add("Ping", "60", "echo ping").await;
        assert!(store.set_enabled(&task.id, false).await);
        assert!(store.due(10_000).await.is_empty());
    }
}
