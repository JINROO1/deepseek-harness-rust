use dsh_core::PluginManifest;
use dsh_plugin_host::PluginHost;
use dsh_proot::ProotConfig;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::Manager;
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

/// Lista los plugins descubiertos en el directorio de plugins de la app.
#[tauri::command]
async fn list_plugins(state: tauri::State<'_, AppState>) -> Result<Vec<PluginManifest>, String> {
    state.list_plugins().await
}

/// Ejecuta un comando dentro del rootfs Linux gestionado por PRoot.
#[tauri::command]
async fn proot_exec(
    state: tauri::State<'_, AppState>,
    program: String,
    args: Vec<String>,
) -> Result<String, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    state.proot_exec(&program, &args).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // Scoped Storage: todo el estado vive dentro del directorio privado de la app.
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir());
            let proot = ProotConfig {
                proot_bin: data_dir.join("proot"),
                rootfs_dir: data_dir.join("rootfs"),
                tmp_dir: data_dir.join("proot-tmp"),
                workdir: "/root".to_string(),
                bind_mounts: Vec::new(),
            };
            app.manage(AppState::new(data_dir.join("plugins"), proot));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![list_plugins, proot_exec])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
