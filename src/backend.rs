//! Input backends. Linux injects real events through /dev/uinput
//! (works on Wayland/Hyprland and X11 alike), Windows through
//! SendInput, macOS through CoreGraphics CGEvents (needs the
//! Accessibility permission; see check_platform_permission).
//! Anything else logs events, exactly like the Python prototype did.

pub trait InputBackend: Send {
    fn name(&self) -> &'static str;
    fn move_rel(&mut self, dx: i32, dy: i32);
    fn click(&mut self, button: &str, count: u32);
    /// Button down/up, for tap-hold-drag and held-button dragging.
    fn button(&mut self, button: &str, down: bool);
    fn scroll(&mut self, dx: i32, dy: i32);
    /// Press and release a key or combo ("ctrl+c", "super+shift+tab").
    fn key(&mut self, name: &str);
    /// Key down/up, for sticky modifier latches.
    fn key_state(&mut self, name: &str, down: bool);
    fn type_text(&mut self, text: &str);
    /// Media keys: play_pause, next_track, prev_track, stop,
    /// volume_up, volume_down, volume_mute.
    fn media(&mut self, action: &str);
    /// Release every button and modifier (page hidden / disconnect).
    fn release_all(&mut self);
}

/// Fallback: records events instead of injecting them.
pub struct LogBackend;

impl InputBackend for LogBackend {
    fn name(&self) -> &'static str {
        "log (no injection on this platform yet)"
    }
    fn move_rel(&mut self, dx: i32, dy: i32) {
        println!("[zeiger] move {dx} {dy}");
    }
    fn click(&mut self, button: &str, count: u32) {
        println!("[zeiger] click {button} x{count}");
    }
    fn button(&mut self, button: &str, down: bool) {
        println!("[zeiger] button {button} {}", if down { "down" } else { "up" });
    }
    fn scroll(&mut self, dx: i32, dy: i32) {
        println!("[zeiger] scroll {dx} {dy}");
    }
    fn key(&mut self, name: &str) {
        println!("[zeiger] key {name}");
    }
    fn key_state(&mut self, name: &str, down: bool) {
        println!("[zeiger] key {name} {}", if down { "down" } else { "up" });
    }
    fn type_text(&mut self, text: &str) {
        println!("[zeiger] type {text:?}");
    }
    fn media(&mut self, action: &str) {
        println!("[zeiger] media {action}");
    }
    fn release_all(&mut self) {
        println!("[zeiger] release_all");
    }
}

pub fn make_backend() -> Box<dyn InputBackend> {
    #[cfg(target_os = "linux")]
    {
        match uinput::UInputBackend::new() {
            Ok(backend) => return Box::new(backend),
            Err(exc) => {
                eprintln!("[zeiger] uinput unavailable ({exc}); logging events only");
            }
        }
    }
    #[cfg(windows)]
    {
        return Box::new(win::SendInputBackend);
    }
    #[cfg(target_os = "macos")]
    {
        return Box::new(mac::CoreGraphicsBackend::new());
    }
    #[allow(unreachable_code)]
    Box::new(LogBackend)
}

/// One-time platform permission check, called from the foreground
/// parent before daemonizing so the user actually sees it in their
/// terminal (the daemon's stderr goes to the log file). macOS needs
/// Accessibility access for CGEvent posting; Linux needs write
/// access to /dev/uinput, root-only by default on plain Arch and
/// friends (Omarchy and some distros pre-wire it).
pub fn check_platform_permission() {
    #[cfg(target_os = "macos")]
    mac::check_permission();
    #[cfg(target_os = "linux")]
    linux::check_permission();
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::{BufRead, IsTerminal, Write};
    use std::process::Command;

    /// The one-time setup: udev rule so /dev/uinput is group-writable
    /// forever, user joins the input group, ACL so this session works
    /// before the next login.
    fn setup_cmd(user: &str) -> String {
        let rule = "KERNEL==\"uinput\", GROUP=\"input\", MODE=\"0660\", OPTIONS+=\"static_node=uinput\"";
        format!(
            "printf '%s\n' '{rule}' | sudo tee /etc/udev/rules.d/99-zeiger-uinput.rules >/dev/null \
             && sudo udevadm control --reload-rules \
             && sudo modprobe uinput \
             && sudo udevadm trigger --subsystem-match=misc --sysname-match=uinput \
             && sudo usermod -aG input {user} \
             && sudo setfacl -m u:{user}:rw /dev/uinput"
        )
    }

    pub fn check_permission() {
        // Writable already (Omarchy, pre-wired distro, root): done.
        if std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/uinput")
            .is_ok()
        {
            return;
        }
        let user = std::env::var("USER").unwrap_or_default();
        let cmd = setup_cmd(&user);
        if user.is_empty()
            || !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal())
        {
            println!(
                "  note: no write access to /dev/uinput, so mouse/keyboard \n                 injection is off. One-time setup:
    {cmd}"
            );
            return;
        }
        println!(
            "zeiger needs permission to inject mouse/keyboard events \n             (/dev/uinput is root-only on this system)."
        );
        print!("Set it up? This runs:
    {cmd}
[y/N] ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        let answer = match std::io::stdin().lock().read_line(&mut answer) {
            Ok(_) => answer.trim().to_lowercase(),
            Err(_) => String::new(),
        };
        if answer != "y" && answer != "yes" {
            println!(
                "  ok, not changing anything. Clipboard still works; \n                 injection stays off until you run:
    {cmd}"
            );
            return;
        }
        // Explicit yes: run it in this terminal so sudo can ask directly.
        let rc = Command::new("sh")
            .args(["-c", &cmd])
            .status()
            .map(|s| s.code().unwrap_or(1))
            .unwrap_or(1);
        if rc == 0 {
            println!(
                "  injection permission set up. Works now via ACL; \n                 after your next login the input group covers it."
            );
        } else {
            println!(
                "  that did not go through (exit {rc}). You can run it \n                 yourself anytime:
    {cmd}"
            );
        }
    }
}

// Linux input event codes (linux/input-event-codes.h), US layout.
// (Also the map a future SendInput/CoreGraphics backend will translate from.)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn key_code(name: &str) -> Option<u16> {
    Some(match name {
        "esc" => 1,
        "1" => 2, "2" => 3, "3" => 4, "4" => 5, "5" => 6, "6" => 7,
        "7" => 8, "8" => 9, "9" => 10, "0" => 11, "-" => 12, "=" => 13,
        "backspace" => 14, "tab" => 15,
        "q" => 16, "w" => 17, "e" => 18, "r" => 19, "t" => 20, "y" => 21,
        "u" => 22, "i" => 23, "o" => 24, "p" => 25, "[" => 26, "]" => 27,
        "enter" => 28, "ctrl" => 29,
        "a" => 30, "s" => 31, "d" => 32, "f" => 33, "g" => 34, "h" => 35,
        "j" => 36, "k" => 37, "l" => 38, ";" => 39, "'" => 40, "`" => 41,
        "shift" => 42, "\\" => 43,
        "z" => 44, "x" => 45, "c" => 46, "v" => 47, "b" => 48, "n" => 49,
        "m" => 50, "," => 51, "." => 52, "/" => 53,
        "alt" => 56, "space" => 57, "capslock" => 58,
        "f1" => 59, "f2" => 60, "f3" => 61, "f4" => 62, "f5" => 63,
        "f6" => 64, "f7" => 65, "f8" => 66, "f9" => 67, "f10" => 68,
        "f11" => 87, "f12" => 88,
        "up" => 103, "left" => 105, "right" => 106, "down" => 108,
        "home" => 102, "end" => 107, "pageup" => 104, "pagedown" => 109,
        "insert" => 110, "delete" => 111,
        "super" | "meta" => 125,
        "mute" => 113, "volumedown" => 114, "volumeup" => 115,
        "playpause" => 164, "nextsong" => 163, "prevsong" => 165,
        "stopcd" => 166,
        _ => return None,
    })
}

