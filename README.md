# zeiger

> *Zeiger* (German): pointer. Also the hand of a clock — the thing that points.

Your phone as a trackpad, keyboard and clipboard for your PC — started with
one command, paired with one QR scan, no GUI and no tray icon.

```sh
zeiger
```

That prints a QR code in your terminal, backgrounds itself, and gives your
terminal back. Scan the QR with your phone (same Wi-Fi), and the phone opens
a control page: drag to move, tap to click, two fingers to scroll or
right-click, type text, and push/pull the clipboard between phone and PC.

```sh
zeiger stop     # stop the background server
zeiger status   # is it running?
zeiger start --foreground   # stay in the terminal, Ctrl+C to stop
```

## Why

[AirPad](https://github.com/frsaghna/airpad) — the predecessor — is a full
Flutter app on both sides with discovery, pairing screens and a desktop GUI.
zeiger is the opposite bet: the server is a single Python file using only the
standard library, the phone side is a web page (nothing to install), and the
whole user interface on the PC is one command and a QR code. Tray GUIs suck.

## How it works

- **Server**: Python 3 stdlib `http.server`, threaded. No dependencies.
  Optional: `qrencode` for the terminal QR (falls back to printing the URL).
- **Pairing/security**: every run generates a random pairing token; the QR
  encodes `http://<lan-ip>:53320/?t=<token>`. Every route requires the token
  (constant-time compared). The server binds to the LAN — treat it like
  AirPad: trusted Wi-Fi only, never port-forward it. There is no TLS in the
  prototype (AirPad has it; see roadmap), so the token travels in cleartext
  on your local network.
- **Input injection (Linux)**: a virtual device on `/dev/uinput`, written
  directly with stdlib `fcntl`/`struct` — works on Wayland (Hyprland) and
  X11 alike, no `ydotool`/`xdotool` needed. You need write access to
  `/dev/uinput` (usually: be in the `input` group). Without it, zeiger logs
  events instead of injecting them and says so.
- **Clipboard**: `wl-copy`/`wl-paste` on Wayland, `xclip`/`xsel` on X11,
  `pbcopy`/`pbpaste` on macOS. Note: browsers block clipboard *reads* on
  plain-HTTP pages, so "clipboard → PC" may ask you to paste into the box
  first. That is a browser rule, not a zeiger bug; HTTPS would fix it.
- **Phone UI**: one self-contained page, OLED black, touch trackpad +
  buttons + text send + clipboard bridge.

## Firewall (phone can't open the page?)

Same wall AirPad hit: a host firewall silently drops inbound LAN traffic
to a new port. Windows at least pops up "allow on Private network?" once;
Linux ufw says nothing. So zeiger asks itself — **never silently, one
explicit yes**:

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
# (The future installer will add this rule for you; Windows also shows
# its own allow dialog the first time zeiger listens.)
New-NetFirewallRule -DisplayName "zeiger" -Direction Inbound -Protocol TCP -LocalPort 53320 -Action Allow -Profile Private

# macOS: no rule to pre-open; say Allow if macOS asks about incoming
# connections for zeiger.
```

Also make sure the phone is on the same Wi-Fi (not mobile data, no
AP/client isolation on the router).

## Install (prototype)

```sh
git clone https://github.com/frsaghna/zeiger
cd zeiger
./zeiger            # or: python3 zeiger.py
```

To get a bare `zeiger` command, symlink it somewhere on your `PATH`:

```sh
ln -s "$PWD/zeiger" ~/.local/bin/zeiger
```

## Status / honesty box

Prototype built in one night. What works: background daemon + QR pairing,
token auth, trackpad move/tap/scroll, click buttons, typing (US layout),
clipboard both ways on Linux/Wayland. What is stubbed or missing:

- Windows/macOS input injection (events are logged, not injected).
- TLS / persistent device identity (AirPad has both; token is per-run here).
- Autostart on boot, native phone app, gestures beyond the basics,
  non-US keyboard layouts, media keys.
- Possible future: a Rust rewrite as a single static binary — if the
  prototype earns it.

## Roadmap

1. Autostart (`systemd --user` unit / Windows startup) + `zeiger` on PATH
   via proper packaging.
2. Persistent pairing (remember the phone, skip the QR after first scan).
3. TLS with a self-signed cert pinned by the QR code.
4. Windows (`SendInput`) and macOS (`CoreGraphics`) injection backends.
5. Desktop-to-desktop mode: one keyboard/mouse for laptop + PC.

## License

MIT. Predecessor and inspiration: [AirPad](https://github.com/frsaghna/airpad).
