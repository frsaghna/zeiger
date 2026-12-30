# zeiger

> *Zeiger* (German): pointer. Also the hand of a clock — the thing that points.

**Your phone as a trackpad, keyboard and clipboard for your PC.**
One command. One QR scan. No tray GUI, no app install.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

![zeiger demo: one command prints a QR, the phone scans it and becomes a trackpad, keyboard and clipboard](assets/demo.gif)

*Animated demo of the flow. The phone UI, terminal output and gestures
are the real ones; the QR is illustrative.*

```sh
zeiger
```

That prints a QR code in your terminal, backgrounds itself, and gives your
terminal back. Scan the QR with your phone (same Wi-Fi) and the phone opens
a control page: drag to move, tap to click, two fingers to scroll or
right-click, type text, and push/pull the clipboard between phone and PC.

```
$ zeiger
zeiger 0.11.0 — scan with your phone (same Wi-Fi):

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

  https://192.168.1.18:53320/?t=…

phone will warn about the self-signed certificate once per device:
tap Advanced -> Proceed. Same cert every run after that.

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
- **One static binary.** Rust, ~1.9 MB, no runtime, no Python, no
  `qrencode`. Download one file, run it. (It started life as a single
  Python stdlib file — that version lives on in
  [`python/zeiger.py`](python/zeiger.py) as the reference implementation.)
- **Honest security.** HTTPS with a persistent self-signed cert, a
  random pairing token per run, LAN only, and a firewall prompt that
  asks once instead of failing silently.

Tray GUIs suck.

## Features

- **Trackpad** — drag to move (sub-pixel accumulation, acceleration curve,
  *no* cursor inertia — the pointer stops when your finger does), tap to
  click, double-tap, tap-hold / press-hold drag for text selection / window dragging,
  two-finger scroll on both axes — horizontal is actual side scroll
  (`REL_HWHEEL` / Windows horizontal wheel), like a real trackpad,
  not a back/forward hijack (scrolling *does* keep inertia),
  two-finger tap for right-click, three-finger tap for middle-click,
  three-finger swipes for workspaces (desktop preset in SET — Hyprland combos by default, GNOME/KDE/macOS/Windows/none selectable), plus holdable
  left/right buttons with back/mid/forward under them, like mouse
  side buttons.
- **Keyboard** — sticky Ctrl/Alt/Shift/Super latches, navigation keys,
  one-tap shortcuts (Ctrl+C/V/X/Z/A/S/F/W, Alt+Tab, Alt+F4, Super+D,
  Ctrl+Alt+T — with the macos preset selected these become Cmd+C/V/X/Z/A/S/F/W,
  Cmd+Tab, Cmd+Space Spotlight, Mission Control, Cmd+Q), F1–F12, and stream-only typing: type on the phone keyboard
  (emoji included) and watch it land on the PC live. Enter is a raw Enter key, not send. Tap the chat-style input field and the phone keyboard spawns the standard way.
  The phone keyboard's backspace keeps deleting on
  the PC even when the phone field is already empty.
- **Media** — play/pause, next/prev, stop, volume up/down/mute.
- **Clipboard both ways** — copy on the phone, paste on the PC;
  copy on the PC, paste on the phone.
- **Settings on the phone** — sensitivity, natural scrolling + independent natural horizontal scrolling (on by
  default: content follows your fingers, macOS-style), scroll
  inertia, three-finger swipe desktop preset, haptics, keep-screen-on, light theme.
  Saved in the browser, no account.
- **QR pairing** — random per-run token encoded in the QR; every route
  requires it. The QR is rendered by the binary itself, true
  black-on-white in any terminal theme.
- **HTTPS by default** — self-signed certificate generated once per
  machine and stored, so the phone's certificate warning is a
  once-per-device tap, not a per-run ritual. Token, keystrokes and
  clipboard ride TLS 1.2/1.3 (WSS for the socket).
- **Background daemon** — starts, prints the QR, gets out of the way.
  `stop` / `status` to manage it.
- **Opt-in autostart + persistent token** — `zeiger autostart`
  installs a login entry (systemd user unit / LaunchAgent / Windows
  Startup) with a stored token, so the URL can be bookmarked.
  Off by default; random-per-run stays the default.
- **`zeiger.local` (mDNS)** — the server answers mDNS for
  `zeiger.local`, so a bookmarked persistent-token URL keeps
  working when the LAN IP changes (home → cafe → campus). The QR
  still encodes the LAN IP. `--no-mdns` turns it off.
- **Firewall first-run prompt** — detects ufw/firewalld, asks once,
  remembers your answer. Never opens a port silently.
- **Wayland-native input** — virtual device on `/dev/uinput`, so it works
  on Hyprland/Wayland and X11 alike. No `ydotool`/`xdotool`.
- **OLED-black phone UI** — trackpad owns the top, always; below it, tabs
  (mouse / keys / media / clipboard / settings) over a chat-style input
  bar pinned at the very bottom, so typing never needs a mode switch. The
  bottom section is sized to fit the mouse tab exactly; the trackpad
  takes every pixel left over. One self-contained page, monospace, minimal.

## Install

Pick your platform, install, run `zeiger`, scan the QR. That's the
whole setup; nothing to install on the phone.

### Arch Linux (AUR)

```sh
yay -S zeiger-bin   # or: paru -S zeiger-bin
zeiger
```

Binary package: [aur.archlinux.org/packages/zeiger-bin](https://aur.archlinux.org/packages/zeiger-bin)

### macOS (Homebrew)

```sh
brew tap frsaghna/zeiger
brew install zeiger
zeiger
```

Tap: [frsaghna/homebrew-zeiger](https://github.com/frsaghna/homebrew-zeiger).
Installs the release binary as bare `zeiger` on your `PATH`. macOS wants
the Accessibility permission below for input injection.

### Windows and other Linux

Download one file from
[Releases](https://github.com/frsaghna/zeiger/releases) and run it.
No installer, nothing else to install.

| Platform | File |
| --- | --- |
| Windows x86_64 | `zeiger-windows-x86_64.exe` |
| Linux x86_64 | `zeiger-linux-x86_64` |
| macOS Apple Silicon | `zeiger-macos-arm64` |
| macOS Intel | `zeiger-macos-x86_64` |

On Linux, make it executable and put it on your `PATH` as `zeiger`
if you want the bare command:

```sh
chmod +x zeiger-linux-x86_64
install -m755 zeiger-linux-x86_64 ~/.local/bin/zeiger
zeiger
```

### Build from source

Requirements: Rust 1.71+ (`cargo`). Per platform (see
[Platform support](#platform-support)): Linux wants write access to
`/dev/uinput` (usually: be in the `input` group) and optionally
`wl-copy`/`wl-paste` (Wayland) or `xclip`/`xsel` (X11) for clipboard;
macOS wants the Accessibility permission below; Windows wants nothing.

```sh
git clone https://github.com/frsaghna/zeiger
cd zeiger
cargo build --release
./target/release/zeiger
# bare `zeiger` command:
ln -s "$PWD/target/release/zeiger" ~/.local/bin/zeiger
```

Dependencies are kept near-zero on purpose: the `qrcode` crate,
`libc` on Unix, and — the deliberate exception — `rustls` (ring
provider, no OpenSSL system dependency) + `rcgen` for TLS and the
self-signed certificate, because TLS must never be hand-rolled.
HTTP, WebSocket, JSON, daemonizing, uinput ioctls and token
generation are std/hand-rolled — including SHA-1 + base64 for the
WebSocket handshake, which is ~100 lines and not worth a crate.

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
| `zeiger autostart` | Start at login with a persistent token; prints bookmarkable URL + QR |
| `zeiger autostart off` | Remove the login entry (token file kept, running server untouched) |
| `zeiger --version` | Print version |
| `zeiger start --port 53321` | Use a different port (default `53320`) |
| `zeiger start --host 127.0.0.1` | Bind address (default `0.0.0.0`, LAN) |
| `zeiger start --no-qr` | Print only the URL, no QR |
| `zeiger start --no-firewall-prompt` | Never prompt about the firewall |
| `zeiger start --token <token>` | Fixed pairing token instead of random (visible in process lists; random preferred) |
| `zeiger start --persistent-token` | Reuse the stored token (created `0600` if missing) instead of random per run |
| `zeiger start --insecure-http` | Plain HTTP instead of HTTPS (debugging / ancient browsers; token + keystrokes in cleartext) |
| `zeiger start --no-mdns` | Don't answer mDNS for `zeiger.local` (on by default) |

Bare flags work too (`zeiger --port 53321`), as do `--port=53321` and
unambiguous prefixes (`--fore` for `--foreground`).

Environment: `ZEIGER_NO_FIREWALL_PROMPT=1` also skips the firewall prompt.

State lives in `~/.local/state/zeiger/` (pid, log) and
`~/.config/zeiger/state.json` (remembered firewall answer) — shared with
the Python version, so swapping binaries keeps your answer. The TLS
certificate lives in `~/.config/zeiger/tls/` on Linux,
`~/Library/Application Support/zeiger/tls/` on macOS, and
`%APPDATA%\zeiger\tls\` on Windows; delete that folder to force a fresh
cert (the phone will warn once more).

### Autostart + persistent token (opt-in)

```sh
zeiger autostart        # install login entry, print URL + QR once
zeiger autostart off    # remove login entry
```

`zeiger autostart` stores a pairing token in
`~/.config/zeiger/token` on Linux (`~/Library/Application
Support/zeiger/token` on macOS, `%APPDATA%\zeiger\token` on Windows;
file mode `0600` on Unix) and installs a login entry that runs
`zeiger start --foreground --persistent-token`: a systemd user unit
(`~/.config/systemd/user/zeiger.service`, enabled with
`systemctl --user`), a LaunchAgent
(`~/Library/LaunchAgents/com.frsaghna.zeiger.plist`), or a Startup
folder script on Windows. Scan the printed QR once and bookmark the
`zeiger.local` URL it prints — it keeps working across restarts,
logins, and networks (the name follows the machine; the LAN IP in
the QR does not). Running plain `zeiger` while a persistent-token
instance is up reprints the QR instead of erroring.

Tradeoff, plainly: the token no longer dies when zeiger stops.
Anyone who gets the URL has mouse + keyboard control until you
rotate it: delete the token file and restart zeiger (or
`zeiger autostart off` then `zeiger autostart`). `autostart off`
removes only the login entry — it keeps the token file and does not
stop a running server. Without `--persistent-token`/`autostart`,
nothing changes: random token per run.

### zeiger.local (mDNS)

While the server runs, it answers mDNS queries for `zeiger.local`
with its current LAN IP (hand-rolled responder, coexists with
avahi/Bonjour on UDP 5353; `--no-mdns` disables). So
`https://zeiger.local:53320/?t=<persistent-token>` is the
bookmark that survives moving networks — the QR still encodes the
raw LAN IP because scanning that is the most reliable path in.
No typing the name by hand: with a persistent token, the page the
QR opens has a bookmark row at the top of its SET tab — tap
`open`, then bookmark that page.

