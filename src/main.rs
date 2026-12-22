//! zeiger — terminal-first phone trackpad/keyboard/clipboard for your PC.
//!
//! Type one command. It backgrounds itself, prints a QR code in the
//! terminal, you scan it with your phone, and the phone becomes a
//! trackpad, keyboard and clipboard bridge. No GUI, no tray icon, no
//! account, no cloud.
//!
//! Rust rewrite of the Python prototype (kept in python/zeiger.py as
//! reference): same CLI, same routes, same phone UI, one static binary.
//! Input injection: /dev/uinput on Linux (Wayland/Hyprland and X11),
//! SendInput on Windows, CoreGraphics on macOS (Accessibility
//! permission required there; startup says so when it's missing).

mod autostart;
mod backend;
mod clipboard;
mod firewall;
mod json;
mod mdns;
mod page;
mod paths;
mod qr;
mod server;
mod tls;
mod ws;

use std::env;
use std::fs;
use std::io::Write;
use std::net::UdpSocket;
use std::process::ExitCode;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_PORT: u16 = 53320;

const HELP: &str = "\
usage: zeiger [--version] [start|stop|status|autostart] [options]

Phone as trackpad/keyboard/clipboard. One command, background server,
QR in terminal. Bare `zeiger` is `zeiger start` with defaults.

commands:
  start                 start server (default)
  stop                  stop the background server
  status                is it running?
  autostart             start at login with a persistent token
                        (prints the bookmarkable URL + QR)
  autostart off         remove the login entry (token file kept)

start options:
  --port <port>         port to listen on (default 53320)
  --host <addr>         bind address (default 0.0.0.0, LAN)
  --token <token>       pairing token (default: random per run;
                        visible in process lists, random preferred)
  --persistent-token    reuse the token stored in the config dir
                        (created 0600 if missing; survives restarts,
                        so the URL can be bookmarked -- anyone with
                        the URL has control until you rotate it by
                        deleting the token file and restarting)
  --foreground          do not background; Ctrl+C to stop
  --no-qr               print only the URL, no QR
  --no-firewall-prompt  never ask about opening the firewall port
                        (also: ZEIGER_NO_FIREWALL_PROMPT=1)
  --insecure-http       serve plain HTTP instead of HTTPS
                        (debugging / ancient browsers only;
                        token + keystrokes in cleartext)
  --no-mdns             do not answer mDNS for zeiger.local
                        (on by default; the name follows the
                        machine across networks, the QR still
                        encodes the LAN IP)

  --version             print version
  -h, --help            print this help
";

#[derive(Clone)]
struct StartArgs {
    port: u16,
    host: String,
    token: Option<String>,
    persistent_token: bool,
    foreground: bool,
    no_qr: bool,
    no_firewall_prompt: bool,
    insecure_http: bool,
    no_mdns: bool,
}

impl Default for StartArgs {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            host: "0.0.0.0".into(),
            token: None,
            persistent_token: false,
            foreground: false,
            no_qr: false,
            no_firewall_prompt: false,
            insecure_http: false,
            no_mdns: false,
        }
    }
}

enum Command {
    Start(StartArgs),
    Stop,
    Status,
    Autostart(bool), // true = enable, false = off
    Version,
    Help,
}

/// Parse like the argparse original: subcommand optional, bare flags mean
/// start, --flag=value works, unambiguous long-flag prefixes work.
fn parse_args(argv: &[String]) -> Result<Command, String> {
    let mut rest: &[String] = argv;
    if let Some(first) = argv.first() {
        match first.as_str() {
            "start" => rest = &argv[1..],
            "autostart" => {
                return match argv.get(1).map(|a| a.as_str()) {
                    None | Some("on") => Ok(Command::Autostart(true)),
                    Some("off") => Ok(Command::Autostart(false)),
                    Some("-h") | Some("--help") => Ok(Command::Help),
                    Some(other) => Err(format!(
                        "invalid choice: {other:?} (choose from on, off)"
                    )),
                };
            }
            "stop" | "status" => {
                if argv.len() > 1 && argv[1] != "-h" && argv[1] != "--help" {
                    return Err(format!("unrecognized arguments: {}", argv[1..].join(" ")));
                }
                if argv.len() > 1 {
                    return Ok(Command::Help);
                }
                return Ok(if first == "stop" { Command::Stop } else { Command::Status });
            }
            "--version" => return Ok(Command::Version),
            "-h" | "--help" => return Ok(Command::Help),
            other if !other.starts_with('-') => {
                return Err(format!(
                    "invalid choice: {other:?} (choose from start, stop, status, autostart)"
                ));
            }
            _ => {} // bare start flags
        }
    }
    parse_start_args(rest).map(Command::Start)
}

