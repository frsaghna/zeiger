#!/usr/bin/env python3
"""zeiger — terminal-first phone trackpad/keyboard/clipboard for your PC.

Type one command. It backgrounds itself, prints a QR code in the terminal,
you scan it with your phone, and the phone becomes a trackpad, keyboard and
clipboard bridge. No GUI, no tray icon, no account, no cloud.

Prototype: Python standard library only. Input injection on Linux goes
through /dev/uinput (works on Wayland/Hyprland and X11). Other platforms
currently log events instead of injecting them (see README roadmap).
"""

from __future__ import annotations

import argparse
import fcntl
import hmac
import json
import os
import secrets
import shutil
import signal
import socket
import struct
import subprocess
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

VERSION = "0.1.0"
DEFAULT_PORT = 53320

STATE_DIR = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state")) / "zeiger"
PID_FILE = STATE_DIR / "zeiger.pid"
LOG_FILE = STATE_DIR / "zeiger.log"
CONFIG_DIR = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "zeiger"
FIREWALL_STATE_FILE = CONFIG_DIR / "state.json"


# --------------------------------------------------------------------------
# Input backends
# --------------------------------------------------------------------------

# Linux input event codes (linux/input-event-codes.h)
EV_SYN, EV_KEY, EV_REL = 0x00, 0x01, 0x02
SYN_REPORT = 0
REL_X, REL_Y, REL_HWHEEL, REL_WHEEL = 0x00, 0x01, 0x06, 0x08
BTN_LEFT, BTN_RIGHT, BTN_MIDDLE = 0x110, 0x111, 0x112

KEY_CODES = {
    "esc": 1, "1": 2, "2": 3, "3": 4, "4": 5, "5": 6, "6": 7, "7": 8,
    "8": 9, "9": 10, "0": 11, "-": 12, "=": 13, "backspace": 14,
    "tab": 15, "q": 16, "w": 17, "e": 18, "r": 19, "t": 20, "y": 21,
    "u": 22, "i": 23, "o": 24, "p": 25, "[": 26, "]": 27, "enter": 28,
    "ctrl": 29, "a": 30, "s": 31, "d": 32, "f": 33, "g": 34, "h": 35,
    "j": 36, "k": 37, "l": 38, ";": 39, "'": 40, "`": 41, "shift": 42,
    "\\": 43, "z": 44, "x": 45, "c": 46, "v": 47, "b": 48, "n": 49,
    "m": 50, ",": 51, ".": 52, "/": 53, "space": 57, "alt": 56,
    "super": 125, "up": 103, "down": 108, "left": 105, "right": 106,
    "home": 102, "end": 107, "pageup": 104, "pagedown": 109,
    "delete": 111, "insert": 110,
}
# Characters that need Shift on a US layout: char -> base key
SHIFTED = {
    "!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6", "&": "7",
    "*": "8", "(": "9", ")": "0", "_": "-", "+": "=", "{": "[", "}": "]",
    "|": "\\", ":": ";", '"': "'", "~": "`", "<": ",", ">": ".", "?": "/",
}


class LogBackend:
    """Fallback: records events instead of injecting them."""

    name = "log (no injection on this platform yet)"

    def move(self, dx: int, dy: int) -> None:
        print(f"[zeiger] move {dx} {dy}", flush=True)

    def click(self, button: str) -> None:
        print(f"[zeiger] click {button}", flush=True)

    def scroll(self, dx: int, dy: int) -> None:
        print(f"[zeiger] scroll {dx} {dy}", flush=True)

    def key(self, name: str) -> None:
        print(f"[zeiger] key {name}", flush=True)

    def type_text(self, text: str) -> None:
        print(f"[zeiger] type {text!r}", flush=True)

    def close(self) -> None:
        pass


