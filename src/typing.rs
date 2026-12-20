//! Auto-keyboard: guess "typing mode" on the PC, tell the phone.
//!
//! The honest route check (2026-12-20, kimlaptop Hyprland 0.57):
//! true text-field focus is only observable by becoming the seat's
//! input method (zwp_input_method_v2 activate/deactivate events).
//! The protocol allows exactly ONE input method per seat, and
//! fcitx5 already holds that slot on Kaf's machine. Zeiger taking
//! it would break his IME, so zeiger does NOT observe text fields.
//!
//! What it does instead, feature-detected and Hyprland-only:
//! listen to Hyprland's IPC event socket (.socket2.sock) for
//! activewindow changes and classify the window class. Terminals,
//! editors, launchers and chat apps count as typing mode; browsers
//! deliberately do not (a focused browser is not a focused input
//! bar, and popping the keyboard for every tab would be worse than
//! the one click this saves). It is a heuristic and labelled as
//! one in the README.
//!
//! Everywhere else (Windows, macOS, X11, other Wayland
//! compositors, no IPC socket) this is a graceful no-op: the
//! watcher thread logs once and keeps quietly re-checking, core
//! zeiger never depends on it, and no new dependencies are added
//! (std UnixStream only).

/// Window classes that mean "you are probably about to type".
/// Matched case-insensitively against the full class and its last
/// dotted component (org.kde.konsole -> konsole).
const TYPING_CLASSES: &[&str] = &[
    // terminals
    "kitty", "alacritty", "foot", "footclient", "wezterm", "ghostty",
    "konsole", "gnome-terminal", "ptyxis", "tilix", "terminator",
    "st", "xterm", "urxvt", "contour", "rio", "tabby", "extraterm",
    // editors / IDEs
    "code", "code-oss", "codium", "vscodium", "zed", "neovide",
    "gedit", "gnome-text-editor", "kate", "kwrite", "mousepad",
    "obsidian", "emacs", "lapce", "helix", "micro",
    // launchers / search (typing is the whole point)
    "rofi", "wofi", "fuzzel", "walker", "anyrun", "vicinae",
    "ulauncher", "albert", "krunner", "bemenu", "tofi",
    // chat / mail (message box is the main surface)
    "discord", "telegramdesktop", "telegram", "slack", "signal",
    "thunderbird", "element", "vesktop",
];

/// JetBrains IDEs report classes like jetbrains-idea / -webstorm.
const TYPING_PREFIXES: &[&str] = &["jetbrains-"];

pub fn is_typing_class(class: &str, extra: &[String]) -> bool {
    let class = class.trim().to_lowercase();
    if class.is_empty() {
        return false;
    }
    let tail = class.rsplit('.').next().unwrap_or(&class);
    TYPING_CLASSES.contains(&class.as_str())
        || TYPING_CLASSES.contains(&tail)
        || TYPING_PREFIXES.iter().any(|p| class.starts_with(p) || tail.starts_with(p))
        || extra.iter().any(|e| e == &class || e == tail)
}

