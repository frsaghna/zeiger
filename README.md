# zeiger

> *Zeiger* (German): pointer. Also the hand of a clock — the thing that points.

**Your phone as a trackpad, keyboard and clipboard for your PC.**
One command. One QR scan. No tray GUI, no app install.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

```sh
zeiger
```

That prints a QR code in your terminal, backgrounds itself, and gives your
terminal back. Scan the QR with your phone (same Wi-Fi) and the phone opens
a control page: drag to move, tap to click, two fingers to scroll or
right-click, type text, and push/pull the clipboard between phone and PC.

```
$ zeiger
zeiger 0.2.0 — scan with your phone (same Wi-Fi):

  █▀▀▀▀▀█ ▄▀ ▄█▀▄ █▀▀▀▀▀█
  █ ███ █ ▀▄█▀▄▀  █ ███ █
  █ ▀▀▀ █ ▄ ▀▄█▄  █ ▀▀▀ █
  ▀▀▀▀▀▀▀ █▄▀▄█▄█ ▀▀▀▀▀▀▀
  ▄▀█▄▀▄█▀ ▄█▀▄▀▄█▀█▄▀▄█
  █▄█▀▄ ▀█▄▀ ▄▀█▄ ▄▀█▀▄█
  █▀▀▀▀▀█ ▀▄█▀▄█ ▄█ ▄ ▀▄
  █ ███ █ █▄ ▀▄▀▄ ▀█▄█▀▄
  █ ▀▀▀ █ ▄▀█▄▀ █▄▀▄█▀▄▀
  ▀▀▀▀▀▀▀ ▀ ▀  ▀ ▀▀▀▀▀▀▀

  http://192.168.1.18:53320/?t=…
running in background (pid 12345). `zeiger stop` to stop, log: ~/.local/state/zeiger/zeiger.log
```

*(QR above is illustrative; yours is generated fresh each run.)*

## Why

Phone-as-trackpad tools usually mean: install a desktop app, install a
phone app, create an account or pair through three screens, and live with
a tray icon forever.

zeiger is the opposite bet:

- **Terminal-first.** The whole PC interface is one command and a QR code.
  It backgrounds itself; your terminal is yours again.
- **Nothing to install on the phone.** The phone side is a web page the
  server serves. Scan, control, close the tab.
- **One static binary.** Rust, ~600 KB, no runtime, no Python, no
  `qrencode`. Download one file, run it. (It started life as a single
  Python stdlib file — that version lives on in
  [`python/zeiger.py`](python/zeiger.py) as the reference implementation.)
- **Honest security.** A random pairing token per run, LAN only, and a
  firewall prompt that asks once instead of failing silently.

Tray GUIs suck.

## Features

- **Trackpad** — drag to move (sub-pixel accumulation, acceleration curve,
  inertia on flicks), tap to click with a haptic tick, two-finger scroll,
  two-finger tap for right-click, plus left/mid/right buttons.
- **Keyboard** — type on the phone, send text + Enter to the PC.
- **Clipboard both ways** — copy on the phone, paste on the PC;
  copy on the PC, paste on the phone.
- **QR pairing** — random per-run token encoded in the QR; every route
  requires it. The QR is rendered by the binary itself, true
  black-on-white in any terminal theme.
- **Background daemon** — starts, prints the QR, gets out of the way.
  `stop` / `status` to manage it.
- **Firewall first-run prompt** — detects ufw/firewalld, asks once,
  remembers your answer. Never opens a port silently.
- **Wayland-native input** — virtual device on `/dev/uinput`, so it works
  on Hyprland/Wayland and X11 alike. No `ydotool`/`xdotool`.
- **OLED-black phone UI** — one self-contained page, monospace, minimal.

## Install

### Download a binary (recommended)

