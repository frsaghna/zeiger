//! The phone UI: one self-contained page, no app install.
//! AirPad parity in a web page: touchpad / shortcuts / media /
//! clipboard / settings tabs under a permanent trackpad
//! (all the height the bottom section doesn't need), chat-style
//! input bar pinned at the bottom,
//! sticky modifiers, double-tap,
//! tap-hold-drag, 2-finger scroll (both axes), 3-finger tap/swipes,
//! F-keys, media keys, text streaming, sensitivity / natural scroll /
//! haptics / theme / wake-lock settings (localStorage).
//! Cursor movement has NO inertia (Kaf's call); scrolling keeps it.

pub const PAGE: &str = r##"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no,interactive-widget=resizes-content">
<title>zeiger</title>
<style>
  /* Layout (Kaf's spec): trackpad on top, always; below it,
     top to bottom: tabs, tab content, and an input bar pinned
     at the very bottom outside the tab content — chat-app
     intuitive, typing never needs a mode switch. The bottom
     section is NOT half the screen: it is exactly as tall as
     the MOUSE tab needs (nav + 278px of content + input bar),
     and the trackpad takes every pixel left over. Taller tabs
     scroll inside that same 278px; the split never moves.
     OLED black, hairlines, mono: an instrument, not an app.
     No webfont: single binary on a LAN, and mono IS the brand. */
  *{box-sizing:border-box;-webkit-tap-highlight-color:transparent}
  :root{--bg:#000;--fg:#eee;--dim:#888;--card:#0d0d0d;--line:#262626;--active:#eee;--onactive:#000}
  body.light{--bg:#f4f4f4;--fg:#111;--dim:#555;--card:#fff;--line:#bbb;--active:#111;--onactive:#fff}
  body{margin:0;background:var(--bg);color:var(--fg);font-family:ui-monospace,Menlo,monospace;
       height:100dvh;display:flex;flex-direction:column;overflow:hidden}
  /* ---- top: trackpad, all leftover height ---- */
  #padWrap{flex:1 1 auto;min-height:0;position:relative;border-bottom:1px solid var(--line)}
  #pad{position:absolute;inset:0;touch-action:none;user-select:none;-webkit-user-select:none}
  #padHint{position:absolute;left:14px;bottom:10px;color:var(--dim);font-size:11px;
           line-height:1.8;pointer-events:none}
  header{position:absolute;top:0;left:0;right:0;padding:10px 14px;display:flex;
         justify-content:space-between;align-items:center;font-size:12px;color:var(--dim);
         pointer-events:none}
  header b{color:var(--fg);letter-spacing:.25em;font-size:13px}
  /* ---- bottom: tabs / content / input bar, fit-content ---- */
  #bottom{flex:0 1 auto;min-height:0;display:flex;flex-direction:column;position:relative}
  nav{display:flex;border-bottom:1px solid var(--line)}
  nav button{flex:1;padding:11px 2px;font-size:11px;letter-spacing:.12em;
             background:none;border:none;border-radius:0;color:var(--dim)}
  nav button.on{background:none;color:var(--fg);box-shadow:inset 0 -2px 0 var(--fg)}
  /* touch-action:pan-y, NOT none: tab content must scroll even
     when the finger starts on a button (Kaf's bug). The browser
     takes over vertical drags as scroll and fires pointercancel;
     taps/holds still reach the button. Only #pad is none. */
  button{background:var(--card);color:var(--fg);border:1px solid var(--line);border-radius:8px;
         padding:13px 6px;font:inherit;font-size:13px;touch-action:pan-y;user-select:none;-webkit-user-select:none}
  button:active{background:var(--line)}
  button.on{background:var(--active);color:var(--onactive)}
  /* pan-y here too: vertical drags scroll the tab content,
     horizontal drags reach the swipe-to-switch-tabs handler.
     Height is the MOUSE tab exactly, no scroll, no dead space:
     row(10+44) x3 + grid(10+44+8+44) + 10 = 278px.
     flex-shrink lets it give way (and scroll) when the phone
     keyboard eats the viewport, instead of crushing the pad. */
  .tab{display:none;flex:0 1 278px;height:278px;flex-direction:column;min-height:0;overflow-y:auto;
       padding-bottom:10px;touch-action:pan-y}
  .tab.show{display:flex}
  .row{display:flex;gap:8px;padding:10px 10px 0}
  .row button{flex:1}
  /* fixed 44px rows are what make the 278px above exact,
     whatever the phone's mono font metrics are */
  .row button,.grid button,.grid3 button,.grid6 button{height:44px;padding-top:0;padding-bottom:0}
  .grid{display:grid;grid-template-columns:repeat(4,1fr);gap:8px;padding:10px 10px 0}
  .grid3{display:grid;grid-template-columns:repeat(3,1fr);gap:8px;padding:10px 10px 0}
  .grid6{display:grid;grid-template-columns:repeat(6,1fr);gap:8px;padding:10px 10px 0}
  h3{margin:16px 10px 0;font-size:11px;letter-spacing:.15em;color:var(--dim);font-weight:normal}
  /* pan-y, not auto: the clipboard box must not eat horizontal
     drags — they belong to the swipe-to-switch-tabs handler.
     Vertical drags still scroll the box/content natively, tap
     still places the cursor and edits. */
  textarea{flex:3;background:var(--card);color:var(--fg);border:1px solid var(--line);border-radius:8px;
           padding:12px;font:inherit;font-size:14px;min-width:0;width:100%;touch-action:pan-y}
  #status{position:absolute;left:14px;right:14px;bottom:64px;font-size:11px;color:var(--dim);
          pointer-events:none;text-shadow:0 1px 0 var(--bg)}
  .set{display:flex;justify-content:space-between;align-items:center;padding:14px 10px 0;font-size:13px}
  .set button{flex:0 0 76px;padding:9px 6px}
  input[type=range]{flex:0 0 45%;padding:0}
  /* ---- input bar: pinned, outside tab content, chat-style ---- */
  #inputBar{display:flex;gap:8px;padding:8px 10px calc(8px + env(safe-area-inset-bottom));
            border-top:1px solid var(--line);background:var(--bg)}
  #text{flex:1;min-width:0;background:var(--card);color:var(--fg);border:1px solid var(--line);
        border-radius:999px;padding:12px 16px;font:inherit;font-size:15px;outline:none}
  #text:focus{border-color:var(--dim)}
  @media (max-height:480px){#padHint{display:none}}
  #sendEnter{flex:0 0 48px;border-radius:999px;background:var(--active);color:var(--onactive);
             font-size:17px;padding:0}
