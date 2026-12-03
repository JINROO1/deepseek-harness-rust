//! Comandos de Tauri expuestos a la UI móvil (`window.__TAURI__.core.invoke`).

use crate::settings::Settings;
use crate::{rootfs, AppState};
use async_trait::async_trait;
use dsh_agent::{Agent, AgentConfig};
use dsh_core::{DshError, PluginManifest, Preset, Tool};
use dsh_llm::DeepSeekClient;
use dsh_proot::ProotConfig;
use dsh_telemetry::Telemetry;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

/// Estado del entorno Linux (rootfs + PRoot) para la barra de estado de la UI.
#[derive(Serialize)]
pub struct EnvStatus {
    ready: bool,
    rootfs_ready: bool,
    proot_ready: bool,
    loader_ready: bool,
    rootfs_dir: String,
    proot_bin: String,
    loader_bin: Option<String>,
    native_lib_dir: Option<String>,
    plugins_dir: String,
    version: String,
}

impl EnvStatus {
    fn from_state(state: &AppState) -> Self {
        let rootfs_ready = rootfs::rootfs_ready(&state.proot.rootfs_dir);
        let proot_ready = state.proot.proot_bin.is_file();
        let loader_ready = state
            .proot
            .loader_bin
            .as_ref()
            .map(|path| path.is_file())
            .unwrap_or(false);
        Self {
            ready: rootfs_ready && proot_ready && loader_ready,
            rootfs_ready,
            proot_ready,
            loader_ready,
            rootfs_dir: state.proot.rootfs_dir.to_string_lossy().into_owned(),
            proot_bin: state.proot.proot_bin.to_string_lossy().into_owned(),
            loader_bin: state
                .proot
                .loader_bin
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            native_lib_dir: state
                .native_lib_dir
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            plugins_dir: state.plugins_dir.to_string_lossy().into_owned(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }
}

#[tauri::command]
pub fn env_status(state: State<'_, AppState>) -> EnvStatus {
    EnvStatus::from_state(&state)
}

/// Prepara el entorno: extrae el rootfs y copia los plugins incluidos en el APK.
#[tauri::command]
pub async fn env_setup(app: AppHandle, state: State<'_, AppState>) -> Result<EnvStatus, String> {
    let rootfs_dir = state.proot.rootfs_dir.clone();
    let tmp_dir = state.proot.tmp_dir.clone();
    let plugins_dir = state.plugins_dir.clone();
    let emitter = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        rootfs::ensure_rootfs(&rootfs_dir, &tmp_dir, &|msg| {
            let _ = emitter.emit("setup-progress", msg);
        })?;
        rootfs::ensure_plugins(&plugins_dir, &|msg| {
            let _ = emitter.emit("setup-progress", msg);
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(EnvStatus::from_state(&state))
}

#[derive(Serialize)]
pub struct ExecOutput {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// Ejecuta un programa dentro del rootfs (sin PTY) y devuelve su salida.
#[tauri::command]
pub async fn proot_exec(
    state: State<'_, AppState>,
    program: String,
    args: Vec<String>,
) -> Result<ExecOutput, String> {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut cmd = state.proot.build_command(&program, &refs);
    let out = cmd
        .output()
        .await
        .map_err(|e| format!("No se pudo ejecutar {}: {e}", state.proot.proot_bin.display()))?;
    Ok(ExecOutput {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

/// Lista los plugins descubiertos en el directorio de plugins de la app.
#[tauri::command]
pub async fn list_plugins(state: State<'_, AppState>) -> Result<Vec<PluginManifest>, String> {
    let mut host = state.plugin_host.lock().await;
    host.discover_and_load().await.map_err(|e| e.to_string())
}

/// Devuelve el HTML de la UI declarada por un plugin (`ui_entry`).
#[tauri::command]
pub async fn plugin_ui(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let host = state.plugin_host.lock().await;
    let plugin = host
        .get(&id)
        .ok_or_else(|| format!("Plugin no encontrado: {id}"))?;
    let entry = plugin
        .manifest
        .ui_entry
        .as_deref()
        .ok_or_else(|| format!("El plugin {id} no declara ui_entry"))?;
    let mut relative = PathBuf::new();
    for part in entry.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err("ui_entry no puede salir del directorio del plugin".to_string()),
            other => relative.push(other),
        }
    }
    let file = plugin.root_dir.join(relative);
    std::fs::read_to_string(&file)
        .map_err(|e| format!("No se pudo leer {}: {e}", file.display()))
}

#[derive(Serialize)]
pub struct FileEntry {
    name: String,
    path: String,
    is_dir: bool,
    is_symlink: bool,
    size: u64,
}

/// Traduce una ruta del guest (`/etc/passwd`) a una ruta dentro del rootfs, sin permitir `..`.
fn resolve_rootfs_path(rootfs: &Path, path: &str) -> Result<PathBuf, String> {
    let mut out = rootfs.to_path_buf();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err("Ruta no permitida".to_string()),
            other => out.push(other),
        }
    }
    Ok(out)
}

fn join_guest_path(dir: &str, name: &str) -> String {
    format!("{}/{}", dir.trim_end_matches('/'), name)
}

/// Lista un directorio del rootfs.
#[tauri::command]
pub async fn rootfs_list(state: State<'_, AppState>, path: String) -> Result<Vec<FileEntry>, String> {
    if !rootfs::rootfs_ready(&state.proot.rootfs_dir) {
        return Err(
            "El rootfs Ubuntu aún no está listo. Pulsa «Reintentar» en la barra superior."
                .to_string(),
        );
    }
    let dir = resolve_rootfs_path(&state.proot.rootfs_dir, &path)?;
    let read = std::fs::read_dir(&dir).map_err(|e| format!("No se pudo leer {path}: {e}"))?;
    let mut entries = Vec::new();
    for item in read {
        let item = item.map_err(|e| e.to_string())?;
        let link_meta = std::fs::symlink_metadata(item.path()).ok();
        let is_symlink = link_meta
            .as_ref()
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(false);
        let meta = std::fs::metadata(item.path()).ok().or(link_meta);
        let name = item.file_name().to_string_lossy().into_owned();
        entries.push(FileEntry {
            path: join_guest_path(&path, &name),
            name,
            is_dir: meta.as_ref().map(|meta| meta.is_dir()).unwrap_or(false),
            is_symlink,
            size: meta.as_ref().map(|meta| meta.len()).unwrap_or(0),
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

/// Lee un fichero de texto del rootfs (máximo 1 MiB).
#[tauri::command]
pub async fn rootfs_read(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let file = resolve_rootfs_path(&state.proot.rootfs_dir, &path)?;
    let meta = std::fs::metadata(&file).map_err(|e| format!("No se pudo abrir {path}: {e}"))?;
    if meta.is_dir() {
        return Err(format!("{path} es un directorio"));
    }
    if meta.len() > 1024 * 1024 {
        return Err(format!("{path} es demasiado grande ({} bytes)", meta.len()));
    }
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Escribe un fichero de texto en el rootfs.
#[tauri::command]
pub async fn rootfs_write(
    state: State<'_, AppState>,
    path: String,
    content: String,
) -> Result<(), String> {
    let file = resolve_rootfs_path(&state.proot.rootfs_dir, &path)?;
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&file, content).map_err(|e| format!("No se pudo guardar {path}: {e}"))
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    Ok(state.settings.lock().await.clone())
}

#[tauri::command]
pub async fn save_settings(state: State<'_, AppState>, settings: Settings) -> Result<(), String> {
    crate::settings::save(&state.settings_path, &settings)?;
    *state.settings.lock().await = settings;
    Ok(())
}

fn parse_preset(name: &str) -> Preset {
    match name {
        "ptc" => Preset::Ptc,
        "minimal" => Preset::Minimal,
        "creative" => Preset::Creative,
        _ => Preset::Standard,
    }
}

fn system_prompt(settings: &Settings) -> String {
    let style = match parse_preset(&settings.preset) {
        Preset::Standard => "Responde de forma clara y equilibrada.",
        Preset::Ptc => "Sé preciso y técnico: muestra comandos y pasos concretos.",
        Preset::Minimal => "Responde con la mínima extensión posible.",
        Preset::Creative => "Propón alternativas y soluciones creativas.",
    };
    format!(
        "Eres DeepSeek Harness, un asistente que se ejecuta en un dispositivo Android dentro de un \
         rootfs Ubuntu 24.04 (arm64) gestionado por PRoot. El usuario puede ejecutar comandos en la \
         pestaña Terminal y explorar ficheros en la pestaña Archivos. {style}"
    )
}

struct ProotShellTool {
    proot: ProotConfig,
    app: AppHandle,
    telemetry: dsh_telemetry::Telemetry,
}

#[async_trait]
impl Tool for ProotShellTool {
    fn name(&self) -> &str {
        "proot_shell"
    }

    fn description(&self) -> &str {
        "Ejecuta un comando de shell dentro del entorno Ubuntu 24.04 (PRoot)"
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "Comando a ejecutar con /bin/sh -c" }
            },
            "required": ["command"]
        })
    }

    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let cmd_str = args["command"]
            .as_str()
            .ok_or_else(|| DshError::ToolError("Falta el parámetro 'command'".to_string()))?;
        for blocked in ["rm -rf /", "mkfs.", ":(){"] {
            if cmd_str.contains(blocked) {
                return Err(DshError::ToolError(format!(
                    "Comando bloqueado por política de seguridad: contiene '{blocked}'"
                )));
            }
        }
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "proot_shell", "status": "running", "detail": cmd_str }),
        );
        if !rootfs::rootfs_ready(&self.proot.rootfs_dir) {
            self.telemetry
                .record_tool_call("proot_shell", started.elapsed().as_millis() as u64, false)
                .await;
            let _ = self.app.emit(
                "agent-tool",
                json!({ "tool": "proot_shell", "status": "error", "detail": "rootfs no listo" }),
            );
            return Err(DshError::ToolError("El rootfs Ubuntu aún no está listo".to_string()));
        }
        let mut cmd = self.proot.build_command("/bin/sh", &["-c", cmd_str]);
        let res = cmd.output().await.map_err(|e| DshError::ToolError(e.to_string()));
        let ms = started.elapsed().as_millis() as u64;
        match res {
            Ok(out) => {
                self.telemetry.record_tool_call("proot_shell", ms, true).await;
                let _ = self.app.emit(
                    "agent-tool",
                    json!({ "tool": "proot_shell", "status": "done", "detail": cmd_str }),
                );
                Ok(json!({
                    "exit_code": out.status.code(),
                    "stdout": String::from_utf8_lossy(&out.stdout),
                    "stderr": String::from_utf8_lossy(&out.stderr),
                }))
            }
            Err(e) => {
                self.telemetry.record_tool_call("proot_shell", ms, false).await;
                let _ = self.app.emit(
                    "agent-tool",
                    json!({ "tool": "proot_shell", "status": "error", "detail": e.to_string() }),
                );
                Err(e)
            }
        }
    }
}

