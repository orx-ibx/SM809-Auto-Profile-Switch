"""Regenerate the checked-in Windows icon and egui RGBA asset."""
from pathlib import Path
import math
import struct
import zlib

DIR = Path(__file__).resolve().parent


def segment(x, y, x1, y1, x2, y2):
    sx, sy = x2 - x1, y2 - y1
    t = max(0, min(1, ((x - x1) * sx + (y - y1) * sy) / (sx * sx + sy * sy)))
    return math.hypot(x - x1 - t * sx, y - y1 - t * sy)


def pixel(x, y):
    # Squared-off slate tile, ivory mouse shell, green profile marker.
    tile = math.hypot(max(abs(x - 32) - 23, 0), max(abs(y - 32) - 23, 0))
    if tile > 7:
        return 0, 0, 0, 0
    if tile > 5.5:
        return 61, 83, 75, 255
    shell = math.hypot(max(abs(x - 32) - 3, 0), max(abs(y - 32) - 8.5, 0))
    if 10.3 < shell < 13.7:
        return 220, 236, 230, 255
    if segment(x, y, 32, 16, 32, 26) < 1.65:
        return 220, 236, 230, 255
    if min(segment(x, y, 28, 35, 32, 39), segment(x, y, 32, 39, 39, 32)) < 1.8:
        return 106, 225, 169, 255
    return 23, 32, 30, 255


def render(size):
    scale = 4
    data = bytearray()
    for row in range(size):
        for col in range(size):
            samples = [
                pixel((col + (dx + .5) / scale) * 64 / size,
                      (row + (dy + .5) / scale) * 64 / size)
                for dx in range(scale) for dy in range(scale)
            ]
            solid = [sample for sample in samples if sample[3]]
            rgb = [round(sum(sample[i] for sample in solid) / len(solid)) for i in range(3)] if solid else [0] * 3
            data.extend((*rgb, round(255 * len(solid) / len(samples))))
    return data


def png(size, rgba):
    def chunk(kind, content):
        return struct.pack(">I", len(content)) + kind + content + struct.pack(">I", zlib.crc32(kind + content))
    payload = b"".join(b"\0" + rgba[i:i + size * 4] for i in range(0, len(rgba), size * 4))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(payload, 9)) + chunk(b"IEND", b""))


sizes = [16, 20, 24, 32, 48, 64, 128, 256]
header = struct.pack("<HHH", 0, 1, len(sizes))
images = bytearray()
for size in sizes:
    rgba = render(size)
    if size == 64:
        (DIR / "sm809.rgba").write_bytes(rgba)
        (DIR / "sm809.png").write_bytes(png(size, rgba))
    if size <= 48:
        # Uncompressed DIB entries support older shell icon loaders.
        bgra = bytes(channel for row in range(size - 1, -1, -1)
                     for col in range(size) for channel in
                     (rgba[(row * size + col) * 4 + i] for i in (2, 1, 0, 3)))
        mask = bytes(((size + 31) // 32) * 4 * size)
        encoded = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, len(bgra), 0, 0, 0, 0) + bgra + mask
    else:
        encoded = png(size, rgba)
    header += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32,
                          len(encoded), 6 + len(sizes) * 16 + len(images))
    images.extend(encoded)
(DIR / "sm809.ico").write_bytes(header + images)