</style></head><body>
<div id="padWrap">
  <div id="pad"></div>
  <header><b>ZEIGER</b><span id="conn">connecting…</span></header>
  <div id="padHint">drag move · tap click · tap-hold-drag<br>two fingers scroll both axes · three tap mid</div>
</div>

<div id="bottom">
<nav>
  <button data-tab="padTab" class="on">MOUSE</button>
  <button data-tab="keysTab">KEYS</button>
  <button data-tab="mediaTab">MEDIA</button>
  <button data-tab="clipTab">CLIP</button>
  <button data-tab="setTab">SET</button>
</nav>

<section id="padTab" class="tab show">
  <div class="row">
    <button id="btnLeft">left</button><button id="btnRight">right</button>
  </div>
  <div class="row">
    <button id="btnBack">back</button><button id="btnMid">mid</button><button id="btnForward">forward</button>
  </div>
  <div class="row" id="mods">
    <button data-mod="ctrl">ctrl</button><button data-mod="alt">alt</button>
    <button data-mod="shift">shift</button><button data-mod="super">super</button>
  </div>
  <div class="grid" id="navKeys"></div>
</section>

<section id="keysTab" class="tab">
  <h3 id="shortcutsTitle">SHORTCUTS</h3>
  <div class="grid" id="shortcuts"></div>
  <h3>FUNCTION KEYS</h3>
  <div class="grid6" id="fkeys"></div>
  <h3>NAVIGATION</h3>
  <div class="grid" id="navKeys2"></div>
</section>

<section id="mediaTab" class="tab">
  <h3>MEDIA &amp; AUDIO</h3>
  <div class="grid3">
    <button data-media="prev_track">|&lt;&lt; prev</button>
    <button data-media="play_pause">&gt; / || play</button>
    <button data-media="next_track">next &gt;&gt;|</button>
    <button data-media="volume_down">vol −</button>
    <button data-media="volume_mute">mute</button>
    <button data-media="volume_up">vol +</button>
    <button data-media="stop">stop</button>
  </div>
</section>

<section id="clipTab" class="tab">
  <h3>CLIPBOARD</h3>
  <div class="row"><textarea id="clip" rows="4" placeholder="paste here to send clipboard to PC"></textarea></div>
  <div class="row">
    <button id="clipToPc">clipboard → PC</button>
    <button id="clipFromPc">PC → clipboard</button>
  </div>
  <div class="row">
    <button id="clipCopyPhone">copy box to phone clipboard</button>
  </div>
</section>

<section id="setTab" class="tab">
  <!--ZEIGER_BOOKMARK_LINK-->
  <h3>TOUCHPAD &amp; GESTURES</h3>
  <div class="set"><span>sensitivity <span id="sensVal"></span></span>
    <input type="range" id="sens" min="0.5" max="2.5" step="0.1"></div>
  <div class="set"><span>natural scrolling</span><button id="setNatural"></button></div>
  <div class="set"><span>natural horizontal scrolling<br><small style="color:var(--dim)">independent of vertical</small></span><button id="setNaturalH"></button></div>
  <div class="set"><span>scroll inertia</span><button id="setScrollInertia"></button></div>
  <div class="set"><span>three-finger swipes<br><small style="color:var(--dim)">desktop preset — hyprland is the default</small></span><button id="setThree"></button></div>
  <div class="set"><span>haptic feedback</span><button id="setHaptics"></button></div>
  <div class="set"><span>keep screen on</span><button id="setWake"></button></div>
  <div class="set"><span>light theme</span><button id="setTheme"></button></div>
  <h3>ABOUT</h3>
  <div class="set"><span id="about">zeiger</span></div>
</section>

<div id="status"></div>
<div id="inputBar">
  <!-- autocapitalize/autocorrect/spellcheck off: text streams to the PC
       as typed, so a keyboard rewrite of already-sent text would churn
       backspace-and-retype on the PC and can corrupt a terminal command -->
  <input id="text" placeholder="type to PC…" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" enterkeyhint="enter">
  <button id="sendEnter" aria-label="enter">↵</button>
</div>
</div>
<script>
const token = new URLSearchParams(location.search).get("t") || "";
/*ZEIGER_BOOKMARK_JS*/
const status = document.getElementById("status");
// Bottom status line has two owners: one-off messages (clipboard,
// errors) and transport state. Track which, so a reconnect can
// clear a stale "socket dropped" without eating a real message.
let statusIsTransport = false;
function showStatus(msg){ statusIsTransport = false; status.textContent = msg; }
function transportStatus(msg){ statusIsTransport = true; status.textContent = msg; }
const $ = id => document.getElementById(id);

// ---------- settings (AirPad SettingsScreen, web edition) ----------
const S = Object.assign(
  {sens:1.0, natural:true, naturalH:true, scrollInertia:true, three:true, threePreset:"hyprland", haptics:true, wake:false, light:false},
  // v2: the natural-scroll sign was inverted in v1, so a stored
  // toggle would preserve the old felt direction. Fresh defaults
  // (natural on) apply once; settings re-save under the new key.
  JSON.parse(localStorage.getItem("zeiger-settings-v2") || "{}"));
if (!("naturalH" in JSON.parse(localStorage.getItem("zeiger-settings-v2") || "{}")))
  S.naturalH = S.natural; // inherit vertical once; independent after
function saveS(){ localStorage.setItem("zeiger-settings-v2", JSON.stringify(S)); }
// Three-finger swipe presets. The original combos are Kaf's Hyprland
// bindings — on GNOME/KDE/Windows/macOS they do something else or
// nothing,
// so they're a named preset now, not a silent assumption. "none"
// disables swipes (three-finger tap = middle click still works).
const THREE_PRESETS = {
  hyprland: {left:"super+tab", right:"super+shift+tab", up:"super+space", down:"super+s"},
  gnome:    {left:"super+pagedown", right:"super+pageup", up:"super", down:"escape"},
  kde:      {left:"super+ctrl+right", right:"super+ctrl+left", up:"super+w", down:"super+d"},
  // macOS: "super" is Command. Cmd+Tab / Cmd+Shift+Tab switch apps,
  // Ctrl+Up Mission Control, Ctrl+Down App Exposé (macOS defaults).
  macos:    {left:"super+tab", right:"super+shift+tab", up:"ctrl+up", down:"ctrl+down"},
  // Windows: Alt+Tab / Alt+Shift+Tab switch windows, Win+Tab Task
  // View, Win+D show desktop ("super" is the Windows key).
  windows:  {left:"alt+tab", right:"alt+shift+tab", up:"super+tab", down:"super+d"},
  none:     null,
};
if (!THREE_PRESETS.hasOwnProperty(S.threePreset)) S.threePreset = "hyprland";
if (S.three === false && !JSON.parse(localStorage.getItem("zeiger-settings-v2") || "{}").threePreset)
  S.threePreset = "none"; // migrate the old on/off toggle