struct RootfsReadTool {
    rootfs_dir: PathBuf,
    app: AppHandle,
    telemetry: dsh_telemetry::Telemetry,
}

#[async_trait]
impl Tool for RootfsReadTool {
    fn name(&self) -> &str {
        "rootfs_read_file"
    }

    fn description(&self) -> &str {
        "Lee el contenido de un fichero dentro del rootfs Ubuntu"
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Ruta absoluta dentro del rootfs (ej. /root/nota.txt)" }
            },
            "required": ["path"]
        })
    }

    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let path = args["path"]
            .as_str()
            .ok_or_else(|| DshError::ToolError("Falta el parámetro 'path'".to_string()))?;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "rootfs_read_file", "status": "running", "detail": path }),
        );
        let file = resolve_rootfs_path(&self.rootfs_dir, path).map_err(DshError::ToolError)?;
        let res = std::fs::read_to_string(&file).map_err(DshError::Io);
        self.telemetry
            .record_tool_call("rootfs_read_file", started.elapsed().as_millis() as u64, res.is_ok())
            .await;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "rootfs_read_file", "status": if res.is_ok() { "done" } else { "error" }, "detail": path }),
        );
        Ok(json!({ "path": path, "content": res? }))
    }
}

struct RootfsWriteTool {
    rootfs_dir: PathBuf,
    app: AppHandle,
    telemetry: dsh_telemetry::Telemetry,
}

#[async_trait]
impl Tool for RootfsWriteTool {
    fn name(&self) -> &str {
        "rootfs_write_file"
    }

    fn description(&self) -> &str {
        "Escribe o sobrescribe un fichero dentro del rootfs Ubuntu"
    }

    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Ruta absoluta dentro del rootfs" },
                "content": { "type": "string", "description": "Contenido completo del fichero" }
            },
            "required": ["path", "content"]
        })
    }

    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let path = args["path"]
            .as_str()
            .ok_or_else(|| DshError::ToolError("Falta el parámetro 'path'".to_string()))?;
        let content = args["content"]
            .as_str()
            .ok_or_else(|| DshError::ToolError("Falta el parámetro 'content'".to_string()))?;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "rootfs_write_file", "status": "running", "detail": path }),
        );
        let file = resolve_rootfs_path(&self.rootfs_dir, path).map_err(DshError::ToolError)?;
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(DshError::Io)?;
        }
        let res = std::fs::write(&file, content).map_err(DshError::Io);
        self.telemetry
            .record_tool_call("rootfs_write_file", started.elapsed().as_millis() as u64, res.is_ok())
            .await;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "rootfs_write_file", "status": if res.is_ok() { "done" } else { "error" }, "detail": path }),
        );
        res?;
        Ok(json!({ "ok": true, "path": path }))
    }
}