/// Extra classes from ZEIGER_TYPING_CLASSES (comma-separated).
fn extra_classes() -> Vec<String> {
    std::env::var("ZEIGER_TYPING_CLASSES")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Parse one .socket2.sock line. Returns the new active window
/// class for `activewindow>>CLASS,TITLE`, None for other events.
/// An empty class means no window focused (typing mode off).
pub fn parse_activewindow_event(line: &str) -> Option<String> {
    let rest = line.trim_end().strip_prefix("activewindow>>")?;
    Some(rest.split(',').next().unwrap_or("").to_string())
}

/// Start the watcher thread. `on_change(typing, class)` fires on
/// transitions only. No-op (with one log line) where Hyprland IPC
/// is unavailable; never blocks or breaks the server.
pub fn spawn_watcher<F>(on_change: F)
where
    F: Fn(bool, &str) + Send + 'static,
{
    #[cfg(unix)]
    {
        std::thread::spawn(move || unix::watch(on_change));
    }
    #[cfg(not(unix))]
    {
        let _ = on_change;
        println!("[zeiger] auto-keyboard: no typing detection on this platform (no-op)");
    }
}

#[cfg(unix)]
mod unix {
    use super::{extra_classes, is_typing_class, parse_activewindow_event};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::time::Duration;

    fn runtime_dir() -> Option<PathBuf> {
        if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
            if !dir.is_empty() {
                return Some(PathBuf::from(dir));
            }
        }
        // Daemon started over SSH / from cron has no session env;
        // the socket still lives under /run/user/<uid>.
        // SAFETY: getuid has no preconditions.
        let uid = unsafe { libc::getuid() };
        Some(PathBuf::from(format!("/run/user/{uid}")))
    }

    /// Locate .socket2.sock: env signature first, else scan
    /// $XDG_RUNTIME_DIR/hypr/*/ for the newest instance.
    fn find_socket2() -> Option<PathBuf> {
        let hypr = runtime_dir()?.join("hypr");
        if let Ok(sig) = std::env::var("HYPRLAND_INSTANCE_SIGNATURE") {
            let path = hypr.join(&sig).join(".socket2.sock");
            if path.exists() {
                return Some(path);
            }
        }
        let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
        for entry in std::fs::read_dir(&hypr).ok()?.flatten() {
            let path = entry.path().join(".socket2.sock");
            if let Ok(meta) = std::fs::metadata(&path) {
                let modified = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
                    best = Some((modified, path));
                }
            }
        }
        best.map(|(_, path)| path)
    }

    /// Initial state: ask .socket.sock for the active window so a
    /// phone connecting mid-terminal-session gets typing mode
    /// without waiting for a focus change.
    fn initial_class(socket2: &PathBuf) -> Option<String> {
        let socket = socket2.with_file_name(".socket.sock");
        let mut stream = UnixStream::connect(socket).ok()?;
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .ok()?;
        stream.write_all(b"j/activewindow").ok()?;
        let mut reply = String::new();
        stream.read_to_string(&mut reply).ok()?;
        let value = crate::json::parse(reply.as_bytes()).ok()?;
        value.get("class")?.as_str().map(str::to_string)
    }

    pub fn watch<F>(on_change: F)
    where
        F: Fn(bool, &str),
    {
        let extra = extra_classes();
        let mut last: Option<bool> = None;
        let mut announced = false;
        loop {
            let Some(socket2) = find_socket2() else {
                if !announced {
                    println!(
                        "[zeiger] auto-keyboard: no Hyprland IPC socket found, \
                         typing detection off (no-op; --no-auto-keyboard silences this)"
                    );
                    announced = true;
                }
                std::thread::sleep(Duration::from_secs(30));
                continue;
            };
            if !announced {
                println!("[zeiger] auto-keyboard: watching Hyprland focus (heuristic)");
                announced = true;
            }
            if let Some(class) = initial_class(&socket2) {
                report(&on_change, &extra, &class, &mut last);
            }
            match UnixStream::connect(&socket2) {
                Ok(stream) => {
                    let reader = BufReader::new(stream);
                    for line in reader.lines() {
                        let Ok(line) = line else { break };
                        if let Some(class) = parse_activewindow_event(&line) {
                            report(&on_change, &extra, &class, &mut last);
                        }
                    }
                }
                Err(_) => {}
            }
            // Hyprland restarted / socket went away: rescan.
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    fn report<F>(on_change: &F, extra: &[String], class: &str, last: &mut Option<bool>)
    where
        F: Fn(bool, &str),
    {
        let typing = is_typing_class(class, extra);
        if *last != Some(typing) {
            *last = Some(typing);
            on_change(typing, class);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_classes() {
        let extra = vec!["myapp".to_string()];
        for class in ["kitty", "Alacritty", "org.kde.konsole", "code",
                      "jetbrains-idea", "rofi", "discord", "myapp"] {
            assert!(is_typing_class(class, &extra), "{class}");
        }
        for class in ["zen", "firefox", "chromium", "mpv", "steam", "", "  "] {
            assert!(!is_typing_class(class, &extra), "{class}");
        }
    }

    #[test]
    fn activewindow_parse() {
        assert_eq!(
            parse_activewindow_event("activewindow>>kitty,~/Projects\n"),
            Some("kitty".into())
        );
        assert_eq!(parse_activewindow_event("activewindow>>,"), Some("".into()));
        assert_eq!(parse_activewindow_event("workspace>>3"), None);
        assert_eq!(parse_activewindow_event("activewindowv2>>0x123"), None);
    }
}
