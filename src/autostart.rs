//! Opt-in autostart at login: systemd --user unit on Linux,
//! LaunchAgent on macOS, Startup-folder .cmd on Windows. The entry
//! runs the foreground server with --persistent-token, because a
//! random-per-run token nobody sees (no terminal, no QR) would make
//! autostart useless. Enabling/disabling never starts/stops a
//! running server by itself beyond `systemctl enable --now` when
//! nothing is running, and never deletes the token file.

use crate::paths;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Outcome {
    pub path: PathBuf,
    pub notes: Vec<String>,
    /// True when the OS was actually told to start it now
    /// (systemctl enable --now / launchctl bootstrap succeeded).
    pub started_now: bool,
}

fn skip_systemctl() -> bool {
    env::var_os("ZEIGER_AUTOSTART_NO_SYSTEMCTL").is_some()
}

fn run(cmd: &str, args: &[&str]) -> Result<(), String> {
    match Command::new(cmd).args(args).output() {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => Err(format!(
            "{cmd} {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )),
        Err(exc) => Err(format!("could not run {cmd}: {exc}")),
    }
}

fn write_entry(path: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}

fn remove_entry(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(exc) if exc.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(exc) => Err(exc),
    }
}

// ---- entry content (pure, unit-tested) ----
// Each generator is only called on its own OS; all are tested
// everywhere, hence allow(dead_code) on the other platforms.

#[allow(dead_code)]
pub fn systemd_unit(exe: &Path) -> String {
    // systemd: quote the path, %% escapes a literal percent
    // (specifier expansion), \\" escapes the quote.
    let exe = exe
        .display()
        .to_string()
        .replace('%', "%%")
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    format!(
        "[Unit]\n\
         Description=zeiger phone trackpad/keyboard/clipboard\n\
         After=network.target\n\
         \n\
         [Service]\n\
         ExecStart=\"{exe}\" start --foreground --no-qr --no-firewall-prompt --persistent-token\n\
         Restart=on-failure\n\
         RestartSec=2\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n"
    )
}

#[allow(dead_code)]
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[allow(dead_code)]
pub fn launch_agent_plist(exe: &Path, log: &Path) -> String {
    let exe = xml_escape(&exe.display().to_string());
    let log = xml_escape(&log.display().to_string());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>Label</key>\n\
         \t<string>com.frsaghna.zeiger</string>\n\
         \t<key>ProgramArguments</key>\n\
         \t<array>\n\
         \t\t<string>{exe}</string>\n\
         \t\t<string>start</string>\n\
         \t\t<string>--foreground</string>\n\
         \t\t<string>--no-qr</string>\n\
         \t\t<string>--no-firewall-prompt</string>\n\
         \t\t<string>--persistent-token</string>\n\
         \t</array>\n\
         \t<key>RunAtLoad</key>\n\
         \t<true/>\n\
         \t<key>KeepAlive</key>\n\
         \t<true/>\n\
         \t<key>StandardOutPath</key>\n\
         \t<string>{log}</string>\n\
         \t<key>StandardErrorPath</key>\n\
         \t<string>{log}</string>\n\
         </dict>\n\
         </plist>\n"
    )
}

#[allow(dead_code)]
pub fn windows_startup_cmd(exe: &Path) -> String {
    format!(
        "@echo off\r\n\
         start \"zeiger\" /min \"{}\" start --foreground --no-qr --no-firewall-prompt --persistent-token\r\n",
        exe.display()
    )
}

// ---- entry locations ----

#[cfg(target_os = "linux")]
fn entry_path() -> PathBuf {
    // config_dir() is <config-home>/zeiger; the unit lives in
    // <config-home>/systemd/user/.
    paths::config_dir()
        .parent()
        .map(|p| p.join("systemd").join("user").join("zeiger.service"))
        .unwrap_or_else(|| PathBuf::from("zeiger.service"))
}

#[cfg(target_os = "macos")]
fn entry_path() -> PathBuf {
    paths::home()
        .join("Library")
        .join("LaunchAgents")
        .join("com.frsaghna.zeiger.plist")
}

#[cfg(windows)]
fn entry_path() -> PathBuf {
    let appdata = env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| paths::home().join("AppData").join("Roaming"));
    appdata
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Startup")
        .join("zeiger.cmd")
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn entry_path() -> PathBuf {
    PathBuf::from("zeiger-autostart")
}

// ---- enable / disable ----

