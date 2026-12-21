//! State/config locations — identical to the Python version so the two
//! can be swapped without losing the remembered firewall answer.

use std::env;
use std::path::PathBuf;

fn home_dir() -> PathBuf {
    if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home);
    }
    if let Some(profile) = env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        return PathBuf::from(profile);
    }
    PathBuf::from(".")
}

fn xdg_dir(var: &str, fallback: &[&str]) -> PathBuf {
    if let Some(dir) = env::var_os(var).filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    let mut path = home_dir();
    for part in fallback {
        path.push(part);
    }
    path
}

/// ~/.local/state/zeiger (pid + log)
pub fn state_dir() -> PathBuf {
    xdg_dir("XDG_STATE_HOME", &[".local", "state"]).join("zeiger")
}

/// ~/.config/zeiger (remembered firewall answer)
pub fn config_dir() -> PathBuf {
    xdg_dir("XDG_CONFIG_HOME", &[".config"]).join("zeiger")
}

pub fn pid_file() -> PathBuf {
    state_dir().join("zeiger.pid")
}

pub fn log_file() -> PathBuf {
    state_dir().join("zeiger.log")
}

/// Runtime info for the running server (port/scheme/persistent flag,
/// never the token) next to the pidfile, so a second `zeiger` can
/// reprint the QR for a persistent-token instance.
pub fn runtime_file() -> PathBuf {
    state_dir().join("zeiger.runtime")
}

pub fn firewall_state_file() -> PathBuf {
    config_dir().join("state.json")
}

/// Per-OS app config dir: %APPDATA%\zeiger on Windows,
/// ~/Library/Application Support/zeiger on macOS,
/// ~/.config/zeiger elsewhere (XDG_CONFIG_HOME honored).
pub fn app_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = env::var_os("APPDATA").filter(|v| !v.is_empty()) {
            return PathBuf::from(appdata).join("zeiger");
        }
    }
    #[cfg(target_os = "macos")]
    {
        return home_dir()
            .join("Library")
            .join("Application Support")
            .join("zeiger");
    }
    #[allow(unreachable_code)]
    config_dir()
}

/// Where the persistent self-signed TLS cert lives: tls/ inside
/// app_dir(). ZEIGER_TLS_DIR overrides (tests, throwaway instances).
pub fn tls_dir() -> PathBuf {
    if let Some(dir) = env::var_os("ZEIGER_TLS_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    app_dir().join("tls")
}

/// Opt-in persistent pairing token file, sibling of tls/ inside
/// app_dir(). ZEIGER_TOKEN_FILE overrides (tests).
pub fn token_file() -> PathBuf {
    if let Some(file) = env::var_os("ZEIGER_TOKEN_FILE").filter(|v| !v.is_empty()) {
        return PathBuf::from(file);
    }
    app_dir().join("token")
}

/// Home dir for autostart entries (LaunchAgents etc.;
/// only called on macOS/Windows).
#[allow(dead_code)]
pub fn home() -> PathBuf {
    home_dir()
}
