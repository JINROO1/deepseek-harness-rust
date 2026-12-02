//! Sesión de terminal: PTY interactivo sobre PRoot, con la salida emitida como eventos de Tauri.

use crate::AppState;
use dsh_proot::{PtyControl, PtySession};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, State};

/// Estado de la sesión PTY activa (el lector vive en un hilo propio).
pub struct PtyHandle {
    writer: Box<dyn Write + Send>,
    control: PtyControl,
}

type PtySlot = Arc<Mutex<Option<PtyHandle>>>;

fn lock(slot: &PtySlot) -> Result<MutexGuard<'_, Option<PtyHandle>>, String> {
    slot.lock().map_err(|_| "Sesión de terminal bloqueada".to_string())
}

/// Abre un PTY con `proot ... /bin/sh -i` y empieza a emitir `pty-output` / `pty-exit`.
#[tauri::command]
pub async fn pty_open(
    app: AppHandle,
    state: State<'_, AppState>,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    if lock(&state.pty)?.is_some() {
        return Err("Ya hay una sesión de terminal abierta".to_string());
    }
    if !crate::rootfs::rootfs_ready(&state.proot.rootfs_dir) {
        return Err(
            "El rootfs Ubuntu aún no está listo. Espera a que termine la extracción o pulsa Reintentar."
                .to_string(),
        );
    }
    if !state.proot.proot_bin.is_file() {
        return Err(format!(
            "No se encontró PRoot en {}",
            state.proot.proot_bin.display()
        ));
    }
    let proot = state.proot.clone();
    let session: PtySession = tauri::async_runtime::spawn_blocking(move || proot.spawn_pty(cols, rows))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("No se pudo abrir el PTY: {e}"))?;

    let PtySession {
        writer,
        mut reader,
        control,
    } = session;

    let emitter = app.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let _ = emitter.emit("pty-output", text);
                }
                Err(_) => break,
            }
        }
        let _ = emitter.emit("pty-exit", ());
    });

    *lock(&state.pty)? = Some(PtyHandle { writer, control });
    Ok(())
}

/// Escribe texto (teclas, líneas) en el PTY.
#[tauri::command]
pub async fn pty_write(state: State<'_, AppState>, data: String) -> Result<(), String> {
    let slot = state.pty.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = lock(&slot)?;
        let handle = guard
            .as_mut()
            .ok_or_else(|| "No hay ninguna sesión de terminal abierta".to_string())?;
        handle.writer.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        handle.writer.flush().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Cambia el tamaño del PTY (por ejemplo, al rotar la pantalla).
#[tauri::command]
pub async fn pty_resize(state: State<'_, AppState>, cols: u16, rows: u16) -> Result<(), String> {
    let slot = state.pty.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let guard = lock(&slot)?;
        let handle = guard
            .as_ref()
            .ok_or_else(|| "No hay ninguna sesión de terminal abierta".to_string())?;
        handle.control.resize(cols, rows).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Termina la sesión PTY.
#[tauri::command]
pub async fn pty_close(state: State<'_, AppState>) -> Result<(), String> {
    let slot = state.pty.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = lock(&slot)?;
        if let Some(mut handle) = guard.take() {
            let _ = handle.control.kill();
            let _ = handle.control.try_wait();
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| e.to_string())?
}
