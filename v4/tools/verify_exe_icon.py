#!/usr/bin/env python3
"""Verify that a built time-tracker.exe really embeds the clock icon resource.

Uses only Win32 APIs through ctypes (zero third-party packages):
  * LoadLibraryExW(..., LOAD_LIBRARY_AS_DATAFILE) + EnumResourceNamesW
      -> lists RT_GROUP_ICON (14) and RT_ICON (3) resources and parses the
         GRPICONDIR to show every image size stored in the exe.
  * ExtractIconExW(path, -1, ...) -> total icon count reported by Windows.
  * ExtractIconExW(path, 0, ...) -> first large + small HICON, drawn with
    DrawIconEx into a 32bpp DIB to inspect the actual pixels.
  * PrivateExtractIconsW for each size -> exact-size HICON (incl. 256px PNG),
    rendered and compared with the matching frame in assets/time-tracker.ico.

Exit code 0 = PASS, 1 = no/insufficient icon resources, 2 = usage/API error.

    python tools/verify_exe_icon.py [path\to\time-tracker.exe] [--asset ico] [--json]
"""

from __future__ import annotations

import argparse
import contextlib
import ctypes
import json
import struct
import sys
import zlib
from ctypes import wintypes
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_EXE = ROOT / "target" / "release" / "time-tracker.exe"
DEFAULT_ICO = ROOT / "assets" / "time-tracker.ico"

RT_ICON = 3
RT_GROUP_ICON = 14
LOAD_LIBRARY_AS_DATAFILE = 0x00000002
DI_NORMAL = 0x0003
DIB_RGB_COLORS = 0
BI_RGB = 0

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
user32 = ctypes.WinDLL("user32", use_last_error=True)
shell32 = ctypes.WinDLL("shell32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)

P = ctypes.c_void_p
ENUMRESNAMEPROCW = ctypes.WINFUNCTYPE(wintypes.BOOL, P, P, P, P)

kernel32.LoadLibraryExW.argtypes = [wintypes.LPCWSTR, P, wintypes.DWORD]
kernel32.LoadLibraryExW.restype = P
kernel32.FreeLibrary.argtypes = [P]
kernel32.FreeLibrary.restype = wintypes.BOOL
kernel32.EnumResourceNamesW.argtypes = [P, P, ENUMRESNAMEPROCW, P]
kernel32.EnumResourceNamesW.restype = wintypes.BOOL
kernel32.FindResourceW.argtypes = [P, P, P]
kernel32.FindResourceW.restype = P
kernel32.SizeofResource.argtypes = [P, P]
kernel32.SizeofResource.restype = wintypes.DWORD
kernel32.LoadResource.argtypes = [P, P]
kernel32.LoadResource.restype = P
kernel32.LockResource.argtypes = [P]
kernel32.LockResource.restype = P

shell32.ExtractIconExW.argtypes = [wintypes.LPCWSTR, ctypes.c_int, ctypes.POINTER(P), ctypes.POINTER(P), wintypes.UINT]
shell32.ExtractIconExW.restype = wintypes.UINT
user32.PrivateExtractIconsW.argtypes = [wintypes.LPCWSTR, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.POINTER(P), ctypes.POINTER(wintypes.UINT), wintypes.UINT, wintypes.UINT]
user32.PrivateExtractIconsW.restype = wintypes.UINT
user32.DestroyIcon.argtypes = [P]
user32.DestroyIcon.restype = wintypes.BOOL
user32.DrawIconEx.argtypes = [P, ctypes.c_int, ctypes.c_int, P, ctypes.c_int, ctypes.c_int, wintypes.UINT, P, wintypes.UINT]
user32.DrawIconEx.restype = wintypes.BOOL
user32.GetDC.argtypes = [P]
user32.GetDC.restype = P
user32.ReleaseDC.argtypes = [P, P]
user32.ReleaseDC.restype = ctypes.c_int

gdi32.CreateCompatibleDC.argtypes = [P]
gdi32.CreateCompatibleDC.restype = P
gdi32.DeleteDC.argtypes = [P]
gdi32.DeleteDC.restype = wintypes.BOOL
gdi32.SelectObject.argtypes = [P, P]
gdi32.SelectObject.restype = P
gdi32.DeleteObject.argtypes = [P]
gdi32.DeleteObject.restype = wintypes.BOOL


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", wintypes.DWORD), ("biWidth", wintypes.LONG), ("biHeight", wintypes.LONG),
        ("biPlanes", wintypes.WORD), ("biBitCount", wintypes.WORD), ("biCompression", wintypes.DWORD),
        ("biSizeImage", wintypes.DWORD), ("biXPelsPerMeter", wintypes.LONG), ("biYPelsPerMeter", wintypes.LONG),
        ("biClrUsed", wintypes.DWORD), ("biClrImportant", wintypes.DWORD),
    ]