struct RootfsEditTool {
    rootfs_dir: PathBuf,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for RootfsEditTool {
    fn name(&self) -> &str {
        "rootfs_edit_file"
    }
    fn description(&self) -> &str {
        "Reemplaza una ocurrencia exacta de old_text por new_text en un fichero del rootfs."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string" },
                "old_text": { "type": "string" },
                "new_text": { "type": "string" }
            },
            "required": ["path", "old_text", "new_text"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let path = args["path"].as_str().ok_or_else(|| DshError::ToolError("Falta 'path'".into()))?;
        let old_text = args["old_text"].as_str().ok_or_else(|| DshError::ToolError("Falta 'old_text'".into()))?;
        let new_text = args["new_text"].as_str().ok_or_else(|| DshError::ToolError("Falta 'new_text'".into()))?;
        let _ = self.app.emit("agent-tool", json!({ "tool": "rootfs_edit_file", "status": "running", "detail": path }));
        let file = resolve_rootfs_path(&self.rootfs_dir, path).map_err(DshError::ToolError)?;
        let content = std::fs::read_to_string(&file).map_err(DshError::Io)?;
        if !content.contains(old_text) {
            self.telemetry.record_tool_call("rootfs_edit_file", started.elapsed().as_millis() as u64, false).await;
            return Err(DshError::ToolError("old_text no encontrado en el fichero".into()));
        }
        let updated = content.replacen(old_text, new_text, 1);
        std::fs::write(&file, updated).map_err(DshError::Io)?;
        self.telemetry.record_tool_call("rootfs_edit_file", started.elapsed().as_millis() as u64, true).await;
        let _ = self.app.emit("agent-tool", json!({ "tool": "rootfs_edit_file", "status": "done", "detail": path }));
        Ok(json!({ "ok": true, "path": path }))
    }
}

struct RootfsSearchTool {
    rootfs_dir: PathBuf,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for RootfsSearchTool {
    fn name(&self) -> &str {
        "rootfs_search"
    }
    fn description(&self) -> &str {
        "Busca texto dentro de ficheros en un directorio del rootfs (máx. 50 coincidencias)."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Directorio dentro del rootfs (ej. /root)" },
                "query": { "type": "string", "description": "Texto a buscar" }
            },
            "required": ["path", "query"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let path = args["path"].as_str().unwrap_or("/root");
        let query = args["query"].as_str().ok_or_else(|| DshError::ToolError("Falta 'query'".into()))?;
        let _ = self.app.emit("agent-tool", json!({ "tool": "rootfs_search", "status": "running", "detail": query }));
        let base = resolve_rootfs_path(&self.rootfs_dir, path).map_err(DshError::ToolError)?;
        let mut hits = Vec::new();
        let mut stack = vec![base];
        while let Some(dir) = stack.pop() {
            if hits.len() >= 50 { break; }
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if let Ok(txt) = std::fs::read_to_string(&p) {
                        for (idx, line) in txt.lines().enumerate() {
                            if line.contains(query) {
                                hits.push(json!({ "file": p.display().to_string(), "line": idx + 1, "text": line }));
                                if hits.len() >= 50 { break; }
                            }
                        }
                    }
                }
            }
        }
        self.telemetry.record_tool_call("rootfs_search", started.elapsed().as_millis() as u64, true).await;
        let _ = self.app.emit("agent-tool", json!({ "tool": "rootfs_search", "status": "done", "detail": query }));
        Ok(json!({ "matches": hits }))
    }
}

struct HttpFetchTool {
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for HttpFetchTool {
    fn name(&self) -> &str {
        "http_fetch"
    }
    fn description(&self) -> &str {
        "Realiza una petición HTTP GET y devuelve el estado y los primeros 16 KB del cuerpo."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "url": { "type": "string" } },
            "required": ["url"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let url = args["url"].as_str().ok_or_else(|| DshError::ToolError("Falta 'url'".into()))?;
        let _ = self.app.emit("agent-tool", json!({ "tool": "http_fetch", "status": "running", "detail": url }));
        let resp = reqwest::get(url).await.map_err(|e| DshError::ToolError(e.to_string()))?;
        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        let truncated: String = body.chars().take(16_000).collect();
        self.telemetry.record_tool_call("http_fetch", started.elapsed().as_millis() as u64, true).await;
        let _ = self.app.emit("agent-tool", json!({ "tool": "http_fetch", "status": "done", "detail": url }));
        Ok(json!({ "status": status, "body": truncated }))
    }
}

struct PlanTool {
    plans: Arc<tokio::sync::Mutex<Vec<String>>>,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for PlanTool {
    fn name(&self) -> &str {
        "plan_manage"
    }
    fn description(&self) -> &str {
        "Añade o lista pasos del plan actual del agente."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["add", "list", "clear"] },
                "step": { "type": "string" }
            },
            "required": ["action"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let action = args["action"].as_str().unwrap_or("list");
        let _ = self.app.emit("agent-tool", json!({ "tool": "plan_manage", "status": "running", "detail": action }));
        let mut guard = self.plans.lock().await;
        match action {
            "add" => {
                if let Some(s) = args["step"].as_str() {
                    guard.push(s.to_string());
                }
            }
            "clear" => guard.clear(),
            _ => {}
        }
        let list = guard.clone();
        self.telemetry.record_tool_call("plan_manage", started.elapsed().as_millis() as u64, true).await;
        let _ = self.app.emit("agent-tool", json!({ "tool": "plan_manage", "status": "done", "detail": action }));
        Ok(json!({ "steps": list }))
    }
}

struct RootfsGlobTool {
    rootfs_dir: PathBuf,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for RootfsGlobTool {
    fn name(&self) -> &str {
        "rootfs_glob"
    }
    fn description(&self) -> &str {
        "Lista ficheros dentro de un directorio del rootfs filtrando opcionalmente por sufijo (ej. .rs, .py)."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Directorio dentro del rootfs (ej. /root)" },
                "suffix": { "type": "string", "description": "Sufijo opcional (ej. .rs)" }
            },
            "required": ["path"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let path = args["path"].as_str().unwrap_or("/root");
        let suffix = args["suffix"].as_str().unwrap_or("");
        let _ = self.app.emit("agent-tool", json!({ "tool": "rootfs_glob", "status": "running", "detail": path }));
        let base = resolve_rootfs_path(&self.rootfs_dir, path).map_err(DshError::ToolError)?;
        let mut files = Vec::new();
        let mut stack = vec![base];
        while let Some(dir) = stack.pop() {
            if files.len() >= 100 { break; }
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else {
                        let s = p.display().to_string();
                        if suffix.is_empty() || s.ends_with(suffix) {
                            files.push(s);
                            if files.len() >= 100 { break; }
                        }
                    }
                }
            }
        }
        self.telemetry.record_tool_call("rootfs_glob", started.elapsed().as_millis() as u64, true).await;
        let _ = self.app.emit("agent-tool", json!({ "tool": "rootfs_glob", "status": "done", "detail": path }));
        Ok(json!({ "files": files }))
    }
}

