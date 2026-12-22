#!/usr/bin/env python3
"""Generate the Garden demo site's painterly artwork deterministically.

Usage: python3 scripts/make_site_art.py
Outputs PNG files under site/assets/ and site/assets/plants/.
The generated images are committed to the repository, so running this is
optional; it exists so the art can be regenerated or tweaked.
"""
from __future__ import annotations

import math
import os
import random
from PIL import Image, ImageDraw, ImageFilter

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "site", "assets")
os.makedirs(os.path.join(ROOT, "plants"), exist_ok=True)
S = 2  # supersampling factor


def lerp(a, b, t):
    return tuple(int(round(a[i] + (b[i] - a[i]) * t)) for i in range(3))


def vgrad(size, top, bottom, mid=None):
    w, h = size
    img = Image.new("RGB", size, top)
    px = img.load()
    for y in range(h):
        t = y / max(1, h - 1)
        if mid is None:
            c = lerp(top, bottom, t)
        else:
            c = lerp(top, mid, t * 2) if t < 0.5 else lerp(mid, bottom, (t - 0.5) * 2)
        for x in range(w):
            px[x, y] = c
    return img


def radial_glow(img, center, radius, color, alpha=90, blur=60):
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    cx, cy = center
    d.ellipse((cx - radius, cy - radius, cx + radius, cy + radius), fill=color + (alpha,))
    layer = layer.filter(ImageFilter.GaussianBlur(blur))
    img.alpha_composite(layer) if img.mode == "RGBA" else img.paste(Image.alpha_composite(img.convert("RGBA"), layer).convert("RGB"), (0, 0))


def add_layer(base, draw_fn, blur=0.0, alpha=255):
    layer = Image.new("RGBA", base.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    draw_fn(d)
    if blur:
        layer = layer.filter(ImageFilter.GaussianBlur(blur))
    if alpha < 255:
        r, g, b, a = layer.split()
        a = a.point(lambda v: int(v * alpha / 255))
        layer = Image.merge("RGBA", (r, g, b, a))
    out = Image.alpha_composite(base.convert("RGBA"), layer)
    return out


def leaf_polygon(cx, cy, length, width, angle):
    """A pointed oval (vesica) leaf rotated by angle (radians)."""
    pts = []
    steps = 24
    ca, sa = math.cos(angle), math.sin(angle)
    for i in range(steps + 1):
        t = i / steps
        # half ellipse with pointed ends
        x = (t - 0.5) * length
        w = width * math.sin(math.pi * t) * (0.55 + 0.45 * math.sin(math.pi * t))
        pts.append((cx + x * ca - w * sa, cy + x * sa + w * ca))
    for i in range(steps, -1, -1):
        t = i / steps
        x = (t - 0.5) * length
        w = width * math.sin(math.pi * t) * (0.55 + 0.45 * math.sin(math.pi * t))
        pts.append((cx + x * ca + w * sa, cy + x * sa - w * ca))
    return pts


def finish(img, path, w, h, grain=8, seed=1):
    img = img.resize((w, h), Image.LANCZOS)
    rnd = random.Random(seed)
    px = img.load()
    for y in range(h):
        for x in range(w):
            r, g, b = px[x, y][:3]
            n = rnd.randint(-grain, grain)
            px[x, y] = (max(0, min(255, r + n)), max(0, min(255, g + n)), max(0, min(255, b + n)))
    img.save(path)


def scene_meadow():
    w, h = 1200 * S, 800 * S
    base = vgrad((w, h), (248, 236, 214), (224, 234, 218), (241, 228, 208)).convert("RGBA")
    # sun
    base = Image.alpha_composite(base, _glow_layer(base.size, (w * 0.72, h * 0.30), 190 * S, (250, 205, 150), 200, 70 * S))
    def sun(d):
        cx, cy, r = w * 0.72, h * 0.30, 92 * S
        d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=(252, 224, 180, 245))
    base = add_layer(base, sun, blur=3 * S)
    # distant hills
    def hill(d, base_y, amp, fill, seed):
        rnd = random.Random(seed)
        pts = [(0, h)]
        ph = rnd.random() * 6
        for x in range(0, w + 20, 20):
            y = base_y + math.sin(x / (w * 0.14) + ph) * amp + math.sin(x / (w * 0.05) + ph * 2) * amp * 0.35
            pts.append((x, y))
        pts.append((w, h))
        d.polygon(pts, fill=fill)
    base = add_layer(base, lambda d: hill(d, h * 0.56, 46 * S, (166, 196, 172, 255), 3), blur=3 * S)
    base = add_layer(base, lambda d: hill(d, h * 0.66, 54 * S, (116, 164, 140, 255), 7), blur=2 * S)
    base = add_layer(base, lambda d: hill(d, h * 0.78, 40 * S, (65, 118, 101, 255), 11), blur=1.5 * S)
    # foreground blades & flowers
    rnd = random.Random(5)
    def blades(d):
        for _ in range(160):
            x = rnd.random() * w
            y = h - rnd.random() * h * 0.16
            ln = (30 + rnd.random() * 70) * S
            bend = (rnd.random() - 0.5) * 40 * S
            col = rnd.choice([(44, 92, 78), (58, 110, 92), (80, 132, 108), (36, 78, 66)])
            d.line([(x, y), (x + bend * 0.5, y - ln * 0.6), (x + bend, y - ln)], fill=col + (230,), width=int(3 * S))
    base = add_layer(base, blades, blur=0.8 * S)
    def flowers(d):
        for _ in range(46):
            x = rnd.random() * w
            y = h * (0.80 + rnd.random() * 0.17)
            r = (4 + rnd.random() * 6) * S
            col = rnd.choice([(248, 238, 224), (244, 196, 146), (236, 170, 150), (250, 216, 160)])
            d.ellipse((x - r, y - r, x + r, y + r), fill=col + (240,))
    base = add_layer(base, flowers, blur=1.2 * S)
    finish(base.convert("RGB"), os.path.join(ROOT, "meadow.png"), 1200, 800, grain=7, seed=1)