Grab the file for your platform from
[Releases](https://github.com/frsaghna/zeiger/releases):

| Platform | File |
| --- | --- |
| Linux x86_64 | `zeiger-linux-x86_64` |
| Windows x86_64 | `zeiger-windows-x86_64.exe` |
| macOS Apple Silicon | `zeiger-macos-arm64` |
| macOS Intel | `zeiger-macos-x86_64` |

```sh
chmod +x zeiger-linux-x86_64
./zeiger-linux-x86_64
```

One file, nothing else to install. Put it somewhere on your `PATH` as
`zeiger` if you want the bare command:

```sh
install -m755 zeiger-linux-x86_64 ~/.local/bin/zeiger
```

### Build from source

Requirements: Rust 1.70+ (`cargo`). Linux for real input injection (see
[Platform support](#platform-support)), write access to `/dev/uinput`
(usually: be in the `input` group), and optionally `wl-copy`/`wl-paste`
(Wayland) or `xclip`/`xsel` (X11) for clipboard.

```sh
git clone https://github.com/frsaghna/zeiger
cd zeiger
cargo build --release
./target/release/zeiger
# bare `zeiger` command:
ln -s "$PWD/target/release/zeiger" ~/.local/bin/zeiger
```

Dependencies are kept near-zero on purpose: the `qrcode` crate, and
`libc` on Unix. HTTP, JSON, daemonizing, uinput ioctls and token
generation are std/hand-rolled.

### Python reference version

The original prototype — single file, Python 3.10+ standard library only —
is kept at [`python/zeiger.py`](python/zeiger.py):

```sh
python3 python/zeiger.py
```

Same CLI, same routes, same phone UI. It needs `qrencode` for a scannable
terminal QR (the Rust binary renders its own). New work happens in Rust.

## Usage

| Command | What it does |
| --- | --- |
| `zeiger` | Start in background, print QR + URL, return terminal |
| `zeiger start` | Same as above (explicit) |
| `zeiger start --foreground` | Stay in the terminal, Ctrl+C to stop |
| `zeiger stop` | Stop the background server |
| `zeiger status` | Is it running? |
| `zeiger --version` | Print version |
| `zeiger start --port 53321` | Use a different port (default `53320`) |
| `zeiger start --host 127.0.0.1` | Bind address (default `0.0.0.0`, LAN) |
| `zeiger start --no-qr` | Print only the URL, no QR |
| `zeiger start --no-firewall-prompt` | Never prompt about the firewall |
| `zeiger start --token <token>` | Fixed pairing token instead of random |

Bare flags work too (`zeiger --port 53321`), as do `--port=53321` and
unambiguous prefixes (`--fore` for `--foreground`).

Environment: `ZEIGER_NO_FIREWALL_PROMPT=1` also skips the firewall prompt.

State lives in `~/.local/state/zeiger/` (pid, log) and
`~/.config/zeiger/state.json` (remembered firewall answer) — shared with
the Python version, so swapping binaries keeps your answer.

### Phone gestures

| Gesture | Action |
| --- | --- |
| Drag one finger | Move cursor (flick for inertia) |
| Tap | Left click |
| Two-finger drag | Scroll |
| Two-finger tap | Right click |
| `left` / `mid` / `right` buttons | Click that button |
| Type + `send ⏎` | Type text on PC, press Enter |
| `clipboard → PC` | Send phone clipboard (or pasted text) to PC |
| `PC → clipboard` | Pull PC clipboard to the phone |

## How it works

```
┌─────────────┐   scan QR    ┌──────────────────┐
│   terminal  │ ───────────▶ │  phone browser   │
│   zeiger    │              │  control page    │
└──────┬──────┘              └────────┬─────────┘
       │ backgrounds                  │ HTTP + token
       ▼                              ▼
┌────────────────────────────────────────────────┐
│  zeiger — single Rust binary, std TcpListener  │
│  token auth · event batching · clipboard       │
└──────┬──────────────────────────────┬──────────┘
       ▼                              ▼
  /dev/uinput                   wl-copy / wl-paste
  (virtual mouse+keyboard)      (Wayland clipboard)
```

- **Server**: hand-rolled HTTP/1.1 on `std::net::TcpListener`, thread per
  connection, keep-alive. Routes: `GET /` (phone page), `GET /api/ping`,
  `GET /api/clipboard`, `POST /api/event` (batched events).
- **Input injection (Linux)**: a virtual device on `/dev/uinput`, ioctls
  issued directly — works on Wayland (Hyprland) and X11 alike. Without
  uinput access, zeiger logs events instead of injecting them and says so.
  Windows (`SendInput`) and macOS (`CoreGraphics`) backends plug into the
  same trait; they currently log.
- **Clipboard**: `wl-copy`/`wl-paste` on Wayland, `xclip`/`xsel` on X11,
  `pbcopy`/`pbpaste` on macOS. Browsers block clipboard *reads* on
  plain-HTTP pages, so "clipboard → PC" may ask you to paste into the box
  first. That is a browser rule, not a zeiger bug; HTTPS would fix it.
- **Phone UI**: one self-contained page, OLED black, touch trackpad +
  buttons + text send + clipboard bridge. Events are batched client-side.

## Security model

Read this before you run it. zeiger gives whoever holds the token full
mouse + keyboard control of your PC. Treat the QR like a key.

- **Per-run token.** Every start generates a random pairing token
  (OS randomness: `/dev/urandom`, `BCryptGenRandom` on Windows); the QR
  encodes `http://<lan-ip>:53320/?t=<token>`. Every route requires the
  token, compared in constant time. Stop zeiger and the token is dead.
- **LAN only.** The server binds to your local network. Use it on trusted
  Wi-Fi only. **Never port-forward it to the internet.**
- **No TLS yet.** The token and your keystrokes travel in cleartext on
  your local network. Anyone sniffing your Wi-Fi can read them. This is
  the biggest known gap — TLS pinned by the QR code is on the roadmap.
- **Firewall consent.** zeiger never opens a firewall port silently. On
  first run it detects an active firewall, asks once in your terminal,
  and remembers your answer either way (see below).

## Firewall (phone can't open the page?)

Same wall every LAN tool hits: a host firewall silently drops inbound
traffic to a new port. Windows at least pops up "allow on Private
network?" once; Linux ufw says nothing. So zeiger asks itself — **never
silently, one explicit yes**:

On first run, if zeiger detects an active firewall (ufw or firewalld)
and its port is not already allowed, it asks in the terminal:

```
zeiger needs port 53320/tcp open on your LAN so your phone can connect (ufw is active).
Allow it? This runs: sudo ufw allow 53320/tcp  [y/N]
```

- **Yes** → it runs that command right there (sudo asks for your password
  in your terminal), remembers the answer in
  `~/.config/zeiger/state.json`, and never asks again.
- **No** → nothing is changed, the decline is remembered too, and zeiger
  just prints the command in case you change your mind.
- **Non-interactive** (no tty: systemd, scripts, SSH pipes) → it never
  prompts and never records a decline; it only prints the exact command.
- Skip the whole thing with `--no-firewall-prompt` or
  `ZEIGER_NO_FIREWALL_PROMPT=1`.

Manual equivalents, if you prefer doing it yourself:

```sh
# Linux (UFW)
sudo ufw allow 53320/tcp

# Linux (firewalld)
sudo firewall-cmd --permanent --add-port=53320/tcp && sudo firewall-cmd --reload

# Windows (PowerShell, admin) — allow on Private network.
# (Windows also shows its own allow dialog the first time zeiger listens.)
New-NetFirewallRule -DisplayName "zeiger" -Direction Inbound -Protocol TCP -LocalPort 53320 -Action Allow -Profile Private

# macOS: no rule to pre-open; say Allow if macOS asks about incoming
# connections for zeiger.
```

Also make sure the phone is on the same Wi-Fi (not mobile data, no
AP/client isolation on the router).

## Platform support

| Platform | Server | Input injection | Clipboard |
| --- | --- | --- | --- |
| Linux (Wayland) | ✅ | ✅ `/dev/uinput` | ✅ `wl-copy`/`wl-paste` |
| Linux (X11) | ✅ | ✅ `/dev/uinput` | ✅ `xclip`/`xsel` |
| Windows | ✅ | 🚧 logged, not injected | 🚧 |
| macOS | ✅ | 🚧 logged, not injected | ✅ `pbcopy`/`pbpaste` |

Release binaries are built by GitHub Actions for Linux x86_64, Windows
x86_64, and macOS arm64 + x86_64 on every `v*` tag. Windows
(`SendInput`) and macOS (`CoreGraphics`) injection backends are roadmap
items; the trait they plug into already exists. The phone side works in
any modern mobile browser.

## zeiger vs AirPad

[AirPad](https://github.com/frsaghna/airpad) is zeiger's predecessor: a
full Flutter app on both sides, with discovery, pairing screens, a
desktop GUI, TLS and persistent device identity. It works out of the box
on Windows and is the right choice if you want an app.

zeiger is the same idea stripped to its skeleton: one binary, one
command, one QR scan, nothing installed on the phone, no tray icon.
What it gives up (for now): TLS, persistent pairing, Windows/macOS
injection, native phone app. What it gains: starting it takes one word,
and the whole server is a few thousand lines you can read in one sitting.

## Status / honesty box

Prototype built in one night (Python), used for real the same night,
rewritten in Rust the next morning. What works: background daemon + QR
pairing, token auth, trackpad move/tap/scroll with acceleration and
inertia, click buttons, typing (US layout), clipboard both ways on
Linux/Wayland, firewall first-run prompt.

Stubbed or missing: Windows/macOS input injection, Windows clipboard,
TLS, persistent device identity, autostart on boot, native phone app,
gestures beyond the basics, non-US keyboard layouts, media keys.

## Roadmap

1. Autostart (`systemd --user` unit / Windows startup) + packaging
   (`cargo install zeiger`, AUR, winget).
2. Persistent pairing (remember the phone, skip the QR after first scan).
3. TLS with a self-signed cert pinned by the QR code.
4. Windows (`SendInput`) and macOS (`CoreGraphics`) injection backends.
5. Desktop-to-desktop mode: one keyboard/mouse/clipboard for laptop + PC.
6. Native phone app, if the web page ever becomes the bottleneck.

## Contributing

Issues and PRs welcome. Keep it minimal: near-zero dependencies, no tray
GUI, no account, no cloud. If a feature needs a heavy dependency, it
probably doesn't belong here yet. `python/zeiger.py` is the frozen
reference implementation — fixes go in the Rust code.

## License

MIT. Predecessor and inspiration: [AirPad](https://github.com/frsaghna/airpad).