const buzz = () => { if (S.haptics && navigator.vibrate) navigator.vibrate(10); };

// ---------- transport: WebSocket first, HTTP fallback ----------
// AirPad feels stable because native UDP drops stale move packets
// invisibly; HTTP POST batches queue behind TCP retransmits and
// stutter. WebSocket is the upgrade that fits a browser page:
// one persistent socket, no per-batch request cost. Moves/scroll
// coalesce at rAF (~60Hz): deltas SUM into one packet per frame
// (relative moves must not lose distance), and if the socket is
// backed up the stale packet is dropped, latest wins. Clicks,
// keys, buttons are reliable: they flush pending moves first,
// then send immediately, in order. If the socket fails, events
// fall back to the old HTTP POST pump and WS retries in the
// background; ordering within each transport is preserved.
let ws = null, wsOpen = false, wsRetryMs = 500, backendName = "";
// Single source of truth for transport: header (paintConn) and
// the bottom status line both render from this, never separately.
// Kaf's anomaly: drop set bottom "socket dropped — HTTP fallback"
// and header http, reconnect set header ws but bottom stayed stale.
let transport = "connecting"; // connecting | ws | http | lost | badtoken
function setTransport(t){
  transport = t;
  wsOpen = t === "ws";
  paintConn();
  // Recovered: a transport-owned bottom message is now stale.
  if ((t === "ws" || t === "http") && statusIsTransport) {
    status.textContent = ""; statusIsTransport = false;
  }
}
function connectWs(){
  let sock;
  try {
    sock = ws = new WebSocket((location.protocol === "https:" ? "wss://" : "ws://") + location.host + "/api/ws?t=" + encodeURIComponent(token));
  } catch(e) { scheduleWsRetry(); return; }
  sock.onopen = () => { wsRetryMs = 500; setTransport("ws"); };
  sock.onmessage = e => {
    try {
      const d = JSON.parse(e.data);
      if (!d.ok) showStatus(d.error || "event failed");
    } catch(err) {}
  };
  // onerror is always followed by onclose; retry only there,
  // or we'd open two sockets.
  sock.onerror = () => { try { sock.close(); } catch(e) {} };
  sock.onclose = () => {
    const wasOpen = wsOpen;
    setTransport(backendName ? "http" : "connecting");
    if (wasOpen) transportStatus("socket dropped — HTTP fallback");
    scheduleWsRetry();
  };
}
function scheduleWsRetry(){
  setTimeout(connectWs, wsRetryMs);
  wsRetryMs = Math.min(wsRetryMs * 2, 5000);
}
function paintConn(){
  $("conn").textContent =
    transport === "badtoken" ? "bad token" :
    transport === "lost" ? "○ offline — retrying" :
    backendName ? ("● live · " + transport + " · " + backendName)
    : "connecting…";
}
connectWs();
// Heartbeat: browsers can't send WS ping frames, so a noop event
// keeps the socket (and the server's read timeout) happy.
setInterval(() => {
  if (wsOpen) ws.send(JSON.stringify({events:[{type:"noop"}]}));
}, 25000);

let queue = [], sending = false;
function sendBatch(events){
  if (wsOpen) { ws.send(JSON.stringify({events})); return; }
  queue.push(...events); pump();
}
async function pump(){
  if (sending || !queue.length) return;
  sending = true;
  const batch = queue; queue = [];
  try {
    await fetch("/api/event?t=" + encodeURIComponent(token), {
      method: "POST", headers: {"Content-Type": "application/json"},
      body: JSON.stringify({events: batch}), keepalive: true});
    if (transport === "lost") setTransport("http");
  } catch(e) {
    // A dropped batch is a dropped click. Retry once, in order
    // (flag on the NEW array: concat drops custom props, and
    // losing it retried forever, never reaching "connection lost"),
    // before anything queued after it.
    if (!batch.retried) { queue = batch.concat(queue); queue.retried = true; }
    else { setTransport("lost"); transportStatus("connection lost"); }
  }
  sending = false; pump();
}

// Moves/scroll: coalesce to one packet per animation frame.
let pendMove = null, pendScroll = null, frameScheduled = false;
function flushPending(){
  frameScheduled = false;
  const events = [];
  if (pendMove && (pendMove.dx || pendMove.dy)) events.push({type:"move", ...pendMove});
  if (pendScroll && (pendScroll.dx || pendScroll.dy)) events.push({type:"scroll", ...pendScroll});
  pendMove = pendScroll = null;
  if (!events.length) return;
  // Backed-up socket: this packet is already stale. Drop it;
  // the next frame carries fresher deltas. (Reliable events
  // never take this path.)
  if (wsOpen && ws.bufferedAmount > 65536) return;
  sendBatch(events);
}
function post(ev){
  if (ev.type === "move" || ev.type === "scroll") {
    const pend = ev.type === "move"
      ? (pendMove ??= {dx:0, dy:0}) : (pendScroll ??= {dx:0, dy:0});
    pend.dx += ev.dx; pend.dy += ev.dy;
    if (!frameScheduled) {
      frameScheduled = true;
      requestAnimationFrame(flushPending);
    }
    return;
  }
  // Reliable + ordered: pending moves land before the click/key
  // that depends on cursor position.
  flushPending();
  sendBatch([ev]);
}
async function ping(){
  try {
    const r = await fetch("/api/ping?t=" + encodeURIComponent(token));
    const d = await r.json();
    if (d.ok) {
      backendName = d.backend;
      if (!wsOpen && transport !== "http") setTransport("http"); else paintConn();
      $("about").textContent = "zeiger " + d.version + " · " + d.backend;
    } else setTransport("badtoken");
  } catch(e) { if (!wsOpen) setTransport("lost"); }
}
ping(); setInterval(ping, 5000);

// ---------- tabs ----------
const tabBtns = [...document.querySelectorAll("nav button")];
const tabSecs = [...document.querySelectorAll(".tab")];
let tabIdx = 0;
function showTab(i) {
  tabIdx = Math.max(0, Math.min(tabBtns.length - 1, i));  // clamp, no wrap
  tabBtns.forEach((x, j) => x.classList.toggle("on", j === tabIdx));
  tabSecs.forEach(t => t.classList.toggle("show", t.id === tabBtns[tabIdx].dataset.tab));
}
tabBtns.forEach((b, i) => b.onclick = () => { showTab(i); buzz(); });