class UInputBackend:
    """Real input injection via /dev/uinput, pure stdlib."""

    name = "uinput"

    # ioctl numbers from linux/uinput.h
    UI_SET_EVBIT = 0x40045564
    UI_SET_KEYBIT = 0x40045565
    UI_SET_RELBIT = 0x40045566
    UI_DEV_CREATE = 0x5501
    UI_DEV_DESTROY = 0x5502

    def __init__(self) -> None:
        self.fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
        for ev in (EV_KEY, EV_REL):
            fcntl.ioctl(self.fd, self.UI_SET_EVBIT, ev)
        for code in set(KEY_CODES.values()) | {BTN_LEFT, BTN_RIGHT, BTN_MIDDLE}:
            fcntl.ioctl(self.fd, self.UI_SET_KEYBIT, code)
        for rel in (REL_X, REL_Y, REL_WHEEL, REL_HWHEEL):
            fcntl.ioctl(self.fd, self.UI_SET_RELBIT, rel)
        # struct uinput_user_dev: name[80], input_id(4x u16), ff_effects_max,
        # absmax/absmin/absfuzz/absflat (64 x s32 each)
        dev = struct.pack(
            "80sHHHHI" + "i" * 256,
            b"zeiger virtual input",
            0x03, 0x5A45, 0x4947, 1,  # BUS_USB, vendor, product, version
            0,
            *([0] * 256),
        )
        os.write(self.fd, dev)
        fcntl.ioctl(self.fd, self.UI_DEV_CREATE)
        time.sleep(0.2)  # let the compositor pick the device up

    def _emit(self, ev_type: int, code: int, value: int) -> None:
        # struct input_event: timeval (2x long), u16 type, u16 code, s32 value
        os.write(self.fd, struct.pack("llHHi", 0, 0, ev_type, code, value))

    def _sync(self) -> None:
        self._emit(EV_SYN, SYN_REPORT, 0)

    def move(self, dx: int, dy: int) -> None:
        if dx:
            self._emit(EV_REL, REL_X, dx)
        if dy:
            self._emit(EV_REL, REL_Y, dy)
        self._sync()

    def click(self, button: str) -> None:
        code = {"left": BTN_LEFT, "right": BTN_RIGHT, "middle": BTN_MIDDLE}.get(
            button, BTN_LEFT
        )
        self._emit(EV_KEY, code, 1)
        self._sync()
        self._emit(EV_KEY, code, 0)
        self._sync()

    def scroll(self, dx: int, dy: int) -> None:
        if dy:
            self._emit(EV_REL, REL_WHEEL, dy)
        if dx:
            self._emit(EV_REL, REL_HWHEEL, dx)
        self._sync()

    def _press(self, code: int) -> None:
        self._emit(EV_KEY, code, 1)
        self._sync()
        self._emit(EV_KEY, code, 0)
        self._sync()

    def key(self, name: str) -> None:
        parts = [p.strip().lower() for p in name.split("+") if p.strip()]
        mods, main = parts[:-1], parts[-1] if parts else ""
        for mod in mods:
            if mod in KEY_CODES:
                self._emit(EV_KEY, KEY_CODES[mod], 1)
        self._sync()
        if main in KEY_CODES:
            self._press(KEY_CODES[main])
        for mod in reversed(mods):
            if mod in KEY_CODES:
                self._emit(EV_KEY, KEY_CODES[mod], 0)
        self._sync()

    def type_text(self, text: str) -> None:
        for ch in text:
            if ch == "\n":
                self._press(KEY_CODES["enter"])
            elif ch == "\t":
                self._press(KEY_CODES["tab"])
            elif ch == " ":
                self._press(KEY_CODES["space"])
            elif ch.isupper() and ch.lower() in KEY_CODES:
                self._emit(EV_KEY, KEY_CODES["shift"], 1)
                self._sync()
                self._press(KEY_CODES[ch.lower()])
                self._emit(EV_KEY, KEY_CODES["shift"], 0)
                self._sync()
            elif ch in SHIFTED:
                self._emit(EV_KEY, KEY_CODES["shift"], 1)
                self._sync()
                self._press(KEY_CODES[SHIFTED[ch]])
                self._emit(EV_KEY, KEY_CODES["shift"], 0)
                self._sync()
            elif ch.lower() in KEY_CODES:
                self._press(KEY_CODES[ch.lower()])
            # Unknown characters are skipped in the prototype.

    def close(self) -> None:
        try:
            fcntl.ioctl(self.fd, self.UI_DEV_DESTROY)
        finally:
            os.close(self.fd)


def make_backend():
    if sys.platform.startswith("linux") and os.access("/dev/uinput", os.W_OK):
        try:
            return UInputBackend()
        except OSError as exc:
            print(f"[zeiger] uinput unavailable ({exc}); logging events only",
                  file=sys.stderr)
    return LogBackend()