fn parse_start_args(argv: &[String]) -> Result<StartArgs, String> {
    const FLAGS: &[&str] = &[
        "--port",
        "--host",
        "--token",
        "--persistent-token",
        "--foreground",
        "--no-qr",
        "--no-firewall-prompt",
        "--insecure-http",
        "--no-mdns",
        "--help",
    ];
    let mut args = StartArgs::default();
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        if arg == "-h" {
            // Help is handled by the caller via a sentinel error message.
            return Err("\0help".into());
        }
        if arg == "--" {
            i += 1;
            if i < argv.len() {
                return Err(format!("unrecognized arguments: {}", argv[i..].join(" ")));
            }
            break;
        }
        if !arg.starts_with("--") {
            return Err(format!("unrecognized arguments: {arg}"));
        }
        let (name, inline_value) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (arg.as_str(), None),
        };
        let matched: Vec<&&str> = FLAGS.iter().filter(|f| f.starts_with(name)).collect();
        let flag = match matched.as_slice() {
            [only] => **only,
            [] => return Err(format!("unrecognized arguments: {arg}")),
            _ => return Err(format!("ambiguous option: {name}")),
        };
        let take_value = |i: &mut usize| -> Result<String, String> {
            if let Some(value) = &inline_value {
                return Ok(value.clone());
            }
            *i += 1;
            argv.get(*i)
                .cloned()
                .ok_or_else(|| format!("argument {flag}: expected one argument"))
        };
        match flag {
            "--help" => return Err("\0help".into()),
            "--port" => {
                let value = take_value(&mut i)?;
                args.port = value
                    .parse()
                    .map_err(|_| format!("argument --port: invalid value: {value:?}"))?;
            }
            "--host" => args.host = take_value(&mut i)?,
            "--token" => args.token = Some(take_value(&mut i)?),
            "--persistent-token" => args.persistent_token = true,
            "--foreground" => args.foreground = true,
            "--no-qr" => args.no_qr = true,
            "--no-firewall-prompt" => args.no_firewall_prompt = true,
            "--insecure-http" => args.insecure_http = true,
            "--no-mdns" => args.no_mdns = true,
            _ => unreachable!(),
        }
        i += 1;
    }
    Ok(args)
}

pub(crate) fn lan_ip() -> String {
    // No packet is sent; connecting a UDP socket picks the LAN interface.
    let result = (|| -> std::io::Result<String> {
        let sock = UdpSocket::bind("0.0.0.0:0")?;
        sock.connect("8.8.8.8:80")?;
        Ok(sock.local_addr()?.ip().to_string())
    })();
    result.unwrap_or_else(|_| "127.0.0.1".into())
}

/// 16 random bytes, base64url without padding — same shape as Python's
/// secrets.token_urlsafe(16). Fails closed: the token is the only
/// authentication, so no OS randomness means no token, no server --
/// never a predictable fallback seeded from the clock.
fn random_token() -> std::io::Result<String> {
    let mut bytes = [0u8; 16];
    fill_random(&mut bytes)?;
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(22);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |acc, &b| (acc << 8) | b as u32)
            << (8 * (3 - chunk.len()));
        for shift in [18, 12, 6, 0].iter().take(chunk.len() + 1) {
            out.push(ALPHABET[((n >> shift) & 63) as usize] as char);
        }
    }
    Ok(out)
}

#[cfg(unix)]
fn fill_random(bytes: &mut [u8]) -> std::io::Result<()> {
    use std::io::Read;
    fs::File::open("/dev/urandom")?.read_exact(bytes)
}