// Swipe left/right on the tab CONTENT switches tabs (left =
// next, right = previous, clamps at both ends). Axis-locked
// axis-locked: horizontal-dominant locks to
// swipe, vertical-dominant is abandoned to native scroll
// (touch-action:pan-y hands it to the browser). Fires once per
// swipe at TAB_SWIPE_FIRE px, lift to re-arm. The click a
// button under the finger would otherwise get on release is
// suppressed briefly. Slider/select starts are excluded —
// those own horizontal drags. The clipboard textarea is NOT
// excluded (Kaf's bug: it ate side swipes): with
// touch-action:pan-y a horizontal drag on the box switches
// tabs, vertical still scrolls, tap still edits. A long press
// before moving means text selection, not a swipe, so a swipe
// must axis-lock quickly or it's abandoned. Pad untouched.
const TAB_SWIPE_LOCK = 18, TAB_SWIPE_FIRE = 56, TAB_SWIPE_HOLD_MS = 400;
for (const sec of tabSecs) {
  let pid = null, sx = 0, sy = 0, downAt = 0, fromText = false;
  let locked = false, fired = false, suppressUntil = 0;
  sec.addEventListener("pointerdown", e => {
    if (e.pointerType === "mouse") return;
    if (pid !== null) { pid = null; return; }  // second finger cancels
    if (e.target.closest("input,select")) return;
    pid = e.pointerId; sx = e.clientX; sy = e.clientY;
    downAt = Date.now();
    fromText = !!e.target.closest("textarea");
    locked = false; fired = false;
  });
  sec.addEventListener("pointermove", e => {
    if (e.pointerId !== pid || fired) return;
    const dx = e.clientX - sx, dy = e.clientY - sy;
    if (!locked) {
      if (Date.now() - downAt > TAB_SWIPE_HOLD_MS) {
        pid = null; return;  // held first: selection/edit, not swipe
      }
      if (Math.abs(dy) > TAB_SWIPE_LOCK && Math.abs(dy) >= Math.abs(dx)) {
        pid = null; return;  // vertical: it's a scroll
      }
      if (Math.abs(dx) > TAB_SWIPE_LOCK && Math.abs(dx) > 1.4 * Math.abs(dy)) locked = true;
      else return;
    }
    if (Math.abs(dx) >= TAB_SWIPE_FIRE) {
      fired = true;
      suppressUntil = Date.now() + 500;
      const next = tabIdx + (dx < 0 ? 1 : -1);
      if (next >= 0 && next < tabBtns.length) {
        showTab(next); buzz();
        // leaving the clipboard box: end editing so the phone
        // keyboard doesn't stay up over the next tab
        if (fromText && document.activeElement?.tagName === "TEXTAREA")
          document.activeElement.blur();
      }
    }
  });
  const end = e => { if (e.pointerId === pid) pid = null; };
  sec.addEventListener("pointerup", end);
  sec.addEventListener("pointercancel", end);
  sec.addEventListener("click", e => {
    if (Date.now() < suppressUntil) {
      suppressUntil = 0; e.preventDefault(); e.stopPropagation();
    }
  }, true);
}

// ---------- sticky modifiers (physically held via key down/up) ----------
const latched = new Set();
function releaseMods(){
  for (const m of latched) post({type:"key", key:m, state:"up"});
  latched.clear();
  document.querySelectorAll("#mods button").forEach(b => b.classList.remove("on"));
}
document.querySelectorAll("#mods button").forEach(b => b.onclick = () => {
  const m = b.dataset.mod, on = !latched.has(m);
  on ? latched.add(m) : latched.delete(m);
  b.classList.toggle("on", on);
  post({type:"key", key:m, state:on ? "down" : "up"});
  buzz();
});

// ---------- mouse buttons: tap = click, hold = held ----------
// Hold vs scroll: with touch-action:pan-y the browser may claim
// a vertical drag starting here as tab scroll and fire
// pointercancel. Sending button-down instantly would turn every
// such scroll into a stray click, so engagement waits HOLD_MS:
// release before that = plain click (down+up), still holding =
// held, move/cancel before that = scroll, nothing sent.
const BTN_HOLD_MS = 90, BTN_SLOP = 10;
for (const [id, btn] of [["btnLeft","left"],["btnRight","right"],["btnBack","back"],["btnMid","middle"],["btnForward","forward"]]) {
  const el = $(id);
  let held = false, timer = null, sx = 0, sy = 0;
  const engage = () => { timer = null; held = true;
    post({type:"button", button:btn, state:"down"}); buzz(); };
  const cancelPending = () => { if (timer !== null) { clearTimeout(timer); timer = null; } };
  el.addEventListener("pointerdown", e => {
    sx = e.clientX; sy = e.clientY; cancelPending();
    timer = setTimeout(engage, BTN_HOLD_MS);
  });
  el.addEventListener("pointermove", e => {
    if (timer !== null && Math.hypot(e.clientX - sx, e.clientY - sy) > BTN_SLOP)
      cancelPending();  // it's a scroll, not a hold
  });
  el.addEventListener("pointerup", () => {
    if (timer !== null) { cancelPending(); engage(); }  // tap = click
    if (held) { held = false; post({type:"button", button:btn, state:"up"}); }
  });
  const abort = () => { cancelPending();
    if (held) { held = false; post({type:"button", button:btn, state:"up"}); } };
  el.addEventListener("pointercancel", abort);  // browser took it as scroll
  el.addEventListener("pointerleave", abort);
}

// ---------- key grids ----------
function keyGrid(el, items){
  for (const [label, key] of items) {
    const b = document.createElement("button");
    b.textContent = label;
    b.onclick = () => { post({type:"key", key}); buzz(); };
    el.appendChild(b);
  }
}
const NAV = [["esc","esc"],["tab","tab"],["bksp","backspace"],["enter","enter"],
             ["←","left"],["↑","up"],["↓","down"],["→","right"]];
keyGrid($("navKeys"), NAV);
keyGrid($("navKeys2"), NAV.concat([["home","home"],["end","end"],["pgup","pageup"],["pgdn","pagedown"]]));
// Shortcut grid follows the desktop preset: macos gets Cmd combos
// ("super" is Command there), every other preset keeps the generic
// Ctrl set. Re-rendered when the SET preset cycles.
const SHORTCUTS_GENERIC = [
  ["ctrl+c","ctrl+c"],["ctrl+v","ctrl+v"],["ctrl+x","ctrl+x"],["ctrl+z","ctrl+z"],
  ["ctrl+a","ctrl+a"],["ctrl+s","ctrl+s"],["ctrl+f","ctrl+f"],["ctrl+w","ctrl+w"],
  ["alt+tab","alt+tab"],["alt+f4","alt+f4"],["super+d","super+d"],["ctrl+alt+t","ctrl+alt+t"]];
