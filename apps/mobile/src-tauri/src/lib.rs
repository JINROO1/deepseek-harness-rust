mod android;
mod commands;
mod pty;
mod rootfs;
mod settings;

use crate::pty::PtyHandle;
use crate::settings::Settings;
use dsh_agent::Agent;
use dsh_jobs::JobManager;
use dsh_plugin_host::PluginHost;
use dsh_schedule::ScheduleStore;
use dsh_storage::SessionStore;
use dsh_todo::TodoStore;
use dsh_proot::ProotConfig;
use dsh_telemetry::Telemetry;
use std::path::PathBuf;
use std::sync::{Arc, Mutex as StdMutex};
use tauri::Manager;
use tokio::sync::Mutex;

pub struct AgentState {
    pub agent: Agent,
    pub signature: String,
}

pub struct AppState {
    pub plugin_host: Arc<Mutex<PluginHost>>,
    pub proot: ProotConfig,
    pub native_lib_dir: Option<PathBuf>,
    pub plugins_dir: PathBuf,
    pub skills_dir: PathBuf,
    pub settings_path: PathBuf,
    pub settings: Arc<Mutex<Settings>>,
    pub agent: Arc<Mutex<Option<AgentState>>>,
    pub pty: Arc<StdMutex<Option<PtyHandle>>>,
    pub telemetry: Telemetry,
    pub jobs: JobManager,
    pub todos: TodoStore,
    pub schedules: ScheduleStore,
    /// Sesiones persistidas en SQLite (`filesDir/sessions.db`).
    pub storage: Arc<StdMutex<Option<SessionStore>>>,
    /// Traza de ejecución (llamadas a herramientas) para la vista de trayectoria.
    pub trace: Arc<Mutex<Vec<serde_json::Value>>>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("dsh-mobile"));
            let cache_dir = app
                .path()
                .app_cache_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("dsh-mobile-cache"));
            let _ = std::fs::create_dir_all(&data_dir);
            let _ = std::fs::create_dir_all(&cache_dir);

            let native_lib_dir = android::native_library_dir();
            // En Android 10+ (targetSdk >= 29) sólo se pueden ejecutar binarios desde
            // `nativeLibraryDir`, donde Gradle extrae `jniLibs/arm64-v8a/libproot.so` y
            // `libproot_loader.so` con permisos 0755.
            let proot_bin = native_lib_dir
                .as_ref()
                .map(|dir| dir.join("libproot.so"))
                .unwrap_or_else(|| data_dir.join("proot"));
            let loader_bin = native_lib_dir
                .as_ref()
                .map(|dir| dir.join("libproot_loader.so"));

            let mut bind_mounts = Vec::new();
            for host in ["/dev", "/proc", "/sys", "/system", "/apex", "/vendor", "/product"] {
                let path = PathBuf::from(host);
                if path.exists() {
                    bind_mounts.push((path, host.to_string()));
                }
            }

            let proot = ProotConfig {
                proot_bin,
                loader_bin,
                rootfs_dir: data_dir.join("rootfs"),
                tmp_dir: cache_dir.join("proot-tmp"),
                workdir: "/root".to_string(),
                bind_mounts,
                proot_args: vec!["--link2symlink".to_string()],
            };

            let plugins_dir = data_dir.join("plugins");
            let skills_dir = data_dir.join("skills");
            let _ = std::fs::create_dir_all(&skills_dir);
            let settings_path = data_dir.join("settings.json");
            let storage = SessionStore::open(data_dir.join("sessions.db")).ok();
            let loaded_settings = settings::load(&settings_path);

            app.manage(AppState {
                plugin_host: Arc::new(Mutex::new(PluginHost::new(plugins_dir.clone()))),
                proot,
                native_lib_dir,
                plugins_dir,
                skills_dir,
                settings_path,
                settings: Arc::new(Mutex::new(loaded_settings)),
                agent: Arc::new(Mutex::new(None)),
                pty: Arc::new(StdMutex::new(None)),
                telemetry: Telemetry::new(),
                jobs: JobManager::new(),
                todos: TodoStore::new(),
                schedules: ScheduleStore::new(),
                storage: Arc::new(StdMutex::new(storage)),
                trace: Arc::new(Mutex::new(Vec::new())),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::env_status,
            commands::env_setup,
            commands::proot_exec,
            commands::list_plugins,
            commands::plugin_ui,
            commands::rootfs_list,
            commands::rootfs_read,
            commands::rootfs_write,
            commands::get_settings,
            commands::save_settings,
            commands::agent_chat,
            commands::agent_chat_stream,
            commands::agent_chat_attachments,
            commands::agent_reset,
            commands::get_telemetry,
            commands::list_jobs,
            commands::list_skills,
            commands::save_skill,
            commands::list_todos,
            commands::todo_add,
            commands::todo_set_status,
            commands::schedule_add,
            commands::schedule_control,
            commands::list_schedules,
            commands::list_sessions,
            commands::save_session,
            commands::load_session,
            commands::search_sessions,
            commands::list_trace,
            commands::answer_interaction,
            commands::export_chat_markdown,
            pty::pty_open,
            pty::pty_write,
            pty::pty_resize,
            pty::pty_close,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
