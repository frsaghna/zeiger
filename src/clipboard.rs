//! Clipboard bridge via the platform's own tools, same candidates and
//! order as the Python version: wl-copy/wl-paste (Wayland), xclip/xsel
//! (X11), pbcopy/pbpaste (macOS). Windows has no candidate yet — the
//! route reports "no clipboard tool found", same as before.

use std::env;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(5);

fn which(cmd: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(cmd);
        if is_executable(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let with_exe = dir.join(format!("{cmd}.exe"));
            if is_executable(&with_exe) {
                return Some(with_exe);
            }
        }
    }
    None
}

#[cfg(unix)]
fn is_executable(path: &PathBuf) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &PathBuf) -> bool {
    path.is_file()
}

/// The daemon may start without WAYLAND_DISPLAY (systemd, SSH); find the
/// compositor socket in the runtime dir so wl-copy can still connect.
fn clipboard_env() -> Vec<(String, String)> {
    #[allow(unused_mut)] // only mutated on unix (Wayland socket hunt)
    let mut extra = Vec::new();
    #[cfg(unix)]
    {
        if env::var_os("WAYLAND_DISPLAY").is_none() {
            let runtime = env::var_os("XDG_RUNTIME_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    // SAFETY: getuid has no preconditions.
                    PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() }))
                });
            for candidate in ["wayland-1", "wayland-0"] {
                if runtime.join(candidate).exists() {
                    extra.push(("WAYLAND_DISPLAY".into(), candidate.into()));
                    if env::var_os("XDG_RUNTIME_DIR").is_none() {
                        extra.push((
                            "XDG_RUNTIME_DIR".into(),
                            runtime.to_string_lossy().into_owned(),
                        ));
                    }
                    break;
                }
            }
        }
    }
    extra
}

fn wait_with_timeout(child: &mut Child) -> bool {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return false,
        }
    }
}

pub fn clipboard_set(text: &str) -> bool {
    let extra_env = clipboard_env();
    let candidates: &[&[&str]] = &[
        &["wl-copy"],
        &["xclip", "-selection", "clipboard"],
        &["xsel", "--clipboard", "--input"],
        &["pbcopy"],
    ];
    for cmd in candidates {
        let Some(program) = which(cmd[0]) else { continue };
        let spawned = Command::new(program)
            .args(&cmd[1..])
            .envs(extra_env.iter().cloned())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = spawned else { continue };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
            // Dropping stdin closes it, signalling EOF to the tool.
        }
        if wait_with_timeout(&mut child) {
            return true;
        }
    }
    false
}

pub fn clipboard_get() -> Option<String> {
    let extra_env = clipboard_env();
    let candidates: &[&[&str]] = &[
        &["wl-paste", "--no-newline"],
        &["xclip", "-selection", "clipboard", "-o"],
        &["xsel", "--clipboard", "--output"],
        &["pbpaste"],
    ];
    for cmd in candidates {
        let Some(program) = which(cmd[0]) else { continue };
        let spawned = Command::new(program)
            .args(&cmd[1..])
            .envs(extra_env.iter().cloned())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = spawned else { continue };
        let Some(mut stdout) = child.stdout.take() else { continue };
        let reader = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stdout.read_to_end(&mut buf);
            buf
        });
        if wait_with_timeout(&mut child) {
            if let Ok(bytes) = reader.join() {
                return Some(String::from_utf8_lossy(&bytes).into_owned());
            }
        }
    }
    None
}
