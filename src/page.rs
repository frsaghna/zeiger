//! The phone UI: one self-contained OLED-black page, no app install.
//! Same layout and ids as the Python version; the trackpad feel got
//! three upgrades — sub-pixel accumulation (slow drags no longer lose
//! movement to rounding), a mild acceleration curve (fast flicks travel
//! further), inertia after a flick, and a haptic tick on tap.

pub const PAGE: &str = r#"<!doctype html>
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
const buzz = () => { if (navigator.vibrate) navigator.vibrate(10); };

const pad = document.getElementById("pad");
let touches = new Map(), startT = 0, moved = 0, lastScroll = null, scrollAcc = 0;
let accX = 0, accY = 0, velX = 0, velY = 0, lastMoveT = 0, inertiaId = null;
function stopInertia(){ if (inertiaId !== null) cancelAnimationFrame(inertiaId); inertiaId = null; }
function startInertia(){
  stopInertia();
  const step = () => {
    velX *= 0.94; velY *= 0.94;
    accX += velX; accY += velY;
    const ix = Math.trunc(accX), iy = Math.trunc(accY);
    accX -= ix; accY -= iy;
    if (ix || iy) post({type:"move", dx:ix, dy:iy});
    inertiaId = Math.hypot(velX, velY) > 0.4 ? requestAnimationFrame(step) : null;
  };
  inertiaId = requestAnimationFrame(step);
}
pad.addEventListener("touchstart", e => {
  e.preventDefault();
  stopInertia();
  for (const t of e.changedTouches) touches.set(t.identifier, {x:t.clientX, y:t.clientY});
  if (touches.size === 1) { startT = Date.now(); moved = 0; accX = accY = velX = velY = 0; lastMoveT = performance.now(); }
  if (touches.size === 2) { lastScroll = [...touches.values()].map(t => t.y); scrollAcc = 0; }
}, {passive:false});
pad.addEventListener("touchmove", e => {
  e.preventDefault();
  if (touches.size === 1) {
    const t = e.changedTouches[0], prev = touches.get(t.identifier);
    if (!prev) return;
    const rawX = t.clientX - prev.x, rawY = t.clientY - prev.y;
    // Acceleration: 1.6x for precise drags, up to 3.2x on fast flicks.
    const gain = 1.6 * (1 + Math.min(Math.hypot(rawX, rawY) / 48, 1));
    accX += rawX * gain; accY += rawY * gain;
    const dx = Math.trunc(accX), dy = Math.trunc(accY);
    accX -= dx; accY -= dy;
    moved += Math.abs(dx) + Math.abs(dy);
    if (dx || dy) post({type:"move", dx, dy});
    const now = performance.now(), dt = Math.max(now - lastMoveT, 1);
    velX = 0.7 * velX + 0.3 * (dx / dt * 16.7);
    velY = 0.7 * velY + 0.3 * (dy / dt * 16.7);
    lastMoveT = now;
    touches.set(t.identifier, {x:t.clientX, y:t.clientY});
  } else if (touches.size === 2) {
    for (const t of e.changedTouches) touches.set(t.identifier, {x:t.clientX, y:t.clientY});
    const ys = [...touches.values()].map(t => t.y);
    scrollAcc += (ys[0] - lastScroll[0]) / 18;
    lastScroll = ys;
    const dy = Math.trunc(scrollAcc);
    if (dy) { scrollAcc -= dy; post({type:"scroll", dx:0, dy:-dy}); moved += 10; }
  }
}, {passive:false});
pad.addEventListener("touchend", e => {
  e.preventDefault();
  const wasTwo = touches.size === 2;
  for (const t of e.changedTouches) touches.delete(t.identifier);
  if (Date.now() - startT < 250 && moved < 8) {
    post({type:"click", button: wasTwo ? "right" : "left"}); buzz();
  } else if (!wasTwo && touches.size === 0 && Math.hypot(velX, velY) > 2) {
    startInertia();
  }
}, {passive:false});

for (const [id, btn] of [["left","left"],["mid","middle"],["right","right"]])
  document.getElementById(id).onclick = () => { post({type:"click", button:btn}); buzz(); };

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
"#;
