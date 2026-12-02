use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryEvent {
    pub name: String,
    pub duration_ms: u64,
    pub success: bool,
}

#[derive(Default)]
pub struct TelemetryRecorder {
    events: Vec<TelemetryEvent>,
}

impl TelemetryRecorder {
    pub fn record(&mut self, name: impl Into<String>, duration_ms: u64, success: bool) {
        self.events.push(TelemetryEvent {
            name: name.into(),
            duration_ms,
            success,
        });
    }

    pub fn events(&self) -> &[TelemetryEvent] {
        &self.events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_record_telemetry() {
        let mut rec = TelemetryRecorder::default();
        rec.record("llm.chat", 120, true);
        assert_eq!(rec.events().len(), 1);
    }
}
