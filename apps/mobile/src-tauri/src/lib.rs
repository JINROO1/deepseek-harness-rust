use dsh_core::PluginManifest;
use dsh_plugin_host::PluginHost;
use dsh_proot::ProotConfig;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

pub struct AppState {
    pub plugin_host: Arc<Mutex<PluginHost>>,
    pub proot: ProotConfig,
}

impl AppState {
    pub fn new(plugins_dir: PathBuf, proot: ProotConfig) -> Self {
        Self {
            plugin_host: Arc::new(Mutex::new(PluginHost::new(plugins_dir))),
            proot,
        }
    }

    pub async fn list_plugins(&self) -> Result<Vec<PluginManifest>, String> {
        let mut host = self.plugin_host.lock().await;
        host.discover_and_load().await.map_err(|e| e.to_string())
    }

    pub async fn proot_exec(&self, program: &str, args: &[&str]) -> Result<String, String> {
        let mut cmd = self.proot.build_command(program, args);
        let out = cmd.output().await.map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