class RGBQUAD(ctypes.Structure):
    _fields_ = [("rgbBlue", wintypes.BYTE), ("rgbGreen", wintypes.BYTE), ("rgbRed", wintypes.BYTE), ("rgbReserved", wintypes.BYTE)]


class BITMAPINFO(ctypes.Structure):
    _fields_ = [("bmiHeader", BITMAPINFOHEADER), ("bmiColors", RGBQUAD * 1)]


gdi32.CreateDIBSection.argtypes = [P, ctypes.POINTER(BITMAPINFO), wintypes.UINT, ctypes.POINTER(P), P, wintypes.DWORD]
gdi32.CreateDIBSection.restype = P


def _empty_ok(err: int) -> bool:
    return err in (0, 259, 1812, 1813, 1814)


def enum_resource_ids(hmod: int, rtype: int) -> list[int]:
    ids: list[int] = []

    def cb(_h, _t, name, _l):  # (hModule, lpType, lpName, lParam)
        if name is not None and name <= 0xFFFF:
            ids.append(int(name))
        return True

    proc = ENUMRESNAMEPROCW(cb)
    ok = kernel32.EnumResourceNamesW(hmod, P(rtype), proc, None)
    if not ok:
        err = ctypes.get_last_error()
        if not _empty_ok(err):
            raise ctypes.WinError(err)
    return sorted(ids)


def resource_bytes(hmod: int, res_id: int, rtype: int) -> bytes:
    hres = kernel32.FindResourceW(hmod, P(res_id), P(rtype))
    if not hres:
        raise ctypes.WinError(ctypes.get_last_error())
    size = kernel32.SizeofResource(hmod, hres)
    hglob = kernel32.LoadResource(hmod, hres)
    if not hglob:
        raise ctypes.WinError(ctypes.get_last_error())
    ptr = kernel32.LockResource(hglob)
    if not ptr:
        raise OSError("LockResource failed")
    return ctypes.string_at(ptr, size)


def read_group_icon(hmod: int, group_id: int) -> list[dict]:
    data = resource_bytes(hmod, group_id, RT_GROUP_ICON)
    reserved, kind, count = struct.unpack_from("<HHH", data, 0)
    if reserved != 0 or kind != 1:
        raise ValueError(f"group {group_id}: not an icon directory (reserved={reserved}, type={kind})")
    images = []
    for i in range(count):
        if 6 + i * 14 + 14 > len(data):
            raise ValueError(f"group {group_id}: truncated GRPICONDIR")
        w, h, colors, _res, planes, bits, nbytes, rid = struct.unpack_from("<BBBBHHIH", data, 6 + i * 14)
        images.append({
            "width": w or 256, "height": h or 256, "colors": colors,
            "planes": planes, "bit_count": bits, "bytes": nbytes, "resource_id": rid,
        })
    return images


def render_hicon(hicon: int, size: int) -> bytes:
    """DrawIconEx a HICON into a top-down 32bpp DIB; return BGRA bytes."""
    screen = user32.GetDC(None)
    if not screen:
        raise OSError("GetDC failed")
    mem = gdi32.CreateCompatibleDC(screen)
    if not mem:
        user32.ReleaseDC(None, screen)
        raise OSError("CreateCompatibleDC failed")
    dib = None
    old = None
    try:
        bmi = BITMAPINFO()
        bmi.bmiHeader.biSize = ctypes.sizeof(BITMAPINFOHEADER)
        bmi.bmiHeader.biWidth = size
        bmi.bmiHeader.biHeight = -size  # top-down, same row order as our RGBA assets
        bmi.bmiHeader.biPlanes = 1
        bmi.bmiHeader.biBitCount = 32
        bmi.bmiHeader.biCompression = BI_RGB
        bits = P()
        dib = gdi32.CreateDIBSection(mem, ctypes.byref(bmi), DIB_RGB_COLORS, ctypes.byref(bits), None, 0)
        if not dib or not bits.value:
            raise ctypes.WinError(ctypes.get_last_error())
        old = gdi32.SelectObject(mem, dib)
        if not user32.DrawIconEx(mem, 0, 0, P(hicon), size, size, 0, None, DI_NORMAL):
            raise ctypes.WinError(ctypes.get_last_error())
        return ctypes.string_at(bits.value, size * size * 4)
    finally:
        if old:
            gdi32.SelectObject(mem, old)
        if dib:
            gdi32.DeleteObject(dib)
        gdi32.DeleteDC(mem)
        user32.ReleaseDC(None, screen)


