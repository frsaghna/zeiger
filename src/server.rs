//! HTTP server on std TcpListener, thread per connection, keep-alive.
//! Same routes and JSON shapes as the Python version:
//!   GET  /              phone control page
//!   GET  /api/ping      {"ok": true, "version": ..., "backend": ...}
//!   GET  /api/clipboard {"ok": true, "text": ...}
//!   POST /api/event     {"events": [...]} or a single event object
//!   GET  /api/ws        WebSocket upgrade; same event JSON per
//!                       message, ack JSON back. The page prefers
//!                       this (persistent, no per-batch HTTP cost)
//!                       and falls back to POST /api/event.
//! Every route requires the pairing token (?t= or X-Zeiger-Token),
//! checked before the WebSocket upgrade too.

use crate::backend::{make_backend, InputBackend};
use crate::clipboard;
use crate::json::{self, Value};
use crate::page::PAGE;
use crate::typing;
use crate::ws;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct Server {
    token: String,
    backend: Mutex<Box<dyn InputBackend>>,
    auto_keyboard: bool,
    /// (typing mode, window class) — heuristic, see typing.rs.
    typing: Mutex<(bool, String)>,
    /// Live WebSocket writers for server->phone broadcasts.
    ws_clients: Mutex<Vec<Arc<Mutex<TcpStream>>>>,
}

impl Server {
    /// Typing-mode transition from the watcher: remember it (new
    /// phones get current state on connect) and broadcast to all
    /// connected phones. Dead sockets are pruned on write error.
    fn set_typing(&self, on: bool, class: &str) {
        {
            let mut state = self.typing.lock().unwrap();
            if state.0 == on {
                state.1 = class.to_string();
                return;
            }
            *state = (on, class.to_string());
        }
        let message = typing_message(on, class);
        self.ws_clients
            .lock()
            .unwrap()
            .retain(|client| ws::write_text(client, &message).is_ok());
    }
}

fn typing_message(on: bool, class: &str) -> String {
    format!(
        "{{\"type\": \"typing\", \"on\": {}, \"class\": {}}}",
        on,
        json::quote(class)
    )
}

/// Bind, announce, run `on_bound` (the daemon writes its pidfile there,
/// so a failed bind never leaves a stale pid), then serve forever.
pub fn serve(
    host: &str,
    port: u16,
    token: String,
    auto_keyboard: bool,
    on_bound: impl FnOnce(),
) -> io::Result<()> {
    let backend = make_backend();
    let backend_name = backend.name();
    let listener = TcpListener::bind((host, port))?;
    println!("[zeiger] listening on {host}:{port} backend={backend_name}");
    let _ = io::stdout().flush();
    on_bound();
    let server = Arc::new(Server {
        token,
        backend: Mutex::new(backend),
        auto_keyboard,
        typing: Mutex::new((false, String::new())),
        ws_clients: Mutex::new(Vec::new()),
    });
    if auto_keyboard {
        // Feature-detected inside: Hyprland IPC or a quiet no-op.
        let watcher_server = Arc::clone(&server);
        typing::spawn_watcher(move |on, class| watcher_server.set_typing(on, class));
    }
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let server = Arc::clone(&server);
                std::thread::spawn(move || handle_connection(stream, &server));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    Ok(())
}

