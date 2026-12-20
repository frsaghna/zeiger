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
zeiger 0.4.0 — scan with your phone (same Wi-Fi):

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
  *no* cursor inertia — the pointer stops when your finger does), tap to
  click, double-tap, tap-hold / press-hold drag for text selection / window dragging,
  two-finger scroll on both axes (scrolling *does* keep inertia),
  two-finger swipe left/right for back/forward like mouse side buttons,
  two-finger tap for right-click, three-finger tap for middle-click,
  three-finger swipes for workspaces, plus holdable left/mid/right buttons.
- **Keyboard** — sticky Ctrl/Alt/Shift/Super latches, navigation keys,
  one-tap shortcuts (Ctrl+C/V/X/Z/A/S/F/W, Alt+Tab, Alt+F4, Super+D,
  Ctrl+Alt+T), F1–F12, and stream-only typing: type on the phone keyboard
  (emoji included) and watch it land on the PC live. Enter is a raw Enter key, not send. The ⌨ button in the input bar spawns/dismisses the phone keyboard (browsers only open it from a tap, never programmatically).
  The phone keyboard's backspace keeps deleting on
  the PC even when the phone field is already empty.
- **Media** — play/pause, next/prev, stop, volume up/down/mute.
- **Clipboard both ways** — copy on the phone, paste on the PC;
  copy on the PC, paste on the phone.
- **Settings on the phone** — sensitivity, natural scrolling (on by
  default: content follows your fingers, macOS-style), scroll
  inertia, three-finger swipes, haptics, keep-screen-on, light theme.
  Saved in the browser, no account.
- **QR pairing** — random per-run token encoded in the QR; every route
  requires it. The QR is rendered by the binary itself, true
  black-on-white in any terminal theme.
- **Background daemon** — starts, prints the QR, gets out of the way.
  `stop` / `status` to manage it.
- **Firewall first-run prompt** — detects ufw/firewalld, asks once,
  remembers your answer. Never opens a port silently.
- **Wayland-native input** — virtual device on `/dev/uinput`, so it works
  on Hyprland/Wayland and X11 alike. No `ydotool`/`xdotool`.
- **OLED-black phone UI** — screen split in half: trackpad owns the top
  half, always; bottom half is tabs (mouse / keys / media / clipboard /
  settings) over a chat-style input bar pinned at the very bottom, so
  typing never needs a mode switch. One self-contained page, monospace, minimal.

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
`libc` on Unix. HTTP, WebSocket, JSON, daemonizing, uinput ioctls and
token generation are std/hand-rolled — including SHA-1 + base64 for
the WebSocket handshake, which is ~100 lines and not worth a crate.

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
| `zeiger start --no-auto-keyboard` | Disable typing-mode keyboard auto-pop (below) |

Bare flags work too (`zeiger --port 53321`), as do `--port=53321` and
unambiguous prefixes (`--fore` for `--foreground`).

Environment: `ZEIGER_NO_FIREWALL_PROMPT=1` also skips the firewall prompt.
`ZEIGER_AUTO_KEYBOARD=0` disables auto-keyboard;
`ZEIGER_TYPING_CLASSES=app1,app2` adds window classes that count as
typing mode.

### Auto-keyboard (typing mode, heuristic)

Focus a terminal, editor, launcher or chat app on the PC and zeiger
tells the phone "typing mode": the phone tries to pop its keyboard,
and dismisses it when focus leaves. One less click — when it works.

Honest limits, because there are two:

- **PC side is a heuristic, not text-field detection.** True
  text-field focus on Wayland is only visible to the seat's input
  method (`zwp_input_method_v2`), there is exactly one per seat, and
  fcitx5/IBus already holds that slot — zeiger taking it would break
  your IME. So zeiger watches Hyprland's IPC socket for the focused
  window *class* instead. Terminals/editors/launchers/chat count;
  browsers deliberately don't (a focused browser is not a focused
  input bar). Hyprland only; on Windows/macOS/X11/other compositors
  it is a silent no-op and nothing else changes.
- **Phone side is best-effort.** Browsers only open the virtual
  keyboard from a user gesture, and the VirtualKeyboard API needs a
  secure context (zeiger is plain HTTP on your LAN). The page tries
  `focus()` + `virtualKeyboard.show()` anyway and tells you if it
  was blocked; the ⌨ tap always works. If your browser allows it,
  the click is saved; if not, nothing is worse than before.

Opt out with `--no-auto-keyboard`, `ZEIGER_AUTO_KEYBOARD=0`, or the
SET tab toggle on the phone.

State lives in `~/.local/state/zeiger/` (pid, log) and
`~/.config/zeiger/state.json` (remembered firewall answer) — shared with
the Python version, so swapping binaries keeps your answer.

### Phone gestures

| Gesture | Action |
| --- | --- |
| Drag one finger | Move cursor (acceleration, no inertia) |
| Tap | Left click (forgiving, like a real trackpad: slow/drifty taps count; no drift compensation — aiming adjustments always stick in full, no snap-back) |
| Double-tap | Double click |
| Tap, then hold + drag — or press, hold, drag | Drag: text selection, window move (drag windows are tight on purpose — second touch within 250ms near the tap, or a deliberate still hold — so a forgiving tap never becomes an accidental grab) |
| Two-finger drag ↑ / ↓ | Scroll, both axes (inertia on flick) |
| Two-finger swipe ← / → | Back / forward, like mouse side buttons (`BTN_SIDE` / `BTN_EXTRA`). Horizontal-dominant drags axis-lock to swipe instead of horizontal scroll; fires once per swipe |
| Two-finger tap | Right click |
| Three-finger tap | Middle click |
| Three-finger swipe ← / → | Next / previous workspace (`Super+Tab` / `Super+Shift+Tab`) |
| Three-finger swipe ↑ / ↓ | Launcher (`Super+Space`) / scratchpad (`Super+S`) |
| `left` / `mid` / `right` buttons | Tap to click, hold to keep held |
| `ctrl` / `alt` / `shift` / `super` | Sticky modifier latches |
| MOUSE tab | Holdable buttons, sticky modifiers, navigation keys |
| KEYS tab | Shortcuts, F1–F12, navigation, keyboard toggle |
| Input bar (always visible) | Type, tap ↑ or Enter to send to the PC |
| MEDIA tab | Play/pause, tracks, volume |
| `clipboard → PC` | Send phone clipboard (or pasted text) to PC |
| `PC → clipboard` | Pull PC clipboard to the phone |
| SET tab | Sensitivity, scrolling, haptics, theme, wake lock, auto keyboard |

