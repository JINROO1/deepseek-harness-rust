# Plan Maestro de Migración: DeepSeek Harness -> Rust + Tauri v2 Mobile (Android 15/16)

## Fase 0: Auditoría y Memoria (Actual)
- [x] Clonar `deepseek-ai/deepseek-harness` en `/home/user/deepseek-harness`.
- [x] Auditar estructura de `apps/` y `packages/`.
- [x] Definir stack móvil (**Tauri v2 Mobile**) y arquitectura de plugins dinámicos con UI.
- [x] Crear sistema de memoria persistente en `/home/user/dsh-rust-plan/`.

## Fase 1: Fundación del Motor en Rust (`dsh-workspace`)
- [ ] Instalar/verificar toolchain de Rust (`rustup`, `cargo`, targets Android NDK).
- [ ] Crear workspace Cargo (`/home/user/dsh-rust/`) con `dsh-core`, `dsh-llm`, `dsh-context`, `dsh-storage`, `dsh-tools`.
- [ ] Implementar contratos base del agente (equivalentes a `core`, `llm`, `session`, `fs`, `shell`).
- [ ] Pruebas unitarias y de integración del bucle del agente en CLI.

## Fase 2: Sistema de Plugins Dinámicos (Modo Creador con UI)
- [ ] Diseñar especificación `plugin.json` (capacidades, permisos, entrada de backend, entrada de UI).
- [ ] Implementar cargador de plugins en Rust (`dsh-plugin-host`) con puente JSON-RPC / Tauri IPC.
- [ ] Implementar contenedor seguro en el frontend para montar UI generada por plugins (Web Components / iframe sandboxed + SDK de mensajería).

## Fase 3: Terminal PRoot para Android 15/16
- [ ] Compilar/empaquetar `proot` y `talloc` con NDK r27+ (alineación **16 KB page size** obligatoria para Android 15/16).
- [ ] Implementar gestor de rootfs (descarga/extracción de Alpine/Debian minimal en `filesDir`).
- [ ] Implementar puente PTY en Rust conectado a `xterm.js` en la interfaz móvil.
- [ ] Validar ejecución sin violaciones W^X / SELinux en Android 15/16.

## Fase 4: Interfaz Móvil en Tauri v2
- [ ] Inicializar proyecto Tauri v2 (`apps/mobile`) reutilizando/adaptando la lógica de `apps/web`.
- [ ] Rediseñar navegación para móvil: Chat/Agente, Terminal PRoot, Explorador de Archivos, Gestor de Plugins.
- [ ] Integrar almacenamiento seguro de API keys (Android Keystore) y permisos.

## Fase 5: Paridad Funcional, QA y Empaquetado
- [ ] Verificar paridad de presets (Standard, PTC, Minimal, Creative) y herramientas MCP/LSP.
- [ ] Optimización de rendimiento, memoria y tamaño del APK/AAB.
- [ ] Pruebas end-to-end en emulador/dispositivo Android 15 y 16.
