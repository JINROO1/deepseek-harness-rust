use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentChunk {
    pub index: usize,
    pub content: String,
}

/// Divide un documento en fragmentos de como máximo `max_chars` caracteres respetando líneas.
pub fn chunk_text(text: &str, max_chars: usize) -> Vec<DocumentChunk> {
    let max_chars = max_chars.max(1);
    let mut chunks = Vec::new();
    let mut current = String::new();

    for line in text.lines() {
        if !current.is_empty() && current.len() + line.len() + 1 > max_chars {
            chunks.push(DocumentChunk {
                index: chunks.len(),
                content: std::mem::take(&mut current),
            });
        }
        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(line);
    }
    if !current.is_empty() {
        chunks.push(DocumentChunk {
            index: chunks.len(),
            content: current,
        });
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chunk_text() {
        let chunks = chunk_text("linea1\nlinea2\nlinea3", 10);
        assert!(chunks.len() >= 2);
    }
}