#[cfg(windows)]
fn fill_random(bytes: &mut [u8]) -> std::io::Result<()> {
    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(
            algorithm: *mut std::ffi::c_void,
            buffer: *mut u8,
            len: u32,
            flags: u32,
        ) -> i32;
    }
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    // SAFETY: null algorithm + system-preferred flag is the documented
    // way to get OS randomness; buffer/len describe our slice.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("BCryptGenRandom failed (status {status:#x})"),
        ));
    }
    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn fill_random(_bytes: &mut [u8]) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "no OS randomness source on this platform",
    ))
}

/// Validate a token read from the token file. Loose on purpose
/// (a user may hand-write their own), strict about the things that
/// would silently break the URL: empty, whitespace, control chars.
fn validate_token(token: &str) -> Result<(), String> {
    if token.is_empty() {
        return Err("token is empty".into());
    }
    if token.len() > 256 {
        return Err("token is longer than 256 characters".into());
    }
    if token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("token contains whitespace or control characters".into());
    }
    Ok(())
}

/// Load the opt-in persistent token, creating it (0600 on Unix) if
/// the file is missing or empty. A corrupt/unreadable file is a
/// hard error, never a silent random fallback: that would break
/// the bookmark/autostart URL without telling anyone.
fn load_or_create_persistent_token(path: &std::path::Path) -> std::io::Result<String> {
    match fs::read_to_string(path) {
        Ok(content) => {
            let token = content.trim();
            if !token.is_empty() {
                validate_token(token).map_err(|why| {
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("{}: {why}; fix or delete the file", path.display()),
                    )
                })?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
                }
                return Ok(token.to_string());
            }
            // Empty file: fall through and (re)create below.
        }
        Err(exc) if exc.kind() == std::io::ErrorKind::NotFound => {}
        Err(exc) => {
            return Err(std::io::Error::new(
                exc.kind(),
                format!("could not read token file {}: {exc}", path.display()),
            ));
        }
    }
    let token = random_token()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|exc| {
        std::io::Error::new(
            exc.kind(),
            format!("could not write token file {}: {exc}", path.display()),
        )
    })?;
    writeln!(file, "{token}")?;
    Ok(token)
}

/// Runtime info next to the pidfile: port/scheme/persistent/mdns,
/// never the token. Lets a second `zeiger` reprint the QR when the
/// running instance uses the persistent token.
#[derive(Debug, PartialEq)]
struct RuntimeInfo {
    port: u16,
    scheme: String,
    persistent: bool,
    mdns: bool,
}

fn runtime_info_text(info: &RuntimeInfo) -> String {
    format!(
        "port={}\nscheme={}\npersistent={}\nmdns={}\n",
        info.port,
        info.scheme,
        if info.persistent { 1 } else { 0 },
        if info.mdns { 1 } else { 0 }
    )
}

fn parse_runtime_info(text: &str) -> Option<RuntimeInfo> {
    let mut port = None;
    let mut scheme = None;
    let mut persistent = false;
    // Missing mdns= means a pre-mDNS daemon wrote the file:
    // it does not answer zeiger.local, so default false.
    let mut mdns = false;
    for line in text.lines() {
        let (key, value) = line.split_once('=')?;
        match key {
            "port" => port = value.parse().ok(),
            "scheme" => scheme = Some(value.to_string()),
            "persistent" => persistent = value == "1",
            "mdns" => mdns = value == "1",
            _ => {}
        }
    }
    Some(RuntimeInfo {
        port: port?,
        scheme: scheme?,
        persistent,
        mdns,
    })
}

fn read_runtime_info() -> Option<RuntimeInfo> {
    parse_runtime_info(&fs::read_to_string(paths::runtime_file()).ok()?)
}

fn pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: kill with signal 0 only probes existence.
        let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
        rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
            fn GetExitCodeProcess(handle: *mut std::ffi::c_void, code: *mut u32) -> i32;
            fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        }
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        const STILL_ACTIVE: u32 = 259;
        // SAFETY: standard process query; handle closed before return.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return false;
            }
            let mut code = 0u32;
            let ok = GetExitCodeProcess(handle, &mut code) != 0;
            CloseHandle(handle);
            ok && code == STILL_ACTIVE
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

fn running_pid() -> Option<u32> {
    let pid: u32 = fs::read_to_string(paths::pid_file()).ok()?.trim().parse().ok()?;
    pid_alive(pid).then_some(pid)
}