struct Request {
    method: String,
    target: String,
    version: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Option<Request> {
    let mut line = String::new();
    // Tolerate a stray blank line before the request line (RFC 9112).
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) if line.trim().is_empty() => continue,
            Ok(_) => break,
        }
    }
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let version = parts.next().unwrap_or("HTTP/1.1").to_string();

    let mut headers = Vec::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {}
        }
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            headers.push((name.trim().to_string(), value.trim().to_string()));
        }
        if headers.len() > 100 {
            return None;
        }
    }
    let request = Request { method, target, version, headers, body: Vec::new() };

    if request
        .header("expect")
        .map(|v| v.eq_ignore_ascii_case("100-continue"))
        .unwrap_or(false)
    {
        let mut stream = reader.get_ref();
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }

    let mut body = Vec::new();
    if request
        .header("transfer-encoding")
        .map(|v| v.to_lowercase().contains("chunked"))
        .unwrap_or(false)
    {
        loop {
            line.clear();
            if reader.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let size = usize::from_str_radix(line.trim().split(';').next()?, 16).ok()?;
            if size == 0 {
                // Trailer headers end with a blank line.
                loop {
                    line.clear();
                    if reader.read_line(&mut line).ok()? == 0 || line.trim().is_empty() {
                        break;
                    }
                }
                break;
            }
            let mut chunk = vec![0u8; size];
            reader.read_exact(&mut chunk).ok()?;
            body.extend_from_slice(&chunk);
            line.clear();
            reader.read_line(&mut line).ok()?; // trailing CRLF
            if body.len() > 2_000_000 {
                return None;
            }
        }
    } else if let Some(length) = request
        .header("content-length")
        .and_then(|v| v.parse::<usize>().ok())
    {
        if length > 2_000_000 {
            return None;
        }
        body = vec![0u8; length];
        reader.read_exact(&mut body).ok()?;
    }
    Some(Request { body, ..request })
}

fn handle_connection(stream: TcpStream, server: &Server) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_nodelay(true);
    let Ok(write_half) = stream.try_clone() else { return };
    let mut reader = BufReader::new(stream);
    let mut writer = write_half;
    while let Some(request) = read_request(&mut reader) {
        if is_ws_upgrade(&request) {
            handle_ws(&mut reader, &mut writer, server, &request);
            break; // the socket is a WebSocket now (or rejected); no keep-alive
        }
        let keep_alive = match request.header("connection") {
            Some(value) if value.eq_ignore_ascii_case("close") => false,
            Some(value) if value.eq_ignore_ascii_case("keep-alive") => true,
            _ => request.version != "HTTP/1.0",
        };
        let (code, content_type, body) = route(server, &request);
        let reason = match code {
            200 => "OK",
            400 => "Bad Request",
            401 => "Unauthorized",
            404 => "Not Found",
            501 => "Not Implemented",
            _ => "Error",
        };
        let head = format!(
            "HTTP/1.1 {code} {reason}\r\nContent-Type: {content_type}\r\n\
             Content-Length: {}\r\n\r\n",
            body.len()
        );
        if writer.write_all(head.as_bytes()).is_err()
            || writer.write_all(&body).is_err()
            || writer.flush().is_err()
            || !keep_alive
        {
            break;
        }
    }
}

fn is_ws_upgrade(request: &Request) -> bool {
    let path = request.target.split('?').next().unwrap_or("");
    request.method == "GET"
        && path == "/api/ws"
        && request
            .header("upgrade")
            .map(|v| v.eq_ignore_ascii_case("websocket"))
            .unwrap_or(false)
        && request
            .header("connection")
            .map(|v| {
                v.split(',')
                    .any(|part| part.trim().eq_ignore_ascii_case("upgrade"))
            })
            .unwrap_or(false)
}

/// Token from ?t= or X-Zeiger-Token, same for HTTP and the WS upgrade
/// (browsers can't set headers on a WebSocket, so the page uses ?t=).
fn given_token(request: &Request) -> String {
    let query = request.target.split_once('?').map(|(_, q)| q).unwrap_or("");
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == "t")
        .map(|(_, value)| percent_decode(value))
        .filter(|value| !value.is_empty())
        .or_else(|| request.header("x-zeiger-token").map(str::to_string))
        .unwrap_or_default()
}