Honest caveats: cafe/campus Wi-Fi often has client isolation,
where phone and laptop can't see each other at all — no name
fixes that. Android resolves `zeiger.local` through its system
resolver (a legacy unicast querier -- the responder answers it in
plain-DNS form, no cache-flush bit); a phone-wide private-DNS
filter may still intercept `.local` lookups on some setups, in
which case the QR/IP URL still works. One zeiger
per LAN for the name to be unambiguous. The token is never put
in mDNS records (that would broadcast the credential); mDNS only
answers "where is zeiger", the token still gates every route.
The cert covers `zeiger.local`, so upgrading regenerated it once
— one extra certificate warning per device, then never again.

### Phone gestures

| Gesture | Action |
| --- | --- |
| Drag one finger | Move cursor (acceleration, no inertia) |
| Tap | Left click (forgiving, like a real trackpad: slow/drifty taps count; no drift compensation — aiming adjustments always stick in full, no snap-back) |
| Double-tap | Double click |
| Tap, then hold + drag — or press, hold, drag | Drag: text selection, window move (drag windows are tight on purpose — second touch within 250ms near the tap, or a deliberate still hold — so a forgiving tap never becomes an accidental grab) |
| Two-finger drag ↑ / ↓ / ← / → | Scroll, both axes — horizontal is real side scroll (inertia on flick). Back/forward are buttons in the MOUSE tab, not a swipe hijack |
| Two-finger tap | Right click |
| Three-finger tap | Middle click |
| Three-finger swipe ← / → / ↑ / ↓ | Desktop preset key combos — **Hyprland defaults** out of the box (`Super+Tab` / `Super+Shift+Tab` workspace, `Super+Space` launcher, `Super+S` scratchpad). These are compositor-specific: on GNOME/KDE/macOS/Windows they do something different or nothing, so pick your desktop in the SET tab (see below) |
| `left` / `right` buttons, `back` / `mid` / `forward` under them | Tap to click, hold to keep held (`back`/`forward` = mouse side buttons, `BTN_SIDE` / `BTN_EXTRA`, XBUTTON1/2 on Windows) |
| `ctrl` / `alt` / `shift` / `super` | Sticky modifier latches |
| MOUSE tab | `left`/`right` on top, `back`/`mid`/`forward` under them, sticky modifiers, navigation keys |
| KEYS tab | Shortcuts (Cmd set when the macos preset is selected), F1–F12, navigation |
| Input bar (always visible) | Tap to spawn the phone keyboard; typing streams to the PC live, Enter is a raw Enter key |
| MEDIA tab | Play/pause, tracks, volume |
| `clipboard → PC` | Send phone clipboard (or pasted text) to PC |
| `PC → clipboard` | Pull PC clipboard into the box (auto-copies to the phone when the browser allows) |
| `copy box to phone clipboard` | Write the box to the phone clipboard — async Clipboard API under HTTPS, legacy select-and-copy fallback where the browser blocks it |
| SET tab | Sensitivity, natural scrolling (vertical + independent horizontal toggle), scroll inertia, three-finger desktop preset, haptics, theme, wake lock |
| Swipe ← / → on tab content | Previous / next tab (clamps at both ends, no wrap; axis-locked, so vertical drags still scroll the content — works from the clipboard box too, tap there still edits) |

