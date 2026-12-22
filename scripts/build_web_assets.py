#!/usr/bin/env python3
"""Generate optimized, self-hosted web assets for the Aura landing page.

Sources are the repository's own Vintage 1999 screenshots, bundled OFL fonts,
and app icon. Everything is emitted into web/assets so the deployed site has
no runtime dependency on external CDNs, fonts or images.
"""
from pathlib import Path
import shutil
from PIL import Image, ImageDraw, ImageFont
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
WEB = ROOT / "web"
IMG_OUT = WEB / "assets" / "img"
FONT_OUT = WEB / "assets" / "fonts"
ICO_OUT = WEB / "assets" / "icons"
for d in (IMG_OUT, FONT_OUT, ICO_OUT):
    d.mkdir(parents=True, exist_ok=True)

SHOTS = [
    "vintage-newtab",
    "vintage-newtab-dark",
    "vintage-focus",
    "vintage-focus-dark",
    "vintage-settings",
    "vintage-guide-dark",
    "vintage-switcher",
    "vintage-shortcuts",
    "vintage-space-popup",
    "vintage-managed-policy",
    "vintage-private",
    "vintage-error",
    "vintage-garden-notes",
    "vintage-garden-explore",
    "alt-material-sakura",
    "alt-glass-rain",
]
src_dir = ROOT / "docs" / "screenshots"
for name in SHOTS:
    src = src_dir / f"{name}.png"
    if not src.exists():
        raise SystemExit(f"missing screenshot {src}")
    im = Image.open(src).convert("RGB")
    # Keep native 1440x920 for crisp lightbox display; WebP keeps payload small.
    out = IMG_OUT / f"{name}.webp"
    im.save(out, "WEBP", quality=84, method=6)
    print(f"img {out.relative_to(ROOT)} {out.stat().st_size // 1024} KiB")

# Fonts: static OFL files -> compact WOFF2.
FONTS = [
    ("CormorantGaramond-SemiBold.ttf", "cormorant-600.woff2"),
    ("CormorantGaramond-Bold.ttf", "cormorant-700.woff2"),
    ("CormorantGaramond-MediumItalic.ttf", "cormorant-500-italic.woff2"),
    ("Cinzel-SemiBold.ttf", "cinzel-600.woff2"),
    ("Cinzel-Bold.ttf", "cinzel-700.woff2"),
    ("PlusJakartaSans-Regular.ttf", "jakarta-400.woff2"),
    ("PlusJakartaSans-Medium.ttf", "jakarta-500.woff2"),
    ("PlusJakartaSans-SemiBold.ttf", "jakarta-600.woff2"),
    ("PlusJakartaSans-Bold.ttf", "jakarta-700.woff2"),
]
font_src = ROOT / "repos" / "aui" / "assets" / "fonts"
for src_name, dst_name in FONTS:
    src = font_src / src_name
    if not src.exists():
        raise SystemExit(f"missing font {src}")
    font = TTFont(src)
    font.flavor = "woff2"
    out = FONT_OUT / dst_name
    font.save(out)
    print(f"font {out.relative_to(ROOT)} {out.stat().st_size // 1024} KiB")
for lic in ("OFL-CormorantGaramond.txt", "OFL-Cinzel.txt", "OFL-PlusJakartaSans.txt"):
    p = font_src / lic
    if p.exists():
        shutil.copyfile(p, FONT_OUT / lic)

# Icons from the generated app icon.
icon_src = Image.open(ROOT / "assets" / "icon.png").convert("RGBA")
for size, name in ((512, "icon-512.png"), (192, "icon-192.png"), (180, "apple-touch-icon.png"), (64, "icon-64.png"), (32, "favicon-32.png")):
    icon_src.resize((size, size), Image.LANCZOS).save(ICO_OUT / name)
icon_src.resize((256, 256), Image.LANCZOS).save(
    ROOT / "web" / "favicon.ico", sizes=[(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
)

# Subtle paper grain tile (original procedural texture).
import random
random.seed(1999)
tile = Image.new("RGBA", (256, 256), (0, 0, 0, 0))
td = ImageDraw.Draw(tile)
for _ in range(1100):
    x = random.randrange(256)
    y = random.randrange(256)
    a = random.randint(8, 28)
    col = (74, 60, 42, a) if random.random() < 0.7 else (255, 250, 236, a)
    if random.random() < 0.45:
        ln = random.randint(1, 7)
        td.line([(x, y), (x + ln, y)], fill=col, width=1)
    else:
        td.point((x, y), fill=col)
tile.save(IMG_OUT / "paper-grain.png")

# Social card (1200x630), composed from the app icon + bundled fonts.
W, H = 1200, 630
og = Image.new("RGB", (W, H), (19, 31, 27))
d = ImageDraw.Draw(og)
for y in range(H):
    t = y / H
    r = int(30 * (1 - t) + 14 * t)
    g = int(47 * (1 - t) + 24 * t)
    b = int(41 * (1 - t) + 21 * t)
    d.line([(0, y), (W, y)], fill=(r, g, b))
# rings
for rr in (290, 230, 170, 110):
    d.ellipse([W - 250 - rr, 120 - rr, W - 250 + rr, 120 + rr], outline=(176, 138, 78), width=2)
d.rounded_rectangle([28, 28, W - 28, H - 28], radius=16, outline=(190, 152, 88), width=3)
d.rounded_rectangle([42, 42, W - 42, H - 42], radius=10, outline=(120, 108, 80), width=1)
logo = icon_src.resize((196, 196), Image.LANCZOS)
og.paste(logo, (92, 112), logo)
corm = ImageFont.truetype(str(font_src / "CormorantGaramond-Bold.ttf"), 116)
cinzel = ImageFont.truetype(str(font_src / "Cinzel-SemiBold.ttf"), 25)
jak = ImageFont.truetype(str(font_src / "PlusJakartaSans-Medium.ttf"), 28)
d.text((320, 120), "Aura", font=corm, fill=(244, 234, 212))
d.text((324, 252), "AURA ARCHIVE · EST. 1999", font=cinzel, fill=(206, 166, 94))
d.line([(324, 305), (1080, 305)], fill=(160, 126, 72), width=2)
d.text((324, 335), "A quieter web, bound in ink & brass.", font=jak, fill=(232, 221, 197))
d.text((324, 392), "Windows x64  ·  macOS Apple Silicon (arm64)", font=cinzel, fill=(208, 168, 96))
d.ellipse([324, 462, 338, 476], fill=(180, 66, 46))
d.text((352, 457), "v0.1.0  /  Rust · AuraUI · TypeLua · Lua 5.4 sandbox", font=cinzel, fill=(170, 156, 128))
og.save(IMG_OUT / "og.png")
print("wrote web/assets/img/og.png")

# Copy license for the generated site.
lic_dst = WEB / "licenses"
lic_dst.mkdir(exist_ok=True)
for lic in ("LICENSE", "OFL-CormorantGaramond.txt", "OFL-Cinzel.txt", "OFL-PlusJakartaSans.txt"):
    p = ROOT / ("LICENSE" if lic == "LICENSE" else f"repos/aui/assets/fonts/{lic}")
    if p.exists():
        shutil.copyfile(p, lic_dst / lic)
print("web assets built")
