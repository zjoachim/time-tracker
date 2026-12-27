#!/usr/bin/env python3
"""Regenerate assets/time-tracker.ico (and a 256px preview PNG).

Zero third-party dependencies: Python stdlib only (struct, zlib, subprocess).

Pipeline
--------
1. Compile tools/icon_render.rs, which includes the real ../src/iconart.rs and
   prints icon_rgba(size) frames for every size below.
2. Pack the frames as a Windows .ico:
     * 16..128 px  -> classic 32bpp bottom-up BGRA DIB + 1bpp AND mask
                      (works with every Windows icon loader, including old ones)
     * 256 px      -> PNG-compressed RGBA entry (deflate level 9, stored as
                      required by the ICO format for a 256 px image)
3. Write assets/time-tracker.ico and assets/time-tracker.png (256 px preview).

Run from anywhere:
    python v4/tools/gen_icon.py
"""

from __future__ import annotations

import os
import shutil
import struct
import subprocess
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SIZES = (16, 20, 24, 32, 48, 64, 128, 256)  # keep in sync with tools/icon_render.rs
PNG_SIZES = frozenset({256})
MAGIC = b"TTIRAW1\0"
ICO_PATH = ROOT / "assets" / "time-tracker.ico"
PREVIEW_PATH = ROOT / "assets" / "time-tracker.png"
BUILD_DIR = ROOT / "target" / "icon-gen"


# --------------------------------------------------------------------------- #
# 1. Render frames with the program's own Rust renderer
# --------------------------------------------------------------------------- #
def render_frames() -> dict[int, bytes]:
    rustc = os.environ.get("RUSTC") or shutil.which("rustc")
    if not rustc:
        sys.exit("error: rustc not found (put it on PATH or set RUSTC)")

    BUILD_DIR.mkdir(parents=True, exist_ok=True)
    exe = BUILD_DIR / "icon_render.exe"
    src = ROOT / "tools" / "icon_render.rs"
    subprocess.run(
        [rustc, "--edition=2024", "-O", str(src), "-o", str(exe)],
        check=True,
    )
    raw = subprocess.run([str(exe)], check=True, stdout=subprocess.PIPE).stdout

    if raw[: len(MAGIC)] != MAGIC:
        sys.exit("error: bad frame container magic from icon_render.exe")
    (count,) = struct.unpack_from("<I", raw, len(MAGIC))
    pos = len(MAGIC) + 4
    frames: dict[int, bytes] = {}
    for _ in range(count):
        size, byte_len = struct.unpack_from("<II", raw, pos)
        pos += 8
        rgba = raw[pos : pos + byte_len]
        pos += byte_len
        if len(rgba) != byte_len or byte_len != size * size * 4:
            sys.exit(f"error: truncated/sized frame for {size}px")
        frames[size] = rgba
    if pos != len(raw):
        sys.exit("error: trailing bytes in frame container")
    missing = [s for s in SIZES if s not in frames]
    if missing or set(frames) != set(SIZES):
        sys.exit(f"error: frame sizes mismatch: got {sorted(frames)}, missing {missing}")
    return frames


# --------------------------------------------------------------------------- #
# 2. Encoders
# --------------------------------------------------------------------------- #
def png_bytes(size: int, rgba: bytes) -> bytes:
    """Straight-alpha RGBA8 PNG, filter 0 on every row, deflate level 9."""
    stride = size * 4
    raw = bytearray()
    for y in range(size):
        raw.append(0)  # filter type None
        raw += rgba[y * stride : (y + 1) * stride]

    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag)
        crc = zlib.crc32(data, crc) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)  # RGBA8, no interlace
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )


def dib_entry(size: int, rgba: bytes) -> bytes:
    """Classic icon DIB: BITMAPINFOHEADER + bottom-up 32bpp BGRA XOR + AND mask."""
    stride = size * 4
    and_stride = ((size + 31) // 32) * 4
    xor = bytearray(size * stride)
    and_mask = bytearray(size * and_stride)

    for y in range(size):
        dst_y = size - 1 - y  # DIB rows are stored bottom-up
        src_row = rgba[y * stride : (y + 1) * stride]
        xor_row = memoryview(xor)[dst_y * stride : (dst_y + 1) * stride]
        mask_base = dst_y * and_stride
        for x in range(size):
            r, g, b, a = src_row[x * 4 : x * 4 + 4]
            xor_row[x * 4 : x * 4 + 4] = bytes((b, g, r, a))  # RGBA -> BGRA
            if a == 0:  # AND bit 1 = transparent on pre-alpha icon renderers
                and_mask[mask_base + (x >> 3)] |= 0x80 >> (x & 7)

    header = struct.pack(
        "<IiiHHIIiiII",
        40,              # biSize
        size,            # biWidth
        size * 2,        # biHeight = XOR + AND halves
        1,               # biPlanes
        32,              # biBitCount
        0,               # BI_RGB
        len(xor),        # biSizeImage (colour data)
        0,               # biXPelsPerMeter
        0,               # biYPelsPerMeter
        0,               # biClrUsed
        0,               # biClrImportant
    )
    return header + bytes(xor) + bytes(and_mask)


def build_ico(frames: dict[int, bytes]) -> bytes:
    payloads: list[tuple[int, bytes]] = []
    for size in SIZES:
        if size in PNG_SIZES:
            payloads.append((size, png_bytes(size, frames[size])))
        else:
            payloads.append((size, dib_entry(size, frames[size])))

    offset = 6 + 16 * len(payloads)
    entries = bytearray()
    blob = bytearray()
    for size, data in payloads:
        dim = 0 if size >= 256 else size  # 0 means 256 in an ICONDIRENTRY
        entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset)
        blob += data
        offset += len(data)
    return struct.pack("<HHH", 0, 1, len(payloads)) + bytes(entries) + bytes(blob)


# --------------------------------------------------------------------------- #
# 3. Main
# --------------------------------------------------------------------------- #
def main() -> None:
    frames = render_frames()
    ico = build_ico(frames)
    preview = png_bytes(256, frames[256])

    ICO_PATH.parent.mkdir(parents=True, exist_ok=True)
    ICO_PATH.write_bytes(ico)
    PREVIEW_PATH.write_bytes(preview)

    print(f"rendered from {ROOT / 'src' / 'iconart.rs'} via tools/icon_render.rs")
    print(f"{'size':>5}  {'storage':<22} {'bytes':>7}  {'opaque%':>7} {'transparent%':>12}")
    offset = 6 + 16 * len(SIZES)
    for size in SIZES:
        rgba = frames[size]
        px = size * size
        opaque = sum(1 for i in range(3, len(rgba), 4) if rgba[i] == 255) / px * 100
        clear = sum(1 for i in range(3, len(rgba), 4) if rgba[i] == 0) / px * 100
        kind = "PNG RGBA8 (deflate 9)" if size in PNG_SIZES else "BMP 32bpp + AND mask"
        nbytes = len(png_bytes(size, rgba)) if size in PNG_SIZES else len(dib_entry(size, rgba))
        print(f"{size:>4}px  {kind:<22} {nbytes:>7}  {opaque:>6.1f}% {clear:>11.1f}%")
        offset += nbytes
    print(f"wrote {ICO_PATH} ({len(ico)} bytes)")
    print(f"wrote {PREVIEW_PATH} ({len(preview)} bytes)")


if __name__ == "__main__":
    main()