## How it works

```
┌─────────────┐   scan QR    ┌──────────────────┐
│   terminal  │ ───────────▶ │  phone browser   │
│   zeiger    │              │  control page    │
└──────┬──────┘              └────────┬─────────┘
       │ backgrounds                  │ WebSocket + token
       ▼                              ▼
┌────────────────────────────────────────────────┐
│  zeiger — single Rust binary, std TcpListener  │
│  token auth · event batching · clipboard       │
└──────┬──────────────────────────────┬──────────┘
       ▼                              ▼
  /dev/uinput                   wl-copy / wl-paste
  (virtual mouse+keyboard)      (Wayland clipboard)
```

- **Server**: hand-rolled HTTP/1.1 + WebSocket (RFC 6455) on
  `std::net::TcpListener`, thread per connection, keep-alive. Routes:
  `GET /` (phone page), `GET /api/ping`, `GET /api/clipboard`,
  `POST /api/event` (batched events), `GET /api/ws` (WebSocket upgrade,
  token checked first).
- **Transport**: events ride one persistent WebSocket — no per-batch
  HTTP request cost, no queueing behind retransmits. Moves/scroll
  coalesce client-side at ~60Hz (deltas summed into one packet per
  frame; a backed-up socket drops the stale packet, latest wins).
  Clicks/keys/buttons are reliable and ordered: pending moves flush
  first, then the event sends immediately. If the socket fails, the
  page falls back to `POST /api/event` and retries the socket in the
  background. (Still TCP underneath — true UDP-style unreliable
  delivery would need WebRTC; WebSocket is the feel upgrade that fits
  a browser page with no install.)
- **Input injection (Linux)**: a virtual device on `/dev/uinput`, ioctls
  issued directly — works on Wayland (Hyprland) and X11 alike. Without
  uinput access, zeiger logs events instead of injecting them and says so.
  Windows (`SendInput`) and macOS (`CoreGraphics`) backends plug into the
  same trait; they currently log.
- **Clipboard**: `wl-copy`/`wl-paste` on Wayland, `xclip`/`xsel` on X11,
  `pbcopy`/`pbpaste` on macOS. Browsers block clipboard *reads* on
  plain-HTTP pages, so "clipboard → PC" may ask you to paste into the box
  first. That is a browser rule, not a zeiger bug; HTTPS would fix it.
- **Phone UI**: one self-contained page (dark OLED or light). Top half
  is the trackpad; bottom half is tabs (mouse / keys / media / clipboard /
  settings) with a chat-style input bar pinned under the tab content.
  Held buttons/modifiers are released if the page hides.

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

zeiger copies AirPad's *controls* — gestures, sticky modifiers,
shortcuts, F-keys, media keys, text streaming, settings — into a web
page, and strips everything else to a skeleton: one binary, one
command, one QR scan, nothing installed on the phone, no tray icon.
What it gives up (for now): TLS, auto-discovery, trusted-device
identity, Windows/macOS injection, native phone app. What it gains:
starting it takes one word, and the whole server is a few thousand
lines you can read in one sitting.

## Status / honesty box

Prototype built in one night (Python), used for real the same night,
rewritten in Rust the next morning, then given AirPad's full control
surface. What works: background daemon + QR pairing, token auth,
trackpad move/tap/double-tap/tap-hold-drag, two-finger scroll with
inertia (cursor deliberately has none), three-finger tap/swipes,
sticky modifiers, shortcuts, F-keys, media keys, text streaming
(US layout; emoji/non-ASCII via Linux `Ctrl+Shift+U` entry, which some
apps ignore), clipboard both ways on Linux/Wayland, phone settings,
firewall first-run prompt.

Stubbed or missing: Windows/macOS input injection, Windows clipboard,
TLS, auto-discovery, autostart on boot, native phone app, non-US
keyboard layouts.

## Roadmap

1. TLS with a self-signed cert pinned by the QR code.
2. Windows (`SendInput`) and macOS (`CoreGraphics`) injection backends.
3. Autostart (`systemd --user` unit / Windows startup) + packaging
   (`cargo install zeiger`, AUR, winget).
4. QR stays the way in — scanning is the elegance, and the alternative
   (typing the laptop's IP by hand) is worse. Convenience additions
   only: mDNS (`zeiger.local`) so the URL is memorable, and an optional
   persistent token for people who bookmark the page. No
   skip-the-QR pairing flow.
5. Desktop-to-desktop mode: one keyboard/mouse/clipboard for laptop + PC.
6. Native phone app, if the web page ever becomes the bottleneck.

## Contributing

Issues and PRs welcome. Keep it minimal: near-zero dependencies, no tray
GUI, no account, no cloud. If a feature needs a heavy dependency, it
probably doesn't belong here yet. `python/zeiger.py` is the frozen
reference implementation — fixes go in the Rust code.

## License

MIT. Predecessor and inspiration: [AirPad](https://github.com/frsaghna/airpad).