def _glow_layer(size, center, radius, color, alpha, blur):
    layer = Image.new("RGBA", size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    cx, cy = center
    d.ellipse((cx - radius, cy - radius, cx + radius, cy + radius), fill=color + (alpha,))
    return layer.filter(ImageFilter.GaussianBlur(blur))


def scene_leaves():
    w, h = 1200 * S, 800 * S
    base = vgrad((w, h), (22, 58, 47), (17, 44, 37), (30, 72, 58)).convert("RGBA")
    rnd = random.Random(21)
    # soft background leaves
    def bg_leaves(d):
        for _ in range(26):
            cx = rnd.random() * w
            cy = rnd.random() * h
            ln = (200 + rnd.random() * 230) * S
            wd = ln * (0.22 + rnd.random() * 0.12)
            ang = rnd.random() * math.tau
            col = rnd.choice([(40, 92, 76), (52, 108, 90), (64, 122, 100), (34, 82, 68)])
            d.polygon(leaf_polygon(cx, cy, ln, wd, ang), fill=col + (200,))
    base = add_layer(base, bg_leaves, blur=8 * S)
    # mid leaves
    def mid_leaves(d):
        for _ in range(7):
            cx = w * (0.12 + rnd.random() * 0.76)
            cy = h * (0.14 + rnd.random() * 0.7)
            ln = (260 + rnd.random() * 160) * S
            wd = ln * (0.26 + rnd.random() * 0.08)
            ang = -0.9 + rnd.random() * 1.8
            col = rnd.choice([(96, 164, 134), (120, 184, 152), (78, 142, 116)])
            pts = leaf_polygon(cx, cy, ln, wd, ang)
            d.polygon(pts, fill=col + (235,))
            # midrib
            ca, sa = math.cos(ang), math.sin(ang)
            d.line([(cx - ln * 0.48 * ca, cy - ln * 0.48 * sa), (cx + ln * 0.48 * ca, cy + ln * 0.48 * sa)], fill=(38, 84, 68, 200), width=int(4 * S))
            for k in range(-4, 5):
                if k == 0:
                    continue
                t = k / 10.0
                bx = cx + ln * t * ca
                by = cy + ln * t * sa
                side = 1 if k % 2 == 0 else -1
                ww = wd * 0.75 * math.cos(abs(t) * 1.4)
                d.line([(bx, by), (bx - ww * sa * side + ln * 0.05 * ca, by + ww * ca * side + ln * 0.05 * sa)], fill=(38, 84, 68, 150), width=int(3 * S))
    base = add_layer(base, mid_leaves, blur=1.2 * S)
    # gold accent light
    base = add_layer(base, lambda d: d.ellipse((w * 0.66 - 140 * S, h * 0.18 - 140 * S, w * 0.66 + 140 * S, h * 0.18 + 140 * S), fill=(240, 196, 140, 80)), blur=90 * S)
    def accent(d):
        for _ in range(5):
            cx = w * (0.55 + rnd.random() * 0.3)
            cy = h * (0.2 + rnd.random() * 0.5)
            ln = (120 + rnd.random() * 90) * S
            d.polygon(leaf_polygon(cx, cy, ln, ln * 0.3, rnd.random() * math.tau), fill=(233, 184, 132, 220))
    base = add_layer(base, accent, blur=0.8 * S)
    finish(base.convert("RGB"), os.path.join(ROOT, "leaves.png"), 1200, 800, grain=6, seed=2)


def scene_pond():
    w, h = 1200 * S, 800 * S
    base = vgrad((w, h), (222, 238, 232), (78, 140, 132), (139, 190, 180)).convert("RGBA")
    base = add_layer(base, lambda d: d.ellipse((w * 0.5 - 380 * S, h * 0.22 - 240 * S, w * 0.5 + 380 * S, h * 0.22 + 240 * S), fill=(246, 244, 230, 90)), blur=100 * S)
    rnd = random.Random(33)
    # ripples
    def ripples(d):
        for _ in range(26):
            cx = rnd.random() * w
            cy = h * (0.35 + rnd.random() * 0.62)
            rw = (60 + rnd.random() * 220) * S
            rh = rw * (0.12 + rnd.random() * 0.08)
            col = (226, 242, 236, 70 + int(rnd.random() * 70))
            d.arc((cx - rw, cy - rh, cx + rw, cy + rh), 0, 180, fill=col, width=int(4 * S))
    base = add_layer(base, ripples, blur=2.5 * S)
    # lily pads
    def pads(d):
        for _ in range(12):
            cx = rnd.random() * w
            cy = h * (0.42 + rnd.random() * 0.55)
            rx = (50 + rnd.random() * 75) * S
            ry = rx * (0.42 + rnd.random() * 0.1)
            col = rnd.choice([(78, 138, 106), (98, 156, 122), (60, 116, 90), (118, 168, 132)])
            d.ellipse((cx - rx, cy - ry, cx + rx, cy + ry), fill=col + (242,))
            # notch
            ang = rnd.random() * math.tau
            d.polygon([(cx, cy), (cx + rx * 1.1 * math.cos(ang - 0.16), cy + ry * 1.1 * math.sin(ang - 0.16)), (cx + rx * 1.1 * math.cos(ang + 0.16), cy + ry * 1.1 * math.sin(ang + 0.16))], fill=(139, 190, 180, 255))
            # highlight
            d.arc((cx - rx * 0.8, cy - ry * 0.8, cx + rx * 0.8, cy + ry * 0.8), 200, 320, fill=(200, 228, 204, 150), width=int(4 * S))
    base = add_layer(base, pads, blur=0.8 * S)
    # lotus
    def lotus(d, cx, cy, size):
        for layer in range(3):
            for k in range(8):
                ang = k / 8 * math.tau + layer * 0.3
                ln = size * (1.0 - layer * 0.22)
                wd = size * 0.22
                col = [(250, 224, 224), (246, 196, 198), (240, 166, 172)][layer]
                d.polygon(leaf_polygon(cx, cy, ln, wd, ang), fill=col + (245,))
        d.ellipse((cx - size * 0.12, cy - size * 0.12, cx + size * 0.12, cy + size * 0.12), fill=(250, 214, 150, 255))
    def lotuses(d):
        for cx, cy, sz in [(w * 0.3, h * 0.66, 120 * S), (w * 0.68, h * 0.52, 96 * S), (w * 0.52, h * 0.82, 84 * S)]:
            lotus(d, cx, cy, sz)
    base = add_layer(base, lotuses, blur=0.6 * S)
    finish(base.convert("RGB"), os.path.join(ROOT, "pond.png"), 1200, 800, grain=6, seed=3)


def scene_stones():
    w, h = 1200 * S, 800 * S
    base = vgrad((w, h), (244, 232, 214), (224, 206, 182), (236, 222, 200)).convert("RGBA")
    base = add_layer(base, lambda d: d.ellipse((w * 0.2 - 300 * S, h * 0.1 - 200 * S, w * 0.2 + 300 * S, h * 0.1 + 200 * S), fill=(255, 248, 232, 130)), blur=110 * S)
    def raked(d):
        for i in range(28):
            y = h * 0.58 + i * 16 * S + math.sin(i * 0.5) * 14 * S
            d.arc((w * 0.1, y - 220 * S, w * 0.9, y + 220 * S), 10, 170, fill=(208, 190, 164, 120), width=int(5 * S))
    base = add_layer(base, raked, blur=3 * S)
    rnd = random.Random(44)
    def stone_stack(d, cx, base_y, sizes):
        y = base_y
        for i, (rx, ry) in enumerate(sizes):
            rx *= S; ry *= S
            col = [(124, 128, 120), (148, 148, 138), (110, 116, 110), (168, 160, 146)][i % 4]
            d.ellipse((cx - rx + 10 * S, y - 7 * S, cx + rx + 10 * S, y + 12 * S), fill=(120, 104, 86, 90))
            d.ellipse((cx - rx, y - ry, cx + rx, y + ry), fill=col + (255,))
            d.ellipse((cx - rx * 0.8, y - ry * 0.95, cx + rx * 0.1, y - ry * 0.05), fill=(210, 208, 196, 110))
            y -= ry * 1.72
    # Shadow pass, then stones
    base = add_layer(base, lambda d: stone_stack(d, w * 0.5, h * 0.80, [(220, 92), (160, 68), (112, 54), (74, 40)]), blur=0.8 * S)
    def grass(d):
        for _ in range(34):
            x = w * 0.5 + (rnd.random() - 0.5) * 780 * S
            y = h * 0.82 + rnd.random() * 30 * S
            ln = (40 + rnd.random() * 70) * S
            bend = (rnd.random() - 0.5) * 50 * S
            d.line([(x, y), (x + bend * 0.4, y - ln * 0.6), (x + bend, y - ln)], fill=rnd.choice([(86, 122, 96), (104, 142, 108), (70, 106, 84)]) + (230,), width=int(4 * S))
    base = add_layer(base, grass, blur=0.8 * S)
    finish(base.convert("RGB"), os.path.join(ROOT, "stones.png"), 1200, 800, grain=7, seed=4)


def plant_card_image(name, top, bottom, seed, draw_fn):
    w, h = 900 * S, 600 * S
    base = vgrad((w, h), top, bottom).convert("RGBA")
    base = add_layer(base, lambda d: draw_fn(d, w, h, random.Random(seed)), blur=0.9 * S)
    finish(base.convert("RGB"), os.path.join(ROOT, "plants", name + ".png"), 900, 600, grain=6, seed=seed)


def draw_fern(d, w, h, rnd):
    for k in range(5):
        x0 = w * (0.25 + k * 0.12)
        bend = (k - 2) * 90 * S
        top = (x0 + bend, h * 0.10 + k * 20 * S)
        col = [(64, 118, 96), (86, 140, 112), (108, 160, 128), (50, 100, 84), (76, 132, 106)][k % 5]
        d.line([(x0, h * 0.95), ((x0 + top[0]) / 2 + bend * 0.2, h * 0.5), top], fill=col + (220,), width=int(6 * S))
        for i in range(1, 16):
            t = i / 16
            px = x0 + (top[0] - x0) * t + bend * 0.2 * math.sin(math.pi * t)
            py = h * 0.95 + (top[1] - h * 0.95) * t
            ll = (120 * (1 - t) + 20) * S
            for side in (-1, 1):
                ang = -math.pi / 2 + side * (0.95 - t * 0.4)
                d.polygon(leaf_polygon(px, py, ll, ll * 0.26, ang), fill=col + (225,))


def draw_succulent(d, w, h, rnd):
    cx, cy = w * 0.5, h * 0.62
    layers = [(250 * S, 30, (58, 110, 96)), (205 * S, 20, (86, 138, 118)), (160 * S, 16, (120, 166, 140)), (112 * S, 12, (162, 196, 170)), (70 * S, 8, (206, 222, 196))]
    for li, (ln, count, col) in enumerate(layers):
        for k in range(count):
            ang = -math.pi / 2 + (k / count - 0.5) * math.tau * (0.85 if li < 3 else 0.6) + li * 0.2
            ox = cx + math.cos(ang) * 34 * S * li * 0.6
            oy = cy + math.sin(ang) * 30 * S * li * 0.5
            l = ln
            wd = l * 0.34
            d.polygon(leaf_polygon(ox + math.cos(ang) * l * 0.35, oy + math.sin(ang) * l * 0.35, l, wd, ang), fill=col + (245,))
            d.arc((ox - 2 * S, oy - 2 * S, ox + 2 * S, oy + 2 * S), 0, 360, fill=col + (200,))
    d.ellipse((cx - 30 * S, cy - 22 * S, cx + 30 * S, cy + 26 * S), fill=(226, 204, 176, 255))


def draw_moss(d, w, h, rnd):
    greens = [(36, 86, 64), (52, 106, 78), (74, 128, 92), (98, 148, 104), (122, 164, 116)]
    for cx, cy, rw, rh in [(w * 0.35, h * 0.66, 230 * S, 110 * S), (w * 0.58, h * 0.7, 200 * S, 120 * S), (w * 0.5, h * 0.58, 170 * S, 100 * S)]:
        for _ in range(170):
            a = rnd.random() * math.tau
            rr = math.sqrt(rnd.random())
            x = cx + math.cos(a) * rw * rr
            y = cy + math.sin(a) * rh * rr
            r = (12 + rnd.random() * 26) * S * (1.1 - rr * 0.5)
            d.ellipse((x - r, y - r, x + r, y + r), fill=rnd.choice(greens) + (235,))
    for _ in range(12):
        x = rnd.random() * w
        y = h * (0.38 + rnd.random() * 0.35)
        r = (5 + rnd.random() * 7) * S
        d.ellipse((x - r, y - r, x + r, y + r), fill=(224, 238, 226, 200))


def draw_maple(d, w, h, rnd):
    # branch
    d.line([(w * 0.1, h * 0.85), (w * 0.38, h * 0.55), (w * 0.6, h * 0.38), (w * 0.86, h * 0.26)], fill=(90, 62, 46, 240), width=int(14 * S))
    d.line([(w * 0.38, h * 0.55), (w * 0.58, h * 0.68), (w * 0.8, h * 0.66)], fill=(90, 62, 46, 220), width=int(8 * S))
    d.line([(w * 0.6, h * 0.38), (w * 0.56, h * 0.2)], fill=(90, 62, 46, 210), width=int(6 * S))
    cols = [(196, 88, 58), (214, 118, 66), (232, 158, 82), (168, 70, 52), (226, 134, 74)]
    for _ in range(34):
        cx = w * (0.16 + rnd.random() * 0.74)
        cy = h * (0.14 + rnd.random() * 0.6)
        sz = (38 + rnd.random() * 36) * S
        ang = rnd.random() * math.tau
        col = rnd.choice(cols)
        for k in range(5):
            a = ang + k * math.tau / 5
            d.polygon(leaf_polygon(cx + math.cos(a) * sz * 0.5, cy + math.sin(a) * sz * 0.5, sz, sz * 0.55, a), fill=col + (232,))


def draw_lavender(d, w, h, rnd):
    for k in range(11):
        x = w * (0.12 + rnd.random() * 0.76)
        top_y = h * (0.1 + rnd.random() * 0.2)
        bend = (rnd.random() - 0.5) * 70 * S
        base_x = x + bend * 0.2
        d.line([(base_x, h * 0.98), (x + bend * 0.5, h * 0.6), (x + bend, top_y + 80 * S)], fill=(96, 124, 104, 225), width=int(5 * S))
        for i in range(11):
            t = i / 10
            px = x + bend * (0.4 + 0.6 * t)
            py = h * 0.32 + (top_y + 40 * S - h * 0.32) * t
            for side in (-1, 1):
                rr = (9 + (1 - t) * 4) * S
                d.ellipse((px - rr + side * 8 * S, py - rr, px + rr + side * 8 * S, py + rr), fill=rnd.choice([(138, 112, 180), (160, 132, 200), (118, 96, 164), (178, 152, 212)]) + (235,))
        # basal leaves
        for side in (-1, 1):
            d.polygon(leaf_polygon(base_x + side * 30 * S, h * 0.9, 130 * S, 16 * S, -math.pi / 2 + side * 0.5), fill=(120, 146, 122, 220))


def draw_bamboo(d, w, h, rnd):
    greens = [(86, 134, 100), (110, 156, 116), (72, 118, 90), (132, 170, 128), (98, 142, 108)]
    for k in range(7):
        x = w * (0.1 + k * 0.13 + rnd.random() * 0.03)
        wd = (22 + rnd.random() * 14) * S
        col = rnd.choice(greens)
        d.rectangle((x - wd / 2, 0, x + wd / 2, h), fill=col + (228,))
        d.rectangle((x - wd / 2 + 4 * S, 0, x - wd / 2 + 12 * S, h), fill=(190, 214, 180, 90))
        y = 20 * S + rnd.random() * 30 * S
        while y < h:
            d.line([(x - wd / 2 - 3 * S, y), (x + wd / 2 + 3 * S, y)], fill=(54, 92, 74, 235), width=int(5 * S))
            y += (110 + rnd.random() * 50) * S
        for _ in range(4):
            ly = rnd.random() * h
            side = rnd.choice([-1, 1])
            ll = (120 + rnd.random() * 90) * S
            ang = side * (0.5 + rnd.random() * 0.5)
            d.polygon(leaf_polygon(x + side * ll * 0.35, ly, ll, ll * 0.16, ang if side > 0 else math.pi - ang), fill=rnd.choice(greens) + (232,))


def main():
    scene_meadow()
    scene_leaves()
    scene_pond()
    scene_stones()
    plant_card_image("fern", (222, 236, 222), (164, 200, 176), 11, draw_fern)
    plant_card_image("succulent", (250, 232, 214), (236, 204, 178), 12, draw_succulent)
    plant_card_image("moss", (30, 58, 48), (20, 42, 36), 13, draw_moss)
    plant_card_image("maple", (234, 228, 214), (212, 206, 190), 14, draw_maple)
    plant_card_image("lavender", (232, 224, 238), (196, 186, 218), 15, draw_lavender)
    plant_card_image("bamboo", (214, 230, 214), (158, 190, 168), 16, draw_bamboo)
    print("Wrote artwork to", os.path.normpath(ROOT))


if __name__ == "__main__":
    main()
