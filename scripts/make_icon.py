#!/usr/bin/env python3
"""Generate the original Aura Vintage 1999 app icon (assets/icon.png).

Pure Pillow drawing: ink-green rounded plate, brass astrolabe rings, compass
star, cream paper tabs and a vermilion centre gem. No third-party artwork.
"""
from PIL import Image, ImageDraw, ImageFilter
import math

SIZE = 1024
SS = 2
N = SIZE * SS


def s(v):
    return int(round(v * N / 1024.0))


img = Image.new("RGBA", (N, N), (0, 0, 0, 0))
d = ImageDraw.Draw(img)

# Rounded ink-green plate with a subtle warm vignette.
plate_box = [s(48), s(48), s(976), s(976)]
d.rounded_rectangle(plate_box, radius=s(190), fill=(22, 35, 31, 255))
grad = Image.new("RGBA", (N, N), (0, 0, 0, 0))
gd = ImageDraw.Draw(grad)
for y in range(s(48), s(976)):
    t = (y - s(48)) / float(s(928))
    r = int(34 * (1 - t) + 15 * t)
    g = int(54 * (1 - t) + 25 * t)
    b = int(47 * (1 - t) + 22 * t)
    gd.line([(s(48), y), (s(976), y)], fill=(r, g, b, 255))
mask = Image.new("L", (N, N), 0)
ImageDraw.Draw(mask).rounded_rectangle(plate_box, radius=s(190), fill=255)
img.paste(grad, (0, 0), mask)
d = ImageDraw.Draw(img)

# Warm lamp glows.
glow = Image.new("RGBA", (N, N), (0, 0, 0, 0))
gl = ImageDraw.Draw(glow)
gl.ellipse([s(540), s(90), s(1100), s(600)], fill=(173, 134, 71, 48))
gl.ellipse([s(-120), s(610), s(480), s(1120)], fill=(60, 110, 102, 42))
glow = glow.filter(ImageFilter.GaussianBlur(s(120)))
img = Image.alpha_composite(img, Image.composite(glow, Image.new("RGBA", (N, N), (0, 0, 0, 0)), mask))
d = ImageDraw.Draw(img)

# Brass outer frame and inner rules.
d.rounded_rectangle([s(78), s(78), s(946), s(946)], radius=s(162), outline=(210, 170, 98, 255), width=s(12))
d.rounded_rectangle([s(112), s(112), s(912), s(912)], radius=s(132), outline=(210, 170, 98, 120), width=s(4))

# Paper fibres.
import random
rng = random.Random(1999)
for _ in range(140):
    x = rng.randint(s(140), s(884))
    y = rng.randint(s(140), s(884))
    ln = rng.randint(s(4), s(16))
    d.line([(x, y), (x + ln, y + rng.choice([0, 1, -1]))], fill=(240, 225, 195, rng.randint(14, 34)), width=max(1, s(1)))

# Astrolabe rings.
cx, cy = s(512), s(512)
def ring(radius, width, color):
    r = s(radius)
    d.ellipse([cx - r, cy - r, cx + r, cy + r], outline=color, width=max(1, s(width)))

ring(304, 9, (214, 176, 104, 255))
ring(260, 4, (240, 228, 200, 125))
ring(176, 4, (240, 228, 200, 105))
ring(112, 5, (214, 176, 104, 225))

# Degree ticks.
for i in range(48):
    a = i * math.tau / 48.0
    long = i % 4 == 0
    r0 = 268 if long else 284
    r1 = 304
    col = (238, 220, 180, 220) if long else (238, 220, 180, 110)
    d.line([(cx + s(r0) * math.cos(a), cy + s(r0) * math.sin(a)),
            (cx + s(r1) * math.cos(a), cy + s(r1) * math.sin(a))],
           fill=col, width=s(5 if long else 3))

# Compass star.
for i in range(8):
    a = i * math.tau / 8.0
    long = i % 2 == 0
    r = s(238 if long else 150)
    r0 = s(30)
    p0 = (cx + r0 * math.cos(a), cy + r0 * math.sin(a))
    p1 = (cx + r * math.cos(a), cy + r * math.sin(a))
    d.line([p0, p1], fill=(222, 184, 112, 255) if long else (222, 184, 112, 170), width=s(10 if long else 6))
    if long:
        # small diamond at the four cardinal tips
        perp = a + math.pi / 2
        tip = p1
        back = (cx + s(190) * math.cos(a), cy + s(190) * math.sin(a))
        w = s(20)
        d.polygon([tip,
                   (back[0] + w * math.cos(perp), back[1] + w * math.sin(perp)),
                   (back[0] - w * math.cos(perp), back[1] - w * math.sin(perp))],
                  fill=(214, 96, 70, 235))

# Diagonal fine rays.
for i in range(8):
    a = (i + 0.5) * math.tau / 8.0
    d.line([(cx + s(46) * math.cos(a), cy + s(46) * math.sin(a)),
            (cx + s(102) * math.cos(a), cy + s(102) * math.sin(a))],
           fill=(240, 228, 200, 155), width=s(4))

# Centre medallion + vermilion gem.
ring(56, 5, (238, 220, 180, 220))
d.ellipse([cx - s(30), cy - s(30), cx + s(30), cy + s(30)], fill=(164, 58, 40, 255))
d.ellipse([cx - s(10), cy - s(12), cx + s(6), cy + s(4)], fill=(250, 214, 186, 170))

# Four small paper corner brackets.
for sx, sy in [(1, 1), (-1, 1), (1, -1), (-1, -1)]:
    x0 = cx + sx * s(350)
    y0 = cy + sy * s(350)
    d.line([(x0, y0), (x0 - sx * s(52), y0)], fill=(234, 204, 148, 235), width=s(8))
    d.line([(x0, y0), (x0, y0 - sy * s(52))], fill=(234, 204, 148, 235), width=s(8))
    d.polygon([(x0 - sx * s(22), y0 - sy * s(22)),
               (x0 - sx * s(10), y0 - sy * s(34)),
               (x0 - sx * s(34), y0 - sy * s(10))], fill=(214, 96, 70, 255))

img = img.resize((SIZE, SIZE), Image.LANCZOS)
img.save("assets/icon.png")
print("wrote assets/icon.png", img.size)