/// Characters that need Shift on a US layout: char -> base key.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn shifted_base(ch: char) -> Option<&'static str> {
    Some(match ch {
        '!' => "1", '@' => "2", '#' => "3", '$' => "4", '%' => "5",
        '^' => "6", '&' => "7", '*' => "8", '(' => "9", ')' => "0",
        '_' => "-", '+' => "=", '{' => "[", '}' => "]", '|' => "\\",
        ':' => ";", '"' => "'", '~' => "`", '<' => ",", '>' => ".",
        '?' => "/",
        _ => return None,
    })
}

/// AirPad/browser-style key names -> zeiger names.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn normalize_key(name: &str) -> String {
    match name.to_lowercase().as_str() {
        "control" | "controlleft" | "controlright" => "ctrl".into(),
        "altleft" | "altright" => "alt".into(),
        "shiftleft" | "shiftright" => "shift".into(),
        "metaleft" | "metaright" | "win" | "cmd" | "command" => "super".into(),
        "escape" => "esc".into(),
        "arrowup" => "up".into(),
        "arrowdown" => "down".into(),
        "arrowleft" => "left".into(),
        "arrowright" => "right".into(),
        " " | "spacebar" => "space".into(),
        other => other.to_string(),
    }
}

/// Media action -> key name in key_code().
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn media_key(action: &str) -> Option<&'static str> {
    Some(match action {
        "play_pause" | "playpause" => "playpause",
        "next_track" | "next" => "nextsong",
        "prev_track" | "prev" | "previous_track" => "prevsong",
        "stop" => "stopcd",
        "volume_up" => "volumeup",
        "volume_down" => "volumedown",
        "volume_mute" | "mute" => "mute",
        _ => return None,
    })
}

/// Zeiger key name -> macOS virtual keycode (ANSI layout, kVK_* from
/// Carbon HIToolbox Events.h). "super" is Command, "alt" is Option.
/// Media keys have no keycode — they are NX system-defined events
/// (see mac_media_key_type). Kept outside the cfg(macos) module so
/// the map is unit-tested on every platform.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn mac_key_code(name: &str) -> Option<u16> {
    Some(match name {
        "a" => 0, "s" => 1, "d" => 2, "f" => 3, "h" => 4, "g" => 5,
        "z" => 6, "x" => 7, "c" => 8, "v" => 9, "b" => 11,
        "q" => 12, "w" => 13, "e" => 14, "r" => 15, "y" => 16,
        "t" => 17,
        "1" => 18, "2" => 19, "3" => 20, "4" => 21, "6" => 22,
        "5" => 23, "=" => 24, "9" => 25, "7" => 26, "-" => 27,
        "8" => 28, "0" => 29, "]" => 30, "o" => 31, "u" => 32,
        "[" => 33, "i" => 34, "p" => 35,
        "enter" => 36, "l" => 37, "j" => 38, "'" => 39, "k" => 40,
        ";" => 41, "\\" => 42, "," => 43, "/" => 44, "n" => 45,
        "m" => 46, "." => 47, "tab" => 48, "space" => 49, "`" => 50,
        "backspace" => 51, "esc" => 53,
        "super" | "meta" => 55, // Command
        "shift" => 56, "capslock" => 57,
        "alt" => 58, // Option
        "ctrl" => 59,
        "f5" => 96, "f6" => 97, "f7" => 98, "f3" => 99, "f8" => 100,
        "f9" => 101, "f11" => 103, "f10" => 109, "f12" => 111,
        "f4" => 118, "f2" => 120, "f1" => 122,
        "insert" => 114, // no Insert key on Mac; Help is its slot
        "home" => 115, "pageup" => 116, "delete" => 117,
        "end" => 119, "pagedown" => 121,
        "left" => 123, "right" => 124, "down" => 125, "up" => 126,
        _ => return None,
    })
}

/// Zeiger modifier name -> CGEventFlags bit (CGEventTypes.h).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn mac_modifier_flag(name: &str) -> Option<u64> {
    Some(match name {
        "capslock" => 0x0001_0000, // kCGEventFlagMaskAlphaShift
        "shift" => 0x0002_0000,    // kCGEventFlagMaskShift
        "ctrl" => 0x0004_0000,     // kCGEventFlagMaskControl
        "alt" => 0x0008_0000,      // kCGEventFlagMaskAlternate (Option)
        "super" | "meta" => 0x0010_0000, // kCGEventFlagMaskCommand
        _ => return None,
    })
}

/// Media action -> NX_KEYTYPE_* (IOKit hidsystem ev_keymap.h), sent
/// as an NSSystemDefined aux-control-buttons event. There is no NX
/// "stop" key on Mac keyboards, so stop maps to None (no-op there).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn mac_media_key_type(action: &str) -> Option<i64> {
    Some(match action {
        "volume_up" => 0,   // NX_KEYTYPE_SOUND_UP
        "volume_down" => 1, // NX_KEYTYPE_SOUND_DOWN
        "volume_mute" | "mute" => 7, // NX_KEYTYPE_MUTE
        "play_pause" | "playpause" => 16, // NX_KEYTYPE_PLAY
        "next_track" | "next" => 17,     // NX_KEYTYPE_NEXT
        "prev_track" | "prev" | "previous_track" => 18, // NX_KEYTYPE_PREVIOUS
        _ => return None,
    })
}

#[cfg(target_os = "linux")]
mod uinput {
    use super::{key_code, media_key, normalize_key, shifted_base, InputBackend};
    use std::fs::{File, OpenOptions};
    use std::io::{self, Write};
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;
    use std::time::Duration;

    const EV_SYN: u16 = 0x00;
    const EV_KEY: u16 = 0x01;
    const EV_REL: u16 = 0x02;
    const SYN_REPORT: u16 = 0;
    const REL_X: u16 = 0x00;
    const REL_Y: u16 = 0x01;
    const REL_HWHEEL: u16 = 0x06;
    const REL_WHEEL: u16 = 0x08;
    const BTN_LEFT: u16 = 0x110;
    const BTN_RIGHT: u16 = 0x111;
    const BTN_MIDDLE: u16 = 0x112;
    const BTN_SIDE: u16 = 0x113; // mouse back button
    const BTN_EXTRA: u16 = 0x114; // mouse forward button