struct SkillListTool {
    skills_dir: PathBuf,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for SkillListTool {
    fn name(&self) -> &str {
        "skill_list"
    }
    fn description(&self) -> &str {
        "Lista las skills (*/SKILL.md) disponibles en la app."
    }
    fn parameters_schema(&self) -> Value {
        json!({ "type": "object", "properties": {} })
    }
    async fn execute(&self, _args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let _ = self.app.emit("agent-tool", json!({ "tool": "skill_list", "status": "running", "detail": "skills" }));
        let skills = dsh_skill::load_skills(&self.skills_dir);
        self.telemetry.record_tool_call("skill_list", started.elapsed().as_millis() as u64, true).await;
        let _ = self.app.emit("agent-tool", json!({ "tool": "skill_list", "status": "done", "detail": "skills" }));
        Ok(json!({ "skills": skills }))
    }
}

struct JobListTool {
    jobs: dsh_jobs::JobManager,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for JobListTool {
    fn name(&self) -> &str {
        "job_list"
    }
    fn description(&self) -> &str {
        "Lista los trabajos registrados en segundo plano."
    }
    fn parameters_schema(&self) -> Value {
        json!({ "type": "object", "properties": {} })
    }
    async fn execute(&self, _args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let _ = self.app.emit("agent-tool", json!({ "tool": "job_list", "status": "running", "detail": "jobs" }));
        let list = self.jobs.list().await;
        self.telemetry.record_tool_call("job_list", started.elapsed().as_millis() as u64, true).await;
        let _ = self.app.emit("agent-tool", json!({ "tool": "job_list", "status": "done", "detail": "jobs" }));
        Ok(json!({ "jobs": list }))
    }
}

struct DeliverableSaveTool {
    deliverables_dir: PathBuf,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for DeliverableSaveTool {
    fn name(&self) -> &str {
        "deliverable_save"
    }
    fn description(&self) -> &str {
        "Guarda un entregable final (informe, código, resumen) en el directorio de entregables de la app."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "filename": { "type": "string" },
                "content": { "type": "string" }
            },
            "required": ["filename", "content"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let filename = args["filename"].as_str().ok_or_else(|| DshError::ToolError("Falta 'filename'".into()))?;
        let content = args["content"].as_str().ok_or_else(|| DshError::ToolError("Falta 'content'".into()))?;
        let safe_name = filename.replace(['/', '\\'], "_");
        let _ = self.app.emit("agent-tool", json!({ "tool": "deliverable_save", "status": "running", "detail": &safe_name }));
        std::fs::create_dir_all(&self.deliverables_dir).map_err(DshError::Io)?;
        let path = self.deliverables_dir.join(&safe_name);
        std::fs::write(&path, content).map_err(DshError::Io)?;
        self.telemetry.record_tool_call("deliverable_save", started.elapsed().as_millis() as u64, true).await;
        let _ = self.app.emit("agent-tool", json!({ "tool": "deliverable_save", "status": "done", "detail": &safe_name }));
        Ok(json!({ "ok": true, "path": path.display().to_string() }))
    }
}

struct TelemetryTool {
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for TelemetryTool {
    fn name(&self) -> &str {
        "telemetry_snapshot"
    }
    fn description(&self) -> &str {
        "Devuelve las métricas actuales de peticiones LLM, llamadas a herramientas y errores."
    }
    fn parameters_schema(&self) -> Value {
        json!({ "type": "object", "properties": {} })
    }
    async fn execute(&self, _args: Value) -> dsh_core::Result<Value> {
        let _ = self.app.emit("agent-tool", json!({ "tool": "telemetry_snapshot", "status": "running", "detail": "metrics" }));
        let snap = self.telemetry.snapshot().await;
        let _ = self.app.emit("agent-tool", json!({ "tool": "telemetry_snapshot", "status": "done", "detail": "metrics" }));
        Ok(serde_json::to_value(snap).unwrap_or_else(|_| json!({})))
    }
}

struct TodoTool {
    todos: dsh_todo::TodoStore,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for TodoTool {
    fn name(&self) -> &str {
        "todo_manage"
    }
    fn description(&self) -> &str {
        "Añade, actualiza, elimina o lista las tareas pendientes del agente."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["add", "set_status", "done", "remove", "clear", "list"] },
                "title": { "type": "string", "description": "Título de la tarea (action=add)" },
                "id": { "type": "string", "description": "Identificador de la tarea" },
                "status": { "type": "string", "enum": ["pending", "in_progress", "done", "blocked"] }
            },
            "required": ["action"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let action = args["action"].as_str().unwrap_or("list").to_string();
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "todo_manage", "status": "running", "detail": &action }),
        );
        let result: dsh_core::Result<()> = async {
            match action.as_str() {
                "add" => {
                    let title = args["title"]
                        .as_str()
                        .ok_or_else(|| DshError::ToolError("Falta 'title'".into()))?;
                    self.todos.add(title).await;
                    Ok(())
                }
                "set_status" => {
                    let id = args["id"]
                        .as_str()
                        .ok_or_else(|| DshError::ToolError("Falta 'id'".into()))?;
                    let status = dsh_todo::TodoStatus::parse(
                        args["status"].as_str().unwrap_or("pending"),
                    )
                    .ok_or_else(|| DshError::ToolError("Estado de tarea no válido".into()))?;
                    if !self.todos.set_status(id, status).await {
                        return Err(DshError::ToolError(format!("Tarea no encontrada: {id}")));
                    }
                    Ok(())
                }
                "done" => {
                    let id = args["id"]
                        .as_str()
                        .ok_or_else(|| DshError::ToolError("Falta 'id'".into()))?;
                    if !self.todos.set_status(id, dsh_todo::TodoStatus::Done).await {
                        return Err(DshError::ToolError(format!("Tarea no encontrada: {id}")));
                    }
                    Ok(())
                }
                "remove" => {
                    let id = args["id"]
                        .as_str()
                        .ok_or_else(|| DshError::ToolError("Falta 'id'".into()))?;
                    let _ = self.todos.remove(id).await;
                    Ok(())
                }
                "clear" => {
                    self.todos.clear().await;
                    Ok(())
                }
                "list" => Ok(()),
                other => Err(DshError::ToolError(format!("Acción desconocida: {other}"))),
            }
        }
        .await;
        let items = self.todos.list().await;
        let summary = dsh_todo::TodoSummary::of(&items);
        self.telemetry
            .record_tool_call("todo_manage", started.elapsed().as_millis() as u64, result.is_ok())
            .await;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "todo_manage", "status": "done", "detail": &action }),
        );
        result?;
        Ok(json!({ "todos": items, "summary": summary }))
    }
}

struct ScheduleTool {
    schedules: dsh_schedule::ScheduleStore,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for ScheduleTool {
    fn name(&self) -> &str {
        "schedule_task"
    }
    fn description(&self) -> &str {
        "Programa, pausa, elimina o lista tareas recurrentes (cron de 5 campos o intervalo en segundos)."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["add", "enable", "disable", "remove", "list"] },
                "name": { "type": "string" },
                "cron": { "type": "string", "description": "Cron de 5 campos o segundos, p. ej. \"0 9 * * *\" o \"3600\"" },
                "command": { "type": "string" },
                "id": { "type": "string" }
            },
            "required": ["action"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let action = args["action"].as_str().unwrap_or("list").to_string();
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "schedule_task", "status": "running", "detail": &action }),
        );
        let result: dsh_core::Result<()> = async {
            match action.as_str() {
                "add" => {
                    let name = args["name"]
                        .as_str()
                        .ok_or_else(|| DshError::ToolError("Falta 'name'".into()))?;
                    let command = args["command"]
                        .as_str()
                        .ok_or_else(|| DshError::ToolError("Falta 'command'".into()))?;
                    self.schedules
                        .add(name, args["cron"].as_str().unwrap_or("0 * * * *"), command)
                        .await;
                    Ok(())
                }
                "enable" | "disable" => {
                    let id = args["id"]
                        .as_str()
                        .ok_or_else(|| DshError::ToolError("Falta 'id'".into()))?;
                    if !self.schedules.set_enabled(id, action == "enable").await {
                        return Err(DshError::ToolError(format!("Tarea no encontrada: {id}")));
                    }
                    Ok(())
                }
                "remove" => {
                    let id = args["id"]
                        .as_str()
                        .ok_or_else(|| DshError::ToolError("Falta 'id'".into()))?;
                    let _ = self.schedules.remove(id).await;
                    Ok(())
                }
                "list" => Ok(()),
                other => Err(DshError::ToolError(format!("Acción desconocida: {other}"))),
            }
        }
        .await;
        let tasks = self.schedules.list().await;
        self.telemetry
            .record_tool_call("schedule_task", started.elapsed().as_millis() as u64, result.is_ok())
            .await;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "schedule_task", "status": "done", "detail": &action }),
        );
        result?;
        Ok(json!({ "tasks": tasks }))
    }
}

