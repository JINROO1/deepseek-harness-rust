use dsh_core::{Message, Role};

/// Compacta el historial manteniendo siempre los mensajes `System` y los últimos `keep_last` mensajes.
pub fn compact_history(messages: Vec<Message>, keep_last: usize) -> Vec<Message> {
    if messages.len() <= keep_last {
        return messages;
    }

    let mut system_msgs: Vec<Message> = messages
        .iter()
        .filter(|m| m.role == Role::System)
        .cloned()
        .collect();

    let non_system: Vec<Message> = messages
        .into_iter()
        .filter(|m| m.role != Role::System)
        .collect();

    let start = non_system.len().saturating_sub(keep_last);
    system_msgs.extend(non_system.into_iter().skip(start));
    system_msgs
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn msg(role: Role, text: &str) -> Message {
        Message {
            id: Uuid::new_v4(),
            role,
            content: text.to_string(),
            reasoning_content: None,
            tool_calls: None,
            tool_call_id: None,
        }
    }

    #[test]
    fn test_compact_preserves_system_and_recent() {
        let msgs = vec![
            msg(Role::System, "sys"),
            msg(Role::User, "u1"),
            msg(Role::Assistant, "a1"),
            msg(Role::User, "u2"),
        ];
        let compacted = compact_history(msgs, 2);
        assert_eq!(compacted.len(), 3);
        assert_eq!(compacted[0].content, "sys");
        assert_eq!(compacted[1].content, "a1");
        assert_eq!(compacted[2].content, "u2");
    }
}