Three-finger swipe presets (SET tab → "three-finger swipes", cycles
hyprland → gnome → kde → macos → windows → none, saved on the phone). The combos are
just keystrokes — what they *do* depends on your desktop's bindings,
so if you've rebound yours, the preset names are a starting point,
not a promise:

| Preset | ← | → | ↑ | ↓ |
| --- | --- | --- | --- | --- |
| hyprland (default) | `Super+Tab` | `Super+Shift+Tab` | `Super+Space` | `Super+S` |
| gnome | `Super+PageDown` | `Super+PageUp` | `Super` (overview) | `Esc` |
| kde | `Super+Ctrl+Right` | `Super+Ctrl+Left` | `Super+W` (overview) | `Super+D` (show desktop) |
| macos | `Cmd+Tab` (switch app) | `Cmd+Shift+Tab` | `Ctrl+Up` (Mission Control) | `Ctrl+Down` (App Exposé) |
| windows | `Alt+Tab` (switch window) | `Alt+Shift+Tab` | `Win+Tab` (Task View) | `Win+D` (show desktop) |
| none | — | — | — | — (swipes off; three-finger tap still middle-clicks) |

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

- **Server**: hand-rolled HTTP/1.1 + WebSocket (RFC 6455) over
  rustls TLS on `std::net::TcpListener`, thread per connection,
  keep-alive. Routes:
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
- **Input injection**: one trait, three backends, all direct FFI/ioctls,
  no crates. Linux: a virtual device on `/dev/uinput` — works on
  Wayland (Hyprland) and X11 alike; without uinput access zeiger logs
  events instead of injecting them and says so. Windows: `SendInput`.
  macOS: CoreGraphics `CGEvent`s (mouse incl. side buttons, line-unit
  scroll both axes, ANSI keycodes + modifier flags, unicode-string
  typing, NX system-defined media keys). Super is Command and Alt is
  Option there.
