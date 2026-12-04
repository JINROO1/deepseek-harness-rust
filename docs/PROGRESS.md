# Memoria de Progreso — DeepSeek Harness Rust + Android

**Última actualización**: 2026-12-03
**Estado actual**: Fases 1–4 implementadas; APK Android 15/16 (16 KB) compilando en verde en CI.

## Decisiones Confirmadas
1. **UI Móvil**: Tauri v2 Mobile (Rust + Web UI responsiva).
2. **Plugins en Modo Creador**: Arquitectura híbrida con manifiesto `plugin.json` + IPC tipado (Rust) + carga dinámica de UI en el frontend (Web Components / iframe sandboxed) sin recompilar el APK.
3. **Android 15/16 PRoot**: Soporte obligatorio para 16 KB page size, W^X y Scoped Storage.

## Logros Recientes
- Rust `1.100.1` instalado + script de recuperación `/home/user/dsh-rust/scripts/bootstrap.sh`.
- Workspace Cargo `/home/user/dsh-rust/` con 17 miembros compilando y probados: `dsh-core`, `dsh-llm` (streaming SSE), `dsh-tools` (`read_file`, `edit_file`, `shell`), `dsh-agent` (tool-calling + `SubagentRunner`), `dsh-plugin-host`, `dsh-proot` (PTY + Android 15/16), `dsh-storage` (SQLite), `dsh-mcp` (JSON-RPC + `McpStdioClient`), `dsh-context`, `dsh-security`, `dsh-workflow`, `dsh-ssh`, `dsh-lsp`, `dsh-telemetry`, `dsh-jobs`, `dsh-cli` y `apps/mobile/src-tauri`.
- App móvil Tauri v2 (`apps/mobile/dist/index.html` + `apps/mobile/src-tauri`) con bridge `postMessage` <-> Tauri IPC para plugins en modo creador, proyecto Android generado en `src-tauri/gen/android` y `minirootfs` Alpine (`aarch64`) extraído en `assets/rootfs`.
- CLI interactivo (`dsh-cli`) conectado a `Agent`, `PluginHost` y `SessionStore`.
- Scripts de continuidad y build: `scripts/bootstrap.sh`, `scripts/build-android.sh` (16 KB page size) y `scripts/prepare-rootfs.sh`.


## Estado por Fases (Plan Maestro)

| Fase | Alcance | Estado |
| --- | --- | --- |
| 1 | Paridad de motor y herramientas (subagent, todo, schedule, session, lsp, browser, mcp, interaction) | ✅ Implementado (`dsh-subagent`, `dsh-todo`, `dsh-schedule`, `dsh-storage::search/list_sessions`, `dsh-mcp::mcp_request`) |
| 2 | Streaming token a token + confirmación interactiva | ✅ `dsh-llm::chat_stream_turn`, `Agent::run_turn_streaming`, comando `agent_chat_stream`, evento `agent-delta`, `ask_user` → `agent-ask` |
| 3 | Ecosistema: sesiones, adjuntos, skills, trayectoria | ✅ `agent_chat_attachments`, `save_session`/`load_session`, `list_sessions`/`search_sessions`, gestor de Skills (`save_skill`), traza (`list_trace`, `TracedTool`) |
| 4 | Validación en dispositivo | ⏳ Pendiente de prueba manual en Android 15/16 ARM64 |

### Herramientas del agente en la app (21)
`proot_shell`, `rootfs_read_file`, `rootfs_write_file`, `rootfs_edit_file`, `rootfs_search`, `rootfs_glob`,
`http_fetch`, `browser_fetch`, `plan_manage`, `skill_list`, `job_list`, `deliverable_save`, `telemetry_snapshot`,
`todo_manage`, `schedule_task`, `subagent_spawn`, `session_search`, `lsp_symbols`, `mcp_call`, `ask_user`, `trace_list`.

Todas se registran a través de `reg()` → `TracedTool`, que añade cada ejecución a la traza visible en la pestaña **Tareas**.

### Comandos Tauri expuestos
`env_status`, `env_setup`, `proot_exec`, `list_plugins`, `plugin_ui`, `rootfs_list`, `rootfs_read`, `rootfs_write`,
`get_settings`, `save_settings`, `agent_chat`, `agent_chat_stream`, `agent_chat_attachments`, `agent_reset`,
`get_telemetry`, `list_jobs`, `list_skills`, `save_skill`, `list_todos`, `todo_add`, `todo_set_status`,
`list_schedules`, `schedule_add`, `schedule_control`, `list_sessions`, `save_session`, `load_session`,
`search_sessions`, `list_trace`, `answer_interaction`, `export_chat_markdown`, `pty_open`, `pty_write`,
`pty_resize`, `pty_close`.

## Notas de Build Android (APK)
- El APK se genera con `tauri android init` + `tauri android build --target aarch64 --debug --apk` (job `build-apk` de `.github/workflows/android.yml`, artefacto `deepseek-harness-android-apk`).
- `portable-pty` no compila para Android (`serial` → `termios 0.2` sin soporte Android), por lo que en `dsh-proot` la dependencia y `spawn_pty` quedan restringidas a `cfg(not(target_os = "android"))`. El backend de PTY para Android está pendiente.
- El CLI de Tauri sólo reenvía `PATH` (no `CC_*`) al proceso de Cargo: el binario `aarch64-linux-android*-clang` del NDK debe estar en el `PATH` para que `cc-rs` compile el código C de `ring`/`rustls`.
- La alineación de 16 KB se aplica con `CARGO_ENCODED_RUSTFLAGS` (el CLI sobrescribe `CARGO_TARGET_<TRIPLE>_RUSTFLAGS`).
- `tauri::generate_context!` exige que `src-tauri/icons/icon.png` sea **RGBA** (con canal alfa); un PNG RGB hace fallar la compilación con `icon ... is not RGBA`.
- Maven Central devuelve `429` con frecuencia desde los runners de GitHub Actions: el job instala `scripts/gradle-central-mirrors.init.gradle.kts` en `~/.gradle/init.d` y reintenta el build.

## Próximo Paso Inmediato
- **Fase 4**: instalar el APK del artefacto `deepseek-harness-android-apk` en un dispositivo Android 15/16 ARM64 y validar extracción del rootfs, PRoot/PTY, streaming del agente y herramientas.
