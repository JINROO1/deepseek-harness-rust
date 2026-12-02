//! Ajustes de la app: múltiples proveedores de IA (compatibles con OpenAI `/chat/completions`),
//! proveedor activo y preset, guardados en `filesDir/settings.json`.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub active_provider_id: String,
    pub providers: Vec<ProviderConfig>,
    pub preset: String,
    // Campos heredados (compatibilidad con versiones anteriores).
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub model: String,
}

pub fn default_providers() -> Vec<ProviderConfig> {
    vec![
        ProviderConfig {
            id: "deepseek".to_string(),
            name: "DeepSeek".to_string(),
            base_url: "https://api.deepseek.com/v1".to_string(),
            api_key: String::new(),
            model: "deepseek-chat".to_string(),
        },
        ProviderConfig {
            id: "openai".to_string(),
            name: "OpenAI".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            api_key: String::new(),
            model: "gpt-4o-mini".to_string(),
        },
        ProviderConfig {
            id: "openrouter".to_string(),
            name: "OpenRouter".to_string(),
            base_url: "https://openrouter.ai/api/v1".to_string(),
            api_key: String::new(),
            model: "deepseek/deepseek-chat".to_string(),
        },
        ProviderConfig {
            id: "ollama".to_string(),
            name: "Ollama (local)".to_string(),
            base_url: "http://127.0.0.1:11434/v1".to_string(),
            api_key: "ollama".to_string(),
            model: "qwen2.5:7b".to_string(),
        },
    ]
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            active_provider_id: "deepseek".to_string(),
            providers: default_providers(),
            preset: "standard".to_string(),
            api_key: String::new(),
            base_url: String::new(),
            model: String::new(),
        }
    }
}

impl Settings {
    /// Devuelve el proveedor activo (o el primero disponible).
    pub fn active_provider(&self) -> ProviderConfig {
        if let Some(p) = self
            .providers
            .iter()
            .find(|p| p.id == self.active_provider_id)
        {
            return p.clone();
        }
        self.providers
            .first()
            .cloned()
            .unwrap_or_else(|| ProviderConfig {
                id: "custom".to_string(),
                name: "Personalizado".to_string(),
                base_url: if self.base_url.is_empty() {
                    "https://api.deepseek.com/v1".to_string()
                } else {
                    self.base_url.clone()
                },
                api_key: self.api_key.clone(),
                model: if self.model.is_empty() {
                    "deepseek-chat".to_string()
                } else {
                    self.model.clone()
                },
            })
    }
}

pub fn load(path: &Path) -> Settings {
    let mut s: Settings = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    if s.providers.is_empty() {
        s.providers = default_providers();
    }
    if s.active_provider_id.is_empty() {
        s.active_provider_id = s.providers[0].id.clone();
    }
    s
}

pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| format!("No se pudieron guardar los ajustes: {e}"))
}
