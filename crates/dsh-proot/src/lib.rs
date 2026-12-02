#[cfg(not(target_os = "android"))]
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
#[cfg(not(target_os = "android"))]
use std::io::{Read, Write};
use std::path::PathBuf;
use tokio::process::Command;

/// `PATH` dentro del rootfs Linux (Ubuntu Base).
const GUEST_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

/// Configuration for running PRoot on Android 15/16+
/// - `proot_bin`: path to the 16KB-aligned `libproot.so` / `proot` binary inside app `filesDir` or `nativeLibraryDir`
/// - `loader_bin`: path to the PRoot loader (`libproot_loader.so`). Android 10+ (targetSdk >= 29) forbids
///   executing files from the app data directory (SELinux W^X), so both `proot` and its loader must live in
///   `nativeLibraryDir`, which is the only writable-by-install, executable location.
/// - `rootfs_dir`: path to the extracted Linux rootfs inside `Context.getFilesDir()` (Scoped Storage compliant)
/// - `tmp_dir`: writable temp dir inside app private storage (required for PRoot loader & W^X compliance)
/// - `workdir`: working directory inside the guest (e.g. `/root`)
/// - `bind_mounts`: host path -> guest path bindings
/// - `proot_args`: extra proot options placed before the guest program (e.g. `--kill-on-exit`)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProotConfig {
    pub proot_bin: PathBuf,
    #[serde(default)]
    pub loader_bin: Option<PathBuf>,
    pub rootfs_dir: PathBuf,
    pub tmp_dir: PathBuf,
    pub workdir: String,
    pub bind_mounts: Vec<(PathBuf, String)>,
    #[serde(default)]
    pub proot_args: Vec<String>,
}

impl ProotConfig {
    /// Environment variables handed to the `proot` process (and inherited by the guest).
    fn env_pairs(&self) -> Vec<(&'static str, String)> {
        let mut env = vec![
            ("PROOT_TMP_DIR", self.tmp_dir.to_string_lossy().into_owned()),
            // Android: ptrace + seccomp filtering is unreliable on vendor kernels.
            ("PROOT_NO_SECCOMP", "1".to_string()),
            // glibc 2.35+ (Ubuntu 22.04/24.04) registers rseq; it can crash under ptrace.
            ("GLIBC_TUNABLES", "glibc.pthread.rseq=0".to_string()),
            ("LANG", "C.UTF-8".to_string()),
            ("TERM", "xterm-256color".to_string()),
            ("HOME", self.workdir.clone()),
            ("PATH", GUEST_PATH.to_string()),
        ];
        if let Some(loader) = &self.loader_bin {
            env.push(("PROOT_LOADER", loader.to_string_lossy().into_owned()));
        }
        env
    }

    /// Arguments that configure proot itself (everything before the guest program).
    fn proot_argv(&self) -> Vec<String> {
        let mut argv = vec![
            "-r".to_string(),
            self.rootfs_dir.to_string_lossy().into_owned(),
            "-w".to_string(),
            self.workdir.clone(),
            "-0".to_string(), // fake root uid/gid inside guest
        ];
        for (host, guest) in &self.bind_mounts {
            argv.push("-b".to_string());
            argv.push(format!("{}:{}", host.display(), guest));
        }
        argv.extend(self.proot_args.iter().cloned());
        argv
    }