# --------------------------------------------------------------------------- #
# Independent .ico reader (expected pixels from assets/time-tracker.ico)
# --------------------------------------------------------------------------- #
def _decode_png_rgba8(data: bytes) -> tuple[int, bytes]:
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError("not a PNG")
    pos = 8
    idat = bytearray()
    w = h = None
    while pos + 12 <= len(data):
        (length,) = struct.unpack_from(">I", data, pos)
        tag = data[pos + 4 : pos + 8]
        body = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if tag == b"IHDR":
            w, h, depth, color, comp, filt, interlace = struct.unpack(">IIBBBBB", body)
            if (depth, color, comp, filt, interlace) != (8, 6, 0, 0, 0):
                raise ValueError("expected non-interlaced RGBA8 PNG")
        elif tag == b"IDAT":
            idat += body
        elif tag == b"IEND":
            break
    if w is None or h is None:
        raise ValueError("PNG without IHDR")
    raw = zlib.decompress(bytes(idat))
    stride = w * 4
    out = bytearray()
    p = 0
    for _ in range(h):
        ft = raw[p]
        p += 1
        if ft != 0:
            raise ValueError(f"unsupported PNG filter {ft} in asset")
        out += raw[p : p + stride]
        p += stride
    if len(out) != w * h * 4:
        raise ValueError("PNG size mismatch")
    return w, bytes(out)


def _decode_ico_dib(payload: bytes, size: int) -> bytes:
    bi_size, bi_width, bi_height, planes, bpp, comp = struct.unpack_from("<IiiHHI", payload, 0)
    if (bi_size, bi_width, bi_height, planes, bpp, comp) != (40, size, size * 2, 1, 32, 0):
        raise ValueError(f"unexpected DIB header for {size}px")
    stride = size * 4
    out = bytearray(size * stride)
    for y in range(size):
        src = 40 + (size - 1 - y) * stride  # stored bottom-up
        for x in range(size):
            b, g, r, a = payload[src + x * 4 : src + x * 4 + 4]
            out[y * stride + x * 4 : y * stride + x * 4 + 4] = bytes((r, g, b, a))
    return bytes(out)


def load_ico_frames(path: Path) -> tuple[list[dict], dict[int, bytes]]:
    data = path.read_bytes()
    reserved, kind, count = struct.unpack_from("<HHH", data, 0)
    if reserved != 0 or kind != 1:
        raise ValueError("not an .ico file")
    entries, frames = [], {}
    for i in range(count):
        w, h, _colors, _res, _planes, _bits, nbytes, offset = struct.unpack_from("<BBBBHHII", data, 6 + i * 16)
        size = w or 256
        payload = data[offset : offset + nbytes]
        if len(payload) != nbytes:
            raise ValueError(f"ico entry {size}px truncated")
        if payload.startswith(b"\x89PNG\r\n\x1a\n"):
            pw, rgba = _decode_png_rgba8(payload)
            if pw != size:
                raise ValueError("PNG width differs from directory entry")
            storage = "png"
        else:
            rgba = _decode_ico_dib(payload, size)
            storage = "bmp32"
        entries.append({"size": size, "storage": storage, "bytes": nbytes})
        frames[size] = rgba
    return entries, frames


