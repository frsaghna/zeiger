#!/usr/bin/env python3
"""Programmatic zeiger demo GIF.

Faithful to the real phone UI (src/page.rs: OLED black, mono, hairlines,
trackpad on top, MOUSE tab, chat-style input bar) and the real terminal
output shape. It is an animated illustration of the flow, not a screen
recording: terminal command -> QR -> phone connects -> drag moves the
cursor -> two-finger scroll -> typing lands on the PC.
"""
import math
import os
import random

from PIL import Image, ImageDraw, ImageFont

W, H = 960, 540
FPS = 12
DURATION = 13.0
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "demo.gif")

BG = (8, 8, 8)
PANEL = (13, 13, 13)
LINE = (38, 38, 38)
FG = (238, 238, 238)
DIM = (136, 136, 136)
ACCENT = (183, 166, 232)  # lavender, used sparingly: finger + cursor trail
WHITE = (255, 255, 255)
BLACK = (0, 0, 0)

MONO = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"
MONO_B = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf"


def font(size, bold=False):
    return ImageFont.truetype(MONO_B if bold else MONO, size)


def clamp01(x):
    return max(0.0, min(1.0, x))


def ease(x):
    x = clamp01(x)
    return x * x * (3 - 2 * x)


def lerp(a, b, t):
    return a + (b - a) * t


# deterministic pseudo-QR (illustrative, like the README's block QR)
rng = random.Random(53320)
QR_N = 25
QR = [[rng.random() < 0.46 for _ in range(QR_N)] for _ in range(QR_N)]


def draw_qr(d, x, y, cell):
    d.rectangle([x - 8, y - 8, x + QR_N * cell + 8, y + QR_N * cell + 8], fill=WHITE)
    for r in range(QR_N):
        for c in range(QR_N):
            if QR[r][c]:
                d.rectangle([x + c * cell, y + r * cell,
                             x + (c + 1) * cell - 1, y + (r + 1) * cell - 1], fill=BLACK)
    for fx, fy in [(0, 0), (QR_N - 7, 0), (0, QR_N - 7)]:
        d.rectangle([x + fx * cell, y + fy * cell,
                     x + (fx + 7) * cell - 1, y + (fy + 7) * cell - 1], fill=BLACK)
        d.rectangle([x + (fx + 1) * cell, y + (fy + 1) * cell,
                     x + (fx + 6) * cell - 1, y + (fy + 6) * cell - 1], fill=WHITE)
        d.rectangle([x + (fx + 2) * cell, y + (fy + 2) * cell,
                     x + (fx + 5) * cell - 1, y + (fy + 5) * cell - 1], fill=BLACK)


def rounded(d, box, radius, **kw):
    d.rounded_rectangle(box, radius=radius, **kw)


