#!/usr/bin/env python3
"""DSIP's app icon, made from the Feryx emblem (tool/emblem.png) in pure Python so anyone can make it again:
`python3 tool/icons.py`.

The silver F on a black rounded square, for macOS (the AppIcon set), Windows (app_icon.ico), Linux
(linux/packaging/dsip.png, the installers' icon); on a full, opaque square for iOS (the AppIcon set), which rounds the
corners itself and refuses an alpha channel. Android cuts its own shape out of a larger square (the adaptive icon:
ic_launcher_foreground, and its one-colour form for themed icons), and shows a notification's icon by its alpha alone, so
that one is the F in white on nothing (ic_stat_dsip)."""

import math
import os
import struct
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
# The side, in the emblem's pixels, of the square about its middle that an icon shows. The F is 809 wide.
TILE, SMALL, SQUARE, ADAPTIVE, NOTIFY = 1100, 1000, 1180, 1900, 930


def read_png(path):
    """The rows of an 8-bit RGB PNG that is not interlaced."""
    data = open(path, "rb").read()
    at, idat = 8, b""
    while at < len(data):
        n, kind = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + n]
        if kind == b"IHDR":
            width, height, depth, colour, _, _, interlace = struct.unpack(">IIBBBBB", body)
            assert (depth, colour, interlace) == (8, 2, 0), "an 8-bit RGB PNG that is not interlaced"
        elif kind == b"IDAT":
            idat += body
        at += 12 + n
    raw, stride, rows, prev = zlib.decompress(idat), width * 3, [], bytearray(width * 3)
    for y in range(height):
        kind, row = raw[y * (stride + 1)], bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            left, up, corner = (row[i - 3], prev[i], prev[i - 3]) if i >= 3 else (0, prev[i], 0)
            if kind == 1:
                row[i] = (row[i] + left) & 255
            elif kind == 2:
                row[i] = (row[i] + up) & 255
            elif kind == 3:
                row[i] = (row[i] + (left + up) // 2) & 255
            elif kind == 4:
                p = left + up - corner
                a, b, c = abs(p - left), abs(p - up), abs(p - corner)
                row[i] = (row[i] + (left if a <= b and a <= c else up if b <= c else corner)) & 255
        rows.append(row)
        prev = row
    return width, rows


WIDTH, EMBLEM = read_png(os.path.join(HERE, "emblem.png"))


def spans(size, side):
    """For each of `size` pixels, the emblem's pixels it covers and how much of each, when it shows the `side` in the middle.
    What lies outside the emblem is left out: it is black."""
    out, start, step = [], (WIDTH - side) / 2, side / size
    for i in range(size):
        a, b = start + i * step, start + (i + 1) * step
        out.append([(k, (min(b, k + 1) - max(a, k)) / step) for k in range(max(0, math.floor(a)), min(WIDTH, math.ceil(b)))])
    return out


def emblem(size, side):
    """The middle `side` of the emblem as `size` rows of `size` (r, g, b), each the mean of what it covers."""
    across = spans(size, side)
    lines = {}

    def line(y):
        if y not in lines:
            row = EMBLEM[y]
            lines[y] = [tuple(sum(row[3 * k + c] * w for k, w in cover) for c in range(3)) for cover in across]
        return lines[y]

    out = []
    for cover in spans(size, side):
        parts = [(line(y), w) for y, w in cover]
        out.append([tuple(sum(l[x][c] * w for l, w in parts) for c in range(3)) for x in range(size)])
        for y in [y for y in lines if cover and y < cover[-1][0]]:
            del lines[y]
    return out


def tile(x, y):
    """A rounded square with a margin, as macOS lays out an app icon."""
    half, radius = 0.40, 0.13
    dx, dy = max(abs(x) - (half - radius), 0), max(abs(y) - (half - radius), 0)
    return math.hypot(dx, dy) <= radius


def cover(size, px, py, ss=4):
    """How much of a pixel lies on the tile."""
    return sum(tile((px + (i + 0.5) / ss) / size - 0.5, (py + (j + 0.5) / ss) / size - 0.5) for i in range(ss) for j in range(ss)) / (ss * ss)


def rounded(size):
    """The emblem on the tile, which is 0.8 of the icon: a little larger where there are few pixels to show it."""
    rows = []
    for y, line in enumerate(emblem(size, (SMALL if size <= 48 else TILE) / 0.8)):
        rows.append(b"\0" + b"".join(bytes([*(round(c) for c in rgb), round(255 * cover(size, x, y))]) for x, rgb in enumerate(line)))
    return png(size, b"".join(rows))


def full(size, side):
    """The emblem on the whole square."""
    return png(size, b"".join(b"\0" + bytes(round(c) for rgb in line for c in rgb) for line in emblem(size, side)), opaque=True)


def white(size, side):
    """The emblem's shape in white on nothing. The F is nowhere darker than about 90 of 255."""
    rows = []
    for line in emblem(size, side):
        rows.append(b"\0" + b"".join(bytes([255, 255, 255, round(255 * min(1, max(0, (sum(rgb) / 3 - 8) / 80)))]) for rgb in line))
    return png(size, b"".join(rows))


def png(size, raw, opaque=False):
    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", size, size, 8, 2 if opaque else 6, 0, 0, 0)  # 8-bit RGB, or RGBA
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def ico(images):
    """An ICO holding PNG images (Windows Vista and later)."""
    out = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    data = b""
    for size, image in images:
        out += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(image), offset + len(data))
        data += image
    return out + data


