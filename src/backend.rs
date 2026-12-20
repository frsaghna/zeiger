//! Input backends. Linux injects real events through /dev/uinput
//! (works on Wayland/Hyprland and X11 alike). Windows (SendInput) and
//! macOS (CoreGraphics) are roadmap items — until then they log events,
//! exactly like the Python prototype did. The trait is the seam they
//! will plug into.

pub trait InputBackend: Send {
    fn name(&self) -> &'static str;
    fn move_rel(&mut self, dx: i32, dy: i32);
    fn click(&mut self, button: &str);
    fn scroll(&mut self, dx: i32, dy: i32);
    fn key(&mut self, name: &str);
    fn type_text(&mut self, text: &str);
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
    fn click(&mut self, button: &str) {
        println!("[zeiger] click {button}");
    }
    fn scroll(&mut self, dx: i32, dy: i32) {
        println!("[zeiger] scroll {dx} {dy}");
    }
    fn key(&mut self, name: &str) {
        println!("[zeiger] key {name}");
    }
    fn type_text(&mut self, text: &str) {
        println!("[zeiger] type {text:?}");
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
        "alt" => 56, "space" => 57,
        "up" => 103, "left" => 105, "right" => 106, "down" => 108,
        "home" => 102, "end" => 107, "pageup" => 104, "pagedown" => 109,
        "insert" => 110, "delete" => 111,
        "super" => 125,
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

#[cfg(target_os = "linux")]
mod uinput {
    use super::{key_code, shifted_base, InputBackend};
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
            let mut codes: Vec<u16> = vec![BTN_LEFT, BTN_RIGHT, BTN_MIDDLE];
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

        fn click(&mut self, button: &str) {
            let code = match button {
                "right" => BTN_RIGHT,
                "middle" => BTN_MIDDLE,
                _ => BTN_LEFT,
            };
            self.press(code);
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
                .map(|p| p.trim().to_lowercase())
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
                            }
                            // Unknown characters are skipped.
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
        "super",
    ];
}