const SHORTCUTS_MAC = [
  ["cmd+c","super+c"],["cmd+v","super+v"],["cmd+x","super+x"],["cmd+z","super+z"],
  ["cmd+a","super+a"],["cmd+s","super+s"],["cmd+f","super+f"],["cmd+w","super+w"],
  ["cmd+tab","super+tab"],["cmd+space","super+space"],
  ["mission","ctrl+up"],["cmd+q","super+q"]];
function renderShortcuts(){
  const mac = S.threePreset === "macos";
  $("shortcuts").innerHTML = "";
  $("shortcutsTitle").textContent = mac ? "SHORTCUTS — MAC" : "SHORTCUTS";
  keyGrid($("shortcuts"), mac ? SHORTCUTS_MAC : SHORTCUTS_GENERIC);
}
renderShortcuts();
keyGrid($("fkeys"), Array.from({length:12}, (_,i) => ["f"+(i+1), "f"+(i+1)]));

// ---------- media ----------
document.querySelectorAll("[data-media]").forEach(b => b.onclick = () => {
  post({type:"media", action:b.dataset.media}); buzz();
});

// ---------- text streaming ----------
// Stream diffs the field against what was already sent. Problem:
// once the field is empty, phone-keyboard backspace deletes
// nothing locally, so no input event fires and the PC never hears
// it (Kaf's bug). Fix, three layers: (1) a zero-width sentinel
// always sits at the front while streaming, so backspace at the
// start always deletes *something* and fires input; (2)
// beforeinput deleteContentBackward/Forward at the boundary is
// captured and forwarded; (3) real keydown Backspace/Delete/
// arrows (desktop browsers, some Android keyboards) forwarded
// when the field has nothing local to act on. Layers don't
// double-fire: preventDefault in keydown/beforeinput stops the
// later events, and the sentinel path only runs when neither did.
const text = $("text");
const SENTINEL = "\u200b";
let lastStream = ""; // stream-only: typing always goes to the PC live
function streamValue() {  // field content without the sentinel
  return text.value.startsWith(SENTINEL) ? text.value.slice(1) : text.value;
}
function streamSeed() {   // (re)plant sentinel, keep streamed text
  const v = streamValue();
  text.value = SENTINEL + v; lastStream = v;
}
function streamClear() { text.value = SENTINEL; lastStream = ""; }
// Keyboard spawn is the standard one: tap the chat-style input
// field and the OS virtual keyboard opens. No button, no
// auto-spawn heuristic -- same on every platform.
streamSeed();
// Diff lastStream -> v and forward it: backspaces for the changed
// tail, then the new tail as typed text. Counted in code points
// (Array.from), NOT UTF-16 units: .length counts an emoji as 2, so
// deleting one used to send two backspaces and eat the character
// before it on the PC, and the prefix scan could split a surrogate
// pair. Code points, not grapheme clusters, because a PC terminal
// backspace deletes one code point -- a ZWJ sequence deleted whole
// on the phone needs that many backspaces to fully clear.
function streamDiff(v) {
  const next = Array.from(v), prev = Array.from(lastStream);
  let i = 0;
  while (i < Math.min(next.length, prev.length) && next[i] === prev[i]) i++;
  for (let n = prev.length - i; n > 0; n--) post({type:"key", key:"backspace"});
  if (i < next.length) post({type:"type", text:next.slice(i).join("")});
  lastStream = v;
}
text.addEventListener("input", () => {
  if (!text.value.startsWith(SENTINEL)) {
    // Sentinel eaten: backspace at the very start (field looked
    // empty), or select-all-delete. Forward the deletion(s).
    const v = text.value;
    if (v === "" || v === lastStream) {
      const n = v === "" ? Math.max(1, Array.from(lastStream).length) : 1;
      for (let k = 0; k < n; k++) post({type:"key", key:"backspace"});
      text.value = SENTINEL + (v === "" ? "" : v);
      lastStream = v === "" ? "" : v;
    } else {  // paste/autocorrect replaced the whole field
      text.value = SENTINEL + v;
      streamDiff(v);
    }
    return;
  }
  streamDiff(streamValue());
});
text.addEventListener("beforeinput", e => {
  if (e.inputType === "insertLineBreak" || e.inputType === "insertParagraph") {
    e.preventDefault(); rawEnter(); return;
  }
  const atStart = text.selectionStart <= 1 && text.selectionEnd <= 1;
  const atEnd = text.selectionStart >= text.value.length;
  if (e.inputType === "deleteContentBackward" && atStart) {
    e.preventDefault(); post({type:"key", key:"backspace"});
  } else if (e.inputType === "deleteContentForward" && atEnd) {
    e.preventDefault(); post({type:"key", key:"delete"});
  }
});
// Enter is a raw Enter key to the PC, not send/submit: streamed
// text is already there. Field resets for the next line.
function rawEnter() { post({type:"key", key:"enter"}); streamClear(); }
$("sendEnter").onclick = rawEnter;
const STREAM_KEYS = {Delete:"delete", ArrowLeft:"left", ArrowRight:"right",
  ArrowUp:"up", ArrowDown:"down", Home:"home", End:"end",
  PageUp:"pageup", PageDown:"pagedown", Escape:"esc", Tab:"tab"};
text.addEventListener("keydown", e => {
  if (e.key === "Enter") { e.preventDefault(); rawEnter(); return; }
  const atStart = text.selectionStart <= 1 && text.selectionEnd <= 1;
  const atEnd = text.selectionStart >= text.value.length;
  if (e.key === "Backspace" && atStart) {
    e.preventDefault(); post({type:"key", key:"backspace"});
  } else if (STREAM_KEYS[e.key] &&
             (streamValue() === "" || (e.key === "Delete" && atEnd))) {
    // Nothing local for the key to act on: it's for the PC.
    e.preventDefault(); post({type:"key", key:STREAM_KEYS[e.key]});
  }
});