- **Clipboard**: `wl-copy`/`wl-paste` on Wayland, `xclip`/`xsel` on X11,
  `pbcopy`/`pbpaste` on macOS. HTTPS makes the phone page a secure
  context, so the async Clipboard API works both ways (the browser may
  still ask permission once); the legacy select-and-copy path remains
  as fallback, and is the only path in `--insecure-http` mode.
- **Phone UI**: one self-contained page (dark OLED or light). Trackpad
  on top; below it, tabs (mouse / keys / media / clipboard / settings)
  sized to fit the mouse tab exactly, with a chat-style input bar pinned
  under the tab content. Taller tabs scroll; the split never moves.
  Held buttons/modifiers are released if the page hides.

## Security model

Read this before you run it. zeiger gives whoever holds the token full
mouse + keyboard control of your PC. Treat the QR like a key.

- **Per-run token (default).** Every start generates a random pairing
  token (OS randomness: `/dev/urandom`, `BCryptGenRandom` on Windows);
  the QR encodes `https://<lan-ip>:53320/?t=<token>`. Every route
  requires the token, compared in constant time. Stop zeiger and the
  token is dead. The one exception is opt-in: `--persistent-token` /
  `zeiger autostart` stores the token in a `0600` file so the URL
  survives restarts — convenient, and exactly as sensitive as it
  sounds. Rotate by deleting the token file and restarting.
- **LAN only.** The server binds to your local network. Use it on trusted
  Wi-Fi only. **Never port-forward it to the internet.**
- **TLS, self-signed.** Token, keystrokes and clipboard travel over
  HTTPS/WSS (TLS 1.2/1.3, rustls). The certificate is self-signed and
  generated once per machine — your phone warns once per device
  (Advanced → Proceed) and remembers it, because the same cert is
  reused every run. It covers your LAN IP, hostname and localhost, and
  regenerates automatically if your LAN IP changes or expiry nears
  (the phone warns once more then). It is an end-entity server cert,
  not a CA, so even a leaked key can't mint certs for other sites.
  Honest limit: a self-signed cert encrypts against passive sniffing;
  it does not authenticate the server to a first-time phone the way a
  public CA would — the per-run token in the QR is still the pairing
  secret, so scan the QR off your own terminal, not someone else's.
  Plain HTTP exists only behind the explicit `--insecure-http` flag,
  and zeiger refuses to fall back to it silently if cert setup fails.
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
| Windows | ✅ | ✅ `SendInput` | ✅ Win32 clipboard |
| macOS | ✅ | ✅ CoreGraphics `CGEvent` | ✅ `pbcopy`/`pbpaste` |

