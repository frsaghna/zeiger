# zeiger

> *Zeiger* (German): pointer. Also the hand of a clock — the thing that points.

**Your phone as a trackpad, keyboard and clipboard for your PC.**
One command. One QR scan. No tray GUI, no app install.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

```sh
./zeiger
```

That prints a QR code in your terminal, backgrounds itself, and gives your
terminal back. Scan the QR with your phone (same Wi-Fi) and the phone opens
a control page: drag to move, tap to click, two fingers to scroll or
right-click, type text, and push/pull the clipboard between phone and PC.

```
$ ./zeiger
zeiger 0.1.0 — scan with your phone (same Wi-Fi):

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
zeiger running in background (pid 12345). Stop with: zeiger stop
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
- **No dependencies.** The server is a single Python 3 file using only the
  standard library. Clone it, run it.
- **Honest security.** A random pairing token per run, LAN only, and a
  firewall prompt that asks once instead of failing silently.

Tray GUIs suck.

## Features

- **Trackpad** — drag to move, tap to click, two-finger scroll,
  two-finger tap for right-click, plus left/mid/right buttons.
- **Keyboard** — type on the phone, send text + Enter to the PC.
- **Clipboard both ways** — copy on the phone, paste on the PC;
  copy on the PC, paste on the phone.
- **QR pairing** — random per-run token encoded in the QR; every route
  requires it.
- **Background daemon** — starts, prints the QR, gets out of the way.
  `stop` / `status` to manage it.
- **Firewall first-run prompt** — detects ufw/firewalld, asks once,
  remembers your answer. Never opens a port silently.
- **Wayland-native input** — virtual device on `/dev/uinput`, so it works
  on Hyprland/Wayland and X11 alike. No `ydotool`/`xdotool`.
- **OLED-black phone UI** — one self-contained page, monospace, minimal.

## Install

Requirements:

- Python 3.10+ (standard library only — nothing to `pip install`)
- Linux for real input injection (see [Platform support](#platform-support))
- Write access to `/dev/uinput` (usually: be in the `input` group)
- Optional: `qrencode` for the terminal QR (falls back to printing the URL)
- Optional, for clipboard: `wl-copy`/`wl-paste` (Wayland) or
  `xclip`/`xsel` (X11)

```sh
git clone https://github.com/frsaghna/zeiger
cd zeiger
./zeiger            # or: python3 zeiger.py
```

To get a bare `zeiger` command, symlink it somewhere on your `PATH`:

```sh
ln -s "$PWD/zeiger" ~/.local/bin/zeiger
```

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

Environment: `ZEIGER_NO_FIREWALL_PROMPT=1` also skips the firewall prompt.

State lives in `~/.local/state/zeiger/` (pid, log) and
`~/.config/zeiger/state.json` (remembered firewall answer).

### Phone gestures

| Gesture | Action |
| --- | --- |
| Drag one finger | Move cursor |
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
│  ./zeiger   │              │  control page    │
└──────┬──────┘              └────────┬─────────┘
       │ backgrounds                  │ HTTP + token
       ▼                              ▼
┌────────────────────────────────────────────────┐
│  zeiger.py — Python stdlib http.server         │
│  token auth · event batching · clipboard       │
└──────┬──────────────────────────────┬──────────┘
       ▼                              ▼
  /dev/uinput                   wl-copy / wl-paste
  (virtual mouse+keyboard)      (Wayland clipboard)
```

- **Server**: Python 3 stdlib `http.server`, threaded. No dependencies.
  Optional `qrencode` for the terminal QR.
- **Input injection (Linux)**: a virtual device on `/dev/uinput`, written
  directly with stdlib `fcntl`/`struct` — works on Wayland (Hyprland) and
  X11 alike. Without uinput access, zeiger logs events instead of
  injecting them and says so.
- **Clipboard**: `wl-copy`/`wl-paste` on Wayland, `xclip`/`xsel` on X11,
  `pbcopy`/`pbpaste` on macOS. Browsers block clipboard *reads* on
  plain-HTTP pages, so "clipboard → PC" may ask you to paste into the box
  first. That is a browser rule, not a zeiger bug; HTTPS would fix it.
- **Phone UI**: one self-contained page, OLED black, touch trackpad +
  buttons + text send + clipboard bridge. Events are batched client-side.

## Security model

Read this before you run it. zeiger gives whoever holds the token full
mouse + keyboard control of your PC. Treat the QR like a key.

- **Per-run token.** Every start generates a random pairing token; the QR
  encodes `http://<lan-ip>:53320/?t=<token>`. Every route requires the
  token, compared in constant time. Stop zeiger and the token is dead.
- **LAN only.** The server binds to your local network. Use it on trusted
  Wi-Fi only. **Never port-forward it to the internet.**
- **No TLS yet.** The token and your keystrokes travel in cleartext on
  your local network. Anyone sniffing your Wi-Fi can read them. This is
  the prototype's biggest known gap — TLS pinned by the QR code is on the
  roadmap.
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
# (A future installer will add this rule for you; Windows also shows
# its own allow dialog the first time zeiger listens.)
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

Windows (`SendInput`) and macOS (`CoreGraphics`) backends are roadmap
items. The phone side works in any modern mobile browser.

## zeiger vs AirPad

[AirPad](https://github.com/frsaghna/airpad) is zeiger's predecessor: a
full Flutter app on both sides, with discovery, pairing screens, a
desktop GUI, TLS and persistent device identity. It works out of the box
on Windows and is the right choice if you want an app.

zeiger is the same idea stripped to its skeleton: one Python file, one
command, one QR scan, nothing installed on the phone, no tray icon.
What it gives up (for now): TLS, persistent pairing, Windows/macOS
injection, native phone app. What it gains: you can read the whole
server in one sitting, and starting it takes one word.

## Status / honesty box

Prototype built in one night, then used for real the same night.
What works: background daemon + QR pairing, token auth, trackpad
move/tap/scroll, click buttons, typing (US layout), clipboard both ways
on Linux/Wayland, firewall first-run prompt.

Stubbed or missing: Windows/macOS input injection, TLS, persistent
device identity, autostart on boot, native phone app, gestures beyond
the basics, non-US keyboard layouts, media keys.

## Roadmap

1. Autostart (`systemd --user` unit / Windows startup) + proper packaging
   so `zeiger` is on PATH.
2. Persistent pairing (remember the phone, skip the QR after first scan).
3. TLS with a self-signed cert pinned by the QR code.
4. Windows (`SendInput`) and macOS (`CoreGraphics`) injection backends.
5. Desktop-to-desktop mode: one keyboard/mouse/clipboard for laptop + PC.
6. Native phone app, if the web page ever becomes the bottleneck.
7. Possible Rust rewrite as a single static binary — if the prototype
   earns it.

## Contributing

Issues and PRs welcome. Keep it minimal: standard library only, no tray
GUI, no account, no cloud. If a feature needs a dependency, it probably
doesn't belong here yet.

## License

MIT. Predecessor and inspiration: [AirPad](https://github.com/frsaghna/airpad).