def pixel_stats(bgra: bytes, size: int, expected_rgba: bytes | None) -> dict:
    total = size * size
    nonzero = opaque = dark = light = 0
    for i in range(0, len(bgra), 4):
        b, g, r, a = bgra[i], bgra[i + 1], bgra[i + 2], bgra[i + 3]
        if a > 0:
            nonzero += 1
        if a >= 200:
            opaque += 1
            if r < 80 and g < 80 and b < 100:
                dark += 1
        if a >= 128 and r > 150 and g > 150 and b > 150:
            light += 1
    stats = {
        "size": size,
        "visible_pct": round(nonzero / total * 100, 1),
        "opaque_pct": round(opaque / total * 100, 1),
        "dark_face_pct": round(dark / total * 100, 1),
        "light_ink_pct": round(light / total * 100, 1),
    }
    if expected_rgba is not None:
        inter = union = exact_alpha = 0
        rgb_total = rgb_exact = 0
        for i in range(0, len(bgra), 4):
            a, e = bgra[i + 3], expected_rgba[i + 3]
            if a > 0 and e > 0:
                inter += 1
            if a > 0 or e > 0:
                union += 1
            if a == e:
                exact_alpha += 1
            if a == 255 and e == 255:
                rgb_total += 1
                if (bgra[i], bgra[i + 1], bgra[i + 2]) == (expected_rgba[i + 2], expected_rgba[i + 1], expected_rgba[i]):
                    rgb_exact += 1
        stats["mask_iou_vs_asset"] = round(inter / union, 4) if union else 0.0
        stats["alpha_exact_pct_vs_asset"] = round(exact_alpha / total * 100, 1)
        stats["opaque_rgb_exact_pct_vs_asset"] = round(rgb_exact / rgb_total * 100, 1) if rgb_total else 0.0
    return stats


def inspect_exe(exe: Path, asset: Path | None) -> tuple[bool, dict]:
    report: dict = {"exe": str(exe), "bytes": exe.stat().st_size}
    failures: list[str] = []

    entries = frames = None
    if asset and asset.is_file():
        entries, frames = load_ico_frames(asset)
        report["asset"] = {"path": str(asset), "entries": entries}

    hmod = kernel32.LoadLibraryExW(str(exe), None, LOAD_LIBRARY_AS_DATAFILE)
    if not hmod:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        group_ids = enum_resource_ids(hmod, RT_GROUP_ICON)
        icon_ids = enum_resource_ids(hmod, RT_ICON)
        groups = {gid: read_group_icon(hmod, gid) for gid in group_ids}
    finally:
        kernel32.FreeLibrary(hmod)

    report["rt_group_icon_ids"] = group_ids
    report["rt_icon_ids"] = icon_ids
    report["groups"] = [{"id": gid, "images": imgs} for gid, imgs in groups.items()]

    print(f"exe   : {exe} ({report['bytes']} bytes)")
    print(f"PE resources (LoadLibraryExW LOAD_LIBRARY_AS_DATAFILE):")
    print(f"  RT_GROUP_ICON (14) ids: {group_ids or 'none'}")
    print(f"  RT_ICON       ( 3) ids: {icon_ids or 'none'}  (one per image)")
    for gid, imgs in groups.items():
        desc = ", ".join(f"{im['width']}x{im['height']}@{im['bit_count']}bpp/{im['bytes']}B" for im in imgs)
        print(f"  icon group {gid}: {len(imgs)} images: {desc}")
    if not group_ids or not icon_ids:
        failures.append("no RT_GROUP_ICON/RT_ICON resource in the executable")

    total = shell32.ExtractIconExW(str(exe), -1, None, None, 0)
    report["extract_icon_ex_total"] = int(total)
    print(f"ExtractIconExW(path, -1): total icons = {total}")
    if total < 1:
        failures.append("ExtractIconExW reports 0 icons")

    extracted = []
    if total >= 1:
        large, small = P(), P()
        got = shell32.ExtractIconExW(str(exe), 0, ctypes.byref(large), ctypes.byref(small), 1)
        print(f"ExtractIconExW(path, 0): extracted {got} icon group (large={'HICON' if large.value else 'null'}, small={'HICON' if small.value else 'null'})")
        try:
            for label, hicon, size in (("large", large.value, 32), ("small", small.value, 16)):
                if not hicon:
                    failures.append(f"ExtractIconExW returned no {label} HICON")
                    continue
                bgra = render_hicon(hicon, size)
                st = pixel_stats(bgra, size, frames.get(size) if frames else None)
                st["source"] = f"ExtractIconExW {label} HICON, drawn {size}x{size}"
                extracted.append(st)
                print("  " + _fmt_stats(st))
                if not (st["visible_pct"] >= 20 and st["dark_face_pct"] >= 5 and st["light_ink_pct"] >= 1):
                    failures.append(f"{label} HICON does not look like the dark-face/light-ink clock icon")
                if "mask_iou_vs_asset" in st and st["mask_iou_vs_asset"] < 0.95:
                    failures.append(f"{label} HICON silhouette differs from the asset (IoU {st['mask_iou_vs_asset']})")
        finally:
            if small.value:
                user32.DestroyIcon(small)
            if large.value:
                user32.DestroyIcon(large)

    if frames:
        sizes = sorted(frames)
        exact = []
        for size in sizes:
            hicon = P()
            icon_id = wintypes.UINT(0)
            got = user32.PrivateExtractIconsW(str(exe), 0, size, size, ctypes.byref(hicon), ctypes.byref(icon_id), 1, 0)
            if got != 1 or not hicon.value:
                failures.append(f"PrivateExtractIconsW could not extract {size}px")
                continue
            try:
                bgra = render_hicon(hicon.value, size)
                st = pixel_stats(bgra, size, frames[size])
                st["source"] = f"PrivateExtractIconsW {size}x{size} (resource id {icon_id.value})"
                exact.append(st)
                print("  " + _fmt_stats(st))
                ok = st["visible_pct"] >= 20 and st["dark_face_pct"] >= 5 and st["light_ink_pct"] >= 1
                if not ok:
                    failures.append(f"{size}px HICON does not look like the clock icon: {st}")
                if st.get("mask_iou_vs_asset", 0) < 0.95:
                    failures.append(f"{size}px HICON silhouette differs from the asset (IoU {st.get('mask_iou_vs_asset')})")
                if entries:
                    asset_entry = next((e for e in entries if e["size"] == size), None)
                    if size == 256 and asset_entry and asset_entry["storage"] != "png":
                        failures.append("256px asset entry is not PNG")
            finally:
                user32.DestroyIcon(hicon)
        report["private_extract"] = exact

    # Every size declared in the asset must be present in the exe's icon group.
    if entries:
        declared = {e["size"] for e in entries}
        embedded = {im["width"] for imgs in groups.values() for im in imgs}
        missing = sorted(declared - embedded)
        report["asset_sizes_missing_from_exe"] = missing
        if missing:
            failures.append(f"exe icon group is missing asset sizes {missing}")
        if embedded - declared:
            print(f"  note: exe embeds extra sizes not in asset: {sorted(embedded - declared)}")
        if entries and any(e["size"] == 256 and e["storage"] != "png" for e in entries):
            pass  # asset check, independent of the exe

    report["extracted"] = extracted
    report["failures"] = failures
    report["pass"] = not failures
    return not failures, report