// ---------- clipboard ----------
const clip = $("clip");
$("clipToPc").onclick = async () => {
  let value = clip.value;
  if (!value && navigator.clipboard?.readText) {
    try { value = await navigator.clipboard.readText(); } catch(e) {}
  }
  if (!value) { showStatus("paste into the box first (browser blocked clipboard read)"); return; }
  post({type:"clipboard_set", text:value});
  showStatus("sent to PC clipboard — paste there"); buzz();
};
// Writing the phone clipboard: HTTPS makes this a secure
// context, so the async Clipboard API is the primary path now
// (the browser may still ask permission once). The legacy path
// stays as fallback -- plain-HTTP mode (--insecure-http) has no
// secure context, and some browsers reject writeText anyway:
// select the text, execCommand("copy") under the user tap. A
// throwaway readonly textarea does the selecting so the real
// box doesn't grab focus (and pop the keyboard); if even that
// fails, select the box itself so a long-press copy is one step.
async function copyTextToPhone(text){
  if (navigator.clipboard?.writeText) {
    try { await navigator.clipboard.writeText(text); return true; }
    catch(e) { /* fall through to the legacy path */ }
  }
  const tmp = document.createElement("textarea");
  tmp.value = text;
  tmp.setAttribute("readonly", "");
  tmp.style.cssText = "position:fixed;top:0;left:0;opacity:0";
  document.body.appendChild(tmp);
  tmp.select();
  tmp.setSelectionRange(0, text.length);
  let ok = false;
  try { ok = document.execCommand("copy"); } catch(e) {}
  tmp.remove();
  return ok;
}
async function copyBoxToPhone(){
  if (!clip.value) { showStatus("box is empty — fetch from PC first"); return; }
  if (await copyTextToPhone(clip.value)) {
    showStatus("copied to phone clipboard — paste anywhere");
  } else {
    clip.focus(); clip.select();
    clip.setSelectionRange(0, clip.value.length);
    showStatus("browser blocked copy — text selected, long-press to copy");
  }
  buzz();
}
$("clipCopyPhone").onclick = copyBoxToPhone;
$("clipFromPc").onclick = async () => {
  const r = await fetch("/api/clipboard?t=" + encodeURIComponent(token));
  const d = await r.json();
  clip.value = d.text ?? "";
  if (!clip.value) { showStatus("PC clipboard is empty"); buzz(); return; }
  // Best effort auto-copy (the fetch may have spent the tap's
  // user activation); the button below is the reliable retry.
  if (await copyTextToPhone(clip.value))
    showStatus("copied to phone clipboard — paste anywhere");
  else
    showStatus("PC clipboard in the box — tap copy to phone");
  buzz();
};

// ---------- settings UI ----------
function toggleBtn(id, key, apply){
  const el = $(id);
  const paint = () => { el.textContent = S[key] ? "on" : "off"; el.classList.toggle("on", !!S[key]); };
  el.onclick = () => { S[key] = !S[key]; saveS(); paint(); if (apply) apply(); buzz(); };
  paint(); if (apply) apply();
}
$("sens").value = S.sens;
$("sensVal").textContent = Number(S.sens).toFixed(1) + "x";
$("sens").oninput = e => {
  S.sens = parseFloat(e.target.value);
  $("sensVal").textContent = S.sens.toFixed(1) + "x";
  saveS();
};
toggleBtn("setNatural", "natural");
toggleBtn("setNaturalH", "naturalH");
toggleBtn("setScrollInertia", "scrollInertia");
{ // preset cycler: hyprland -> gnome -> kde -> macos -> windows -> none
  const order = Object.keys(THREE_PRESETS), el = $("setThree");
  const paint = () => { el.textContent = S.threePreset;
    el.classList.toggle("on", S.threePreset !== "none"); };
  el.onclick = () => { S.threePreset = order[(order.indexOf(S.threePreset) + 1) % order.length];
    S.three = S.threePreset !== "none"; saveS(); paint(); renderShortcuts(); buzz(); };
  paint();
}
toggleBtn("setHaptics", "haptics");
let wakeLock = null;
async function applyWake(){
  try {
    if (S.wake && navigator.wakeLock) wakeLock = await navigator.wakeLock.request("screen");
    else if (wakeLock) { await wakeLock.release(); wakeLock = null; }
  } catch(e) {}
}
toggleBtn("setWake", "wake", applyWake);
toggleBtn("setTheme", "light", () => document.body.classList.toggle("light", S.light));

// ---------- touchpad gestures ----------
// Cursor: acceleration + sub-pixel, NO inertia. Scroll: inertia yes.
const pad = $("pad");
// Tap thresholds, macOS-trackpad generous: a human tap on glass is
// often 300-450ms with centroid drift, and rejecting it feels broken.
// NO drift compensation (Kaf: "try no drag compensation").
// v0.3.1-v0.3.4 undid posted moves before a tap click (whole
// move, then capped at 2 cursor px) so it landed where the
// cursor was when the finger landed; every version ate real
// aims (snap-back). Now nothing is ever undone: a drifty tap
// clicks at the drifted point, like a real trackpad, and every
// aiming adjustment sticks in full. Tap classification uses the
// MAX displacement (moved), never final displacement, so lift
// roll-back can't reclassify an aim as a tap. A slow or dwelled
// aim-sized release is just an aim — no click, adjustment sticks.
// Drag windows are deliberately NARROWER than the tap window
// (Kaf: "tap and drag time window is too wide"). A forgiving tap
// must not mean an easy accidental grab: the second touch only
// starts a drag if it lands fast (250ms) and near the first tap,
// and press-hold only grabs after a deliberate still 550ms —
// past TAP_MS, so a slow tap resolves as a tap, never a grab.
// No dead zone: a still single-finger press released at any
// duration is a click (see endGesture).
const TAP_MS = 500, TAP_SLOP = 24;
// A press that never moved more than this is a still press: it
// clicks on release at any duration (no dead zone past TAP_MS).
const STILL_SLOP = 5;
// Aim movement followed by this much stillness before lift is an
// aim-and-release, not a tap, even if the whole gesture was quick.
const AIM_DWELL_MS = 150;
// Press-hold grab requires a truly still finger. At moved <= 10,
// then <= 5, a slow tiny aim grabbed mid-aim. 3px: deliberate hold
// only, small aiming strokes cancel it.
const HOLD_STILL_SLOP = 3;
const DOUBLE_TAP_MS = 250, DOUBLE_TAP_RADIUS = 40, HOLD_MS = 550;
// A second finger down for less than this is a graze, not a
// two-finger tap; it must not turn a left click into a right click.
const GRAZE_MS = 70;
let touches = new Map(), maxFingers = 0, startT = 0, moved = 0;
let fingerDurations = [], lastAimT = 0;
let accX = 0, accY = 0;
let lastTapEnd = 0, lastTapX = 0, lastTapY = 0, dragging = false, holdTimer = null;
let scrollAccX = 0, scrollAccY = 0, scrollVelX = 0, scrollVelY = 0, lastScrollT = 0, scrollInertiaId = null;
let threeStart = null, threeFired = false;
// Two-finger drag = scroll on BOTH axes, like a real trackpad:
// horizontal is actual side scroll (REL_HWHEEL / Windows HWHEEL),
// not a back/forward hijack. Back/forward live on their own
// buttons in the MOUSE tab, like mouse side buttons. Apps that
// turn side scroll into back/forward still do; we just send the
// standard event and let the compositor/app interpret.

