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
- `apps/mobile/dist/index.html`: UI móvil (embebida por Tauri vía `frontendDist`) con un bridge seguro `postMessage` <-> `window.__TAURI__.core.invoke` para montar interfaces generadas por el agente en `<iframe sandbox="allow-scripts">` sin recompilar el APK.

### 4. Android 15/16 + PRoot (Ubuntu 24.04.3 `arm64`)
- `dsh-proot`: Constructor de comandos `proot` + puente PTY interactivo (`portable-pty`) para `xterm.js` (el PTY sólo se compila fuera de Android: `portable-pty` → `serial` → `termios 0.2` no soporta Android).
  - Alineación **16 KB page size** (`-Wl,-z,max-page-size=16384`).
  - Cumplimiento de **W^X** y **Scoped Storage** (`PROOT_TMP_DIR` y `rootfs` dentro de `filesDir`).
- `apps/mobile/src-tauri/`: Puente Tauri v2 (`mobile_entry_point`, comandos `list_plugins` / `proot_exec`, `tauri.conf.json`, `icons/icon.png`).
- `apps/mobile/src-tauri/gen/android/`: Proyecto Android (Gradle + AGP) generado por `tauri android init`, con `AndroidManifest.xml` e iconos adaptativos propios.

---

## Scripts de Continuidad y Build

- `scripts/bootstrap.sh`: Reinstala Rust (`rustup` minimal) si el entorno se reinicia y ejecuta `cargo test --workspace --exclude dsh-mobile-tauri`.
- `scripts/prepare-rootfs.sh`: Descarga y extrae **Ubuntu Base 24.04.3 (`arm64`)** en `apps/mobile/src-tauri/assets/rootfs`.
- `scripts/build-android.sh`: Compilación cruzada `aarch64-linux-android` con `max-page-size=16384`; con `--apk` genera el APK de depuración con Tauri v2 (requiere `NDK_HOME`, `ANDROID_HOME` y Java 21).
- `scripts/gradle-central-mirrors.init.gradle.kts`: Init script de Gradle que antepone espejos de Maven Central (evita los `429 Too Many Requests` del build del APK).

---

## Estado Actual y Próximo Paso para Otro Agente / Desarrollador

1. **Tests y compilación cruzada** (job `build-android`): El workflow `.github/workflows/android.yml` pasa en verde verificando `cargo test --workspace --exclude dsh-mobile-tauri`, descarga de Ubuntu 24.04.3 y `cargo check --target aarch64-linux-android` con **Android NDK r27c**.
2. **APK** (job `build-apk`): El mismo workflow compila el APK de depuración `arm64-v8a` con Tauri v2 (Java 21, NDK r27c, `@tauri-apps/cli` 2.13.0 fijado en `apps/mobile/package.json`), verifica la alineación de **16 KB** (segmentos `LOAD` del ELF + `zipalign -c -P 16`) y publica el artefacto `deepseek-harness-android-apk` (`.apk` + `.sha256`). Se ejecuta en cada push a `main` o manualmente con **Run workflow**. Para esquivar los `429` de Maven Central, el job instala `scripts/gradle-central-mirrors.init.gradle.kts` en `~/.gradle/init.d` y reintenta `tauri android build` hasta 3 veces.
   - Última ejecución verificada: `deepseek-harness-v0.1.0-arm64-debug.apk` (~129 MB, build de depuración sin optimizar), `libdsh_mobile_tauri_lib.so` con `LOAD align = 0x4000` y `zipalign -c -P 16` en verde.
3. **Pendiente**:
   - Empaquetar el binario `proot` compilado para `arm64-v8a` (16 KB aligned) en `jniLibs/arm64-v8a/` y descargar/extraer el rootfs en `filesDir` en tiempo de ejecución (hoy `prepare-rootfs.sh` sólo lo deja en `assets/`, que no se embebe en el APK).
   - Backend de PTY para Android: `portable-pty` no compila para Android (`termios 0.2`), así que `spawn_pty` queda fuera del APK; la terminal móvil necesita un PTY propio (p. ej. `nix::pty` / JNI) antes de poder conectar `xterm.js`.
   - Regenerar y versionar `Cargo.lock`: está desactualizado y todavía no incluye las dependencias de Tauri (Cargo lo actualiza solo en cada build).
   - Conectar la UI móvil (chat, terminal, explorador, plugins) a los comandos `list_plugins` / `proot_exec`.
