//! Input backends. Linux injects real events through /dev/uinput
//! (works on Wayland/Hyprland and X11 alike), Windows through
//! SendInput. macOS (CoreGraphics) is still a roadmap item — until
//! then it logs events, exactly like the Python prototype did.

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
    #[allow(unreachable_code)]
    Box::new(LogBackend)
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