    pub fn build_command(&self, program: &str, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.proot_bin);
        for (key, value) in self.env_pairs() {
            cmd.env(key, value);
        }
        cmd.args(self.proot_argv());
        cmd.arg(program);
        cmd.args(args);
        cmd
    }

    /// Spawn an interactive PTY session (for `xterm.js` / the mobile terminal tab).
    ///
    /// * Desktop/CLI: `portable-pty`.
    /// * Android: `openpty(3)` + `tokio::process::Command` (`portable-pty` depends on
    ///   `serial` → `termios 0.2`, which has no Android support).
    pub fn spawn_pty(&self, cols: u16, rows: u16) -> std::io::Result<PtySession> {
        #[cfg(not(target_os = "android"))]
        {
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
            for (key, value) in self.env_pairs() {
                cmd.env(key, value);
            }
            for arg in self.proot_argv() {
                cmd.arg(arg);
            }
            cmd.args(["/bin/sh", "-i"]);

            let child = pair.slave.spawn_command(cmd).map_err(std::io::Error::other)?;
            let writer = pair.master.take_writer().map_err(std::io::Error::other)?;
            let reader = pair.master.try_clone_reader().map_err(std::io::Error::other)?;
            Ok(PtySession {
                writer,
                reader,
                control: PtyControl {
                    master: pair.master,
                    child,
                },
            })
        }

        #[cfg(target_os = "android")]
        {
            use std::os::fd::{FromRawFd, OwnedFd};
            use std::os::unix::process::CommandExt;
            use std::process::Stdio;

            let mut master: libc::c_int = -1;
            let mut slave: libc::c_int = -1;
            let winsize = libc::winsize {
                ws_row: rows,
                ws_col: cols,
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            // SAFETY: `master`/`slave` son punteros válidos a `c_int`; `openpty` los inicializa
            // en caso de éxito y devuelve -1 en caso de error.
            let rc = unsafe {
                libc::openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    &winsize,
                )
            };
            if rc != 0 {
                return Err(std::io::Error::last_os_error());
            }
            // SAFETY: `openpty` devolvió descriptores válidos y de nuestra propiedad.
            let master = unsafe { OwnedFd::from_raw_fd(master) };
            let slave = unsafe { OwnedFd::from_raw_fd(slave) };

            let mut cmd = self.build_command("/bin/sh", &["-i"]);
            let std_cmd = cmd.as_std_mut();
            std_cmd.stdin(Stdio::from(slave.try_clone()?));
            std_cmd.stdout(Stdio::from(slave.try_clone()?));
            std_cmd.stderr(Stdio::from(slave));
            // SAFETY: `pre_exec` se ejecuta en el hijo después de `fork`, antes de `exec`; sólo
            // utiliza llamadas async-signal-safe (`setsid`, `ioctl`).
            unsafe {
                std_cmd.pre_exec(|| {
                    if libc::setsid() < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    if libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let child = std_cmd.spawn()?;
            // El `Command` conserva los `Stdio` (y por tanto el esclavo del PTY): hay que
            // soltarlo para que el maestro vea EOF cuando termine el hijo.
            drop(cmd);

            let writer: Box<dyn Write + Send> = Box::new(std::fs::File::from(master.try_clone()?));
            let reader: Box<dyn Read + Send> = Box::new(std::fs::File::from(master.try_clone()?));
            let control_master = std::fs::File::from(master);
            Ok(PtySession {
                writer,
                reader,
                control: PtyControl {
                    master: control_master,
                    child,
                },
            })
        }
    }
}

/// An interactive PTY session running PRoot.
pub struct PtySession {
    pub writer: Box<dyn Write + Send>,
    pub reader: Box<dyn Read + Send>,
    pub control: PtyControl,
}

/// Handles needed to resize or terminate a [`PtySession`] after its reader/writer have been moved.
pub struct PtyControl {
    #[cfg(not(target_os = "android"))]
    master: Box<dyn MasterPty + Send>,
    #[cfg(not(target_os = "android"))]
    child: Box<dyn portable_pty::Child + Send + Sync>,
    #[cfg(target_os = "android")]
    master: std::fs::File,
    #[cfg(target_os = "android")]
    child: std::process::Child,
}

impl PtyControl {
    pub fn resize(&self, cols: u16, rows: u16) -> std::io::Result<()> {
        #[cfg(not(target_os = "android"))]
        {
            self.master
                .resize(PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(std::io::Error::other)
        }
        #[cfg(target_os = "android")]
        {
            use std::os::fd::AsRawFd;
            let winsize = libc::winsize {
                ws_row: rows,
                ws_col: cols,
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            // SAFETY: `winsize` vive durante la llamada y el descriptor es válido.
            let rc = unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ as _, &winsize) };
            if rc != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        }
    }

    pub fn kill(&mut self) -> std::io::Result<()> {
        #[cfg(not(target_os = "android"))]
        {
            self.child.kill().map_err(std::io::Error::other)
        }
        #[cfg(target_os = "android")]
        {
            self.child.kill()
        }
    }

    /// Returns the exit code once the guest process has exited.
    pub fn try_wait(&mut self) -> std::io::Result<Option<i32>> {
        #[cfg(not(target_os = "android"))]
        {
            Ok(self
                .child
                .try_wait()
                .map_err(std::io::Error::other)?
                .map(|status| status.exit_code() as i32))
        }
        #[cfg(target_os = "android")]
        {
            Ok(self.child.try_wait()?.map(|status| status.code().unwrap_or(-1)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_config() -> ProotConfig {
        ProotConfig {
            proot_bin: PathBuf::from("/data/app/lib/arm64/libproot.so"),
            loader_bin: Some(PathBuf::from("/data/app/lib/arm64/libproot_loader.so")),
            rootfs_dir: PathBuf::from("/data/user/0/com.dsh.mobile/files/rootfs"),
            tmp_dir: PathBuf::from("/data/user/0/com.dsh.mobile/cache/proot-tmp"),
            workdir: "/root".to_string(),
            bind_mounts: vec![(PathBuf::from("/sdcard/Download"), "/mnt/downloads".to_string())],
            proot_args: vec!["--kill-on-exit".to_string()],
        }
    }

    #[test]
    fn test_proot_command_builder() {
        let cfg = sample_config();

        let cmd = cfg.build_command("/bin/sh", &["-c", "uname -a"]);
        let std_cmd = cmd.as_std();
        assert_eq!(std_cmd.get_program(), "/data/app/lib/arm64/libproot.so");
        let args: Vec<_> = std_cmd.get_args().map(|a| a.to_string_lossy()).collect();
        assert!(args.contains(&"-r".into()));
        assert!(args.contains(&"-0".into()));
        assert!(args.contains(&"/bin/sh".into()));
        assert!(args.contains(&"--kill-on-exit".into()));
        // Las opciones de proot van antes del programa invitado.
        let program_pos = args.iter().position(|a| a == "/bin/sh").unwrap();
        let kill_pos = args.iter().position(|a| a == "--kill-on-exit").unwrap();
        assert!(kill_pos < program_pos);
    }

    #[test]
    fn test_proot_environment() {
        let cfg = sample_config();
        let cmd = cfg.build_command("/bin/true", &[]);
        let envs: Vec<_> = cmd
            .as_std()
            .get_envs()
            .filter_map(|(k, v)| Some((k.to_string_lossy().into_owned(), v?.to_string_lossy().into_owned())))
            .collect();
        assert!(envs.contains(&(
            "PROOT_LOADER".to_string(),
            "/data/app/lib/arm64/libproot_loader.so".to_string()
        )));
        assert!(envs.contains(&("PROOT_NO_SECCOMP".to_string(), "1".to_string())));
        assert!(envs.iter().any(|(k, _)| k == "PROOT_TMP_DIR"));
    }
}
