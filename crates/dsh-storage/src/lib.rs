use dsh_core::{DshError, Message, Result};
use rusqlite::{params, Connection};
use std::path::Path;

pub struct SessionStore {
    conn: Connection,
}

/// Resumen de una sesión almacenada.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionSummary {
    pub session_id: String,
    pub messages: i64,
    pub last_activity: i64,
}

/// Coincidencia de búsqueda dentro de las sesiones.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionHit {
    pub session_id: String,
    pub role: String,
    pub snippet: String,
    pub created_at: i64,
}

/// Recorta `content` alrededor de `query` para devolver un fragmento legible.
fn snippet(content: &str, query: &str) -> String {
    const WINDOW: usize = 120;
    let lower = content.to_lowercase();
    let needle = query.trim().to_lowercase();
    let center = if needle.is_empty() {
        0
    } else {
        lower.find(&needle).unwrap_or(0)
    };
    let start = center.saturating_sub(WINDOW / 2);
    let mut out: String = content
        .chars()
        .skip(start)
        .take(WINDOW)
        .collect::<String>()
        .replace('\n', " ");
    if start > 0 {
        out.insert(0, '…');
    }
    if content.chars().count() > start + WINDOW {
        out.push('…');
    }
    out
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

    /// Lista las sesiones guardadas con su número de mensajes y última actividad.
    pub fn list_sessions(&self) -> Result<Vec<SessionSummary>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT session_id, COUNT(*), COALESCE(MAX(created_at), 0)
                 FROM messages GROUP BY session_id ORDER BY 3 DESC",
            )
            .map_err(|e| DshError::Io(std::io::Error::other(e)))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(SessionSummary {
                    session_id: row.get(0)?,
                    messages: row.get(1)?,
                    last_activity: row.get(2)?,
                })
            })
            .map_err(|e| DshError::Io(std::io::Error::other(e)))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| DshError::Io(std::io::Error::other(e)))?);
        }
        Ok(out)
    }

    /// Busca `query` (sin distinguir mayúsculas) en el contenido de los mensajes.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SessionHit>> {
        let pattern = format!("%{}%", query.trim());
        let mut stmt = self
            .conn
            .prepare(
                "SELECT session_id, payload, created_at FROM messages
                 WHERE payload LIKE ?1 ORDER BY created_at DESC LIMIT ?2",
            )
            .map_err(|e| DshError::Io(std::io::Error::other(e)))?;
        let rows = stmt
            .query_map(params![pattern, limit as i64], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| DshError::Io(std::io::Error::other(e)))?;
        let mut hits = Vec::new();
        for r in rows {
            let (session_id, payload, created_at) =
                r.map_err(|e| DshError::Io(std::io::Error::other(e)))?;
            let msg: Message = serde_json::from_str(&payload)
                .map_err(|e| DshError::Io(std::io::Error::other(e)))?;
            hits.push(SessionHit {
                session_id,
                role: format!("{:?}", msg.role),
                snippet: snippet(&msg.content, query),
                created_at,
            });
        }
        Ok(hits)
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
