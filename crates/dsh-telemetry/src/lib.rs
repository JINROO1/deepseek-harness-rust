use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    pub llm_requests: u64,
    pub tool_calls: u64,
    pub tool_errors: u64,
    pub tool_durations_ms: HashMap<String, u64>,
}

#[derive(Clone, Default)]
pub struct Telemetry {
    llm_requests: Arc<AtomicU64>,
    tool_calls: Arc<AtomicU64>,
    tool_errors: Arc<AtomicU64>,
    tool_durations_ms: Arc<Mutex<HashMap<String, u64>>>,
}

impl Telemetry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_llm_request(&self) {
        self.llm_requests.fetch_add(1, Ordering::Relaxed);
    }

    pub async fn record_tool_call(&self, name: &str, duration_ms: u64, ok: bool) {
        self.tool_calls.fetch_add(1, Ordering::Relaxed);
        if !ok {
            self.tool_errors.fetch_add(1, Ordering::Relaxed);
        }
        let mut map = self.tool_durations_ms.lock().await;
        *map.entry(name.to_string()).or_insert(0) += duration_ms;
    }

    pub async fn snapshot(&self) -> TelemetrySnapshot {
        TelemetrySnapshot {
            llm_requests: self.llm_requests.load(Ordering::Relaxed),
            tool_calls: self.tool_calls.load(Ordering::Relaxed),
            tool_errors: self.tool_errors.load(Ordering::Relaxed),
            tool_durations_ms: self.tool_durations_ms.lock().await.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_telemetry_counts() {
        let t = Telemetry::new();
        t.record_llm_request();
        t.record_tool_call("proot_shell", 42, true).await;
        t.record_tool_call("proot_shell", 8, false).await;
        let snap = t.snapshot().await;
        assert_eq!(snap.llm_requests, 1);
        assert_eq!(snap.tool_calls, 2);
        assert_eq!(snap.tool_errors, 1);
        assert_eq!(*snap.tool_durations_ms.get("proot_shell").unwrap(), 50);
    }
}