function stopScrollInertia(){
  if (scrollInertiaId !== null) cancelAnimationFrame(scrollInertiaId);
  scrollInertiaId = null;
}
function startScrollInertia(){
  if (!S.scrollInertia) return;
  stopScrollInertia();
  const step = () => {
    scrollVelX *= 0.95; scrollVelY *= 0.95;
    scrollAccX += scrollVelX; scrollAccY += scrollVelY;
    const dx = Math.trunc(scrollAccX), dy = Math.trunc(scrollAccY);
    scrollAccX -= dx; scrollAccY -= dy;
    if (dx || dy) post({type:"scroll", dx, dy});
    scrollInertiaId = Math.hypot(scrollVelX, scrollVelY) > 0.05
      ? requestAnimationFrame(step) : null;
  };
  scrollInertiaId = requestAnimationFrame(step);
}
function endDrag(){
  if (dragging) { dragging = false; post({type:"button", button:"left", state:"up"}); }
}
function cancelHold(){
  if (holdTimer !== null) clearTimeout(holdTimer);
  holdTimer = null;
}
function beginDrag(){
  if (dragging) return;
  dragging = true;
  post({type:"button", button:"left", state:"down"});
  buzz();
}

pad.addEventListener("touchstart", e => {
  e.preventDefault();
  // Touching the pad means done typing. The back gesture hides the
  // keyboard without blurring #text (Kaf's bug), so the field stays
  // focused and the next pad touch pops the keyboard back up.
  if (document.activeElement === text) text.blur();
  stopScrollInertia();
  if (touches.size === 0) {
    // Fresh gesture: reset per-gesture state (threeFired included —
    // leaving it set used to kill every later tap).
    maxFingers = 0; moved = 0; threeFired = false;
    startT = Date.now(); accX = accY = 0;
    fingerDurations = []; lastAimT = 0;
  }
  for (const t of e.changedTouches)
    touches.set(t.identifier, {x:t.clientX, y:t.clientY, sx:t.clientX, sy:t.clientY, t0:Date.now()});
  maxFingers = Math.max(maxFingers, touches.size);
  if (touches.size === 1 && maxFingers === 1) {
    const t = e.changedTouches[0];
    if (Date.now() - lastTapEnd < DOUBLE_TAP_MS &&
        Math.hypot(t.clientX - lastTapX, t.clientY - lastTapY) < DOUBLE_TAP_RADIUS) {
      // Tap-then-hold drag (AirPad): button goes down NOW, on the
      // second touch, so the grab point doesn't shift while moving.
      // Released without moving, down+up is just the second click.
      lastTapEnd = 0;
      beginDrag();
    } else {
      // Press-hold-drag: hold still, button grabs, then drag.
      cancelHold();
      holdTimer = setTimeout(() => {
        holdTimer = null;
        if (touches.size === 1 && moved <= HOLD_STILL_SLOP) beginDrag();
      }, HOLD_MS);
    }
  }
  if (touches.size === 2) { cancelHold(); endDrag(); }
  if (touches.size === 2) { scrollAccX = scrollAccY = scrollVelX = scrollVelY = 0; lastScrollT = performance.now(); }
  if (touches.size === 3) {
    const pts = [...touches.values()];
    threeStart = {x:pts.reduce((a,p)=>a+p.x,0)/3, y:pts.reduce((a,p)=>a+p.y,0)/3};
    threeFired = false;
  }
}, {passive:false});

pad.addEventListener("touchmove", e => {
  e.preventDefault();
  if (touches.size === 1) {
    const t = e.changedTouches[0], prev = touches.get(t.identifier);
    if (!prev) return;
    const rawX = t.clientX - prev.x, rawY = t.clientY - prev.y;
    // Acceleration: 1.6x precise, up to 3.2x on fast flicks, x sensitivity.
    const gain = 1.6 * (1 + Math.min(Math.hypot(rawX, rawY) / 48, 1)) * S.sens;
    accX += rawX * gain; accY += rawY * gain;
    const dx = Math.trunc(accX), dy = Math.trunc(accY);
    accX -= dx; accY -= dy;
    moved = Math.max(moved, Math.hypot(t.clientX - prev.sx, t.clientY - prev.sy));
    if (moved > HOLD_STILL_SLOP) lastAimT = Date.now(); // aiming, not still
    if (moved > HOLD_STILL_SLOP) cancelHold(); // it's a move, not a hold
    if (dx || dy) post({type:"move", dx, dy});
    touches.set(t.identifier, {...prev, x:t.clientX, y:t.clientY});
  } else if (touches.size === 2) {
    // Two-finger scroll, both axes. Natural (the default) = content
    // follows fingers, macOS-style: drag down, content moves down,
    // which is wheel-up (REL_WHEEL positive) on the backend; drag
    // right, content moves right, which is REL_HWHEEL negative
    // (positive hwheel scrolls right, content left). Hence the
    // opposite signs per axis. The vertical sign was once inverted,
    // so "natural" felt traditional.
    const signY = S.natural ? 1 : -1;
    const signX = S.naturalH ? 1 : -1; // horizontal axis has its own toggle
    let sumX = 0, sumY = 0, n = 0;
    for (const t of e.changedTouches) {
      const prev = touches.get(t.identifier);
      if (!prev) continue;
      sumX += t.clientX - prev.x; sumY += t.clientY - prev.y; n++;
      moved = Math.max(moved, Math.hypot(t.clientX - prev.sx, t.clientY - prev.sy));
      touches.set(t.identifier, {...prev, x:t.clientX, y:t.clientY});
    }
    if (!n) return;
    scrollAccX += -signX * (sumX / n) / 14 * S.sens;
    scrollAccY += signY * (sumY / n) / 14 * S.sens;
    const dx = Math.trunc(scrollAccX), dy = Math.trunc(scrollAccY);
    scrollAccX -= dx; scrollAccY -= dy;
    if (dx || dy) {
      post({type:"scroll", dx, dy});
      const now = performance.now(), dt = Math.max(now - lastScrollT, 1);
      scrollVelX = 0.7 * scrollVelX + 0.3 * (dx / dt * 16.7);
      scrollVelY = 0.7 * scrollVelY + 0.3 * (dy / dt * 16.7);
      lastScrollT = now;
    }
  } else if (touches.size === 3 && THREE_PRESETS[S.threePreset] && threeStart && !threeFired) {
    for (const t of e.changedTouches) {
      const prev = touches.get(t.identifier);
      if (prev) touches.set(t.identifier, {...prev, x:t.clientX, y:t.clientY});
    }
    const pts = [...touches.values()];
    const ax = pts.reduce((a,p)=>a+p.x,0)/3 - threeStart.x;
    const ay = pts.reduce((a,p)=>a+p.y,0)/3 - threeStart.y;
    if (Math.max(Math.abs(ax), Math.abs(ay)) >= 45) {
      threeFired = true; moved += 50;
      // Desktop preset combos (Hyprland by default — see
      // THREE_PRESETS; SET tab cycles hyprland/gnome/kde/macos/windows/none).
      const preset = THREE_PRESETS[S.threePreset];
      const key = Math.abs(ax) > Math.abs(ay)
        ? (ax < 0 ? preset.left : preset.right)
        : (ay < 0 ? preset.up : preset.down);
      post({type:"key", key}); buzz();
    }
  }
}, {passive:false});

