#[cfg(not(target_os = "android"))]
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde::{Deserialize, Serialize};
#[cfg(not(target_os = "android"))]
use std::io::{Read, Write};
use std::path::PathBuf;
use tokio::process::Command;

/// Configuration for running PRoot on Android 15/16+
/// - `proot_bin`: path to the 16KB-aligned `libproot.so` / `proot` binary inside app `filesDir` or `nativeLibraryDir`
/// - `rootfs_dir`: path to the extracted Linux rootfs inside `Context.getFilesDir()` (Scoped Storage compliant)
/// - `tmp_dir`: writable temp dir inside app private storage (required for PRoot loader & W^X compliance)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProotConfig {
    pub proot_bin: PathBuf,
    pub rootfs_dir: PathBuf,
    pub tmp_dir: PathBuf,
    pub workdir: String,
    pub bind_mounts: Vec<(PathBuf, String)>,
}

impl ProotConfig {
    pub fn build_command(&self, program: &str, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.proot_bin);
        cmd.env("PROOT_TMP_DIR", &self.tmp_dir);
        cmd.env("PROOT_NO_SECCOMP", "1");

        cmd.arg("-r").arg(&self.rootfs_dir);
        cmd.arg("-w").arg(&self.workdir);
        cmd.arg("-0"); // fake root uid/gid inside guest

        for (host, guest) in &self.bind_mounts {
            cmd.arg("-b").arg(format!("{}:{}", host.display(), guest));
        }

        cmd.arg(program);
        cmd.args(args);
        cmd
    }

    /// Spawn an interactive PTY session for `xterm.js` in Tauri v2 Mobile
    ///
    /// No disponible en Android: `portable-pty` depende de `serial`/`termios 0.2`,
    /// que no compila para Android. El APK usa `build_command` + `tokio::process`
    /// (stdin/stdout por tuberías); el backend de PTY para Android está pendiente.
    #[cfg(not(target_os = "android"))]
    pub fn spawn_pty(&self, cols: u16, rows: u16) -> std::io::Result<(Box<dyn Write + Send>, Box<dyn Read + Send>)> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(std::io::Error::other)?;

        let mut cmd = CommandBuilder::new(&self.proot_bin);
        cmd.env("PROOT_TMP_DIR", &self.tmp_dir);
        cmd.env("PROOT_NO_SECCOMP", "1");
        cmd.args(["-r", &self.rootfs_dir.to_string_lossy(), "-w", &self.workdir, "-0", "/bin/sh"]);

        let _child = pair.slave.spawn_command(cmd).map_err(std::io::Error::other)?;
        let writer = pair.master.take_writer().map_err(std::io::Error::other)?;
        let reader = pair.master.try_clone_reader().map_err(std::io::Error::other)?;
        Ok((writer, reader))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_proot_command_builder() {
        let cfg = ProotConfig {
            proot_bin: PathBuf::from("/data/app/lib/arm64/libproot.so"),
            rootfs_dir: PathBuf::from("/data/user/0/com.dsh.mobile/files/rootfs"),
            tmp_dir: PathBuf::from("/data/user/0/com.dsh.mobile/cache/proot-tmp"),
            workdir: "/root".to_string(),
            bind_mounts: vec![(PathBuf::from("/sdcard/Download"), "/mnt/downloads".to_string())],
        };

        let cmd = cfg.build_command("/bin/sh", &["-c", "uname -a"]);
        let std_cmd = cmd.as_std();
        assert_eq!(std_cmd.get_program(), "/data/app/lib/arm64/libproot.so");
        let args: Vec<_> = std_cmd.get_args().map(|a| a.to_string_lossy()).collect();
        assert!(args.contains(&"-r".into()));
        assert!(args.contains(&"-0".into()));
        assert!(args.contains(&"/bin/sh".into()));
    }
}
