use dsh_core::{DshError, Message, Result};
use rusqlite::{params, Connection};
use std::path::Path;

pub struct SessionStore {
    conn: Connection,
}

impl SessionStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path).map_err(|e| DshError::Io(std::io::Error::other(e)))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                payload TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );",
        )
        .map_err(|e| DshError::Io(std::io::Error::other(e)))?;
        Ok(Self { conn })
    }

    pub fn save_message(&self, session_id: &str, msg: &Message, ts: i64) -> Result<()> {
        let payload = serde_json::to_string(msg)
            .map_err(|e| DshError::Io(std::io::Error::other(e)))?;
        self.conn
            .execute(
                "INSERT OR REPLACE INTO messages (id, session_id, payload, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![msg.id.to_string(), session_id, payload, ts],
            )
            .map_err(|e| DshError::Io(std::io::Error::other(e)))?;
        Ok(())
    }

    pub fn load_session(&self, session_id: &str) -> Result<Vec<Message>> {
        let mut stmt = self
            .conn
            .prepare("SELECT payload FROM messages WHERE session_id = ?1 ORDER BY created_at ASC")
            .map_err(|e| DshError::Io(std::io::Error::other(e)))?;

        let rows = stmt
            .query_map(params![session_id], |row| row.get::<_, String>(0))
            .map_err(|e| DshError::Io(std::io::Error::other(e)))?;

        let mut messages = Vec::new();
        for r in rows {
            let raw = r.map_err(|e| DshError::Io(std::io::Error::other(e)))?;
            let msg: Message = serde_json::from_str(&raw)
                .map_err(|e| DshError::Io(std::io::Error::other(e)))?;
            messages.push(msg);
        }
        Ok(messages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core::Role;
    use uuid::Uuid;

    #[test]
    fn test_save_and_load_session() {
        let store = SessionStore::open(":memory:").unwrap();
        let msg = Message {
            id: Uuid::new_v4(),
            role: Role::User,
            content: "Hola SQLite".into(),
            reasoning_content: None,
            tool_calls: None,
            tool_call_id: None,
        };
        store.save_message("sess-1", &msg, 100).unwrap();
        let loaded = store.load_session("sess-1").unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].content, "Hola SQLite");
    }
}