# --------------------------------------------------------------------------
# Clipboard
# --------------------------------------------------------------------------

def _clipboard_env() -> dict:
    env = dict(os.environ)
    if "WAYLAND_DISPLAY" not in env:
        runtime = Path(env.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}"))
        for candidate in ("wayland-1", "wayland-0"):
            if (runtime / candidate).exists():
                env["WAYLAND_DISPLAY"] = candidate
                env.setdefault("XDG_RUNTIME_DIR", str(runtime))
                break
    return env


def clipboard_set(text: str) -> bool:
    env = _clipboard_env()
    for cmd in (["wl-copy"], ["xclip", "-selection", "clipboard"],
                ["xsel", "--clipboard", "--input"], ["pbcopy"]):
        if shutil.which(cmd[0]):
            try:
                subprocess.run(cmd, input=text.encode(), env=env,
                               timeout=5, check=True)
                return True
            except (OSError, subprocess.SubprocessError):
                continue
    return False


def clipboard_get() -> str | None:
    env = _clipboard_env()
    for cmd in (["wl-paste", "--no-newline"],
                ["xclip", "-selection", "clipboard", "-o"],
                ["xsel", "--clipboard", "--output"], ["pbpaste"]):
        if shutil.which(cmd[0]):
            try:
                out = subprocess.run(cmd, env=env, timeout=5, check=True,
                                     capture_output=True)
                return out.stdout.decode(errors="replace")
            except (OSError, subprocess.SubprocessError):
                continue
    return None


# --------------------------------------------------------------------------
# Web UI (served to the phone; no app install)
# --------------------------------------------------------------------------

