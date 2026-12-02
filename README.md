# DeepSeek Harness — Rust + Tauri v2 Mobile (Android 15/16 PRoot)

Reescritura completa del motor de **DeepSeek Harness** en **Rust** para máximo rendimiento, con interfaz móvil basada en **Tauri v2 Mobile** y entorno de terminal Linux (**Ubuntu Base 24.04.3 `arm64` sobre PRoot**) compatible con **Android 15 y 16**.

---

## Arquitectura del Workspace (`/home/user/dsh-rust`)

El proyecto está organizado como un workspace Cargo de **34 miembros**:

### 1. Motor Core & Agente
- `dsh-core`: Tipos base (`Message`, `Role`, `ToolCall`, `Preset`, `PluginManifest`) y trait `Tool`.
- `dsh-llm`: Cliente HTTP/SSE asíncrono (`reqwest` + `rustls`) con `chat` y `chat_stream`.
- `dsh-agent`: Bucle principal del agente (`Agent`, `run_tool_call`, `SubagentRunner`).
- `dsh-context`: Compactación automática de historial (`compact_history`).
- `dsh-storage`: Persistencia de sesiones en SQLite (`rusqlite` con `bundled`).
- `dsh-security`: Guardrails de comandos y prevención de *path traversal*.
- `dsh-tools`: Herramientas base (`read_file`, `edit_file`, `shell`).
- `dsh-cli`: Binario CLI interactivo conectado a `Agent`, `PluginHost` y `SessionStore`.

### 2. Ecosistema & Paridad Funcional
- `dsh-mcp` (JSON-RPC 2.0 + `McpStdioClient`), `dsh-lsp`, `dsh-ssh`, `dsh-workflow`, `dsh-jobs`, `dsh-telemetry`, `dsh-browser`, `dsh-settings`, `dsh-plan`, `dsh-credentials`, `dsh-deliverables`, `dsh-ptc`, `dsh-team`, `dsh-feedback`, `dsh-account`, `dsh-connector`, `dsh-interaction`, `dsh-document`, `dsh-skill`, `dsh-spill`, `dsh-bundle`, `dsh-computer-use`, `dsh-acp`.

### 3. Plugins en Modo Creador con UI Dinámica
- `dsh-plugin-host`: Descubre plugins mediante `plugin.json` (`ui_entry`, `backend_entry`, `permissions`).
- `plugins/hello-creator-ui/`: Plugin de ejemplo con interfaz propia (`index.html`).
- `apps/mobile/index.html`: Incluye un bridge seguro `postMessage` <-> `window.__TAURI__.core.invoke` para montar interfaces generadas por el agente en `<iframe sandbox="allow-scripts">` sin recompilar el APK.

### 4. Android 15/16 + PRoot (Ubuntu 24.04.3 `arm64`)
- `dsh-proot`: Constructor de comandos `proot` + puente PTY interactivo (`portable-pty`) para `xterm.js`.
  - Alineación **16 KB page size** (`-Wl,-z,max-page-size=16384`).
  - Cumplimiento de **W^X** y **Scoped Storage** (`PROOT_TMP_DIR` y `rootfs` dentro de `filesDir`).
- `apps/mobile/src-tauri/`: Puente Tauri v2 (`mobile_entry_point`, `AndroidManifest.xml`, `tauri.conf.json`).

---

## Scripts de Continuidad y Build

- `scripts/bootstrap.sh`: Reinstala Rust (`rustup` minimal) si el entorno se reinicia y ejecuta `cargo test`.
- `scripts/prepare-rootfs.sh`: Descarga y extrae **Ubuntu Base 24.04.3 (`arm64`)** en `apps/mobile/src-tauri/assets/rootfs`.
- `scripts/build-android.sh`: Compilación cruzada `aarch64-linux-android` con `max-page-size=16384`.

---

## Estado Actual y Próximo Paso para Otro Agente / Desarrollador

1. **Tests y compilación cruzada**: El workflow `.github/workflows/android.yml` pasa en verde verificando `cargo test --workspace --exclude dsh-mobile-tauri`, descarga de Ubuntu 24.04.3 y `cargo check --target aarch64-linux-android` con **Android NDK r27c**.
2. **Para generar el `.apk` descargable en GitHub Actions**:
   - Añadir un paso en `.github/workflows/android.yml` con `actions/setup-java@v4` (Java 17), `npm install -g @tauri-apps/cli@^2`, `tauri android init --ci` y `tauri android build --target aarch64 --debug`, depurando cualquier requisito de iconos/Gradle en `apps/mobile/src-tauri`.
   - Empaquetar el binario `libproot.so` compilado para `arm64-v8a` (16 KB aligned) en `jniLibs/arm64-v8a/`.