fn write_pid_file(args: &StartArgs, persistent: bool) {
    let _ = fs::create_dir_all(paths::state_dir());
    let _ = fs::write(paths::pid_file(), std::process::id().to_string());
    let info = RuntimeInfo {
        port: args.port,
        scheme: if args.insecure_http { "http" } else { "https" }.into(),
        persistent,
        mdns: !args.no_mdns,
    };
    let _ = fs::write(paths::runtime_file(), runtime_info_text(&info));
}

fn serve_and_cleanup(
    args: &StartArgs,
    token: String,
    tls_config: Option<std::sync::Arc<rustls::ServerConfig>>,
    persistent: bool,
) -> i32 {
    // Pid + runtime files are written for foreground runs too
    // (autostart runs foreground under systemd/launchd), so
    // status/stop and the QR reprint see every instance.
    // Bookmark link only when the bookmark would stay true:
    // persistent token and mDNS answering for zeiger.local.
    let bookmark_link = persistent && !args.no_mdns;
    let result = server::serve(&args.host, args.port, token, tls_config, bookmark_link, || {
        write_pid_file(args, persistent);
        // mDNS starts only once the server is actually bound,
        // so zeiger.local never points at a dead port. Failure
        // inside is logged, never fatal (see mdns.rs).
        if !args.no_mdns {
            mdns::spawn(&args.host);
        }
    });
    let _ = fs::remove_file(paths::pid_file());
    let _ = fs::remove_file(paths::runtime_file());
    match result {
        Ok(()) => 0,
        Err(exc) => {
            eprintln!("[zeiger] could not listen on {}:{}: {exc}", args.host, args.port);
            1
        }
    }
}

fn print_url_and_qr(scheme: &str, port: u16, token: &str, no_qr: bool, bookmark: bool) {
    // QR encodes the LAN IP: the most reliable scan. The
    // zeiger.local bookmark line only prints for persistent
    // tokens with mDNS on -- a random token dies with the run,
    // so a bookmark of it would be a lie.
    let url = format!("{scheme}://{}:{port}/?t={token}", lan_ip());
    if !no_qr {
        match qr::render(&url) {
            Some(code) => print!("{code}"),
            None => println!("(could not render QR code)"),
        }
    }
    println!("\n  {url}");
    if bookmark {
        println!(
            "  bookmark: {scheme}://{}:{port}/?t={token}  (same on every network)",
            mdns::MDNS_NAME
        );
    }
    println!();
}