def main():
    app = os.path.join(HERE, "..")
    icons = {size: rounded(size) for size in (16, 32, 48, 64, 128, 256, 512, 1024)}
    mac = os.path.join(app, "macos", "Runner", "Assets.xcassets", "AppIcon.appiconset")
    for size in (16, 32, 64, 128, 256, 512, 1024):
        with open(os.path.join(mac, f"app_icon_{size}.png"), "wb") as f:
            f.write(icons[size])
    with open(os.path.join(app, "windows", "runner", "resources", "app_icon.ico"), "wb") as f:
        f.write(ico([(s, icons[s]) for s in (16, 32, 48, 64, 128, 256)]))
    linux = os.path.join(app, "linux", "packaging")
    os.makedirs(linux, exist_ok=True)
    with open(os.path.join(linux, "dsip.png"), "wb") as f:
        f.write(icons[512])
    res = os.path.join(app, "android", "app", "src", "main", "res")
    for density, scale in (("mdpi", 1), ("hdpi", 1.5), ("xhdpi", 2), ("xxhdpi", 3), ("xxxhdpi", 4)):
        # in dp: the launcher's layers are 108 (what lies within 33 of the middle always shows), a notification's icon 24
        for folder, name, image in (
            ("mipmap", "ic_launcher_foreground", full(round(108 * scale), ADAPTIVE)),
            ("mipmap", "ic_launcher_monochrome", white(round(108 * scale), ADAPTIVE)),
            ("drawable", "ic_stat_dsip", white(round(24 * scale), NOTIFY)),
        ):
            os.makedirs(os.path.join(res, f"{folder}-{density}"), exist_ok=True)
            with open(os.path.join(res, f"{folder}-{density}", f"{name}.png"), "wb") as f:
                f.write(image)
    ios = os.path.join(app, "ios", "Runner", "Assets.xcassets", "AppIcon.appiconset")
    for name in sorted(os.listdir(ios)):
        if name.startswith("Icon-App-") and name.endswith(".png"):
            # Icon-App-83.5x83.5@2x.png: 83.5 points at 2x is 167 pixels.
            points, scale = name[len("Icon-App-"):-len(".png")].split("@")
            size = round(float(points.split("x")[0]) * int(scale[:-1]))
            with open(os.path.join(ios, name), "wb") as f:
                f.write(full(size, SQUARE))


if __name__ == "__main__":
    main()
