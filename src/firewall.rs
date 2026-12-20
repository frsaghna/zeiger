//! Firewall first-run consent — never silently, one explicit yes
//! (like the Windows popup). ufw silently drops inbound LAN traffic to
//! a new port with no popup, so on first run zeiger detects an active
//! firewall, checks whether its port is already allowed, and asks once
//! in the terminal. The answer is remembered in
//! ~/.config/zeiger/state.json so it never nags. Ported 1:1 from the
//! Python version, messages included.

use crate::json::{self, Value};
use crate::paths;
use std::env;
use std::fs;
use std::io::{BufRead, IsTerminal, Write};
use std::process::Command;

fn load_state() -> Value {
    fs::read(paths::firewall_state_file())
        .ok()
        .and_then(|bytes| json::parse(&bytes).ok())
        .filter(|v| matches!(v, Value::Obj(_)))
        .unwrap_or(Value::Obj(Vec::new()))
}

fn save_state(state: &Value) {
    // Remembering is best-effort; never block startup on it.
    let _ = fs::create_dir_all(paths::config_dir());
    let _ = fs::write(
        paths::firewall_state_file(),
        json::to_string_pretty(state) + "\n",
    );
}

fn set_record(state: &mut Value, status: &str, port: u16, manager: &str, prompted: bool) {
    let record = Value::Obj(vec![
        ("status".into(), Value::Str(status.into())),
        ("port".into(), Value::Num(port as f64)),
        ("manager".into(), Value::Str(manager.into())),
        ("prompted".into(), Value::Bool(prompted)),
    ]);
    if let Value::Obj(pairs) = state {
        pairs.retain(|(k, _)| k != "firewall");
        pairs.push(("firewall".into(), record));
    }
}

struct Detected {
    manager: &'static str,
    allow_cmd: String,
    /// Some(true/false) if we can tell unprivileged, None if we cannot.
    already_allowed: Option<bool>,
}

#[cfg(target_os = "linux")]
fn service_active(name: &str) -> bool {
    Command::new("systemctl")
        .args(["is-active", name])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim() == "active")
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn which(cmd: &str) -> bool {
    env::var_os("PATH")
        .map(|path| env::split_paths(&path).any(|dir| dir.join(cmd).is_file()))
        .unwrap_or(false)
}

/// /etc/ufw/user.rules is world-readable on stock installs, so this
/// needs no root.
#[cfg(target_os = "linux")]
fn ufw_port_allowed(port: u16) -> Option<bool> {
    let rules = fs::read_to_string("/etc/ufw/user.rules").ok()?;
    let needle = format!("--dport {port} ");
    Some(rules.lines().any(|line| {
        line.contains(&needle) && line.contains("-p tcp") && line.contains("ACCEPT")
    }))
}

#[cfg(target_os = "linux")]
fn firewalld_port_allowed(port: u16) -> Option<bool> {
    if !which("firewall-cmd") {
        return None;
    }
    Command::new("firewall-cmd")
        .arg(format!("--query-port={port}/tcp"))
        .output()
        .map(|out| out.status.success())
        .ok()
}

fn detect(port: u16) -> Option<Detected> {
    #[cfg(target_os = "linux")]
    {
        if which("ufw") && service_active("ufw") {
            return Some(Detected {
                manager: "ufw",
                allow_cmd: format!("sudo ufw allow {port}/tcp"),
                already_allowed: ufw_port_allowed(port),
            });
        }
        if which("firewall-cmd") && service_active("firewalld") {
            return Some(Detected {
                manager: "firewalld",
                allow_cmd: format!(
                    "sudo firewall-cmd --permanent --add-port={port}/tcp \
                     && sudo firewall-cmd --reload"
                ),
                already_allowed: firewalld_port_allowed(port),
            });
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        // Stub: the installer will add this rule; until then, print it.
        // (Windows itself also pops its own "allow on Private network"
        // dialog the first time a new program listens.)
        Some(Detected {
            manager: "windows",
            allow_cmd: format!(
                "netsh advfirewall firewall add rule name=\"zeiger\" \
                 dir=in action=allow protocol=TCP localport={port} \
                 profile=private  (run as administrator)"
            ),
            already_allowed: None,
        })
    }
    #[cfg(target_os = "macos")]
    {
        // Stub: macOS asks per-app on first listen; nothing to pre-open.
        let _ = port;
        Some(Detected {
            manager: "macos",
            allow_cmd: String::new(),
            already_allowed: None,
        })
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = port;
        None
    }
}

/// First-run firewall consent. Never changes rules silently.
pub fn ensure_firewall(port: u16, no_prompt: bool) {
    if no_prompt || env::var_os("ZEIGER_NO_FIREWALL_PROMPT").is_some() {
        return;
    }
    let Some(detected) = detect(port) else { return };
    let Detected { manager, allow_cmd, already_allowed } = detected;
    let mut state = load_state();
    let record = state.get("firewall").cloned().unwrap_or(Value::Null);
    let same_port = record.get("port").and_then(Value::as_int) == Some(port as i64);
    let status = record.get("status").and_then(Value::as_str).unwrap_or("");

    if already_allowed == Some(true) {
        if !(same_port && status == "allowed") {
            set_record(&mut state, "allowed", port, manager, false);
            save_state(&state);
        }
        return;
    }
    if same_port && status == "allowed" && already_allowed.is_none() {
        return; // user said yes before; we just cannot re-verify unprivileged
    }
    if same_port && status == "declined" {
        println!(
            "  note: {manager} may block port {port}/tcp (you declined \
             before). To allow it: {allow_cmd}"
        );
        return;
    }
    if manager == "macos" {
        println!(
            "  note: macOS may ask to allow incoming connections for \
             zeiger — say Allow."
        );
        return;
    }
    if manager == "windows" {
        println!(
            "  note: if the phone cannot connect, allow zeiger through \
             Windows Firewall (Private network), or run:\n    {allow_cmd}"
        );
        return;
    }
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        // Non-interactive: never prompt, never record a decline — just
        // print the exact command so a human (or a log reader) can run it.
        println!(
            "  note: {manager} firewall is active and port {port}/tcp \
             may be blocked. Allow it once:\n    {allow_cmd}"
        );
        return;
    }
    println!(
        "zeiger needs port {port}/tcp open on your LAN so your phone \
         can connect ({manager} is active)."
    );
    print!("Allow it? This runs: {allow_cmd}  [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let read = std::io::stdin().lock().read_line(&mut answer);
    let answer = match read {
        Ok(_) => answer.trim().to_lowercase(),
        Err(_) => {
            println!();
            String::new()
        }
    };
    if answer != "y" && answer != "yes" {
        set_record(&mut state, "declined", port, manager, true);
        save_state(&state);
        println!(
            "  ok, not changing anything. If the phone cannot open the \
             page, run:\n    {allow_cmd}"
        );
        return;
    }
    // Explicit yes: run it in this terminal so sudo can ask directly.
    #[cfg(unix)]
    let rc = Command::new("sh")
        .args(["-c", &allow_cmd])
        .status()
        .map(|s| s.code().unwrap_or(1))
        .unwrap_or(1);
    #[cfg(not(unix))]
    let rc = 1;
    if rc == 0 {
        set_record(&mut state, "allowed", port, manager, true);
        save_state(&state);
        println!("  port {port}/tcp allowed. Won't ask again.");
    } else {
        println!(
            "  that did not go through (exit {rc}). You can run it \
             yourself anytime:\n    {allow_cmd}"
        );
    }
}