fn handle_ws(
    reader: &mut BufReader<TcpStream>,
    writer: &mut TcpStream,
    server: &Server,
    request: &Request,
) {
    let reject = |writer: &mut TcpStream, code: u16, message: &str| {
        let (_, _, body) = error_json(code, message);
        let head = format!(
            "HTTP/1.1 {code} Error\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = writer.write_all(head.as_bytes());
        let _ = writer.write_all(&body);
        let _ = writer.flush();
    };
    if !token_matches(&given_token(request), &server.token) {
        reject(writer, 401, "bad or missing token");
        return;
    }
    let Some(key) = request.header("sec-websocket-key") else {
        reject(writer, 400, "missing Sec-WebSocket-Key");
        return;
    };
    if request.header("sec-websocket-version") != Some("13") {
        reject(writer, 400, "unsupported WebSocket version");
        return;
    }
    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\
         Connection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        ws::accept_key(key)
    );
    if writer.write_all(response.as_bytes()).is_err() || writer.flush().is_err() {
        return;
    }
    // The page heartbeats a noop every 25s; 90s of silence = dead.
    let _ = reader
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(90)));
    // Register for typing-mode broadcasts; send current state at
    // once so a phone joining mid-terminal-session knows.
    let Ok(shared) = writer.try_clone().map(Mutex::new).map(Arc::new) else {
        return;
    };
    server.ws_clients.lock().unwrap().push(Arc::clone(&shared));
    if server.auto_keyboard {
        let (on, class) = server.typing.lock().unwrap().clone();
        let _ = ws::write_text(&shared, &typing_message(on, &class));
    }
    while let Some(message) = ws::read_message(reader, &shared) {
        match message {
            ws::Message::Text(payload) => {
                let (_, ack) = process_events(server, &payload);
                if ws::write_text(&shared, &ack).is_err() {
                    break;
                }
            }
            ws::Message::Close => break,
        }
    }
    server
        .ws_clients
        .lock()
        .unwrap()
        .retain(|client| !Arc::ptr_eq(client, &shared));
}

fn json_response(code: u16, body: String) -> (u16, &'static str, Vec<u8>) {
    (code, "application/json", body.into_bytes())
}

fn error_json(code: u16, message: &str) -> (u16, &'static str, Vec<u8>) {
    json_response(
        code,
        format!("{{\"ok\": false, \"error\": {}}}", json::quote(message)),
    )
}

/// Constant-time comparison, like hmac.compare_digest in the original.
fn token_matches(given: &str, expected: &str) -> bool {
    let (a, b) = (given.as_bytes(), expected.as_bytes());
    let mut diff = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn route(server: &Server, request: &Request) -> (u16, &'static str, Vec<u8>) {
    if request.method != "GET" && request.method != "POST" {
        return error_json(501, "not implemented");
    }
    let path = request.target.split('?').next().unwrap_or("");
    if !token_matches(&given_token(request), &server.token) {
        return error_json(401, "bad or missing token");
    }

    match (request.method.as_str(), path) {
        ("GET", "/") => (200, "text/html; charset=utf-8", PAGE.as_bytes().to_vec()),
        ("GET", "/api/ping") => {
            let backend = server.backend.lock().unwrap();
            json_response(
                200,
                format!(
                    "{{\"ok\": true, \"version\": {}, \"backend\": {}, \
                     \"auto_keyboard\": {}, \"typing\": {}}}",
                    json::quote(crate::VERSION),
                    json::quote(backend.name()),
                    server.auto_keyboard,
                    server.typing.lock().unwrap().0
                ),
            )
        }
        ("GET", "/api/clipboard") => match clipboard::clipboard_get() {
            Some(text) => json_response(
                200,
                format!("{{\"ok\": true, \"text\": {}}}", json::quote(&text)),
            ),
            None => error_json(501, "no clipboard tool found"),
        },
        ("POST", "/api/event") => handle_events(server, &request.body),
        _ => error_json(404, "not found"),
    }
}

fn handle_events(server: &Server, body: &[u8]) -> (u16, &'static str, Vec<u8>) {
    let (code, body) = process_events(server, body);
    json_response(code, body)
}

/// Shared by POST /api/event and WebSocket messages: identical JSON
/// in, identical ack JSON out.
fn process_events(server: &Server, body: &[u8]) -> (u16, String) {
    let payload = if body.is_empty() {
        Value::Obj(Vec::new())
    } else {
        match json::parse(body) {
            Ok(value) => value,
            Err(exc) => {
                return (
                    400,
                    format!("{{\"ok\": false, \"error\": {}}}", json::quote(&exc)),
                )
            }
        }
    };
    // Python: events = payload.get("events") or [payload]
    let events: Vec<Value> = match payload.get("events") {
        Some(Value::Arr(items)) if !items.is_empty() => items.clone(),
        _ => vec![payload],
    };
    let count = events.len();
    for event in &events {
        if let Err(message) = handle_event(server, event) {
            return (
                400,
                format!(
                    "{{\"ok\": false, \"error\": {}}}",
                    json::quote(&message)
                ),
            );
        }
    }
    (200, format!("{{\"ok\": true, \"handled\": {count}}}"))
}

fn event_int(event: &Value, key: &str) -> Result<i32, String> {
    match event.get(key) {
        None => Ok(0),
        Some(value) => value
            .as_int()
            .map(|n| n as i32)
            .ok_or_else(|| format!("invalid {key}")),
    }
}

fn event_str<'a>(event: &'a Value, key: &str, default: &'a str) -> String {
    match event.get(key) {
        Some(Value::Str(text)) => text.clone(),
        Some(Value::Num(n)) => format!("{n}"),
        _ => default.to_string(),
    }
}