struct SubagentTool {
    client: DeepSeekClient,
    model: String,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for SubagentTool {
    fn name(&self) -> &str {
        "subagent_spawn"
    }
    fn description(&self) -> &str {
        "Delega una subtarea a un subagente aislado y devuelve su resultado."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "task": { "type": "string" } },
            "required": ["task"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let task = args["task"]
            .as_str()
            .ok_or_else(|| DshError::ToolError("Falta 'task'".into()))?
            .to_string();
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "subagent_spawn", "status": "running", "detail": &task }),
        );
        let cfg = AgentConfig {
            model: self.model.clone(),
            preset: Preset::Standard,
            max_turns: 4,
        };
        let result = dsh_subagent::run_subagent(
            self.client.clone(),
            cfg,
            dsh_subagent::DEFAULT_SUBAGENT_PROMPT,
            &task,
        )
        .await;
        let ms = started.elapsed().as_millis() as u64;
        self.telemetry
            .record_tool_call("subagent_spawn", ms, result.is_ok())
            .await;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "subagent_spawn", "status": "done", "detail": &task }),
        );
        let res = result?;
        Ok(json!({ "id": res.id, "task": res.task, "output": res.output }))
    }
}

struct SessionSearchTool {
    storage: Arc<std::sync::Mutex<Option<dsh_storage::SessionStore>>>,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for SessionSearchTool {
    fn name(&self) -> &str {
        "session_search"
    }
    fn description(&self) -> &str {
        "Busca texto en conversaciones anteriores o lista las sesiones guardadas."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": { "type": "string", "description": "Texto a buscar; vacío para listar sesiones" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
            }
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let query = args["query"].as_str().unwrap_or("").to_string();
        let limit = args["limit"].as_u64().unwrap_or(20).clamp(1, 50) as usize;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "session_search", "status": "running", "detail": &query }),
        );
        // El MutexGuard no es `Send`: se resuelve la consulta en un bloque propio
        // para que no cruce ningún punto de suspensión.
        let (hits, sessions) = {
            let guard = self
                .storage
                .lock()
                .map_err(|_| DshError::ToolError("Almacén de sesiones bloqueado".into()))?;
            let store = guard
                .as_ref()
                .ok_or_else(|| DshError::ToolError("Sesiones no disponibles".into()))?;
            if query.trim().is_empty() {
                (Vec::new(), store.list_sessions()?)
            } else {
                (store.search(&query, limit)?, Vec::new())
            }
        };
        self.telemetry
            .record_tool_call("session_search", started.elapsed().as_millis() as u64, true)
            .await;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "session_search", "status": "done", "detail": &query }),
        );
        Ok(json!({ "hits": hits, "sessions": sessions }))
    }
}

struct LspSymbolsTool {
    rootfs_dir: PathBuf,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for LspSymbolsTool {
    fn name(&self) -> &str {
        "lsp_symbols"
    }
    fn description(&self) -> &str {
        "Extrae definiciones (fn, struct, class, def, ...) y su número de línea de un fichero del rootfs."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "path": { "type": "string" } },
            "required": ["path"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let rel = args["path"]
            .as_str()
            .ok_or_else(|| DshError::ToolError("Falta 'path'".into()))?;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "lsp_symbols", "status": "running", "detail": rel }),
        );
        let rel = rel.trim_start_matches('/');
        let base = std::fs::canonicalize(&self.rootfs_dir).map_err(DshError::Io)?;
        let target = std::fs::canonicalize(self.rootfs_dir.join(rel)).map_err(DshError::Io)?;
        if !target.starts_with(&base) {
            return Err(DshError::ToolError("Ruta fuera del rootfs".into()));
        }
        let content = std::fs::read_to_string(&target).map_err(DshError::Io)?;
        let mut symbols = Vec::new();
        for (idx, line) in content.lines().enumerate() {
            let trimmed = line.trim_start();
            let is_symbol = [
                "pub fn ", "fn ", "pub struct ", "struct ", "pub enum ", "enum ", "impl ",
                "pub trait ", "trait ", "def ", "class ", "async fn ", "public ", "private ",
            ]
            .iter()
            .any(|prefix| trimmed.starts_with(prefix));
            if is_symbol {
                symbols.push(json!({
                    "line": idx + 1,
                    "signature": trimmed.chars().take(160).collect::<String>()
                }));
            }
        }
        self.telemetry
            .record_tool_call("lsp_symbols", started.elapsed().as_millis() as u64, true)
            .await;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "lsp_symbols", "status": "done", "detail": rel }),
        );
        let request = dsh_lsp::LspRequest::new(
            1,
            "textDocument/documentSymbol",
            json!({ "textDocument": { "uri": format!("file:///{}", rel) } }),
        );
        let frame = request.encode_frame().ok();
        Ok(json!({ "path": rel, "symbols": symbols, "lsp_request": frame }))
    }
}

struct BrowserFetchTool {
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for BrowserFetchTool {
    fn name(&self) -> &str {
        "browser_fetch"
    }
    fn description(&self) -> &str {
        "Descarga una página web, elimina etiquetas HTML y devuelve texto plano (hasta 12 KB)."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "url": { "type": "string" } },
            "required": ["url"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let url = args["url"]
            .as_str()
            .ok_or_else(|| DshError::ToolError("Falta 'url'".into()))?;
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(DshError::ToolError("URL debe empezar por http:// o https://".into()));
        }
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "browser_fetch", "status": "running", "detail": url }),
        );
        let result = dsh_browser::BrowserClient::new().fetch(url).await;
        let ms = started.elapsed().as_millis() as u64;
        self.telemetry
            .record_tool_call("browser_fetch", ms, result.is_ok())
            .await;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "browser_fetch", "status": "done", "detail": url }),
        );
        let snapshot = result?;
        let text = html_to_text(&snapshot.body);
        Ok(json!({
            "url": snapshot.url,
            "status": snapshot.status,
            "text": text.chars().take(12_000).collect::<String>(),
            "truncated": text.chars().count() > 12_000
        }))
    }
}

