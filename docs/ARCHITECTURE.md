# Arquitectura Objetivo: DeepSeek Harness (Rust + Tauri v2 Mobile + Android proot)

## 1. Decisiones Técnicas Base
- **Motor Principal**: Rust (workspace Cargo multi-crate) para máximo rendimiento, bajo consumo de memoria y portabilidad a Android (`aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android`).
- **Interfaz Móvil**: **Tauri v2 Mobile** (Rust backend + Web UI responsiva adaptada a pantallas táctiles).
- **Sistema de Plugins (Modo Creador con UI)**:
  - **Backend**: Plugins declarados por manifiesto (`plugin.json`) + capacidades RPC sobre Tauri IPC / JSON-RPC. Los plugins de lógica pura pueden correr como scripts/procesos aislados o módulos WASM/JS, mientras que los plugins core viven en Rust.
  - **Frontend (UI dinámica)**: Cuando el agente crea un plugin en modo creador con interfaz propia, genera un bundle ligero (Web Component / ES Module o vista aislada en `<iframe sandbox>` con `postMessage` tipado hacia el bridge de Tauri). La app carga el módulo en caliente sin recompilar el APK.
- **Terminal & Sandbox en Android 15/16**:
  - Reemplazo del sandbox Docker de escritorio por un entorno **PRoot** empaquetado como binario nativo (`libproot.so` / ejecutable en `jniLibs` o `filesDir` con permisos de ejecución compatibles).
  - **Compatibilidad Android 15/16**:
    - Alineación ELF de **16 KB page size** para binarios nativos y librerías compartidas.
    - Cumplimiento estricto de **W^X** (Write XOR Execute) y políticas de **SELinux** en Android 15/16.
    - Manejo de **Scoped Storage** y rutas internas de la app (`Context.getFilesDir()`) para el rootfs Linux (Alpine/Debian minimal).
    - Puente PTY en Rust (`portable-pty` / `nix::pty`) conectado a `xterm.js` en la Web UI móvil.

---

## 2. Mapeo de Paquetes Originales (`packages/`) a Crates Rust

| Categoría | Paquetes Originales (`deepseek-harness/packages/`) | Crate(s) Rust Propuesto(s) | Notas de Migración |
| :--- | :--- | :--- | :--- |
| **Núcleo & Boot** | `core`, `boot`, `host`, `client`, `sdk`, `util` | `dsh-core`, `dsh-plugin-host`, `dsh-sdk` | Microkernel de eventos, ciclo de vida y registro de plugins por manifiesto + IPC. |
| **LLM & Contexto** | `llm`, `api`, `context`, `compaction`, `preset`, `typert` | `dsh-llm`, `dsh-context` | Streaming SSE/HTTP (`reqwest` + `tokio`), gestión de tokens, compactación y presets. |
| **Agente & Flujo** | `session`, `session-query`, `subagent`, `team`, `workflow`, `plan`, `goal`, `todo`, `interaction`, `feedback` | `dsh-agent`, `dsh-session` | Bucle del agente, subagentes, planificación, estado de tareas y colas de interacción. |
| **Herramientas & Ejecución** | `fs`, `shell`, `subprocess`, `terminal`, `sandbox`, `ptc-runtime`, `jobs`, `schedule` | `dsh-tools`, `dsh-pty`, `dsh-proot` | Operaciones de archivos, PTY, ejecución en `proot` (Android) o contenedor/nativo (Desktop). |
| **Protocolos & Conectores** | `mcp`, `acp`, `connector`, `lsp`, `ssh`, `web`, `browser-use`, `computer-use` | `dsh-mcp`, `dsh-connectors` | Cliente/Servidor MCP, LSP, SSH y conectores externos. |
| **Datos & Seguridad** | `storage`, `credentials`, `account`, `identity`, `guard`, `telemetry`, `spill` | `dsh-storage`, `dsh-security` | SQLite (`rusqlite`/`sqlx`), almacenamiento seguro de credenciales (Android Keystore vía JNI), guardrails y telemetría. |
| **Contenido & UI** | `attachment`, `bundle`, `deliverables`, `document`, `extensions`, `settings`, `shared-texture` | `dsh-ui-bridge` + Frontend Web/Tauri | Renderizado de entregables, gestión de adjuntos, ajustes y carga dinámica de UI de plugins. |