fn cmd_start(args: StartArgs) -> i32 {
    if let Some(pid) = running_pid() {
        // Persistent-token instance: the URL is stable, so just
        // show it again instead of erroring. Random-token instance
        // keeps the old behavior (its token died with the terminal
        // that printed it; stop and start for a fresh QR).
        if let Some(info) = read_runtime_info().filter(|i| i.persistent) {
            match load_or_create_persistent_token(&paths::token_file()) {
                Ok(token) => {
                    println!("zeiger already running (pid {pid}), persistent token:");
                    print_url_and_qr(&info.scheme, info.port, &token, args.no_qr, info.mdns);
                    return 0;
                }
                Err(exc) => {
                    eprintln!("[zeiger] {exc}");
                    return 1;
                }
            }
        }
        println!("zeiger already running (pid {pid}). `zeiger stop` first.");
        return 1;
    }
    // Internal: the daemon child (spawned by daemonize) receives its token via env so it
    // never shows in a process listing. It also skips QR/firewall (the
    // parent already handled both).
    let daemon_child = env::var_os("ZEIGER_DAEMON_CHILD").is_some();
    if !daemon_child {
        firewall::ensure_firewall(args.port, args.no_firewall_prompt);
        // macOS Accessibility check, here in the foreground parent:
        // the daemon child's stderr goes to the log file, where a
        // permission warning would never be seen.
        backend::check_platform_permission();
    }
    // Token precedence: daemon-child env (parent already resolved
    // it, kept out of process listings) > --token >
    // --persistent-token (token file) > random per run (default;
    // stop zeiger and the token is dead).
    let daemon_persistent = env::var_os("ZEIGER_DAEMON_PERSISTENT").is_some();
    let (token, persistent) =
        if let Some(token) = env::var("ZEIGER_DAEMON_TOKEN").ok().filter(|t| !t.is_empty()) {
            (token, daemon_persistent)
        } else if let Some(token) = args.token.clone() {
            (token, false)
        } else if args.persistent_token {
            match load_or_create_persistent_token(&paths::token_file()) {
                Ok(token) => (token, true),
                Err(exc) => {
                    eprintln!("[zeiger] {exc}");
                    return 1;
                }
            }
        } else {
            match random_token() {
                Ok(token) => (token, false),
                Err(exc) => {
                    eprintln!("[zeiger] could not get randomness for pairing token: {exc}");
                    return 1;
                }
            }
        };
    // HTTPS by default; the cert is loaded/generated here in the
    // parent so a failure is reported in the terminal, not buried
    // in the daemon log. The daemon child re-runs this and finds
    // the stored cert.
    let tls_config = if args.insecure_http {
        None
    } else {
        match tls::ensure_config(&args.host) {
            Ok(config) => Some(config),
            Err(exc) => {
                eprintln!("[zeiger] could not set up TLS certificate: {exc}");
                eprintln!("[zeiger] refusing to fall back to plain HTTP silently;                            fix the cert dir or pass --insecure-http explicitly");
                return 1;
            }
        }
    };
    if daemon_child {
        return serve_and_cleanup(&args, token, tls_config, persistent);
    }
    let scheme = if args.insecure_http { "http" } else { "https" };
    println!("zeiger {VERSION} — scan with your phone (same Wi-Fi):\n");
    print_url_and_qr(scheme, args.port, &token, args.no_qr, persistent && !args.no_mdns);
    if args.insecure_http {
        println!("WARNING: plain HTTP -- token and keystrokes in cleartext on your LAN.\n");
    } else {
        println!("phone will warn about the self-signed certificate once per device:");
        println!("tap Advanced -> Proceed. Same cert every run after that.\n");
    }
    let _ = std::io::stdout().flush();
    if args.foreground {
        println!("foreground mode — Ctrl+C to stop");
        return serve_and_cleanup(&args, token, tls_config, persistent);
    }
    daemonize(&args, token, persistent)
}

#[cfg(unix)]
fn daemonize(args: &StartArgs, token: String, persistent: bool) -> i32 {
    // Spawn ourselves instead of fork(): on macOS the parent has
    // already touched CoreGraphics (Accessibility check), and a
    // forked child calling CGEventSourceCreate aborts silently
    // (fork-after-framework-init is unsafe there; the beta2 Mac
    // daemon died right after the permission warning, no log).
    // A fresh exec has no such state. Same shape as Windows.
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    let _ = fs::create_dir_all(paths::state_dir());
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths::log_file());
    let (stdout, stderr) = match log {
        Ok(file) => match file.try_clone() {
            Ok(clone) => (Stdio::from(file), Stdio::from(clone)),
            Err(_) => (Stdio::null(), Stdio::null()),
        },
        Err(_) => (Stdio::null(), Stdio::null()),
    };
    let exe = match env::current_exe() {
        Ok(exe) => exe,
        Err(exc) => {
            eprintln!("[zeiger] could not find own executable: {exc}");
            return 1;
        }
    };
    let mut cmd = Command::new(exe);
    cmd.args([
        "start",
        "--foreground",
        "--no-qr",
        "--no-firewall-prompt",
        "--host",
        &args.host,
        "--port",
        &args.port.to_string(),
    ]);
    if args.insecure_http {
        cmd.arg("--insecure-http");
    }
    if args.no_mdns {
        cmd.arg("--no-mdns");
    }
    if persistent {
        cmd.env("ZEIGER_DAEMON_PERSISTENT", "1");
    }
    cmd
    .env("ZEIGER_DAEMON_CHILD", "1")
    .env("ZEIGER_DAEMON_TOKEN", &token)
    .stdin(Stdio::null())
    .stdout(stdout)
    .stderr(stderr);
    // SAFETY: setsid in the child before exec; no allocation.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    match cmd.spawn() {
        Ok(mut child) => {
            for _ in 0..50 {
                if let Some(running) = running_pid() {
                    println!(
                        "running in background (pid {running}). \
                         `zeiger stop` to stop, log: {}",
                        paths::log_file().display()
                    );
                    return 0;
                }
                match child.try_wait() {
                    Ok(Some(status)) => {
                        eprintln!(
                            "[zeiger] background server exited during startup ({status}); \
                             see log: {}",
                            paths::log_file().display()
                        );
                        eprintln!(
                            "[zeiger] diagnose live: zeiger start --foreground"
                        );
                        return 1;
                    }
                    Ok(None) => {}
                    Err(_) => break,
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            eprintln!(
                "[zeiger] background server did not come up; see log: {}",
                paths::log_file().display()
            );
            1
        }
        Err(exc) => {
            eprintln!("[zeiger] could not start background server: {exc}");
            1
        }
    }
}