/// Install the autostart entry. `start_now` asks the OS to also
/// start it immediately (only sensible when nothing is running).
pub fn enable(exe: &Path, start_now: bool) -> io::Result<Outcome> {
    let path = entry_path();
    let mut notes = Vec::new();
    let mut started_now = false;
    #[cfg(target_os = "linux")]
    {
        write_entry(&path, &systemd_unit(exe))?;
        if skip_systemctl() {
            notes.push("systemctl skipped (ZEIGER_AUTOSTART_NO_SYSTEMCTL)".into());
        } else {
            if let Err(exc) = run("systemctl", &["--user", "daemon-reload"]) {
                notes.push(exc);
            }
            let mut args = vec!["--user", "enable"];
            if start_now {
                args.push("--now");
            }
            args.push("zeiger.service");
            match run("systemctl", &args) {
                Ok(()) => started_now = start_now,
                Err(exc) => notes.push(format!(
                    "{exc}\nunit file kept; enable it yourself: \
                     systemctl --user enable --now zeiger.service"
                )),
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = fs::create_dir_all(paths::state_dir());
        write_entry(&path, &launch_agent_plist(exe, &paths::log_file()))?;
        if skip_systemctl() {
            notes.push("launchctl skipped (ZEIGER_AUTOSTART_NO_SYSTEMCTL)".into());
        } else if !start_now {
            // Already running: bootstrapping now would spawn a
            // second instance that exits "already running", and
            // KeepAlive would respawn it in a loop. RunAtLoad
            // picks it up at next login instead.
            notes.push("already running; LaunchAgent takes over at next login".into());
        } else {
            // SAFETY: getuid has no preconditions.
            let uid = unsafe { libc::getuid() };
            let domain = format!("gui/{uid}");
            let plist = path.display().to_string();
            match run("launchctl", &["bootstrap", &domain, &plist]) {
                Ok(()) => started_now = true,
                Err(first) => match run("launchctl", &["load", "-w", &plist]) {
                    Ok(()) => started_now = true,
                    Err(second) => notes.push(format!(
                        "{first}; {second}\nplist kept; load it yourself: \
                         launchctl bootstrap {domain} {plist}"
                    )),
                },
            }
        }
    }
    #[cfg(windows)]
    {
        write_entry(&path, &windows_startup_cmd(exe))?;
        notes.push("starts at next login (Startup folder)".into());
        let _ = start_now;
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = (exe, start_now);
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "autostart is not supported on this platform",
        ));
    }
    #[allow(unreachable_code)]
    Ok(Outcome {
        path,
        notes,
        started_now,
    })
}

/// Remove the autostart entry. Token file and any running server
/// are deliberately left alone.
pub fn disable() -> io::Result<Outcome> {
    let path = entry_path();
    let mut notes = Vec::new();
    #[cfg(target_os = "linux")]
    {
        if skip_systemctl() {
            notes.push("systemctl skipped (ZEIGER_AUTOSTART_NO_SYSTEMCTL)".into());
        } else if let Err(exc) = run("systemctl", &["--user", "disable", "zeiger.service"]) {
            notes.push(exc);
        }
        let removed = remove_entry(&path)?;
        if !removed {
            notes.push("no autostart unit was installed".into());
        }
        if !skip_systemctl() {
            if let Err(exc) = run("systemctl", &["--user", "daemon-reload"]) {
                notes.push(exc);
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if skip_systemctl() {
            notes.push("launchctl skipped (ZEIGER_AUTOSTART_NO_SYSTEMCTL)".into());
        } else {
            // SAFETY: getuid has no preconditions.
            let uid = unsafe { libc::getuid() };
            let target = format!("gui/{uid}/com.frsaghna.zeiger");
            if let Err(exc) = run("launchctl", &["bootout", &target]) {
                notes.push(exc);
            }
        }
        if !remove_entry(&path)? {
            notes.push("no LaunchAgent was installed".into());
        }
    }
    #[cfg(windows)]
    {
        if !remove_entry(&path)? {
            notes.push("no Startup entry was installed".into());
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "autostart is not supported on this platform",
        ));
    }
    #[allow(unreachable_code)]
    Ok(Outcome {
        path,
        notes,
        started_now: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn systemd_unit_runs_persistent_foreground() {
        let unit = systemd_unit(Path::new("/home/kimmi/.local/bin/zeiger"));
        assert!(unit.contains(
            "ExecStart=\"/home/kimmi/.local/bin/zeiger\" start --foreground \
             --no-qr --no-firewall-prompt --persistent-token"
        ));
        assert!(unit.contains("Restart=on-failure"));
        assert!(unit.contains("WantedBy=default.target"));
    }

    #[test]
    fn systemd_unit_escapes_percent_and_quotes() {
        let unit = systemd_unit(Path::new("/opt/100%/ze\"iger"));
        assert!(unit.contains("/opt/100%%/ze\\\"iger"));
    }

    #[test]
    fn plist_runs_persistent_foreground() {
        let plist = launch_agent_plist(
            Path::new("/usr/local/bin/zeiger"),
            Path::new("/Users/k/Library/Logs/zeiger.log"),
        );
        assert!(plist.contains("<string>com.frsaghna.zeiger</string>"));
        assert!(plist.contains("<string>--persistent-token</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
        assert!(plist.contains("/Users/k/Library/Logs/zeiger.log"));
    }

    #[test]
    fn windows_cmd_runs_persistent_foreground() {
        let cmd = windows_startup_cmd(Path::new("C:\\Users\\kimmi\\zeiger.exe"));
        assert!(cmd.contains("start \"zeiger\" /min \"C:\\Users\\kimmi\\zeiger.exe\""));
        assert!(cmd.contains("--persistent-token"));
    }
}