PAGE = """<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no">
<title>zeiger</title>
<style>
  *{box-sizing:border-box;-webkit-tap-highlight-color:transparent}
  body{margin:0;background:#000;color:#eee;font-family:ui-monospace,Menlo,monospace;
       height:100dvh;display:flex;flex-direction:column;overflow:hidden}
  header{padding:10px 14px;display:flex;justify-content:space-between;font-size:13px;color:#999}
  header b{color:#fff;letter-spacing:.2em}
  #pad{flex:1;margin:0 10px;border:1px solid #333;border-radius:14px;touch-action:none;
       display:flex;align-items:center;justify-content:center;color:#444;font-size:13px;user-select:none}
  .row{display:flex;gap:8px;padding:10px}
  button{flex:1;background:#111;color:#eee;border:1px solid #333;border-radius:10px;
         padding:14px 6px;font:inherit;font-size:13px}
  button:active{background:#222}
  input,textarea{flex:3;background:#111;color:#eee;border:1px solid #333;border-radius:10px;
                 padding:12px;font:inherit;font-size:14px;min-width:0}
  #status{padding:0 14px 10px;font-size:12px;color:#777;min-height:16px}
</style></head><body>
<header><b>ZEIGER</b><span id="conn">connecting…</span></header>
<div id="pad">drag to move · tap to click · two fingers scroll / right-click</div>
<div class="row">
  <button id="left">left</button><button id="mid">mid</button><button id="right">right</button>
</div>
<div class="row">
  <input id="text" placeholder="type, then send" autocomplete="off">
  <button id="send" style="flex:1">send ⏎</button>
</div>
<div class="row">
  <textarea id="clip" rows="2" placeholder="paste here to send clipboard to PC"></textarea>
</div>
<div class="row">
  <button id="clipToPc">clipboard → PC</button>
  <button id="clipFromPc">PC → clipboard</button>
</div>
<div id="status"></div>
<script>
const token = new URLSearchParams(location.search).get("t") || "";
const status = document.getElementById("status");
let queue = [], sending = false;
function post(ev){ queue.push(ev); pump(); }
async function pump(){
  if (sending || !queue.length) return;
  sending = true;
  const batch = queue; queue = [];
  try {
    await fetch("/api/event?t=" + encodeURIComponent(token), {
      method: "POST", headers: {"Content-Type": "application/json"},
      body: JSON.stringify({events: batch}), keepalive: true});
  } catch(e) { status.textContent = "connection lost"; }
  sending = false; pump();
}
fetch("/api/ping?t=" + encodeURIComponent(token)).then(r => r.json())
  .then(d => document.getElementById("conn").textContent =
        d.ok ? ("connected · " + d.backend) : "bad token")
  .catch(() => document.getElementById("conn").textContent = "offline");

const pad = document.getElementById("pad");
let touches = new Map(), startT = 0, moved = 0, lastScroll = null;
pad.addEventListener("touchstart", e => {
  e.preventDefault();
  for (const t of e.changedTouches) touches.set(t.identifier, {x:t.clientX, y:t.clientY});
  if (touches.size === 1) { startT = Date.now(); moved = 0; }
  if (touches.size === 2) lastScroll = [...touches.values()].map(t => t.y);
}, {passive:false});
pad.addEventListener("touchmove", e => {
  e.preventDefault();
  if (touches.size === 1) {
    const t = e.changedTouches[0], prev = touches.get(t.identifier);
    if (!prev) return;
    const dx = Math.round((t.clientX - prev.x) * 1.6);
    const dy = Math.round((t.clientY - prev.y) * 1.6);
    moved += Math.abs(dx) + Math.abs(dy);
    if (dx || dy) post({type:"move", dx, dy});
    touches.set(t.identifier, {x:t.clientX, y:t.clientY});
  } else if (touches.size === 2) {
    for (const t of e.changedTouches) touches.set(t.identifier, {x:t.clientX, y:t.clientY});
    const ys = [...touches.values()].map(t => t.y);
    const dy = Math.round((ys[0] - lastScroll[0]) / 18);
    if (dy) { post({type:"scroll", dx:0, dy:-dy}); lastScroll = ys; moved += 10; }
  }
}, {passive:false});
pad.addEventListener("touchend", e => {
  e.preventDefault();
  const wasTwo = touches.size === 2;
  for (const t of e.changedTouches) touches.delete(t.identifier);
  if (Date.now() - startT < 250 && moved < 8)
    post({type:"click", button: wasTwo ? "right" : "left"});
}, {passive:false});

for (const [id, btn] of [["left","left"],["mid","middle"],["right","right"]])
  document.getElementById(id).onclick = () => post({type:"click", button:btn});

const text = document.getElementById("text");
document.getElementById("send").onclick = () => {
  if (text.value) post({type:"type", text:text.value});
  post({type:"key", key:"enter"}); text.value = "";
};
text.addEventListener("keydown", e => {
  if (e.key === "Enter") document.getElementById("send").click();
});

const clip = document.getElementById("clip");
document.getElementById("clipToPc").onclick = async () => {
  let value = clip.value;
  if (!value && navigator.clipboard?.readText) {
    try { value = await navigator.clipboard.readText(); } catch(e) {}
  }
  if (!value) { status.textContent = "paste into the box first (browser blocked clipboard read)"; return; }
  post({type:"clipboard_set", text:value});
  status.textContent = "sent to PC clipboard — paste there";
};
document.getElementById("clipFromPc").onclick = async () => {
  const r = await fetch("/api/clipboard?t=" + encodeURIComponent(token));
  const d = await r.json();
  clip.value = d.text ?? "";
  try { await navigator.clipboard.writeText(clip.value);
        status.textContent = "copied to phone clipboard"; }
  catch(e) { status.textContent = "PC clipboard shown above — copy it manually"; }
};
</script></body></html>
"""


# --------------------------------------------------------------------------
# HTTP server
# --------------------------------------------------------------------------

class ZeigerServer(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, addr, token: str, backend):
        self.token = token
        self.backend = backend
        super().__init__(addr, Handler)

    def server_bind(self) -> None:
        # Skip HTTPServer's getfqdn() lookup: it can stall startup for
        # seconds on machines with slow DNS, and we don't need a hostname.
        import socketserver

        socketserver.TCPServer.server_bind(self)
        self.server_name = self.server_address[0]
        self.server_port = self.server_address[1]