def _fmt_stats(st: dict) -> str:
    line = (
        f"[{st['size']:>3}px] {st['source']}: visible {st['visible_pct']}%  opaque {st['opaque_pct']}%  "
        f"dark-face {st['dark_face_pct']}%  light-ink {st['light_ink_pct']}%"
    )
    if "mask_iou_vs_asset" in st:
        line += (
            f"  | vs asset: mask IoU {st['mask_iou_vs_asset']}  alpha-exact {st['alpha_exact_pct_vs_asset']}%"
            f"  opaque-RGB-exact {st['opaque_rgb_exact_pct_vs_asset']}%"
        )
    return line


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("exe", nargs="?", default=str(DEFAULT_EXE), help="built time-tracker.exe")
    ap.add_argument("--asset", default=str(DEFAULT_ICO), help="expected .ico generated by tools/gen_icon.py")
    ap.add_argument("--json", action="store_true", help="print the JSON report instead of the human summary")
    args = ap.parse_args()

    exe = Path(args.exe).resolve()
    asset = Path(args.asset).resolve() if args.asset else None
    if not exe.is_file():
        print(f"error: exe not found: {exe}", file=sys.stderr)
        return 2
    try:
        if args.json:
            # Keep stdout pure JSON: the human-readable trace goes to stderr.
            with contextlib.redirect_stdout(sys.stderr):
                ok, report = inspect_exe(exe, asset)
        else:
            ok, report = inspect_exe(exe, asset)
    except (OSError, ValueError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    if args.json:
        print(json.dumps(report, ensure_ascii=False, indent=2))
    else:
        print("RESULT:", "PASS - exe embeds the clock icon resource" if ok else "FAIL - " + "; ".join(report["failures"]))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