Release binaries are built by GitHub Actions for Linux x86_64, Windows
x86_64, and macOS arm64 + x86_64 on every `v*` tag. Typing is
layout-independent on Windows (`KEYEVENTF_UNICODE`) and macOS
(`CGEventKeyboardSetUnicodeString`), so emoji/non-ASCII text works
without a layout dance. The phone side works in any modern mobile
browser.

**macOS permission (one time):** posting synthetic events needs the
Accessibility permission, and macOS silently drops events without it.
On first run zeiger checks, asks macOS to prompt, and prints the path:
System Settings > Privacy & Security > Accessibility — enable your
terminal app (Terminal / iTerm / VS Code, whichever you ran `zeiger`
from; the permission belongs to that app), then run `zeiger` again.
Clipboard works without it. Also say Allow if macOS asks about
incoming network connections. There is no media "stop" key on Mac
keyboards, so the stop button is a no-op there.

## zeiger vs AirPad

[AirPad](https://github.com/frsaghna/airpad) is zeiger's predecessor: a
full Flutter app on both sides, with discovery, pairing screens, a
desktop GUI and persistent device identity. It works out of the box
on Windows and is the right choice if you want an app.

zeiger copies AirPad's *controls* — gestures, sticky modifiers,
shortcuts, F-keys, media keys, text streaming, settings — into a web
page, and strips everything else to a skeleton: one binary, one
command, one QR scan, nothing installed on the phone, no tray icon.
What it gives up (for now): auto-discovery, trusted-device
identity, native phone app. What it gains:
starting it takes one word, and the whole server is a few thousand
lines you can read in one sitting.

## Status / honesty box

Prototype built in one night (Python), used for real the same night,
rewritten in Rust the next morning, then given AirPad's full control
surface. What works: background daemon + QR pairing, token auth,
trackpad move/tap/double-tap/tap-hold-drag, two-finger scroll with
inertia (cursor deliberately has none), three-finger tap/swipes,
sticky modifiers, shortcuts, F-keys, media keys, text streaming
(US layout for combos; emoji/non-ASCII via Linux `Ctrl+Shift+U` entry,
which some apps ignore, and layout-independent unicode events on
Windows/macOS), clipboard both ways, phone settings, firewall
first-run prompt. Input injection on all three desktop platforms.

Stubbed or missing: auto-discovery, native
phone app, non-US keyboard layouts (key combos; typed text is
layout-independent on Windows/macOS).

## Roadmap

1. ~~TLS with a self-signed cert.~~ Landed in 0.10.0: persistent
   per-machine cert, HTTPS/WSS by default, `--insecure-http` escape
   hatch. (Cert pinning via the QR is not possible in a browser page;
   the stored cert + once-per-device warning is the browser-shaped
   version of the same idea.)
2. ~~macOS (`CoreGraphics`) injection backend.~~ Landed in 0.9.0
   (Windows `SendInput` in 0.8.0), Homebrew tap included.
3. ~~Autostart + opt-in persistent token.~~ Landed in 0.11.0:
   `zeiger autostart` (systemd user unit / LaunchAgent /
   Windows Startup) with a stored `0600` token; random-per-run stays
   the default. Remaining packaging: winget (the crates.io name
   `zeiger` is already taken, so no `cargo install zeiger`). AUR and
   Homebrew already ship.
4. ~~mDNS (`zeiger.local`).~~ Landed in 0.11.0:
   hand-rolled responder, bookmark URL survives network changes,
   QR stays the way in (scanning is the elegance; typing an IP by
   hand is worse). No skip-the-QR pairing flow.
5. Desktop-to-desktop mode: one keyboard/mouse/clipboard for laptop + PC.
6. Native phone app, if the web page ever becomes the bottleneck.

## Contributing

Issues and PRs welcome. Keep it minimal: near-zero dependencies (TLS
being the one deliberate exception), no tray GUI, no account, no
cloud. If a feature needs a heavy dependency, it probably doesn't
belong here yet. `python/zeiger.py` is the frozen
reference implementation — fixes go in the Rust code.

## License

MIT. Predecessor and inspiration: [AirPad](https://github.com/frsaghna/airpad).