#[cfg(windows)]
fn daemonize(args: &StartArgs, token: String, persistent: bool) -> i32 {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    let _ = fs::create_dir_all(paths::state_dir());
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths::log_file());
    let (stdout, stderr) = match log {
        Ok(file) => match file.try_clone() {
            Ok(clone) => (Stdio::from(file), Stdio::from(clone)),
            Err(_) => (Stdio::null(), Stdio::null()),
        },
        Err(_) => (Stdio::null(), Stdio::null()),
    };
    let exe = match env::current_exe() {
        Ok(exe) => exe,
        Err(exc) => {
            eprintln!("[zeiger] could not find own executable: {exc}");
            return 1;
        }
    };
    let mut command = Command::new(exe);
    command.args([
        "start",
        "--foreground",
        "--no-qr",
        "--no-firewall-prompt",
        "--host",
        &args.host,
        "--port",
        &args.port.to_string(),
    ]);
    if args.insecure_http {
        command.arg("--insecure-http");
    }
    if args.no_mdns {
        command.arg("--no-mdns");
    }
    if persistent {
        command.env("ZEIGER_DAEMON_PERSISTENT", "1");
    }
    let child = command
        .env("ZEIGER_DAEMON_CHILD", "1")
        .env("ZEIGER_DAEMON_TOKEN", &token)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr)
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn();
    match child {
        Ok(_) => {
            for _ in 0..50 {
                if let Some(running) = running_pid() {
                    println!(
                        "running in background (pid {running}). \
                         `zeiger stop` to stop, log: {}",
                        paths::log_file().display()
                    );
                    return 0;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            eprintln!(
                "[zeiger] background server did not come up; see log: {}",
                paths::log_file().display()
            );
            1
        }
        Err(exc) => {
            eprintln!("[zeiger] could not start background server: {exc}");
            1
        }
    }
}

#[cfg(not(any(unix, windows)))]
fn daemonize(args: &StartArgs, token: String, persistent: bool) -> i32 {
    println!("background mode unsupported here; running in foreground");
    let tls_config = if args.insecure_http {
        None
    } else {
        match tls::ensure_config(&args.host) {
            Ok(config) => Some(config),
            Err(exc) => {
                eprintln!("[zeiger] could not set up TLS certificate: {exc}");
                return 1;
            }
        }
    };
    serve_and_cleanup(args, token, tls_config, persistent)
}

fn cmd_stop() -> i32 {
    let Some(pid) = running_pid() else {
        println!("zeiger is not running");
        return 1;
    };
    #[cfg(unix)]
    let stopped = {
        // SAFETY: pid came from our pidfile and is alive.
        let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
        rc == 0
    };
    #[cfg(windows)]
    let stopped = {
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
            fn TerminateProcess(handle: *mut std::ffi::c_void, code: u32) -> i32;
            fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        }
        const PROCESS_TERMINATE: u32 = 0x0001;
        // SAFETY: standard process termination; handle closed after.
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if handle.is_null() {
                false
            } else {
                let ok = TerminateProcess(handle, 0) != 0;
                CloseHandle(handle);
                ok
            }
        }
    };
    #[cfg(not(any(unix, windows)))]
    let stopped = false;
    let _ = fs::remove_file(paths::pid_file());
    let _ = fs::remove_file(paths::runtime_file());
    if stopped {
        println!("stopped zeiger (pid {pid})");
        0
    } else {
        eprintln!("[zeiger] could not stop pid {pid}");
        1
    }
}