    // ioctl numbers from linux/uinput.h
    const UI_SET_EVBIT: libc::c_ulong = 0x4004_5564;
    const UI_SET_KEYBIT: libc::c_ulong = 0x4004_5565;
    const UI_SET_RELBIT: libc::c_ulong = 0x4004_5566;
    const UI_DEV_CREATE: libc::c_ulong = 0x5501;
    const UI_DEV_DESTROY: libc::c_ulong = 0x5502;

    pub struct UInputBackend {
        fd: File,
    }

    impl UInputBackend {
        pub fn new() -> io::Result<Self> {
            let fd = OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open("/dev/uinput")?;
            let raw = fd.as_raw_fd();
            let ioctl = |request: libc::c_ulong, value: libc::c_int| -> io::Result<()> {
                // SAFETY: raw is a valid uinput fd; these ioctls take an int.
                let rc = unsafe { libc::ioctl(raw, request, value) };
                if rc < 0 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                }
            };
            for ev in [EV_KEY, EV_REL] {
                ioctl(UI_SET_EVBIT, ev as libc::c_int)?;
            }
            // Every key we can emit, plus the mouse buttons.
            let mut codes: Vec<u16> = vec![BTN_LEFT, BTN_RIGHT, BTN_MIDDLE, BTN_SIDE, BTN_EXTRA];
            for name in KEY_NAMES {
                if let Some(code) = key_code(name) {
                    if !codes.contains(&code) {
                        codes.push(code);
                    }
                }
            }
            for code in codes {
                ioctl(UI_SET_KEYBIT, code as libc::c_int)?;
            }
            for rel in [REL_X, REL_Y, REL_WHEEL, REL_HWHEEL] {
                ioctl(UI_SET_RELBIT, rel as libc::c_int)?;
            }
            // struct uinput_user_dev: name[80], input_id (4x u16),
            // ff_effects_max (u32), absmax/absmin/absfuzz/absflat (64 x s32).
            let mut dev = [0u8; 1116];
            dev[..20].copy_from_slice(b"zeiger virtual input");
            let put_u16 = |buf: &mut [u8], offset: usize, value: u16| {
                buf[offset..offset + 2].copy_from_slice(&value.to_ne_bytes());
            };
            put_u16(&mut dev, 80, 0x03); // BUS_USB
            put_u16(&mut dev, 82, 0x5A45); // vendor "ZE"
            put_u16(&mut dev, 84, 0x4947); // product "IG"
            put_u16(&mut dev, 86, 1); // version
            // ff_effects_max and abs arrays stay zero.
            (&fd).write_all(&dev)?;
            // SAFETY: raw is a valid uinput fd; UI_DEV_CREATE takes no arg.
            if unsafe { libc::ioctl(raw, UI_DEV_CREATE) } < 0 {
                return Err(io::Error::last_os_error());
            }
            std::thread::sleep(Duration::from_millis(200)); // let compositor pick it up
            Ok(Self { fd })
        }

        fn emit(&mut self, ev_type: u16, code: u16, value: i32) {
            // struct input_event: timeval (2x long), u16 type, u16 code, s32 value.
            let mut event = [0u8; 24];
            event[16..18].copy_from_slice(&ev_type.to_ne_bytes());
            event[18..20].copy_from_slice(&code.to_ne_bytes());
            event[20..24].copy_from_slice(&value.to_ne_bytes());
            let _ = self.fd.write_all(&event);
        }

        fn sync(&mut self) {
            self.emit(EV_SYN, SYN_REPORT, 0);
        }

        fn press(&mut self, code: u16) {
            self.emit(EV_KEY, code, 1);
            self.sync();
            self.emit(EV_KEY, code, 0);
            self.sync();
        }

        fn press_shifted(&mut self, code: u16) {
            let shift = key_code("shift").unwrap();
            self.emit(EV_KEY, shift, 1);
            self.sync();
            self.press(code);
            self.emit(EV_KEY, shift, 0);
            self.sync();
        }
    }

    impl Drop for UInputBackend {
        fn drop(&mut self) {
            // SAFETY: fd is still open here; UI_DEV_DESTROY takes no arg.
            unsafe { libc::ioctl(self.fd.as_raw_fd(), UI_DEV_DESTROY) };
        }
    }

    fn button_code(button: &str) -> u16 {
        match button {
            "right" => BTN_RIGHT,
            "middle" => BTN_MIDDLE,
            "back" | "side" => BTN_SIDE,
            "forward" | "extra" => BTN_EXTRA,
            _ => BTN_LEFT,
        }
    }

    impl InputBackend for UInputBackend {
        fn name(&self) -> &'static str {
            "uinput"
        }

        fn move_rel(&mut self, dx: i32, dy: i32) {
            if dx != 0 {
                self.emit(EV_REL, REL_X, dx);
            }
            if dy != 0 {
                self.emit(EV_REL, REL_Y, dy);
            }
            self.sync();
        }

        fn click(&mut self, button: &str, count: u32) {
            // Hold the button briefly: a zero-duration down+up can be
            // missed or coalesced by compositors/apps.
            let code = button_code(button);
            for i in 0..count.clamp(1, 5) {
                if i > 0 {
                    std::thread::sleep(Duration::from_millis(60));
                }
                self.emit(EV_KEY, code, 1);
                self.sync();
                std::thread::sleep(Duration::from_millis(40));
                self.emit(EV_KEY, code, 0);
                self.sync();
            }
        }

        fn button(&mut self, button: &str, down: bool) {
            self.emit(EV_KEY, button_code(button), down as i32);
            self.sync();
        }

        fn scroll(&mut self, dx: i32, dy: i32) {
            if dy != 0 {
                self.emit(EV_REL, REL_WHEEL, dy);
            }
            if dx != 0 {
                self.emit(EV_REL, REL_HWHEEL, dx);
            }
            self.sync();
        }

        fn key(&mut self, name: &str) {
            let parts: Vec<String> = name
                .split('+')
                .map(|p| normalize_key(p.trim()))
                .filter(|p| !p.is_empty())
                .collect();
            let (mods, main) = match parts.split_last() {
                Some((main, mods)) => (mods, Some(main.as_str())),
                None => (&[][..], None),
            };
            for modifier in mods {
                if let Some(code) = key_code(modifier) {
                    self.emit(EV_KEY, code, 1);
                }
            }
            self.sync();
            if let Some(code) = main.and_then(key_code) {
                self.press(code);
            }
            for modifier in mods.iter().rev() {
                if let Some(code) = key_code(modifier) {
                    self.emit(EV_KEY, code, 0);
                }
            }
            self.sync();
        }

        fn key_state(&mut self, name: &str, down: bool) {
            if let Some(code) = key_code(&normalize_key(name)) {
                self.emit(EV_KEY, code, down as i32);
                self.sync();
            }
        }

        fn media(&mut self, action: &str) {
            if let Some(code) = media_key(action).and_then(key_code) {
                self.press(code);
            }
        }

        fn release_all(&mut self) {
            for code in [BTN_LEFT, BTN_RIGHT, BTN_MIDDLE, BTN_SIDE, BTN_EXTRA] {
                self.emit(EV_KEY, code, 0);
            }
            for name in ["ctrl", "alt", "shift", "super"] {
                if let Some(code) = key_code(name) {
                    self.emit(EV_KEY, code, 0);
                }
            }
            self.sync();
        }

        fn type_text(&mut self, text: &str) {
            for ch in text.chars() {
                match ch {
                    '\n' => self.press(key_code("enter").unwrap()),
                    '\t' => self.press(key_code("tab").unwrap()),
                    ' ' => self.press(key_code("space").unwrap()),
                    _ if ch.is_uppercase() => {
                        let lower: String = ch.to_lowercase().collect();
                        if let Some(code) = key_code(&lower) {
                            self.press_shifted(code);
                        }
                    }
                    _ => {
                        if let Some(base) = shifted_base(ch) {
                            self.press_shifted(key_code(base).unwrap());
                        } else {
                            let lower: String = ch.to_lowercase().collect();
                            if let Some(code) = key_code(&lower) {
                                self.press(code);
                            } else {
                                // Non-ASCII / emoji: Linux unicode entry,
                                // Ctrl+Shift+U <hex> Enter (AirPad does
                                // the same). Works in GTK/Qt apps; some
                                // terminals/compositors ignore it.
                                self.key("ctrl+shift+u");
                                for digit in format!("{:x}", ch as u32).chars() {
                                    let d = digit.to_string();
                                    if let Some(code) = key_code(&d) {
                                        self.press(code);
                                    }
                                }
                                self.press(key_code("enter").unwrap());
                            }
                        }
                    }
                }
            }
        }
    }

    /// Every name key_code() knows, for UI_SET_KEYBIT registration.
    const KEY_NAMES: &[&str] = &[
        "esc", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=",
        "backspace", "tab", "q", "w", "e", "r", "t", "y", "u", "i", "o",
        "p", "[", "]", "enter", "ctrl", "a", "s", "d", "f", "g", "h", "j",
        "k", "l", ";", "'", "`", "shift", "\\", "z", "x", "c", "v", "b",
        "n", "m", ",", ".", "/", "alt", "space", "up", "down", "left",
        "right", "home", "end", "pageup", "pagedown", "delete", "insert",
        "super", "capslock", "f1", "f2", "f3", "f4", "f5", "f6", "f7",
        "f8", "f9", "f10", "f11", "f12", "mute", "volumedown", "volumeup",
        "playpause", "nextsong", "prevsong", "stopcd",
    ];
}