class Handler(BaseHTTPRequestHandler):
    server: ZeigerServer
    protocol_version = "HTTP/1.1"

    def log_message(self, fmt, *args):  # keep terminal clean
        pass

    def _authed(self, query: dict) -> bool:
        given = (query.get("t") or [""])[0] or self.headers.get("X-Zeiger-Token", "")
        return hmac.compare_digest(given, self.server.token)

    def _send(self, code: int, body: bytes, ctype: str) -> None:
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def _json(self, code: int, obj: dict) -> None:
        self._send(code, json.dumps(obj).encode(), "application/json")

    def do_GET(self) -> None:
        parsed = urlparse(self.path)
        query = parse_qs(parsed.query)
        if not self._authed(query):
            self._json(401, {"ok": False, "error": "bad or missing token"})
            return
        if parsed.path == "/":
            self._send(200, PAGE.encode(), "text/html; charset=utf-8")
        elif parsed.path == "/api/ping":
            self._json(200, {"ok": True, "version": VERSION,
                             "backend": self.server.backend.name})
        elif parsed.path == "/api/clipboard":
            text = clipboard_get()
            if text is None:
                self._json(501, {"ok": False, "error": "no clipboard tool found"})
            else:
                self._json(200, {"ok": True, "text": text})
        else:
            self._json(404, {"ok": False, "error": "not found"})

    def do_POST(self) -> None:
        parsed = urlparse(self.path)
        query = parse_qs(parsed.query)
        if not self._authed(query):
            self._json(401, {"ok": False, "error": "bad or missing token"})
            return
        if parsed.path != "/api/event":
            self._json(404, {"ok": False, "error": "not found"})
            return
        try:
            length = int(self.headers.get("Content-Length", 0))
            payload = json.loads(self.rfile.read(length) or b"{}")
            events = payload.get("events") or [payload]
            for ev in events:
                self._handle_event(ev)
            self._json(200, {"ok": True, "handled": len(events)})
        except (ValueError, TypeError) as exc:
            self._json(400, {"ok": False, "error": str(exc)})

    def _handle_event(self, ev: dict) -> None:
        backend = self.server.backend
        kind = ev.get("type")
        if kind == "move":
            backend.move(int(ev.get("dx", 0)), int(ev.get("dy", 0)))
        elif kind == "click":
            backend.click(str(ev.get("button", "left")))
        elif kind == "scroll":
            backend.scroll(int(ev.get("dx", 0)), int(ev.get("dy", 0)))
        elif kind == "key":
            backend.key(str(ev.get("key", "")))
        elif kind == "type":
            backend.type_text(str(ev.get("text", ""))[:2000])
        elif kind == "clipboard_set":
            if not clipboard_set(str(ev.get("text", ""))[:100_000]):
                raise ValueError("no clipboard tool found on PC")
        else:
            raise ValueError(f"unknown event type: {kind!r}")


# --------------------------------------------------------------------------
# CLI: start (background by default), stop, status
# --------------------------------------------------------------------------

def lan_ip() -> str:
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        sock.connect(("8.8.8.8", 80))  # no packet sent; picks the LAN iface
        return sock.getsockname()[0]
    except OSError:
        return "127.0.0.1"
    finally:
        sock.close()


def print_qr(url: str) -> None:
    if shutil.which("qrencode"):
        subprocess.run(["qrencode", "-t", "ANSIUTF8", url], check=False)
        return
    try:
        import qrcode  # type: ignore

        qr = qrcode.QRCode(border=1)
        qr.add_data(url)
        qr.print_ascii(invert=True)
    except ImportError:
        print("(install qrencode for a scannable QR code)")


def running_pid() -> int | None:
    try:
        pid = int(PID_FILE.read_text().strip())
        os.kill(pid, 0)
        return pid
    except (OSError, ValueError):
        return None