/// Convierte HTML en texto plano legible (sin dependencias externas).
fn html_to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut in_tag = false;
    let mut last_was_space = false;
    let mut i = 0;
    let chars: Vec<char> = html.chars().collect();
    while i < chars.len() {
        let c = chars[i];
        if c == '<' {
            // Saltar bloques script/style completos.
            let rest: String = chars[i..].iter().take(9).collect::<String>().to_ascii_lowercase();
            let skip_to = if rest.starts_with("<script") {
                Some("</script>")
            } else if rest.starts_with("<style") {
                Some("</style>")
            } else if rest.starts_with("<noscript") {
                Some("</noscript>")
            } else {
                None
            };
            if let Some(tag) = skip_to {
                let hay: String = chars[i..].iter().collect();
                if let Some(pos) = hay.to_ascii_lowercase().find(tag) {
                    let skip_chars = hay[..pos + tag.len()].chars().count();
                    i += skip_chars;
                    continue;
                }
            }
            in_tag = true;
            i += 1;
            continue;
        }
        if c == '>' {
            in_tag = false;
            i += 1;
            continue;
        }
        if in_tag {
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            if !last_was_space {
                out.push(' ');
                last_was_space = true;
            }
        } else {
            out.push(c);
            last_was_space = false;
        }
        i += 1;
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

struct McpCallTool {
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for McpCallTool {
    fn name(&self) -> &str {
        "mcp_call"
    }
    fn description(&self) -> &str {
        "Envía una petición JSON-RPC 2.0 a un servidor MCP por stdio y devuelve la respuesta."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "program": { "type": "string", "description": "Ejecutable del servidor MCP" },
                "args": { "type": "array", "items": { "type": "string" } },
                "method": { "type": "string", "description": "p. ej. tools/list o tools/call" },
                "params": { "type": "object" }
            },
            "required": ["program", "method"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let program = args["program"]
            .as_str()
            .ok_or_else(|| DshError::ToolError("Falta 'program'".into()))?
            .to_string();
        let method = args["method"]
            .as_str()
            .ok_or_else(|| DshError::ToolError("Falta 'method'".into()))?
            .to_string();
        let argv: Vec<String> = args["args"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let params = if args["params"].is_null() {
            None
        } else {
            Some(args["params"].clone())
        };
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "mcp_call", "status": "running", "detail": format!("{method} → {program}") }),
        );
        let result = dsh_mcp::mcp_request(&program, &argv, &method, params).await;
        let ms = started.elapsed().as_millis() as u64;
        self.telemetry
            .record_tool_call("mcp_call", ms, result.is_ok())
            .await;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "mcp_call", "status": "done", "detail": &method }),
        );
        result
    }
}

struct AskUserTool {
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for AskUserTool {
    fn name(&self) -> &str {
        "ask_user"
    }
    fn description(&self) -> &str {
        "Pide confirmación al usuario antes de una acción sensible o destructiva."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "question": { "type": "string" },
                "options": { "type": "array", "items": { "type": "string" } }
            },
            "required": ["question"]
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let question = args["question"]
            .as_str()
            .ok_or_else(|| DshError::ToolError("Falta 'question'".into()))?;
        let options: Vec<String> = args["options"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_else(|| vec!["Sí".to_string(), "No".to_string()]);
        let prompt = dsh_interaction::InteractionPrompt::new(question, options);
        // La UI escucha `agent-ask` y responde con `answer_interaction`.
        let _ = self.app.emit("agent-ask", &prompt);
        self.telemetry
            .record_tool_call("ask_user", started.elapsed().as_millis() as u64, true)
            .await;
        Ok(json!({
            "prompt_id": prompt.id.to_string(),
            "question": prompt.question,
            "options": prompt.options,
            "note": "Pregunta enviada a la UI; espera la respuesta del usuario."
        }))
    }
}


/// Envuelve una herramienta para registrar cada ejecución en la traza de la app.
struct TracedTool {
    inner: Arc<dyn Tool>,
    trace: Arc<tokio::sync::Mutex<Vec<Value>>>,
}

#[async_trait::async_trait]
impl Tool for TracedTool {
    fn name(&self) -> &str {
        self.inner.name()
    }
    fn description(&self) -> &str {
        self.inner.description()
    }
    fn parameters_schema(&self) -> Value {
        self.inner.parameters_schema()
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let result = self.inner.execute(args).await;
        let entry = json!({
            "tool": self.inner.name(),
            "duration_ms": started.elapsed().as_millis() as u64,
            "ok": result.is_ok(),
            "error": result.as_ref().err().map(|e| e.to_string()),
            "ts": std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        });
        record_trace(&self.trace, entry).await;
        result
    }
}

/// Registra una herramienta envolviéndola en [`TracedTool`].
fn reg(
    agent: &mut Agent,
    trace: &Arc<tokio::sync::Mutex<Vec<Value>>>,
    tool: Arc<dyn Tool>,
) {
    agent.register_tool(Arc::new(TracedTool {
        inner: tool,
        trace: trace.clone(),
    }));
}

/// Añade una entrada a la traza de ejecución (usada por la vista de trayectoria).
pub async fn record_trace(trace: &Arc<tokio::sync::Mutex<Vec<Value>>>, entry: Value) {
    let mut guard = trace.lock().await;
    guard.push(entry);
    const MAX: usize = 500;
    if guard.len() > MAX {
        let drain = guard.len() - MAX;
        guard.drain(0..drain);
    }
}

struct TraceTool {
    trace: Arc<tokio::sync::Mutex<Vec<Value>>>,
    app: AppHandle,
    telemetry: Telemetry,
}

#[async_trait::async_trait]
impl Tool for TraceTool {
    fn name(&self) -> &str {
        "trace_list"
    }
    fn description(&self) -> &str {
        "Devuelve la traza de ejecución (llamadas a herramientas con duración y resultado)."
    }
    fn parameters_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "clear": { "type": "boolean" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 200 }
            }
        })
    }
    async fn execute(&self, args: Value) -> dsh_core::Result<Value> {
        let started = std::time::Instant::now();
        let limit = args["limit"].as_u64().unwrap_or(50).clamp(1, 200) as usize;
        let clear = args["clear"].as_bool().unwrap_or(false);
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "trace_list", "status": "running", "detail": "trace" }),
        );
        let mut guard = self.trace.lock().await;
        let entries: Vec<Value> = guard.iter().rev().take(limit).cloned().collect();
        if clear {
            guard.clear();
        }
        drop(guard);
        self.telemetry
            .record_tool_call("trace_list", started.elapsed().as_millis() as u64, true)
            .await;
        let _ = self.app.emit(
            "agent-tool",
            json!({ "tool": "trace_list", "status": "done", "detail": "trace" }),
        );
        Ok(json!({ "entries": entries }))
    }
}



/// Adjunto del usuario (imagen en base64 lista para el bloque multimodal).
#[derive(Debug, Clone, serde::Deserialize)]
pub struct Attachment {
    /// Tipo MIME, p. ej. `image/png`.
    pub mime: String,
    /// Contenido en base64 (sin cabecera `data:`).
    pub data_b64: String,
}

/// Convierte el historial a mensajes OpenAI sustituyendo el último mensaje de
/// usuario por un bloque multimodal cuando hay adjuntos.
fn build_messages_with_attachments(agent: &Agent, attachments: &[Attachment]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let history = agent.history();
    let total = history.len();
    for (idx, msg) in history.iter().enumerate() {
        let is_last_user = idx + 1 == total && msg.role == dsh_core::Role::User;
        if is_last_user && !attachments.is_empty() {
            let mut parts = vec![json!({ "type": "text", "text": msg.content })];
            for att in attachments {
                parts.push(json!({
                    "type": "image_url",
                    "image_url": { "url": format!("data:{};base64,{}", att.mime, att.data_b64) }
                }));
            }
            out.push(json!({ "role": "user", "content": parts }));
        } else {
            out.push(serde_json::to_value(msg).unwrap_or(json!({})));
        }
    }
    out
}