fn cmd_autostart(enable: bool) -> i32 {
    if !enable {
        return match autostart::disable() {
            Ok(outcome) => {
                println!("autostart off: removed {}", outcome.path.display());
                for note in &outcome.notes {
                    println!("  {note}");
                }
                println!(
                    "token file kept ({}); delete it to rotate/revoke.                      A running server was not stopped.",
                    paths::token_file().display()
                );
                0
            }
            Err(exc) => {
                eprintln!("[zeiger] could not disable autostart: {exc}");
                1
            }
        };
    }
    let token = match load_or_create_persistent_token(&paths::token_file()) {
        Ok(token) => token,
        Err(exc) => {
            eprintln!("[zeiger] {exc}");
            return 1;
        }
    };
    let exe = match env::current_exe() {
        Ok(exe) => exe,
        Err(exc) => {
            eprintln!("[zeiger] could not find own executable: {exc}");
            return 1;
        }
    };
    let running = running_pid();
    match autostart::enable(&exe, running.is_none()) {
        Ok(outcome) => {
            println!("autostart on: {}", outcome.path.display());
            for note in &outcome.notes {
                println!("  {note}");
            }
            match running {
                Some(pid) => println!(
                    "zeiger already running (pid {pid}); it keeps its current                      token until restarted. From next login the URL below works:"
                ),
                None if outcome.started_now => {
                    println!("started now, and at every login. Bookmark this:")
                }
                None => println!(
                    "starts at next login (or now: zeiger start --persistent-token).                      Bookmark this:"
                ),
            }
            print_url_and_qr("https", DEFAULT_PORT, &token, false, true);
            println!(
                "persistent token: anyone with this URL has mouse+keyboard                  control until you rotate it (delete {} and restart).",
                paths::token_file().display()
            );
            0
        }
        Err(exc) => {
            eprintln!("[zeiger] could not enable autostart: {exc}");
            1
        }
    }
}

fn cmd_status() -> i32 {
    match running_pid() {
        Some(pid) => {
            println!("zeiger running (pid {pid})");
            0
        }
        None => {
            println!("zeiger not running");
            1
        }
    }
}

fn main() -> ExitCode {
    let argv: Vec<String> = env::args().skip(1).collect();
    let code = match parse_args(&argv) {
        Ok(Command::Start(args)) => cmd_start(args),
        Ok(Command::Stop) => cmd_stop(),
        Ok(Command::Status) => cmd_status(),
        Ok(Command::Autostart(enable)) => cmd_autostart(enable),
        Ok(Command::Version) => {
            println!("zeiger {VERSION}");
            0
        }
        Ok(Command::Help) => {
            print!("{HELP}");
            0
        }
        Err(message) if message == "\0help" => {
            print!("{HELP}");
            0
        }
        Err(message) => {
            eprintln!("usage: zeiger [--version] [start|stop|status|autostart] [options]");
            eprintln!("zeiger: error: {message}");
            2
        }
    };
    ExitCode::from(code as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_token_path(name: &str) -> std::path::PathBuf {
        let dir = env::temp_dir().join(format!("zeiger-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join("token")
    }

    #[test]
    fn persistent_token_created_then_reused() {
        let path = temp_token_path("reuse");
        let first = load_or_create_persistent_token(&path).unwrap();
        assert!(!first.is_empty());
        let second = load_or_create_persistent_token(&path).unwrap();
        assert_eq!(first, second);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn persistent_token_empty_file_recreated() {
        let path = temp_token_path("empty");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "  \n").unwrap();
        let token = load_or_create_persistent_token(&path).unwrap();
        assert!(!token.is_empty());
        assert_eq!(load_or_create_persistent_token(&path).unwrap(), token);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn persistent_token_corrupt_file_is_fatal() {
        let path = temp_token_path("corrupt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "two tokens\n").unwrap();
        assert!(load_or_create_persistent_token(&path).is_err());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn runtime_info_round_trip() {
        let info = RuntimeInfo {
            port: 53321,
            scheme: "https".into(),
            persistent: true,
            mdns: true,
        };
        assert_eq!(parse_runtime_info(&runtime_info_text(&info)), Some(info));
        assert!(parse_runtime_info("garbage").is_none());
    }
}
