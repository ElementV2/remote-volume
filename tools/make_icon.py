"""Draws the Remote Volume icon (three mixer faders on a blue squircle) and writes icon.ico.

Pure Python (no Pillow): shapes are signed-distance functions, sampled 4x4 per pixel for
anti-aliasing; each size is drawn on its own, with heavier strokes below 32 px so the faders
stay crisp in the taskbar. Run: python tools/make_icon.py
"""

import struct
import sys
import zlib
from pathlib import Path

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
BLUE = (10, 132, 255)
WHITE = (255, 255, 255)
# Knob heights (0 = top, 1 = bottom of the track) for the three faders.
LEVELS = [0.68, 0.22, 0.45]


def rounded_rect(px, py, x0, y0, x1, y1, r):
    """Signed distance from (px, py) to a rounded rectangle (negative inside)."""
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    hx, hy = (x1 - x0) / 2 - r, (y1 - y0) / 2 - r
    dx, dy = abs(px - cx) - hx, abs(py - cy) - hy
    ox, oy = max(dx, 0.0), max(dy, 0.0)
    return (ox * ox + oy * oy) ** 0.5 + min(max(dx, dy), 0.0) - r


def shapes(size):
    """(sdf, colour, alpha) layers, back to front, in unit coordinates."""
    small = size <= 24
    m = 0.04 if small else 0.06  # margin around the squircle
    layers = [(lambda x, y: rounded_rect(x, y, m, m, 1 - m, 1 - m, 0.23), BLUE, 1.0)]
    xs = [0.3, 0.5, 0.7]
    top, bottom = 0.24, 0.76
    track = 0.075 if small else 0.05
    knob_w, knob_h = (0.2, 0.13) if small else (0.17, 0.09)
    for x, level in zip(xs, LEVELS):
        layers.append((
            lambda px, py, x=x: rounded_rect(px, py, x - track / 2, top, x + track / 2, bottom, track / 2),
            WHITE, 0.5 if small else 0.42,
        ))
        ky = top + (bottom - top) * level
        layers.append((
            lambda px, py, x=x, ky=ky: rounded_rect(px, py, x - knob_w / 2, ky - knob_h / 2, x + knob_w / 2, ky + knob_h / 2, knob_h / 2),
            WHITE, 1.0,
        ))
    return layers


def render(size, ss=4):
    layers = shapes(size)
    rows = []
    for j in range(size):
        row = bytearray([0])  # PNG filter: none
        for i in range(size):
            r = g = b = a = 0.0
            for sj in range(ss):
                for si in range(ss):
                    x = (i + (si + 0.5) / ss) / size
                    y = (j + (sj + 0.5) / ss) / size
                    cr = cg = cb = ca = 0.0
                    for sdf, colour, alpha in layers:
                        if sdf(x, y) <= 0:
                            # "over" compositing, premultiplied
                            cr = colour[0] * alpha + cr * (1 - alpha)
                            cg = colour[1] * alpha + cg * (1 - alpha)
                            cb = colour[2] * alpha + cb * (1 - alpha)
                            ca = alpha + ca * (1 - alpha)
                    r, g, b, a = r + cr, g + cg, b + cb, a + ca
            n = ss * ss
            a /= n
            if a > 0:
                row += bytes([round(r / n / a), round(g / n / a), round(b / n / a), round(a * 255)])
            else:
                row += bytes(4)
        rows.append(bytes(row))
    return b"".join(rows)


def png(size, raw):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def ico(images):
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries, data = b"", b""
    for size, blob in images:
        dim = 0 if size >= 256 else size
        entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(blob), offset + len(data))
        data += blob
    return header + entries + data


if __name__ == "__main__":
    root = Path(__file__).resolve().parent.parent
    images = [(s, png(s, render(s))) for s in SIZES]
    (root / "icon.ico").write_bytes(ico(images))
    preview = Path(sys.argv[1]) if len(sys.argv) > 1 else root / "icon.png"
    preview.write_bytes(dict(images)[256])
    print("icon.ico:", ", ".join(f"{s}px" for s in SIZES), "| preview:", preview)