/// Inicializa el agente si cambió el proveedor, el modelo o el preset.
async fn ensure_agent(
    app: &AppHandle,
    state: &AppState,
    settings: &Settings,
    provider: &crate::settings::ProviderConfig,
) -> Result<(), String> {
    let signature = format!(
        "{}|{}|{}|{}|{}",
        provider.id, provider.api_key, provider.base_url, provider.model, settings.preset
    );
    let mut guard = state.agent.lock().await;
    if guard.as_ref().map(|entry| entry.signature.as_str()) == Some(signature.as_str()) {
        return Ok(());
    }
    let client =
        DeepSeekClient::new(provider.api_key.clone()).with_base_url(provider.base_url.clone());
    let config = AgentConfig {
        model: provider.model.clone(),
        preset: parse_preset(&settings.preset),
        max_turns: 12,
    };
    let mut agent = Agent::new(client, config);
    agent.push_system_message(system_prompt(settings));
    reg(&mut agent, &state.trace, Arc::new(ProotShellTool {
        proot: state.proot.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(RootfsReadTool {
        rootfs_dir: state.proot.rootfs_dir.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(RootfsWriteTool {
        rootfs_dir: state.proot.rootfs_dir.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(RootfsEditTool {
        rootfs_dir: state.proot.rootfs_dir.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(RootfsSearchTool {
        rootfs_dir: state.proot.rootfs_dir.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(HttpFetchTool {
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(PlanTool {
        plans: Arc::new(tokio::sync::Mutex::new(Vec::new())),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(RootfsGlobTool {
        rootfs_dir: state.proot.rootfs_dir.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(SkillListTool {
        skills_dir: state.skills_dir.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(JobListTool {
        jobs: state.jobs.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(DeliverableSaveTool {
        deliverables_dir: state
            .skills_dir
            .parent()
            .unwrap_or(&state.skills_dir)
            .join("deliverables"),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(TelemetryTool {
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(TodoTool {
        todos: state.todos.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(ScheduleTool {
        schedules: state.schedules.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(SubagentTool {
        client: DeepSeekClient::new(provider.api_key.clone())
            .with_base_url(provider.base_url.clone()),
        model: provider.model.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(SessionSearchTool {
        storage: state.storage.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(LspSymbolsTool {
        rootfs_dir: state.proot.rootfs_dir.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(BrowserFetchTool {
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(McpCallTool {
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(AskUserTool {
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    reg(&mut agent, &state.trace, Arc::new(TraceTool {
        trace: state.trace.clone(),
        app: app.clone(),
        telemetry: state.telemetry.clone(),
    }));
    *guard = Some(crate::AgentState { agent, signature });
    Ok(())
}

/// Envía un mensaje al agente (proveedor activo) y devuelve la respuesta.
#[tauri::command]
pub async fn agent_chat(
    app: AppHandle,
    state: State<'_, AppState>,
    message: String,
) -> Result<String, String> {
    let settings = state.settings.lock().await.clone();
    let provider = settings.active_provider();
    if provider.api_key.trim().is_empty() && !provider.base_url.contains("127.0.0.1") {
        return Err(format!(
            "Configura la API key de {} en la pestaña Ajustes.",
            provider.name
        ));
    }
    ensure_agent(&app, &state, &settings, &provider).await?;

    let mut guard = state.agent.lock().await;
    let entry = guard
        .as_mut()
        .ok_or_else(|| "Agente no inicializado".to_string())?;
    entry.agent.push_user_message(message);
    entry.agent.run_turn().await.map_err(|e| e.to_string())
}

/// Envía un mensaje al agente y transmite la respuesta token a token por el evento
/// `agent-delta`. Si el proveedor no soporta streaming, cae de vuelta a `agent_chat`.
#[tauri::command]
pub async fn agent_chat_stream(
    app: AppHandle,
    state: State<'_, AppState>,
    message: String,
) -> Result<String, String> {
    // Asegura que el agente está inicializado con el proveedor actual.
    let settings = state.settings.lock().await.clone();
    let provider = settings.active_provider();
    if provider.api_key.trim().is_empty() && !provider.base_url.contains("127.0.0.1") {
        return Err(format!(
            "Configura la API key de {} en la pestaña Ajustes.",
            provider.name
        ));
    }
    ensure_agent(&app, &state, &settings, &provider).await?;

    let mut guard = state.agent.lock().await;
    let entry = guard
        .as_mut()
        .ok_or_else(|| "Agente no inicializado".to_string())?;
    entry.agent.push_user_message(message);

    let app_for_delta = app.clone();
    let streamed = entry
        .agent
        .run_turn_streaming(move |chunk| {
            let _ = app_for_delta.emit("agent-delta", json!({ "delta": chunk }));
        })
        .await;

    match streamed {
        Ok(text) => {
            let _ = app.emit("agent-delta", json!({ "done": true, "text": &text }));
            Ok(text)
        }
        Err(err) => {
            // Fallback sin streaming (proveedores que no implementan SSE correctamente).
            let _ = app.emit("agent-delta", json!({ "reset": true, "error": err.to_string() }));
            entry.agent.run_turn().await.map_err(|e| e.to_string())
        }
    }
}

/// Olvida la conversación actual (el siguiente mensaje empieza de cero).
#[tauri::command]
pub async fn agent_reset(state: State<'_, AppState>) -> Result<(), String> {
    *state.agent.lock().await = None;
    Ok(())
}


/// Añade una tarea pendiente desde la UI.
#[tauri::command]
pub async fn todo_add(
    state: State<'_, AppState>,
    title: String,
) -> Result<Vec<dsh_todo::TodoItem>, String> {
    if !title.trim().is_empty() {
        state.todos.add(title.trim()).await;
    }
    Ok(state.todos.list().await)
}

/// Cambia el estado de una tarea desde la UI.
#[tauri::command]
pub async fn todo_set_status(
    state: State<'_, AppState>,
    id: String,
    status: String,
) -> Result<Vec<dsh_todo::TodoItem>, String> {
    let status = dsh_todo::TodoStatus::parse(&status)
        .ok_or_else(|| format!("Estado no válido: {status}"))?;
    if !state.todos.set_status(&id, status).await {
        return Err(format!("Tarea no encontrada: {id}"));
    }
    Ok(state.todos.list().await)
}

/// Añade una tarea programada desde la UI.
#[tauri::command]
pub async fn schedule_add(
    state: State<'_, AppState>,
    name: String,
    cron: String,
    command: String,
) -> Result<Vec<dsh_schedule::ScheduledTask>, String> {
    state.schedules.add(name, cron, command).await;
    Ok(state.schedules.list().await)
}

/// Habilita, deshabilita o elimina una tarea programada desde la UI.
#[tauri::command]
pub async fn schedule_control(
    state: State<'_, AppState>,
    id: String,
    action: String,
) -> Result<Vec<dsh_schedule::ScheduledTask>, String> {
    match action.as_str() {
        "enable" => {
            state.schedules.set_enabled(&id, true).await;
        }
        "disable" => {
            state.schedules.set_enabled(&id, false).await;
        }
        "remove" => {
            state.schedules.remove(&id).await;
        }
        other => return Err(format!("Acción no válida: {other}")),
    }
    Ok(state.schedules.list().await)
}


/// Envía un mensaje con adjuntos (imágenes) al agente.
#[tauri::command]
pub async fn agent_chat_attachments(
    app: AppHandle,
    state: State<'_, AppState>,
    message: String,
    attachments: Vec<Attachment>,
) -> Result<String, String> {
    let settings = state.settings.lock().await.clone();
    let provider = settings.active_provider();
    if provider.api_key.trim().is_empty() && !provider.base_url.contains("127.0.0.1") {
        return Err(format!(
            "Configura la API key de {} en la pestaña Ajustes.",
            provider.name
        ));
    }
    ensure_agent(&app, &state, &settings, &provider).await?;

    let mut guard = state.agent.lock().await;
    let entry = guard
        .as_mut()
        .ok_or_else(|| "Agente no inicializado".to_string())?;
    entry.agent.push_user_message(message);

    if attachments.is_empty() {
        return entry.agent.run_turn().await.map_err(|e| e.to_string());
    }

    let messages = build_messages_with_attachments(&entry.agent, &attachments);
    let request = json!({
        "model": entry.agent.config().model,
        "messages": messages,
        "stream": false,
        "tools": entry.agent.tool_definitions()
    });
    let reply = dsh_llm::chat_raw(entry.agent.client(), &request)
        .await
        .map_err(|e| e.to_string())?;
    entry.agent.push_assistant_message(reply.clone());
    let _ = app.emit(
        "agent-tool",
        json!({ "tool": "attachment", "status": "done", "detail": format!("{} adjunto(s)", attachments.len()) }),
    );
    Ok(reply)
}

/// Guarda el historial del agente en SQLite bajo `session_id`.
#[tauri::command]
pub async fn save_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<usize, String> {
    let agent_guard = state.agent.lock().await;
    let entry = agent_guard
        .as_ref()
        .ok_or_else(|| "Agente no inicializado".to_string())?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let msgs = entry.agent.history().to_vec();
    drop(agent_guard);
    let total = msgs.len();
    let guard = state.storage.lock().map_err(|e| e.to_string())?;
    let store = guard
        .as_ref()
        .ok_or_else(|| "Sesiones no disponibles".to_string())?;
    for (idx, msg) in msgs.iter().enumerate() {
        store
            .save_message(&session_id, msg, now + idx as i64)
            .map_err(|e| e.to_string())?;
    }
    Ok(total)
}

/// Carga una sesión guardada en el historial del agente.
#[tauri::command]
pub async fn load_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<usize, String> {
    let messages = {
        let guard = state.storage.lock().map_err(|e| e.to_string())?;
        let store = guard
            .as_ref()
            .ok_or_else(|| "Sesiones no disponibles".to_string())?;
        store.load_session(&session_id).map_err(|e| e.to_string())?
    };
    let mut agent_guard = state.agent.lock().await;
    let entry = agent_guard
        .as_mut()
        .ok_or_else(|| "Agente no inicializado".to_string())?;
    entry.agent.clear_history();
    for msg in &messages {
        entry.agent.push_message(msg.clone());
    }
    Ok(messages.len())
}
/// Lista las sesiones guardadas en SQLite (`session-query`).
#[tauri::command]
pub async fn list_sessions(
    state: State<'_, AppState>,
) -> Result<Vec<dsh_storage::SessionSummary>, String> {
    let guard = state.storage.lock().map_err(|e| e.to_string())?;
    let store = guard.as_ref().ok_or_else(|| "Sesiones no disponibles".to_string())?;
    store.list_sessions().map_err(|e| e.to_string())
}

/// Busca texto en conversaciones anteriores (`session-query`).
#[tauri::command]
pub async fn search_sessions(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<dsh_storage::SessionHit>, String> {
    let guard = state.storage.lock().map_err(|e| e.to_string())?;
    let store = guard.as_ref().ok_or_else(|| "Sesiones no disponibles".to_string())?;
    store
        .search(&query, limit.unwrap_or(20).clamp(1, 50))
        .map_err(|e| e.to_string())
}

/// Devuelve la traza de ejecución (`trace_list`) más reciente.
#[tauri::command]
pub async fn list_trace(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<Value>, String> {
    let trace = state.trace.lock().await;
    let limit = limit.unwrap_or(50).clamp(1, 200);
    Ok(trace.iter().rev().take(limit).cloned().collect())
}

/// Registra la respuesta del usuario a una pregunta `ask_user`.
#[tauri::command]
pub async fn answer_interaction(
    state: State<'_, AppState>,
    prompt_id: String,
    selected: String,
) -> Result<(), String> {
    state
        .trace
        .lock()
        .await
        .push(json!({
            "tool": "ask_user",
            "prompt_id": prompt_id,
            "answer": selected,
            "ts": std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        }));
    Ok(())
}

/// Devuelve las métricas de uso del agente y herramientas.
#[tauri::command]
pub async fn get_telemetry(
    state: State<'_, AppState>,
) -> Result<dsh_telemetry::TelemetrySnapshot, String> {
    Ok(state.telemetry.snapshot().await)
}

/// Lista los trabajos registrados en segundo plano.
#[tauri::command]
pub async fn list_jobs(state: State<'_, AppState>) -> Result<Vec<dsh_jobs::JobRecord>, String> {
    Ok(state.jobs.list().await)
}


/// Guarda una skill (`<name>/SKILL.md`) en el directorio de skills de la app.
#[tauri::command]
pub async fn save_skill(
    state: State<'_, AppState>,
    name: String,
    content: String,
) -> Result<Vec<dsh_skill::Skill>, String> {
    let safe: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    if safe.trim().is_empty() {
        return Err("Nombre de skill no válido".into());
    }
    let dir = state.skills_dir.join(&safe);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("SKILL.md"), content).map_err(|e| e.to_string())?;
    Ok(dsh_skill::load_skills(&state.skills_dir))
}

/// Lista las skills (`*/SKILL.md`) instaladas en la app.
#[tauri::command]
pub async fn list_skills(state: State<'_, AppState>) -> Result<Vec<dsh_skill::Skill>, String> {
    Ok(dsh_skill::load_skills(&state.skills_dir))
}

/// Lista las tareas pendientes (`dsh-todo`).
#[tauri::command]
pub async fn list_todos(state: State<'_, AppState>) -> Result<Vec<dsh_todo::TodoItem>, String> {
    Ok(state.todos.list().await)
}

/// Lista las tareas programadas (`dsh-schedule`).
#[tauri::command]
pub async fn list_schedules(
    state: State<'_, AppState>,
) -> Result<Vec<dsh_schedule::ScheduledTask>, String> {
    Ok(state.schedules.list().await)
}

/// Exporta el historial de chat en Markdown dentro de `deliverables/`.
#[tauri::command]
pub async fn export_chat_markdown(
    state: State<'_, AppState>,
    markdown: String,
) -> Result<String, String> {
    let dir = state.skills_dir.parent().unwrap_or(&state.skills_dir).join("deliverables");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = dir.join(format!("chat-{ts}.md"));
    std::fs::write(&path, markdown).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}