#[cfg(windows)]
mod win {
    //! SendInput backend: direct Win32 FFI, no crates. Mouse moves are
    //! relative, side buttons are XBUTTON1/2, scroll notches become
    //! WHEEL_DELTA units, keys are virtual-key codes, and typed text
    //! goes through KEYEVENTF_UNICODE so emoji/non-ASCII just work.
    use super::{media_key, normalize_key, InputBackend};
    use std::time::Duration;

    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;

    const MOUSEEVENTF_MOVE: u32 = 0x0001;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
    const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
    const MOUSEEVENTF_XDOWN: u32 = 0x0080;
    const MOUSEEVENTF_XUP: u32 = 0x0100;
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    const MOUSEEVENTF_HWHEEL: u32 = 0x1000;
    const XBUTTON1: u32 = 0x0001; // back
    const XBUTTON2: u32 = 0x0002; // forward
    const WHEEL_DELTA: i32 = 120;

    const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MouseInput {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        flags: u32,
        time: u32,
        extra: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeybdInput {
        vk: u16,
        scan: u16,
        flags: u32,
        time: u32,
        extra: usize,
    }

    #[repr(C)]
    union InputUnion {
        mouse: MouseInput,
        keyboard: KeybdInput,
    }

    #[repr(C)]
    struct Input {
        kind: u32,
        union: InputUnion,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SendInput(count: u32, inputs: *const Input, size: i32) -> u32;
    }

    fn send(inputs: &[Input]) {
        if inputs.is_empty() {
            return;
        }
        // SAFETY: inputs is a valid slice of repr(C) INPUT structs;
        // size is the struct size Windows expects (40 bytes on x64).
        unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<Input>() as i32,
            );
        }
    }

    fn mouse(flags: u32, dx: i32, dy: i32, data: u32) -> Input {
        Input {
            kind: INPUT_MOUSE,
            union: InputUnion {
                mouse: MouseInput { dx, dy, mouse_data: data, flags, time: 0, extra: 0 },
            },
        }
    }

    fn key_input(vk: u16, scan: u16, flags: u32) -> Input {
        Input {
            kind: INPUT_KEYBOARD,
            union: InputUnion {
                keyboard: KeybdInput { vk, scan, flags, time: 0, extra: 0 },
            },
        }
    }

    /// Zeiger key name -> Windows virtual-key code (US layout).
    fn vk_code(name: &str) -> Option<u16> {
        Some(match name {
            "esc" => 0x1B,
            "backspace" => 0x08,
            "tab" => 0x09,
            "enter" => 0x0D,
            "shift" => 0x10,
            "ctrl" => 0x11,
            "alt" => 0x12,
            "capslock" => 0x14,
            "space" => 0x20,
            "pageup" => 0x21,
            "pagedown" => 0x22,
            "end" => 0x23,
            "home" => 0x24,
            "left" => 0x25,
            "up" => 0x26,
            "right" => 0x27,
            "down" => 0x28,
            "insert" => 0x2D,
            "delete" => 0x2E,
            "super" | "meta" => 0x5B,
            "-" => 0xBD,
            "=" => 0xBB,
            "[" => 0xDB,
            "]" => 0xDD,
            "\\" => 0xDC,
            ";" => 0xBA,
            "'" => 0xDE,
            "`" => 0xC0,
            "," => 0xBC,
            "." => 0xBE,
            "/" => 0xBF,
            // Media keys (VK_VOLUME_*, VK_MEDIA_*).
            "mute" => 0xAD,
            "volumedown" => 0xAE,
            "volumeup" => 0xAF,
            "nextsong" => 0xB0,
            "prevsong" => 0xB1,
            "stopcd" => 0xB2,
            "playpause" => 0xB3,
            _ => {
                let mut chars = name.chars();
                match (chars.next(), chars.next()) {
                    // Letters/digits: VK code is the uppercase ASCII.
                    (Some(c), None) if c.is_ascii_alphanumeric() => {
                        c.to_ascii_uppercase() as u16
                    }
                    // f1..f12 -> VK_F1..VK_F12 (0x70..).
                    (Some('f'), Some(d)) => {
                        let n: u16 = name[1..].parse().ok()?;
                        if (1..=12).contains(&n) {
                            0x6F + n
                        } else {
                            return None;
                        }
                    }
                    _ => return None,
                }
            }
        })
    }

    /// Keys that need KEYEVENTF_EXTENDEDKEY to be told apart from the
    /// numpad cluster (arrows, navigation block, Windows key).
    fn is_extended(name: &str) -> bool {
        matches!(
            name,
            "up" | "down" | "left" | "right" | "home" | "end" | "pageup"
                | "pagedown" | "insert" | "delete" | "super" | "meta"
        )
    }

    fn key_event(name: &str, down: bool) -> Option<Input> {
        let vk = vk_code(name)?;
        let mut flags = if down { 0 } else { KEYEVENTF_KEYUP };
        if is_extended(name) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        Some(key_input(vk, 0, flags))
    }

    fn button_flags(button: &str, down: bool) -> (u32, u32) {
        match (button, down) {
            ("right", true) => (MOUSEEVENTF_RIGHTDOWN, 0),
            ("right", false) => (MOUSEEVENTF_RIGHTUP, 0),
            ("middle", true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
            ("middle", false) => (MOUSEEVENTF_MIDDLEUP, 0),
            ("back" | "side", true) => (MOUSEEVENTF_XDOWN, XBUTTON1),
            ("back" | "side", false) => (MOUSEEVENTF_XUP, XBUTTON1),
            ("forward" | "extra", true) => (MOUSEEVENTF_XDOWN, XBUTTON2),
            ("forward" | "extra", false) => (MOUSEEVENTF_XUP, XBUTTON2),
            (_, true) => (MOUSEEVENTF_LEFTDOWN, 0),
            (_, false) => (MOUSEEVENTF_LEFTUP, 0),
        }
    }

    pub struct SendInputBackend;

    impl SendInputBackend {
        fn press_key(&mut self, name: &str) {
            let mut inputs = Vec::new();
            if let Some(down) = key_event(name, true) {
                inputs.push(down);
            }
            if let Some(up) = key_event(name, false) {
                inputs.push(up);
            }
            send(&inputs);
        }
    }

    impl InputBackend for SendInputBackend {
        fn name(&self) -> &'static str {
            "sendinput"
        }

        fn move_rel(&mut self, dx: i32, dy: i32) {
            if dx != 0 || dy != 0 {
                send(&[mouse(MOUSEEVENTF_MOVE, dx, dy, 0)]);
            }
        }

        fn click(&mut self, button: &str, count: u32) {
            // Hold briefly, same as uinput: zero-duration down+up can
            // be coalesced by apps.
            for i in 0..count.clamp(1, 5) {
                if i > 0 {
                    std::thread::sleep(Duration::from_millis(60));
                }
                self.button(button, true);
                std::thread::sleep(Duration::from_millis(40));
                self.button(button, false);
            }
        }

        fn button(&mut self, button: &str, down: bool) {
            let (flags, data) = button_flags(button, down);
            send(&[mouse(flags, 0, 0, data)]);
        }

        fn scroll(&mut self, dx: i32, dy: i32) {
            // Page sends wheel notches (Linux REL_WHEEL units);
            // Windows wants WHEEL_DELTA per notch, positive = up/right.
            let mut inputs = Vec::new();
            if dy != 0 {
                inputs.push(mouse(MOUSEEVENTF_WHEEL, 0, 0, (dy * WHEEL_DELTA) as u32));
            }
            if dx != 0 {
                inputs.push(mouse(MOUSEEVENTF_HWHEEL, 0, 0, (dx * WHEEL_DELTA) as u32));
            }
            send(&inputs);
        }

        fn key(&mut self, name: &str) {
            let parts: Vec<String> = name
                .split('+')
                .map(|p| normalize_key(p.trim()))
                .filter(|p| !p.is_empty())
                .collect();
            let (mods, main) = match parts.split_last() {
                Some((main, mods)) => (mods, Some(main.as_str())),
                None => (&[][..], None),
            };
            let mut inputs: Vec<Input> =
                mods.iter().filter_map(|m| key_event(m, true)).collect();
            if let Some(main) = main {
                if let (Some(down), Some(up)) = (key_event(main, true), key_event(main, false)) {
                    inputs.push(down);
                    inputs.push(up);
                } else if main.chars().count() == 1 {
                    // Unknown single char: send it as unicode text.
                    send(&inputs);
                    inputs.clear();
                    self.type_text(main);
                }
            }
            inputs.extend(mods.iter().rev().filter_map(|m| key_event(m, false)));
            send(&inputs);
        }

        fn key_state(&mut self, name: &str, down: bool) {
            if let Some(input) = key_event(&normalize_key(name), down) {
                send(&[input]);
            }
        }

        fn media(&mut self, action: &str) {
            if let Some(name) = media_key(action) {
                self.press_key(name);
            }
        }

        fn release_all(&mut self) {
            let mut inputs = Vec::new();
            for button in ["left", "right", "middle", "back", "forward"] {
                let (flags, data) = button_flags(button, false);
                inputs.push(mouse(flags, 0, 0, data));
            }
            for name in ["ctrl", "alt", "shift", "super"] {
                if let Some(input) = key_event(name, false) {
                    inputs.push(input);
                }
            }
            send(&inputs);
        }

        fn type_text(&mut self, text: &str) {
            // KEYEVENTF_UNICODE: layout-independent, handles emoji and
            // non-ASCII directly (surrogate pairs sent as two units).
            let mut inputs = Vec::new();
            for ch in text.chars() {
                match ch {
                    '\n' => {
                        if let (Some(d), Some(u)) =
                            (key_event("enter", true), key_event("enter", false))
                        {
                            inputs.push(d);
                            inputs.push(u);
                        }
                    }
                    '\t' => {
                        if let (Some(d), Some(u)) =
                            (key_event("tab", true), key_event("tab", false))
                        {
                            inputs.push(d);
                            inputs.push(u);
                        }
                    }
                    _ => {
                        let mut buf = [0u16; 2];
                        for unit in ch.encode_utf16(&mut buf) {
                            inputs.push(key_input(0, *unit, KEYEVENTF_UNICODE));
                            inputs.push(key_input(
                                0,
                                *unit,
                                KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                            ));
                        }
                    }
                }
            }
            // SendInput takes the whole batch; chunk to stay polite
            // with very long pastes.
            for chunk in inputs.chunks(512) {
                send(chunk);
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    //! CoreGraphics backend: direct FFI to CoreGraphics/AppKit, no
    //! crates. Mouse events are posted at absolute positions (current
    //! cursor location + relative delta, drag types while a button is
    //! held), scroll is line-unit wheel events on both axes, keys are
    //! ANSI virtual keycodes with CGEventFlags for modifiers, typed
    //! text goes through CGEventKeyboardSetUnicodeString (layout-
    //! independent, emoji included), and media keys are NX
    //! system-defined events built with NSEvent — the standard recipe,
    //! since CGEvent has no media-key constructor.
    //!
    //! Posting events needs the Accessibility permission. Without it
    //! macOS silently drops everything we post, so startup checks
    //! CGPreflightPostEventAccess / AXIsProcessTrusted and tells the
    //! user exactly where to grant it (check_permission, called from
    //! the foreground parent before daemonizing).
    use super::{mac_key_code, mac_media_key_type, mac_modifier_flag, normalize_key, InputBackend};
    use std::ffi::c_void;
    use std::time::Duration;

    type CGEventRef = *mut c_void;
    type CGEventSourceRef = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    // CGEventType values (CGEventTypes.h).
    const LEFT_MOUSE_DOWN: u32 = 1;
    const LEFT_MOUSE_UP: u32 = 2;
    const RIGHT_MOUSE_DOWN: u32 = 3;
    const RIGHT_MOUSE_UP: u32 = 4;
    const MOUSE_MOVED: u32 = 5;
    const LEFT_MOUSE_DRAGGED: u32 = 6;
    const RIGHT_MOUSE_DRAGGED: u32 = 7;
    const OTHER_MOUSE_DOWN: u32 = 25;
    const OTHER_MOUSE_UP: u32 = 26;
    const OTHER_MOUSE_DRAGGED: u32 = 27;

    const HID_EVENT_TAP: u32 = 0; // kCGHIDEventTap
    const SCROLL_UNIT_LINE: u32 = 1; // kCGScrollEventUnitLine
    // CGEventField values.
    const FIELD_CLICK_STATE: u32 = 1; // kCGMouseEventClickState
    const FIELD_BUTTON_NUMBER: u32 = 3; // kCGMouseEventButtonNumber
    const FIELD_DELTA_X: u32 = 4; // kCGMouseEventDeltaX
    const FIELD_DELTA_Y: u32 = 5; // kCGMouseEventDeltaY

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceCreate(state_id: i32) -> CGEventSourceRef;
        fn CGEventCreate(source: CGEventSourceRef) -> CGEventRef;
        fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
        fn CGEventCreateMouseEvent(
            source: CGEventSourceRef,
            event_type: u32,
            point: CGPoint,
            button: u32,
        ) -> CGEventRef;
        fn CGEventCreateScrollWheelEvent2(
            source: CGEventSourceRef,
            units: u32,
            wheel_count: u32,
            wheel1: i32,
            wheel2: i32,
            wheel3: i32,
        ) -> CGEventRef;
        fn CGEventCreateKeyboardEvent(
            source: CGEventSourceRef,
            key_code: u16,
            key_down: bool,
        ) -> CGEventRef;
        fn CGEventKeyboardSetUnicodeString(event: CGEventRef, length: u64, string: *const u16);
        fn CGEventSetFlags(event: CGEventRef, flags: u64);
        fn CGEventSetIntegerValueField(event: CGEventRef, field: u32, value: i64);
        fn CGEventPost(tap: u32, event: CGEventRef);
        fn CGPreflightPostEventAccess() -> bool;
        fn CGRequestPostEventAccess() -> bool;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        // Boolean is an unsigned char in the C headers.
        fn AXIsProcessTrusted() -> u8;
    }

    // AppKit is linked so the NSEvent class exists at runtime; the
    // objc runtime itself is libobjc. Media keys only.
    #[link(name = "AppKit", kind = "framework")]
    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const u8) -> *mut c_void;
        fn sel_registerName(name: *const u8) -> *mut c_void;
        fn objc_msgSend(receiver: *mut c_void, selector: *mut c_void, ...) -> *mut c_void;
    }

    pub fn permission_granted() -> bool {
        // SAFETY: both are plain queries with no preconditions.
        unsafe { CGPreflightPostEventAccess() || AXIsProcessTrusted() != 0 }
    }

    /// Foreground-parent check: request access (macOS shows its
    /// prompt / registers the terminal app in the Accessibility list)
    /// and print where to grant it. Events are silently dropped
    /// until granted, and the grant usually needs a zeiger restart.
    pub fn check_permission() {
        if permission_granted() {
            return;
        }
        // SAFETY: no preconditions; returns whether access is granted.
        unsafe { CGRequestPostEventAccess() };
        eprintln!(
            "[zeiger] macOS Accessibility permission needed for mouse/keyboard injection.\n\
             \x20 System Settings > Privacy & Security > Accessibility — enable your\n\
             \x20 terminal app (Terminal / iTerm / VS Code, whichever you ran zeiger\n\
             \x20 from), then run zeiger again. Shortcut:\n\
             \x20   open \"x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility\"\n\
             \x20 Clipboard works without it; input events are dropped until granted."
        );
    }

    /// Button name -> (CGMouseButton number, down, up, dragged types).
    /// Back/forward are buttons 3/4, like a real mouse's side buttons.
    fn button_spec(button: &str) -> (u32, u32, u32, u32) {
        match button {
            "right" => (1, RIGHT_MOUSE_DOWN, RIGHT_MOUSE_UP, RIGHT_MOUSE_DRAGGED),
            "middle" => (2, OTHER_MOUSE_DOWN, OTHER_MOUSE_UP, OTHER_MOUSE_DRAGGED),
            "back" | "side" => (3, OTHER_MOUSE_DOWN, OTHER_MOUSE_UP, OTHER_MOUSE_DRAGGED),
            "forward" | "extra" => (4, OTHER_MOUSE_DOWN, OTHER_MOUSE_UP, OTHER_MOUSE_DRAGGED),
            _ => (0, LEFT_MOUSE_DOWN, LEFT_MOUSE_UP, LEFT_MOUSE_DRAGGED),
        }
    }

    pub struct CoreGraphicsBackend {
        source: CGEventSourceRef,
        held_mods: Vec<String>,
        held_buttons: Vec<String>,
        last_pos: Option<(f64, f64)>,
    }

    // SAFETY: the event source is only touched through &mut self
    // methods, and the server serializes backend access with a lock.
    unsafe impl Send for CoreGraphicsBackend {}

    impl CoreGraphicsBackend {
        pub fn new() -> Self {
            if !permission_granted() {
                eprintln!(
                    "[zeiger] Accessibility permission not granted; macOS will drop \
                     injected events (see README platform support)"
                );
            }
            // kCGEventSourceStateHIDSystemState = 1. A null source is
            // also accepted by every constructor below, so failure
            // here is not fatal.
            let source = unsafe { CGEventSourceCreate(1) };
            Self { source, held_mods: Vec::new(), held_buttons: Vec::new(), last_pos: None }
        }

        fn flags(&self) -> u64 {
            self.held_mods.iter().filter_map(|m| mac_modifier_flag(m)).fold(0, |a, b| a | b)
        }

        fn post(&self, event: CGEventRef) {
            if event.is_null() {
                return;
            }
            // SAFETY: event is a live CGEvent we created; posting
            // does not take ownership, so release after.
            unsafe {
                CGEventPost(HID_EVENT_TAP, event);
                CFRelease(event);
            }
        }

        fn cursor(&self) -> (f64, f64) {
            // SAFETY: CGEventCreate(null) makes an empty event whose
            // location is the current cursor position.
            unsafe {
                let event = CGEventCreate(std::ptr::null_mut());
                if event.is_null() {
                    return self.last_pos.unwrap_or((0.0, 0.0));
                }
                let point = CGEventGetLocation(event);
                CFRelease(event);
                (point.x, point.y)
            }
        }

        fn mouse_event(
            &mut self,
            event_type: u32,
            button: u32,
            pos: (f64, f64),
            click_state: Option<i64>,
            delta: Option<(i32, i32)>,
        ) {
            self.last_pos = Some(pos);
            // SAFETY: source may be null (accepted); the event is
            // posted and released in post().
            let event = unsafe {
                CGEventCreateMouseEvent(
                    self.source,
                    event_type,
                    CGPoint { x: pos.0, y: pos.1 },
                    button,
                )
            };
            if event.is_null() {
                return;
            }
            unsafe {
                CGEventSetFlags(event, self.flags());
                CGEventSetIntegerValueField(event, FIELD_BUTTON_NUMBER, button as i64);
                if let Some(state) = click_state {
                    CGEventSetIntegerValueField(event, FIELD_CLICK_STATE, state);
                }
                if let Some((dx, dy)) = delta {
                    CGEventSetIntegerValueField(event, FIELD_DELTA_X, dx as i64);
                    CGEventSetIntegerValueField(event, FIELD_DELTA_Y, dy as i64);
                }
            }
            self.post(event);
        }

        fn key_event(&self, name: &str, down: bool, flags: u64) {
            let Some(code) = mac_key_code(name) else { return };
            // SAFETY: source may be null (accepted); posted+released.
            let event = unsafe { CGEventCreateKeyboardEvent(self.source, code, down) };
            if event.is_null() {
                return;
            }
            unsafe { CGEventSetFlags(event, flags) };
            self.post(event);
        }

        fn post_unicode(&self, units: &[u16]) {
            if units.is_empty() {
                return;
            }
            // Keycode 0 with a unicode string: the string is what
            // lands, layout-independent. Down carries the string,
            // up is a plain release.
            // SAFETY: units is a valid UTF-16 slice for the call.
            let down = unsafe { CGEventCreateKeyboardEvent(self.source, 0, true) };
            if !down.is_null() {
                unsafe {
                    CGEventSetFlags(down, self.flags());
                    CGEventKeyboardSetUnicodeString(down, units.len() as u64, units.as_ptr());
                }
                self.post(down);
            }
            let up = unsafe { CGEventCreateKeyboardEvent(self.source, 0, false) };
            if !up.is_null() {
                unsafe { CGEventSetFlags(up, self.flags()) };
                self.post(up);
            }
        }
    }

    impl Drop for CoreGraphicsBackend {
        fn drop(&mut self) {
            if !self.source.is_null() {
                // SAFETY: source came from CGEventSourceCreate and
                // is released exactly once, here.
                unsafe { CFRelease(self.source) };
            }
        }
    }

    impl InputBackend for CoreGraphicsBackend {
        fn name(&self) -> &'static str {
            "coregraphics"
        }

        fn move_rel(&mut self, dx: i32, dy: i32) {
            if dx == 0 && dy == 0 {
                return;
            }
            let (x, y) = self.cursor();
            let pos = (x + dx as f64, y + dy as f64);
            // While a button is held this is a drag, not a move —
            // apps key text selection / window dragging off the type.
            let (button, event_type) = match self.held_buttons.first() {
                Some(held) => {
                    let (number, _, _, dragged) = button_spec(held);
                    (number, dragged)
                }
                None => (0, MOUSE_MOVED),
            };
            self.mouse_event(event_type, button, pos, None, Some((dx, dy)));
        }

        fn click(&mut self, button: &str, count: u32) {
            // Hold briefly + click-state field, same reasoning as the
            // other backends: zero-duration clicks get coalesced, and
            // double-click recognition reads the click state.
            let (number, down_type, up_type, _) = button_spec(button);
            let pos = self.cursor();
            for i in 0..count.clamp(1, 5) {
                if i > 0 {
                    std::thread::sleep(Duration::from_millis(60));
                }
                self.mouse_event(down_type, number, pos, Some(i as i64 + 1), None);
                std::thread::sleep(Duration::from_millis(40));
                self.mouse_event(up_type, number, pos, Some(i as i64 + 1), None);
            }
        }

        fn button(&mut self, button: &str, down: bool) {
            let (number, down_type, up_type, _) = button_spec(button);
            if down {
                if !self.held_buttons.iter().any(|b| b == button) {
                    self.held_buttons.push(button.to_string());
                }
            } else {
                self.held_buttons.retain(|b| b != button);
            }
            let pos = self.cursor();
            self.mouse_event(if down { down_type } else { up_type }, number, pos, Some(1), None);
        }

        fn scroll(&mut self, dx: i32, dy: i32) {
            if dx == 0 && dy == 0 {
                return;
            }
            // Line units, one notch per unit like REL_WHEEL /
            // WHEEL_DELTA. Signs match the other backends: dy
            // positive scrolls up, dx positive scrolls right.
            // SAFETY: source may be null (accepted); posted+released.
            let event = unsafe {
                CGEventCreateScrollWheelEvent2(self.source, SCROLL_UNIT_LINE, 2, dy, dx, 0)
            };
            if event.is_null() {
                return;
            }
            unsafe { CGEventSetFlags(event, self.flags()) };
            self.post(event);
        }

        fn key(&mut self, name: &str) {
            let parts: Vec<String> = name
                .split('+')
                .map(|p| normalize_key(p.trim()))
                .filter(|p| !p.is_empty())
                .collect();
            let (mods, main) = match parts.split_last() {
                Some((main, mods)) => (mods, Some(main.as_str())),
                None => (&[][..], None),
            };
            // Press only modifiers that aren't already latched, and
            // release only those — a combo must not undo a sticky
            // latch the user is still holding.
            let pressed: Vec<&str> = mods
                .iter()
                .map(|m| m.as_str())
                .filter(|m| {
                    mac_modifier_flag(m).is_some() && !self.held_mods.iter().any(|h| h == m)
                })
                .collect();
            let mut flags = self.flags();
            for modifier in mods {
                if let Some(flag) = mac_modifier_flag(modifier) {
                    flags |= flag;
                }
            }
            if let Some(main) = main {
                if let Some(flag) = mac_modifier_flag(main) {
                    flags |= flag;
                }
            }
            for modifier in &pressed {
                self.key_event(modifier, true, flags);
            }
            if let Some(main) = main {
                if mac_key_code(main).is_some() {
                    self.key_event(main, true, flags);
                    self.key_event(main, false, flags);
                } else if main.chars().count() == 1 {
                    // Unknown single char: send it as unicode text,
                    // with the combo modifiers latched for the typing.
                    for modifier in &pressed {
                        self.held_mods.push(modifier.to_string());
                    }
                    self.type_text(main);
                    self.held_mods.retain(|h| !pressed.contains(&h.as_str()));
                }
            }
            for modifier in pressed.iter().rev() {
                self.key_event(modifier, false, flags);
            }
        }

        fn key_state(&mut self, name: &str, down: bool) {
            let name = normalize_key(name);
            if mac_modifier_flag(&name).is_some() {
                if down {
                    if !self.held_mods.contains(&name) {
                        self.held_mods.push(name.clone());
                    }
                    let flags = self.flags();
                    self.key_event(&name, true, flags);
                } else {
                    self.held_mods.retain(|h| h != &name);
                    let flags = self.flags();
                    self.key_event(&name, false, flags);
                }
            } else {
                let flags = self.flags();
                self.key_event(&name, down, flags);
            }
        }

        fn media(&mut self, action: &str) {
            let Some(key_type) = mac_media_key_type(action) else {
                return; // e.g. stop: no NX key exists for it
            };
            post_media_key(key_type);
        }

        fn release_all(&mut self) {
            let pos = self.cursor();
            let buttons = std::mem::take(&mut self.held_buttons);
            for button in &buttons {
                let (number, _, up_type, _) = button_spec(button);
                self.mouse_event(up_type, number, pos, Some(1), None);
            }
            let mods = std::mem::take(&mut self.held_mods);
            for modifier in mods.iter().rev() {
                self.key_event(modifier, false, 0);
            }
        }

        fn type_text(&mut self, text: &str) {
            // Unicode-string events, chunked small (long strings in
            // one event are unreliable) and never splitting a
            // surrogate pair. Enter/tab stay real key events.
            let mut chunk: Vec<u16> = Vec::new();
            for ch in text.chars() {
                match ch {
                    '\n' | '\r' | '\t' => {
                        self.post_unicode(&chunk);
                        chunk.clear();
                        let name = if ch == '\t' { "tab" } else { "enter" };
                        let flags = self.flags();
                        self.key_event(name, true, flags);
                        self.key_event(name, false, flags);
                    }
                    _ => {
                        let mut buf = [0u16; 2];
                        let units = ch.encode_utf16(&mut buf);
                        if chunk.len() + units.len() > 16 {
                            self.post_unicode(&chunk);
                            chunk.clear();
                        }
                        chunk.extend_from_slice(units);
                    }
                }
            }
            self.post_unicode(&chunk);
        }
    }

    /// Media keys via NSSystemDefined aux-control-buttons events:
    /// data1 packs the NX key type and down (0xa) / up (0xb) state.
    /// The CGEvent belongs to the NSEvent, so it is posted but not
    /// released; an autorelease pool scopes the NSEvent's lifetime
    /// (server threads have no pool of their own).
    fn post_media_key(key_type: i64) {
        type Send0 = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
        type SendEvent = unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            u64,
            CGPoint,
            u64,
            f64,
            i64,
            *mut c_void,
            i16,
            i64,
            i64,
        ) -> *mut c_void;
        // SAFETY: objc_msgSend is cast to each selector's exact
        // signature before calling, as the arm64 ABI requires.
        unsafe {
            let send0: Send0 = std::mem::transmute(objc_msgSend as *const ());
            let send_event: SendEvent = std::mem::transmute(objc_msgSend as *const ());
            let pool_class = objc_getClass(b"NSAutoreleasePool\0".as_ptr());
            let event_class = objc_getClass(b"NSEvent\0".as_ptr());
            if pool_class.is_null() || event_class.is_null() {
                return;
            }
            let pool = send0(
                send0(pool_class, sel_registerName(b"alloc\0".as_ptr())),
                sel_registerName(b"init\0".as_ptr()),
            );
            let make_event = sel_registerName(
                b"otherEventWithType:location:modifierFlags:timestamp:windowNumber:context:subtype:data1:data2:\0"
                    .as_ptr(),
            );
            let cg_event_sel = sel_registerName(b"CGEvent\0".as_ptr());
            for state in [0xa_i64, 0xb] {
                let data1 = (key_type << 16) | (state << 8);
                let event = send_event(
                    event_class,
                    make_event,
                    14, // NSSystemDefined
                    CGPoint { x: 0.0, y: 0.0 },
                    0xa00,
                    0.0,
                    0,
                    std::ptr::null_mut(),
                    8, // NX_SUBTYPE_AUX_CONTROL_BUTTONS
                    data1,
                    -1,
                );
                if !event.is_null() {
                    let cg_event = send0(event, cg_event_sel);
                    if !cg_event.is_null() {
                        CGEventPost(HID_EVENT_TAP, cg_event);
                    }
                }
            }
            if !pool.is_null() {
                send0(pool, sel_registerName(b"drain\0".as_ptr()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{mac_key_code, mac_media_key_type, mac_modifier_flag};

    #[test]
    fn mac_key_codes_are_the_ansi_kvk_values() {
        assert_eq!(mac_key_code("a"), Some(0));
        assert_eq!(mac_key_code("z"), Some(6));
        assert_eq!(mac_key_code("1"), Some(18));
        assert_eq!(mac_key_code("enter"), Some(36));
        assert_eq!(mac_key_code("space"), Some(49));
        assert_eq!(mac_key_code("backspace"), Some(51));
        assert_eq!(mac_key_code("esc"), Some(53));
        assert_eq!(mac_key_code("super"), Some(55)); // Command
        assert_eq!(mac_key_code("shift"), Some(56));
        assert_eq!(mac_key_code("alt"), Some(58)); // Option
        assert_eq!(mac_key_code("ctrl"), Some(59));
        assert_eq!(mac_key_code("f1"), Some(122));
        assert_eq!(mac_key_code("f12"), Some(111));
        assert_eq!(mac_key_code("left"), Some(123));
        assert_eq!(mac_key_code("up"), Some(126));
        // Media keys are NX events, not keycodes.
        assert_eq!(mac_key_code("mute"), None);
        assert_eq!(mac_key_code("nope"), None);
    }

    #[test]
    fn mac_covers_every_key_name_the_page_can_send() {
        // Same names key_code() (Linux) knows; only the media keys
        // may be missing, they go through mac_media_key_type.
        let names = [
            "esc", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=",
            "backspace", "tab", "q", "w", "e", "r", "t", "y", "u", "i", "o",
            "p", "[", "]", "enter", "ctrl", "a", "s", "d", "f", "g", "h", "j",
            "k", "l", ";", "'", "`", "shift", "\\", "z", "x", "c", "v", "b",
            "n", "m", ",", ".", "/", "alt", "space", "up", "down", "left",
            "right", "home", "end", "pageup", "pagedown", "delete", "insert",
            "super", "capslock", "f1", "f2", "f3", "f4", "f5", "f6", "f7",
            "f8", "f9", "f10", "f11", "f12",
        ];
        for name in names {
            assert!(mac_key_code(name).is_some(), "no mac keycode for {name}");
        }
    }

    #[test]
    fn mac_modifier_flags_are_distinct_bits() {
        let flags = ["shift", "ctrl", "alt", "super", "capslock"]
            .iter()
            .map(|name| mac_modifier_flag(name).unwrap())
            .collect::<Vec<_>>();
        for (i, flag) in flags.iter().enumerate() {
            assert_eq!(flag.count_ones(), 1);
            assert!(!flags[..i].contains(flag));
        }
        assert_eq!(mac_modifier_flag("a"), None);
    }

    #[test]
    fn mac_media_key_types_are_the_nx_values() {
        assert_eq!(mac_media_key_type("volume_up"), Some(0));
        assert_eq!(mac_media_key_type("volume_down"), Some(1));
        assert_eq!(mac_media_key_type("volume_mute"), Some(7));
        assert_eq!(mac_media_key_type("play_pause"), Some(16));
        assert_eq!(mac_media_key_type("next_track"), Some(17));
        assert_eq!(mac_media_key_type("prev_track"), Some(18));
        assert_eq!(mac_media_key_type("stop"), None); // no NX stop key
    }
}
