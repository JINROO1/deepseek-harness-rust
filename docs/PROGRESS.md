# Memoria de Progreso — DeepSeek Harness Rust + Android

**Última actualización**: 2026-12-01
**Estado actual**: Fase 1 iniciada y compilando (`cargo test` OK).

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

## Notas de Build Android (APK)
- El APK se genera con `tauri android init` + `tauri android build --target aarch64 --debug --apk` (job `build-apk` de `.github/workflows/android.yml`, artefacto `deepseek-harness-android-apk`).
- `portable-pty` no compila para Android (`serial` → `termios 0.2` sin soporte Android), por lo que en `dsh-proot` la dependencia y `spawn_pty` quedan restringidas a `cfg(not(target_os = "android"))`. El backend de PTY para Android está pendiente.
- El CLI de Tauri sólo reenvía `PATH` (no `CC_*`) al proceso de Cargo: el binario `aarch64-linux-android*-clang` del NDK debe estar en el `PATH` para que `cc-rs` compile el código C de `ring`/`rustls`.
- La alineación de 16 KB se aplica con `CARGO_ENCODED_RUSTFLAGS` (el CLI sobrescribe `CARGO_TARGET_<TRIPLE>_RUSTFLAGS`).
- `tauri::generate_context!` exige que `src-tauri/icons/icon.png` sea **RGBA** (con canal alfa); un PNG RGB hace fallar la compilación con `icon ... is not RGBA`.
- Maven Central devuelve `429` con frecuencia desde los runners de GitHub Actions: el job instala `scripts/gradle-central-mirrors.init.gradle.kts` en `~/.gradle/init.d` y reintenta el build.

## Próximo Paso Inmediato
- Completar **Fase 1**: Añadir `dsh-session` / `dsh-agent` (bucle principal del agente con `reasoning_content`, tool calls y presets) + `dsh-storage` (SQLite).