function endGesture(e){
  e.preventDefault();
  for (const t of e.changedTouches) {
    const p = touches.get(t.identifier);
    if (p) fingerDurations.push(Date.now() - p.t0);
    touches.delete(t.identifier);
  }
  if (touches.size > 0) return;
  cancelHold();
  // Fingers that were only down a moment were grazes, not part of
  // the tap. If every finger was brief, it was a fast real tap.
  const solid = fingerDurations.filter(d => d >= GRAZE_MS).length;
  const fingers = solid > 0 ? Math.min(solid, maxFingers) : maxFingers;
  const quick = Date.now() - startT <= TAP_MS;
  const still = moved <= TAP_SLOP;
  // Still single-finger press (never moved > STILL_SLOP) = click at
  // ANY duration: HOLD_MS is past TAP_MS, and the gap between them
  // must not be a dead zone where a press does nothing. Aim-sized
  // movement is deliberate: it clicks only if the gesture was quick
  // with no dwell after the aim (aim-and-tap in one touch), at the
  // adjusted point. Slow or dwelled aim release = aim only, no
  // click, move sticks. Max displacement decides, not endDisp:
  // finger roll-back on lift must not turn an aim into a tap.
  // Multi-finger taps stay timed.
  const dwell = lastAimT ? Date.now() - lastAimT : 0;
  const tapLike = fingers === 1
    ? moved <= STILL_SLOP || (still && quick && dwell < AIM_DWELL_MS)
    : still && quick;
  if (dragging) {
    endDrag();
    lastTapEnd = 0;
  } else if (tapLike && !threeFired) {
    const btn = fingers === 3 ? "middle" : fingers === 2 ? "right" : "left";
    post({type:"click", button:btn, count:1}); buzz();
    if (btn === "left") {
      const t = e.changedTouches[0];
      lastTapEnd = Date.now(); lastTapX = t.clientX; lastTapY = t.clientY;
    } else lastTapEnd = 0;
  } else if (maxFingers === 2 && Math.hypot(scrollVelX, scrollVelY) > 0.15) {
    startScrollInertia();
  }
  maxFingers = 0; threeStart = null; threeFired = false;
}
pad.addEventListener("touchend", endGesture, {passive:false});
// A cancel (browser/system interrupting the touch) used to silently
// eat the tap. With touch-action:none it is rare; if the gesture was
// still tap-shaped, honour it exactly like a touchend.
pad.addEventListener("touchcancel", endGesture, {passive:false});

// Never leave a button/modifier held when the page goes away.
function releaseAll(){
  cancelHold(); endDrag(); releaseMods();
  post({type:"release_all"});
}
document.addEventListener("visibilitychange", () => {
  if (document.hidden) releaseAll();
  else applyWake();
});
window.addEventListener("pagehide", releaseAll);
</script></body></html>
"##;

/// Serve the page, optionally with the zeiger.local bookmark link.
///
/// The QR encodes the LAN IP (most reliable scan), but bookmarking
/// that page saves the IP version, which breaks on the next network.
/// So when the token is persistent and mDNS is on, the SET tab
/// offers a link to itself at zeiger.local: tap it, bookmark that.
/// Top of SET, not on the trackpad: a side feature, not core. The
/// server decides whether the snippet exists at all (random token or
/// --no-mdns: no link, no JS, nothing to lie about); the JS only
/// hides it when already on zeiger.local/localhost and builds the
/// href from the current scheme/port/token.
pub fn render(bookmark_link: bool) -> String {
    if bookmark_link {
        PAGE.replace("<!--ZEIGER_BOOKMARK_LINK-->", BOOKMARK_LINK)
            .replace("/*ZEIGER_BOOKMARK_JS*/", BOOKMARK_JS)
    } else {
        PAGE.replace("<!--ZEIGER_BOOKMARK_LINK-->", "")
            .replace("/*ZEIGER_BOOKMARK_JS*/", "")
    }
}

// A .set row at the top of the SET tab, styled like the settings
// under it. The wrapper carries `hidden` (the row itself is
// display:flex, which would override [hidden] on the link); the JS
// unhides the row only when the link would be true. Inline style on
// the link: the snippet is injected whole or not at all.
const BOOKMARK_LINK: &str = r#"<div id="bookmarkLocalRow" hidden><div class="set"><span>bookmark<br><small style="color:var(--dim)">zeiger.local — same address on every network</small></span><a id="bookmarkLocal" style="flex:0 0 76px;padding:9px 6px;text-align:center;background:var(--card);color:var(--fg);border:1px solid var(--line);border-radius:8px;font-size:13px;text-decoration:none">open ↗</a></div></div>"#;

const BOOKMARK_JS: &str = r#"// zeiger.local bookmark link (persistent token + mDNS only; the
// server omits this snippet otherwise). Already on the name, or on
// localhost where the name means nothing: stay hidden. No token in
// the URL means this page could not have loaded over HTTP anyway
// (every route 401s without it), but hide rather than link bare.
(function(){
  const host = location.hostname.toLowerCase();
  if (!token || host === "zeiger.local" || host === "localhost" ||
      host === "127.0.0.1" || host === "::1") return;
  const link = document.getElementById("bookmarkLocal");
  link.href = location.protocol + "//zeiger.local" +
    (location.port ? ":" + location.port : "") +
    "/?t=" + encodeURIComponent(token);
  document.getElementById("bookmarkLocalRow").hidden = false;
})();
"#;

#[cfg(test)]
mod tests {
    use super::render;

    #[test]
    fn bookmark_link_only_when_enabled() {
        let with = render(true);
        assert!(with.contains(r#"id="bookmarkLocal""#));
        let set = with.find(r#"id="setTab""#).unwrap();
        let link = with.find(r#"id="bookmarkLocal""#).unwrap();
        let touchpad = with.find("TOUCHPAD").unwrap();
        assert!(set < link && link < touchpad, "bookmark row tops the SET tab");
        assert!(with.contains("//zeiger.local"));
        assert!(!with.contains("ZEIGER_BOOKMARK"));
        let without = render(false);
        assert!(!without.contains("bookmarkLocal"));
        assert!(!without.contains("ZEIGER_BOOKMARK"));
    }
}
