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

pub fn firewall_state_file() -> PathBuf {
    config_dir().join("state.json")
}