def serve(host: str, port: int, token: str) -> None:
    backend = make_backend()
    server = ZeigerServer((host, port), token, backend)
    print(f"[zeiger] listening on {host}:{port} backend={backend.name}",
          flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        backend.close()


# --------------------------------------------------------------------------
# Firewall: never silently, one explicit yes (like the Windows popup).
# AirPad hit the same wall: ufw silently drops inbound LAN traffic to a new
# port, with no popup. So on first run we detect an active firewall, check
# whether our port is already allowed, and ask once in the terminal.
# The answer is remembered in ~/.config/zeiger/state.json so we never nag.
# --------------------------------------------------------------------------

def _load_firewall_state() -> dict:
    try:
        return json.loads(FIREWALL_STATE_FILE.read_text())
    except (OSError, ValueError):
        return {}


def _save_firewall_state(state: dict) -> None:
    try:
        CONFIG_DIR.mkdir(parents=True, exist_ok=True)
        FIREWALL_STATE_FILE.write_text(json.dumps(state, indent=2) + "\n")
    except OSError:
        pass  # remembering is best-effort; never block startup on it


def _service_active(name: str) -> bool:
    try:
        return subprocess.run(
            ["systemctl", "is-active", name],
            capture_output=True, text=True, timeout=3,
        ).stdout.strip() == "active"
    except Exception:
        return False


def _ufw_port_allowed(port: int) -> bool | None:
    """True/False if we can tell without root, None if we cannot.
    /etc/ufw/user.rules is world-readable on stock Ubuntu/Arch installs."""
    try:
        rules = Path("/etc/ufw/user.rules").read_text()
    except OSError:
        return None
    needle = f"--dport {port} "
    for line in rules.splitlines():
        if needle in line and "-p tcp" in line and "ACCEPT" in line:
            return True
    return False


def _firewalld_port_allowed(port: int) -> bool | None:
    if not shutil.which("firewall-cmd"):
        return None
    try:
        rc = subprocess.run(
            ["firewall-cmd", f"--query-port={port}/tcp"],
            capture_output=True, timeout=3,
        ).returncode
        return rc == 0
    except Exception:
        return None


def _detect_firewall(port: int) -> tuple[str, str, bool | None] | None:
    """Return (manager, allow-command, port-already-allowed?) or None."""
    if sys.platform.startswith("linux"):
        if shutil.which("ufw") and _service_active("ufw"):
            return "ufw", f"sudo ufw allow {port}/tcp", _ufw_port_allowed(port)
        if shutil.which("firewall-cmd") and _service_active("firewalld"):
            cmd = (f"sudo firewall-cmd --permanent --add-port={port}/tcp "
                   f"&& sudo firewall-cmd --reload")
            return "firewalld", cmd, _firewalld_port_allowed(port)
        return None
    if sys.platform == "win32":
        # Stub: the installer will add this rule; until then, print it.
        # (Windows itself also pops its own "allow on Private network"
        # dialog the first time a new program listens.)
        cmd = ("netsh advfirewall firewall add rule name=\"zeiger\" "
               f"dir=in action=allow protocol=TCP localport={port} "
               "profile=private  (run as administrator)")
        return "windows", cmd, None
    if sys.platform == "darwin":
        # Stub: macOS asks per-app on first listen; nothing to pre-open.
        return "macos", "", None
    return None


def ensure_firewall(port: int, no_prompt: bool = False) -> None:
    """First-run firewall consent. Never changes rules silently."""
    if no_prompt or os.environ.get("ZEIGER_NO_FIREWALL_PROMPT"):
        return
    detected = _detect_firewall(port)
    if detected is None:
        return
    manager, allow_cmd, already_allowed = detected
    state = _load_firewall_state()
    record = state.get("firewall", {})
    same_port = record.get("port") == port

    if already_allowed:
        if not (same_port and record.get("status") == "allowed"):
            state["firewall"] = {"status": "allowed", "port": port,
                                 "manager": manager, "prompted": False}
            _save_firewall_state(state)
        return
    if same_port and record.get("status") == "allowed" and already_allowed is None:
        return  # user said yes before; we just cannot re-verify unprivileged
    if same_port and record.get("status") == "declined":
        print(f"  note: {manager} may block port {port}/tcp (you declined "
              f"before). To allow it: {allow_cmd}", flush=True)
        return
    if manager == "macos":
        print("  note: macOS may ask to allow incoming connections for "
              "zeiger — say Allow.", flush=True)
        return
    if manager == "windows":
        print(f"  note: if the phone cannot connect, allow zeiger through "
              f"Windows Firewall (Private network), or run:\n    {allow_cmd}",
              flush=True)
        return
    if not (sys.stdin.isatty() and sys.stdout.isatty()):
        # Non-interactive: never prompt, never record a decline — just
        # print the exact command so a human (or a log reader) can run it.
        print(f"  note: {manager} firewall is active and port {port}/tcp "
              f"may be blocked. Allow it once:\n    {allow_cmd}", flush=True)
        return
    print(f"zeiger needs port {port}/tcp open on your LAN so your phone "
          f"can connect ({manager} is active).")
    try:
        answer = input(f"Allow it? This runs: {allow_cmd}  [y/N] ").strip().lower()
    except (EOFError, KeyboardInterrupt):
        answer = ""
        print()
    if answer not in ("y", "yes"):
        state["firewall"] = {"status": "declined", "port": port,
                             "manager": manager, "prompted": True}
        _save_firewall_state(state)
        print(f"  ok, not changing anything. If the phone cannot open the "
              f"page, run:\n    {allow_cmd}", flush=True)
        return
    # Explicit yes: run it in this terminal so sudo can ask Kaf directly.
    rc = subprocess.run(allow_cmd, shell=True).returncode
    if rc == 0:
        state["firewall"] = {"status": "allowed", "port": port,
                             "manager": manager, "prompted": True}
        _save_firewall_state(state)
        print(f"  port {port}/tcp allowed. Won't ask again.", flush=True)
    else:
        print(f"  that did not go through (exit {rc}). You can run it "
              f"yourself anytime:\n    {allow_cmd}", flush=True)


def cmd_start(args) -> int:
    if (pid := running_pid()) is not None:
        print(f"zeiger already running (pid {pid}). `zeiger stop` first.")
        return 1
    ensure_firewall(args.port, no_prompt=args.no_firewall_prompt)
    token = args.token or secrets.token_urlsafe(16)
    url = f"http://{lan_ip()}:{args.port}/?t={token}"
    print(f"zeiger {VERSION} — scan with your phone (same Wi-Fi):\n", flush=True)
    if not args.no_qr:
        print_qr(url)
    print(f"\n  {url}\n", flush=True)
    if args.foreground:
        print("foreground mode — Ctrl+C to stop")
        serve(args.host, args.port, token)
        return 0
    # Daemonize: fork, detach, redirect output to the log file.
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    if os.fork() > 0:
        # Parent: wait briefly for the child to write its pid, then report.
        for _ in range(50):
            if running_pid() is not None:
                break
            time.sleep(0.1)
        print(f"running in background (pid {running_pid()}). "
              f"`zeiger stop` to stop, log: {LOG_FILE}")
        return 0
    os.setsid()
    sys.stdout.flush()
    sys.stderr.flush()
    with open(LOG_FILE, "a") as log:
        os.dup2(log.fileno(), sys.stdout.fileno())
        os.dup2(log.fileno(), sys.stderr.fileno())
    PID_FILE.write_text(str(os.getpid()))
    serve(args.host, args.port, token)
    PID_FILE.unlink(missing_ok=True)
    return 0


def cmd_stop(_args) -> int:
    pid = running_pid()
    if pid is None:
        print("zeiger is not running")
        return 1
    os.kill(pid, signal.SIGTERM)
    PID_FILE.unlink(missing_ok=True)
    print(f"stopped zeiger (pid {pid})")
    return 0


def cmd_status(_args) -> int:
    pid = running_pid()
    print(f"zeiger running (pid {pid})" if pid else "zeiger not running")
    return 0 if pid else 1


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(
        prog="zeiger",
        description="Phone as trackpad/keyboard/clipboard. One command, "
                    "background server, QR in terminal.")
    parser.add_argument("--version", action="version",
                        version=f"zeiger {VERSION}")
    sub = parser.add_subparsers(dest="command")
    start = sub.add_parser("start", help="start server (default)")
    start.add_argument("--port", type=int, default=DEFAULT_PORT)
    start.add_argument("--host", default="0.0.0.0",
                       help="bind address (default: all interfaces, LAN)")
    start.add_argument("--token", default=None,
                       help="pairing token (default: random per run)")
    start.add_argument("--foreground", action="store_true",
                       help="do not background; Ctrl+C to stop")
    start.add_argument("--no-qr", action="store_true")
    start.add_argument("--no-firewall-prompt", action="store_true",
                       help="never ask about opening the firewall port "
                            "(also: ZEIGER_NO_FIREWALL_PROMPT=1)")
    sub.add_parser("stop", help="stop the background server")
    sub.add_parser("status", help="is it running?")
    args = parser.parse_args(argv)
    if args.command == "stop":
        return cmd_stop(args)
    if args.command == "status":
        return cmd_status(args)
    if args.command is None:  # bare `zeiger` == `zeiger start` with defaults
        args = parser.parse_args(["start"] + (argv or []))
    return cmd_start(args)


if __name__ == "__main__":
    raise SystemExit(main())
