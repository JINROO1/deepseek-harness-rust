//! Preparación del entorno Linux: extracción del rootfs embebido en el APK y copia de plugins.

use std::path::Path;

/// Asset del APK con el rootfs (aapt2 descomprime `.tar.gz` a `rootfs.tar`).
pub const ROOTFS_ASSET_TAR: &str = "rootfs.tar";
pub const ROOTFS_ASSET_GZ: &str = "rootfs.tar.gz";
/// Carpeta de assets con los plugins incluidos en la app.
pub const PLUGINS_ASSET_DIR: &str = "plugins";
/// Marcador que indica que el rootfs se extrajo por completo.
pub const ROOTFS_MARKER: &str = ".dsh-rootfs-ready";

/// Devuelve `true` si el rootfs ya está extraído y utilizable.
pub fn rootfs_ready(rootfs_dir: &Path) -> bool {
    rootfs_dir.join(ROOTFS_MARKER).exists() && rootfs_dir.join("bin/sh").exists()
}

/// Extrae el rootfs desde los assets del APK la primera vez (o si la extracción quedó a medias).
pub fn ensure_rootfs(rootfs_dir: &Path, tmp_dir: &Path, progress: &dyn Fn(&str)) -> Result<(), String> {
    std::fs::create_dir_all(rootfs_dir)
        .map_err(|e| format!("No se pudo crear {}: {e}", rootfs_dir.display()))?;
    std::fs::create_dir_all(tmp_dir)
        .map_err(|e| format!("No se pudo crear {}: {e}", tmp_dir.display()))?;

    if rootfs_ready(rootfs_dir) {
        return Ok(());
    }

    progress("Extrayendo rootfs Ubuntu 24.04 (arm64)…");
    let raw = match crate::android::read_asset(ROOTFS_ASSET_TAR) {
        Ok(bytes) => bytes,
        Err(_) => {
            let gz = crate::android::read_asset(ROOTFS_ASSET_GZ)?;
            let mut out = Vec::new();
            let mut decoder = flate2::read::GzDecoder::new(&gz[..]);
            std::io::Read::read_to_end(&mut decoder, &mut out)
                .map_err(|e| format!("Error al descomprimir rootfs: {e}"))?;
            out
        }
    };
    let mut archive = tar::Archive::new(&raw[..]);
    archive.set_preserve_permissions(true);
    archive.set_overwrite(true);
    let entries = archive
        .entries()
        .map_err(|e| format!("Rootfs inválido: {e}"))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| format!("Entrada del rootfs inválida: {e}"))?;
        let kind = entry.header().entry_type();
        // Los nodos de dispositivo y los FIFOs requieren privilegios: se omiten.
        if matches!(
            kind,
            tar::EntryType::Char | tar::EntryType::Block | tar::EntryType::Fifo
        ) {
            continue;
        }
        // Android (SELinux untrusted_app) prohíbe `link(2)` (hardlinks): se copian o enlazan simbólicamente.
        if kind == tar::EntryType::Link {
            if let (Ok(rel), Ok(Some(target))) = (entry.path(), entry.link_name()) {
                let dest = rootfs_dir.join(rel.as_ref());
                if let Some(parent) = dest.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::remove_file(&dest);
                let target_path = rootfs_dir.join(target.as_ref());
                if target_path.exists() {
                    std::fs::copy(&target_path, &dest)
                        .map_err(|e| format!("Error al copiar hardlink {:?}: {e}", rel))?;
                } else {
                    let _ = std::os::unix::fs::symlink(target.as_ref(), &dest);
                }
                continue;
            }
        }
        entry
            .unpack_in(rootfs_dir)
            .map_err(|e| format!("Error al extraer {:?}: {e}", entry.path().ok()))?;
    }
    drop(raw);

    finalize_rootfs(rootfs_dir)?;
    std::fs::write(rootfs_dir.join(ROOTFS_MARKER), env!("CARGO_PKG_VERSION"))
        .map_err(|e| format!("No se pudo escribir el marcador del rootfs: {e}"))?;
    progress("Rootfs listo");
    Ok(())
}

/// Ajustes mínimos para que el guest sea utilizable: `/tmp`, `/root`, DNS y hosts.
fn finalize_rootfs(rootfs_dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;

    let tmp = rootfs_dir.join("tmp");
    std::fs::create_dir_all(&tmp).map_err(|e| format!("No se pudo crear /tmp: {e}"))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o1777))
        .map_err(|e| format!("No se pudo ajustar /tmp: {e}"))?;
    std::fs::create_dir_all(rootfs_dir.join("root")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(rootfs_dir.join("etc")).map_err(|e| e.to_string())?;

    let host_resolv = std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
    let resolv = if host_resolv.contains("nameserver") {
        host_resolv
    } else {
        "nameserver 1.1.1.1\nnameserver 8.8.8.8\n".to_string()
    };
    std::fs::write(rootfs_dir.join("etc/resolv.conf"), resolv)
        .map_err(|e| format!("No se pudo escribir /etc/resolv.conf: {e}"))?;
    std::fs::write(
        rootfs_dir.join("etc/hosts"),
        "127.0.0.1\tlocalhost\n::1\tlocalhost ip6-localhost ip6-loopback\n",
    )
    .map_err(|e| format!("No se pudo escribir /etc/hosts: {e}"))?;
    Ok(())
}

/// Copia los plugins incluidos en el APK a `filesDir/plugins` (sin tocar los que ya existan).
pub fn ensure_plugins(plugins_dir: &Path, progress: &dyn Fn(&str)) -> Result<(), String> {
    std::fs::create_dir_all(plugins_dir)
        .map_err(|e| format!("No se pudo crear {}: {e}", plugins_dir.display()))?;

    let plugins = crate::android::list_assets(PLUGINS_ASSET_DIR)?;
    for plugin in &plugins {
        let dest = plugins_dir.join(plugin);
        std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        let files = crate::android::list_assets(&format!("{PLUGINS_ASSET_DIR}/{plugin}"))?;
        for file in files {
            let data = crate::android::read_asset(&format!("{PLUGINS_ASSET_DIR}/{plugin}/{file}"))?;
            std::fs::write(dest.join(&file), data)
                .map_err(|e| format!("No se pudo copiar el plugin {plugin}/{file}: {e}"))?;
        }
    }
    if !plugins.is_empty() {
        progress("Plugins listos");
    }
    Ok(())
}
