# zeiger privacy policy

Last updated: 2027-01-02

zeiger turns your phone into a trackpad, keyboard, and clipboard for your
own PC. It is a local-network tool. It has no account, no cloud service,
no analytics, and no advertising or tracking.

## What zeiger sends, and where

When you use zeiger, your phone browser sends input events to the PC
running zeiger on the same local network. That can include:

- mouse movement, clicks, and scrolling;
- key presses and text you type on the phone;
- media-control actions; and
- clipboard text, but only when you explicitly use a clipboard action to
  send text from the phone to the PC or request the PC clipboard on the
  phone.

That data goes directly between your phone and your PC. zeiger does not
send it to the developer or to any third-party server.

By default, the connection uses HTTPS/WebSocket over TLS with a
self-signed certificate generated on your PC. If you explicitly start
zeiger with `--insecure-http`, that protection is disabled and the
pairing token, input, and clipboard text can travel in cleartext on your
local network. Do not use that mode on a network you do not trust, and do
not port-forward zeiger to the internet.

## Pairing token

By default, zeiger creates a random pairing token for each run. Anyone
who has the complete pairing URL can control the PC's mouse and keyboard
while zeiger is running, so treat the QR code and URL like a key.

Persistent-token mode and autostart are opt-in. If you enable them,
zeiger stores the token locally so the URL keeps working across restarts:
for example, `%APPDATA%\zeiger\token` on Windows,
`~/Library/Application Support/zeiger/token` on macOS, or
`~/.config/zeiger/token` on Linux. You can rotate it by deleting the token
file and restarting zeiger.

## Data stored locally

zeiger stores only the local state it needs to run, on your own devices:

- the self-signed TLS certificate and key on the PC;
- the pairing token, only if you opt in to persistent-token mode or
  autostart;
- a remembered firewall-prompt answer;
- an autostart/login entry, only if you opt in to autostart;
- process/runtime files and a local diagnostic log; and
- phone-page preferences, such as sensitivity and theme, in the phone
  browser's local storage.

If input injection is unavailable on the PC, zeiger may write the input
events it receives to its local diagnostic log instead of injecting them.
That log stays on the PC; zeiger does not upload it. Delete zeiger's local
config/state files and the phone browser's site data to remove this local
data.

zeiger also answers local mDNS queries for `zeiger.local` while it runs,
unless you start it with `--no-mdns`. The mDNS response contains the PC's
local-network address; it does not contain the pairing token, keystrokes,
or clipboard content.

## Contact

Questions or privacy concerns can be raised in the zeiger issue tracker:
https://github.com/frsaghna/zeiger/issues

If this policy changes, the updated version will be published at this
same URL.
