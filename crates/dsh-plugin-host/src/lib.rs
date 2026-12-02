use dsh_core::{DshError, PluginManifest, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::fs;

#[derive(Debug, Clone)]
pub struct LoadedPlugin {
    pub manifest: PluginManifest,
    pub root_dir: PathBuf,
}

pub struct PluginHost {
    plugins_dir: PathBuf,
    loaded: HashMap<String, LoadedPlugin>,
}

impl PluginHost {
    pub fn new(plugins_dir: impl Into<PathBuf>) -> Self {
        Self {
            plugins_dir: plugins_dir.into(),
            loaded: HashMap::new(),
        }
    }

    /// Scan `plugins_dir` for subdirectories containing `plugin.json`
    pub async fn discover_and_load(&mut self) -> Result<Vec<PluginManifest>> {
        if !self.plugins_dir.exists() {
            return Ok(Vec::new());
        }

        let mut entries = fs::read_dir(&self.plugins_dir).await?;
        let mut manifests = Vec::new();

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.is_dir() {
                let manifest_path = path.join("plugin.json");
                if manifest_path.exists() {
                    let raw = fs::read_to_string(&manifest_path).await?;
                    let manifest: PluginManifest = serde_json::from_str(&raw)
                        .map_err(|e| DshError::PluginError(format!("Invalid manifest: {e}")))?;
                    manifests.push(manifest.clone());
                    self.loaded.insert(
                        manifest.id.clone(),
                        LoadedPlugin {
                            manifest,
                            root_dir: path,
                        },
                    );
                }
            }
        }

        Ok(manifests)
    }

    pub fn get(&self, id: &str) -> Option<&LoadedPlugin> {
        self.loaded.get(id)
    }

    pub fn list_ui_entries(&self) -> Vec<(&str, &Path)> {
        self.loaded
            .values()
            .filter_map(|p| {
                p.manifest
                    .ui_entry
                    .as_deref()
                    .map(|entry| (p.manifest.id.as_str(), Path::new(entry)))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_discover_empty_dir() {
        let mut host = PluginHost::new(std::env::temp_dir().join("dsh_nonexistent_plugins"));
        let found = host.discover_and_load().await.unwrap();
        assert!(found.is_empty());
    }
}
