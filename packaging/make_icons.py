#!/usr/bin/env python3
"""Generate Bowser's application icons (PNG) with Pillow.

The mark is deliberately simple: a near-black rounded tile with the amber
outline and accent colour of Bowser's default "carbon" palette and a
monospace "B" followed by a block cursor. Run from the repository root:
    python3 packaging/make_icons.py
Outputs packaging/icons/bowser-{64,128,256}.png.
"""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / 'packaging' / 'icons'
BG = (11, 11, 11, 255)
AMBER = (227, 176, 90, 255)
PANEL = (16, 16, 16, 255)
FONT_CANDIDATES = [
    '/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf',
    '/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf',
    '/usr/share/fonts/truetype/liberation/LiberationMono-Bold.ttf',
]


def render(size):
    scale = 4  # draw large, downscale for smooth edges
    n = size * scale
    im = Image.new('RGBA', (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    pad = int(n * 0.06)
    radius = int(n * 0.18)
    width = max(2, int(n * 0.045))
    d.rounded_rectangle((pad, pad, n - pad - 1, n - pad - 1), radius=radius, fill=BG)
    d.rounded_rectangle((pad, pad, n - pad - 1, n - pad - 1), radius=radius, outline=AMBER, width=width)
    # a thin panel strip at the top, like the terminal title bar
    strip = int(n * 0.20)
    d.rounded_rectangle((pad + width, pad + width, n - pad - width - 1, strip + pad), radius=int(radius * 0.55), fill=PANEL)
    for i in range(3):
        cx = pad + width + int(n * (0.075 + i * 0.07))
        cy = pad + width + (strip - width) // 2
        r = max(2, int(n * 0.018))
        d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=AMBER if i == 0 else (120, 94, 48, 255))
    font = None
    for path in FONT_CANDIDATES:
        if Path(path).exists():
            font = ImageFont.truetype(path, int(n * 0.50))
            break
    if font is None:
        font = ImageFont.load_default()
    text = 'B'
    box = d.textbbox((0, 0), text, font=font)
    tw, th = box[2] - box[0], box[3] - box[1]
    cursor_w = int(n * 0.085)
    cursor_h = int(n * 0.075)
    gap = int(n * 0.035)
    total_w = tw + gap + cursor_w
    x = (n - total_w) // 2 - box[0]
    y = strip + (n - strip - pad) // 2 - th // 2 - box[1] + int(n * 0.01)
    d.text((x, y), text, font=font, fill=AMBER)
    cx0 = x + box[0] + tw + gap
    cy0 = y + box[1] + th - cursor_h
    d.rectangle((cx0, cy0, cx0 + cursor_w, cy0 + cursor_h), fill=AMBER)
    return im.resize((size, size), Image.LANCZOS)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for size in (64, 128, 256):
        render(size).save(OUT / ('bowser-%d.png' % size), optimize=True)
        print('wrote', OUT / ('bowser-%d.png' % size))


if __name__ == '__main__':
    main()