def draw_phone(d, t, finger, scroll_phase, typed):
    # phone frame, right side
    x0, y0, x1, y1 = 640, 28, 924, 512
    rounded(d, [x0, y0, x1, y1], 26, fill=BLACK, outline=(70, 70, 70), width=2)
    ix0, iy0, ix1, iy1 = x0 + 10, y0 + 10, x1 - 10, y1 - 10
    # trackpad area (top, leftover height in the real UI)
    pad_bottom = iy0 + 218
    d.text((ix0 + 14, iy0 + 12), "Z E I G E R", font=font(13, True), fill=FG)
    connected = t >= 3.2
    status = "connected" if connected else "connecting..."
    sw = d.textlength(status, font=font(11))
    d.text((ix1 - 14 - sw, iy0 + 13), status, font=font(11),
           fill=FG if connected else DIM)
    d.text((ix0 + 14, pad_bottom - 42), "drag move · tap click", font=font(10), fill=DIM)
    d.text((ix0 + 14, pad_bottom - 26), "two fingers scroll both axes", font=font(10), fill=DIM)
    d.line([ix0, pad_bottom, ix1, pad_bottom], fill=LINE, width=1)

    # finger dot(s) on the pad
    if finger is not None:
        fx, fy, two = finger
        for dx in ([-26, 26] if two else [0]):
            cx, cy = fx + dx, fy
            d.ellipse([cx - 17, cy - 17, cx + 17, cy + 17],
                      outline=ACCENT, width=2)
            d.ellipse([cx - 4, cy - 4, cx + 4, cy + 4], fill=ACCENT)

    # tabs
    tabs = ["MOUSE", "KEYS", "MEDIA", "CLIP", "SET"]
    tw = (ix1 - ix0) / len(tabs)
    for i, name in enumerate(tabs):
        tx = ix0 + i * tw
        col = FG if i == 0 else DIM
        w = d.textlength(name, font=font(10))
        d.text((tx + (tw - w) / 2, pad_bottom + 10), name, font=font(10), fill=col)
        if i == 0:
            d.line([tx + 6, pad_bottom + 30, tx + tw - 6, pad_bottom + 30],
                   fill=FG, width=2)
    d.line([ix0, pad_bottom + 34, ix1, pad_bottom + 34], fill=LINE, width=1)

    # MOUSE tab buttons, same layout as page.rs
    rows = [["left", "right"], ["back", "mid", "forward"],
            ["ctrl", "alt", "shift", "super"]]
    by = pad_bottom + 44
    for row in rows:
        bw = (ix1 - ix0 - 20 - 8 * (len(row) - 1)) / len(row)
        for i, label in enumerate(row):
            bx = ix0 + 10 + i * (bw + 8)
            rounded(d, [bx, by, bx + bw, by + 36], 8, fill=PANEL, outline=LINE, width=1)
            w = d.textlength(label, font=font(11))
            d.text((bx + (bw - w) / 2, by + 11), label, font=font(11), fill=FG)
        by += 44

    # input bar pinned at the bottom
    bar_y = iy1 - 52
    d.line([ix0, bar_y - 8, ix1, bar_y - 8], fill=LINE, width=1)
    rounded(d, [ix0 + 10, bar_y, ix1 - 66, bar_y + 42], 21,
            fill=PANEL, outline=LINE, width=1)
    shown = typed if typed else "type to pc..."
    d.text((ix0 + 26, bar_y + 13), shown, font=font(12),
           fill=FG if typed else DIM)
    d.ellipse([ix1 - 56, bar_y, ix1 - 14, bar_y + 42], fill=FG)
    d.text((ix1 - 43, bar_y + 11), "↵", font=font(16, True), fill=BLACK)


def draw_left(d, t, cursor, scroll_off, typed):
    # terminal panel
    x0, y0, x1, y1 = 36, 28, 604, 300
    rounded(d, [x0, y0, x1, y1], 10, fill=PANEL, outline=LINE, width=1)
    for i, c in enumerate([(90, 90, 90)] * 3):
        d.ellipse([x0 + 16 + i * 20, y0 + 14, x0 + 26 + i * 20, y0 + 24], fill=c)
    d.text((x0 + 84, y0 + 12), "terminal", font=font(11), fill=DIM)

    cmd = "zeiger"
    n = int(clamp01(t / 0.9) * len(cmd)) if t < 1.2 else len(cmd)
    d.text((x0 + 24, y0 + 46), "$ " + cmd[:n], font=font(17, True), fill=FG)
    if t < 1.4 and int(t * 2) % 2 == 0:
        cx = x0 + 24 + d.textlength("$ " + cmd[:n], font=font(17, True)) + 4
        d.rectangle([cx, y0 + 46, cx + 10, y0 + 66], fill=FG)

    if t >= 1.4:
        a = ease((t - 1.4) / 0.5)
        d.text((x0 + 24, y0 + 82), "zeiger 0.11.0 — scan with your phone",
               font=font(13), fill=FG)
        d.text((x0 + 24, y0 + 104), "(same Wi-Fi):", font=font(13), fill=DIM)
        if a > 0.4:
            draw_qr(d, x0 + 24, y0 + 132, 5)
        d.text((x0 + 190, y0 + 150), "https://192.168.1.18:53320/?t=…",
               font=font(12), fill=DIM)
        d.text((x0 + 190, y0 + 182), "running in background.", font=font(12), fill=FG)
        d.text((x0 + 190, y0 + 204), "`zeiger stop` to stop", font=font(12), fill=DIM)
        if t >= 3.2:
            d.text((x0 + 190, y0 + 232), "phone connected ✓", font=font(12, True),
                   fill=ACCENT)

    # desktop / editor panel under the terminal
    ex0, ey0, ex1, ey1 = 36, 322, 604, 512
    rounded(d, [ex0, ey0, ex1, ey1], 10, fill=(10, 10, 10), outline=LINE, width=1)
    d.text((ex0 + 18, ey0 + 12), "pc", font=font(11), fill=DIM)
    lines = [
        "notes.txt",
        "",
        "the pointer stops when",
        "your finger does.",
        "",
        "scroll keeps inertia,",
        "cursor does not.",
        "",
        "clipboard both ways.",
    ]
    clip = Image.new("RGB", (ex1 - ex0 - 24, ey1 - ey0 - 44), (10, 10, 10))
    cd = ImageDraw.Draw(clip)
    for i, line in enumerate(lines):
        cd.text((6, 4 + i * 20 - scroll_off), line, font=font(13),
                fill=FG if i == 0 else DIM)
    if typed:
        cd.text((6, 4 + len(lines) * 20 - scroll_off), typed,
                font=font(13, True), fill=FG)
    return clip, (ex0 + 12, ey0 + 38), cursor


