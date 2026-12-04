use dsh_core::{DshError, Message, Result, ToolCall};
use futures::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub struct DeepSeekClient {
    http: Client,
    api_key: String,
    base_url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolDefinition {
    #[serde(rename = "type")]
    pub kind: String,
    pub function: FunctionDefinition,
}

#[derive(Debug, Clone, Serialize)]
pub struct FunctionDefinition {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

#[derive(Debug, Serialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<ToolDefinition>>,
}

#[derive(Debug, Deserialize)]
pub struct ChatResponse {
    pub id: String,
    pub choices: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
pub struct Choice {
    pub index: usize,
    pub message: serde_json::Value,
}

impl Choice {
    pub fn content_text(&self) -> String {
        self.message
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    }

    pub fn tool_calls(&self) -> Vec<ToolCall> {
        self.message
            .get("tool_calls")
            .and_then(|v| serde_json::from_value::<Vec<ToolCall>>(v.clone()).ok())
            .unwrap_or_default()
    }
}


/// Resultado de un turno en streaming: texto acumulado y llamadas a herramientas.
#[derive(Debug, Default)]
pub struct StreamTurn {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
}

/// Acumulador de deltas SSE (texto + `tool_calls` fragmentados).
#[derive(Default)]
struct DeltaAccumulator {
    text: String,
    calls: std::collections::BTreeMap<u64, (String, String, String)>,
}

impl DeltaAccumulator {
    fn push(&mut self, delta: &serde_json::Value) -> String {
        let mut chunk = String::new();
        if let Some(content) = delta.get("content").and_then(|v| v.as_str()) {
            self.text.push_str(content);
            chunk.push_str(content);
        }
        if let Some(calls) = delta.get("tool_calls").and_then(|v| v.as_array()) {
            for call in calls {
                let index = call.get("index").and_then(|v| v.as_u64()).unwrap_or(0);
                let entry = self.calls.entry(index).or_default();
                if let Some(id) = call.get("id").and_then(|v| v.as_str()) {
                    if !id.is_empty() {
                        entry.0 = id.to_string();
                    }
                }
                if let Some(name) = call
                    .get("function")
                    .and_then(|f| f.get("name"))
                    .and_then(|v| v.as_str())
                {
                    if !name.is_empty() {
                        entry.1 = name.to_string();
                    }
                }
                if let Some(args) = call
                    .get("function")
                    .and_then(|f| f.get("arguments"))
                    .and_then(|v| v.as_str())
                {
                    entry.2.push_str(args);
                }
            }
        }
        chunk
    }

    fn finish(self) -> StreamTurn {
        let tool_calls = self
            .calls
            .into_values()
            .filter(|(_, name, _)| !name.is_empty())
            .map(|(id, name, args)| ToolCall {
                id: if id.is_empty() {
                    format!("call_{name}")
                } else {
                    id
                },
                name,
                arguments: serde_json::from_str(&args).unwrap_or(serde_json::Value::Null),
            })
            .collect();
        StreamTurn {
            text: self.text,
            tool_calls,
        }
    }
}


/// Envía un cuerpo JSON arbitrario a `/chat/completions` y devuelve el texto del
/// primer `choice`. Útil para bloques multimodales que `ChatRequest` no modela.
pub async fn chat_raw(client: &DeepSeekClient, body: &serde_json::Value) -> Result<String> {
    let resp = client.chat_raw_response(body).await?;
    Ok(resp
        .choices
        .first()
        .map(|c| c.content_text())
        .unwrap_or_default())
}

impl DeepSeekClient {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            http: Client::new(),
            api_key: api_key.into(),
            base_url: "https://api.deepseek.com/v1".to_string(),
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Envía un cuerpo JSON arbitrario y devuelve la respuesta tipada.
    pub async fn chat_raw_response(&self, body: &serde_json::Value) -> Result<ChatResponse> {
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.api_key)
            .json(body)
            .send()
            .await
            .map_err(|e| DshError::LlmError(e.to_string()))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(DshError::LlmError(format!("HTTP {status}: {text}")));
        }
        resp.json::<ChatResponse>()
            .await
            .map_err(|e| DshError::LlmError(e.to_string()))
    }

    pub async fn chat(&self, req: &ChatRequest) -> Result<ChatResponse> {
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.api_key)
            .json(req)
            .send()
            .await
            .map_err(|e| DshError::LlmError(e.to_string()))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(DshError::LlmError(format!("HTTP {status}: {text}")));
        }

        resp.json::<ChatResponse>()
            .await
            .map_err(|e| DshError::LlmError(e.to_string()))
    }


    /// Turno completo en streaming: invoca `on_delta` por cada fragmento de texto y
    /// devuelve el texto y las `tool_calls` acumuladas.
    pub async fn chat_stream_turn<F>(&self, req: &ChatRequest, mut on_delta: F) -> Result<StreamTurn>
    where
        F: FnMut(&str) + Send,
    {
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let mut stream_req = serde_json::to_value(req)
            .map_err(|e| DshError::LlmError(e.to_string()))?;
        if let Some(obj) = stream_req.as_object_mut() {
            obj.insert("stream".into(), serde_json::Value::Bool(true));
        }
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.api_key)
            .json(&stream_req)
            .send()
            .await
            .map_err(|e| DshError::LlmError(e.to_string()))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(DshError::LlmError(format!("HTTP {status}: {text}")));
        }

        let mut acc = DeltaAccumulator::default();
        let mut buffer = String::new();
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| DshError::LlmError(e.to_string()))?;
            buffer.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(pos) = buffer.find('\n') {
                let line: String = buffer.drain(..=pos).collect();
                let line = line.trim();
                if let Some(data) = line.strip_prefix("data:") {
                    let data = data.trim();
                    if data == "[DONE]" {
                        return Ok(acc.finish());
                    }
                    if let Ok(value) = serde_json::from_str::<serde_json::Value>(data) {
                        if let Some(delta) = value
                            .get("choices")
                            .and_then(|c| c.get(0))
                            .and_then(|c| c.get("delta"))
                        {
                            let text = acc.push(delta);
                            if !text.is_empty() {
                                on_delta(&text);
                            }
                        }
                    }
                }
            }
        }
        Ok(acc.finish())
    }

    pub async fn chat_stream(&self, req: &ChatRequest, tx: mpsc::Sender<String>) -> Result<()> {
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.api_key)
            .json(req)
            .send()
            .await
            .map_err(|e| DshError::LlmError(e.to_string()))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(DshError::LlmError(format!("HTTP {status}: {text}")));
        }

        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| DshError::LlmError(e.to_string()))?;
            let text = String::from_utf8_lossy(&bytes).to_string();
            for line in text.lines() {
                if let Some(data) = line.strip_prefix("data: ") {
                    if data.trim() == "[DONE]" {
                        return Ok(());
                    }
                    let _ = tx.send(data.to_string()).await;
                }
            }
        }
        Ok(())
    }
}