fn handle_event(server: &Server, event: &Value) -> Result<(), String> {
    let kind = event.get("type").and_then(Value::as_str);
    match kind {
        Some("move") => {
            let (dx, dy) = (event_int(event, "dx")?.clamp(-1000, 1000),
                            event_int(event, "dy")?.clamp(-1000, 1000));
            server.backend.lock().unwrap().move_rel(dx, dy);
        }
        Some("click") => {
            let button = event_str(event, "button", "left");
            let count = event_int(event, "count")?.clamp(1, 5) as u32;
            server.backend.lock().unwrap().click(&button, count.max(1));
        }
        Some("button") => {
            // Button down/up: tap-hold-drag, held-button dragging.
            let button = event_str(event, "button", "left");
            let down = event_str(event, "state", "down") != "up";
            server.backend.lock().unwrap().button(&button, down);
        }
        Some("scroll") => {
            let (dx, dy) = (event_int(event, "dx")?.clamp(-1000, 1000),
                            event_int(event, "dy")?.clamp(-1000, 1000));
            server.backend.lock().unwrap().scroll(dx, dy);
        }
        Some("key") => {
            // "key" (zeiger) or "code" (AirPad) name; state press/down/up.
            let key = {
                let k = event_str(event, "key", "");
                if k.is_empty() { event_str(event, "code", "") } else { k }
            };
            let mut backend = server.backend.lock().unwrap();
            match event_str(event, "state", "press").as_str() {
                "down" => backend.key_state(&key, true),
                "up" => backend.key_state(&key, false),
                _ => backend.key(&key),
            }
        }
        Some("type") | Some("text") => {
            // "text" (zeiger) or "value" (AirPad).
            let raw = {
                let t = event_str(event, "text", "");
                if t.is_empty() { event_str(event, "value", "") } else { t }
            };
            let text: String = raw.chars().take(2000).collect();
            server.backend.lock().unwrap().type_text(&text);
        }
        Some("media") => {
            let action = event_str(event, "action", "");
            if crate::backend::media_key(&action).is_none() {
                return Err(format!("unknown media action: '{action}'"));
            }
            server.backend.lock().unwrap().media(&action);
        }
        Some("noop") => {
            // WebSocket heartbeat from the page; keeps the socket
            // (and NAT/firewall state) alive. No input.
        }
        Some("release_all") => {
            server.backend.lock().unwrap().release_all();
        }
        Some("clipboard_set") => {
            let text: String = event_str(event, "text", "")
                .chars()
                .take(100_000)
                .collect();
            if !clipboard::clipboard_set(&text) {
                return Err("no clipboard tool found on PC".into());
            }
        }
        Some(other) => return Err(format!("unknown event type: '{other}'")),
        None => return Err("unknown event type: None".into()),
    }
    Ok(())
}