def frame(t):
    img = Image.new("RGB", (W, H), BG)
    d = ImageDraw.Draw(img)

    # --- timeline ---
    # 0.0-1.4 type command, 1.4-3.2 QR + scan, 3.2 connect
    # 4.0-7.5 drag: finger sweeps, cursor follows on the pc panel
    # 7.5-9.5 two-finger scroll, pc lines scroll
    # 9.5-12.0 typing lands on pc, 12.0-13.0 hold caption
    finger = None
    cursor = (150, 430)
    scroll_off = 0
    typed = ""
    full = "hello from my phone"

    if 4.0 <= t < 7.5:
        p = ease((t - 4.0) / 3.5)
        # finger path across the pad (pad roughly x 660-904, y 60-240)
        fx = lerp(700, 860, p)
        fy = 150 + math.sin(p * math.pi * 1.6) * 46
        finger = (fx, fy, False)
        cursor = (lerp(120, 520, p), 430 + math.sin(p * math.pi * 1.6) * 34)
    elif 7.5 <= t < 9.5:
        p = ease((t - 7.5) / 2.0)
        finger = (782, lerp(210, 110, p), True)
        cursor = (520, 396)
        scroll_off = int(54 * p)
    elif t >= 9.5:
        cursor = (520, 396)
        scroll_off = 54
        n = int(clamp01((t - 9.5) / 2.2) * len(full))
        typed = full[:n]

    clip, clip_pos, cursor = draw_left(d, t, cursor, scroll_off, typed)
    img.paste(clip, clip_pos)
    d = ImageDraw.Draw(img)

    # cursor arrow on the pc panel
    if t >= 3.2:
        cx, cy = cursor
        d.polygon([(cx, cy), (cx, cy + 20), (cx + 6, cy + 15),
                   (cx + 10, cy + 24), (cx + 14, cy + 22),
                   (cx + 10, cy + 13), (cx + 16, cy + 13)],
                  fill=WHITE, outline=BLACK)

    draw_phone(d, t, finger, scroll_off, typed)

    # phase caption, bottom-left under pc panel is tight; put top-left small
    captions = [
        (0.0, "one command"),
        (1.4, "scan the QR"),
        (3.2, "connected. no app install"),
        (4.0, "drag on the phone, cursor moves"),
        (7.5, "two fingers scroll"),
        (9.5, "typing lands on the pc"),
        (12.0, "zeiger — github.com/frsaghna/zeiger"),
    ]
    cap = ""
    for start, text in captions:
        if t >= start:
            cap = text
    # caption strip over the gap between panels, rotated is overkill; bottom bar
    d.rectangle([0, H - 26, W, H], fill=BLACK)
    d.text((36, H - 21), cap, font=font(12, True), fill=FG)
    right = "linux · windows · macos"
    d.text((W - 36 - d.textlength(right, font=font(11)), H - 20),
           right, font=font(11), fill=DIM)
    return img


def main():
    frames = []
    total = int(DURATION * FPS)
    for i in range(total):
        frames.append(frame(i / FPS))
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    frames[0].save(
        OUT,
        save_all=True,
        append_images=frames[1:],
        duration=int(1000 / FPS),
        loop=0,
        optimize=True,
    )
    print(OUT, os.path.getsize(OUT), "bytes,", len(frames), "frames")
    # stills for visual check, only when asked: make_demo.py --stills
    if "--stills" in __import__("sys").argv:
        for name, t in [("still-qr", 2.6), ("still-drag", 5.8),
                        ("still-type", 11.4)]:
            p = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                             name + ".png")
            frame(t).save(p)
            print(p)


if __name__ == "__main__":
    main()
