#!/usr/bin/env python3
"""M03 runtime check: launch the real release exe in an isolated profile, read
the live window's WM_GETICON handles back, inspect their bitmaps, capture the
window (incl. title bar), exit through the on-screen Quit button, and record
evidence. Only this script's own child process is ever terminated.

Isolation: LOCALAPPDATA=<v4>/target/selftest-home, TEMP=TMP=<v4>/target/test-tmp.
Refuses to run if another time-tracker.exe exists, or if the per-user
TimeTrackerV4 autostart value already exists (startup::sync would rewrite it).

Zero third-party dependencies beyond Pillow for PNG saving (already used by the
icon preview tooling); Win32 APIs are called via ctypes.
"""
from __future__ import annotations

import argparse
import ctypes
import hashlib
import json
import math
import os
import subprocess
import sys
import time
import winreg
from ctypes import wintypes
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import verify_exe_icon as vei  # noqa: E402  (reuse DrawIconEx reader + ICO frame decoder)

from PIL import Image, ImageGrab  # noqa: E402

DEFAULT_EXE = ROOT / "target" / "release" / "time-tracker.exe"
ASSET_ICO = ROOT / "assets" / "time-tracker.ico"
SELFTEST_HOME = ROOT / "target" / "selftest-home"
TEST_TMP = ROOT / "target" / "test-tmp"
OUT_DIR = ROOT / "target" / "icon-gen"
PICTURE_DIR = ROOT.parent / "picture"
SHOT_PATH = PICTURE_DIR / "v4-gui-icon-window.png"
REPORT_TXT = OUT_DIR / "verify-window-icons.txt"
REPORT_JSON = OUT_DIR / "verify-window-icons.json"
EXPECTED_TITLE = "程序使用时间追踪器"
MUTEX_VALUE_NAME = "TimeTrackerV4"
RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"

P = ctypes.c_void_p
WPARAM = ctypes.c_size_t
LPARAM = ctypes.c_ssize_t
LRESULT = ctypes.c_ssize_t
PTR_MASK = (1 << (ctypes.sizeof(P) * 8)) - 1

user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)


class RECT(ctypes.Structure):
    _fields_ = [("left", wintypes.LONG), ("top", wintypes.LONG), ("right", wintypes.LONG), ("bottom", wintypes.LONG)]


class POINT(ctypes.Structure):
    _fields_ = [("x", wintypes.LONG), ("y", wintypes.LONG)]


class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [
        ("dwSize", wintypes.DWORD), ("cntUsage", wintypes.DWORD), ("th32ProcessID", wintypes.DWORD),
        ("th32DefaultHeapID", ctypes.c_size_t), ("th32ModuleID", wintypes.DWORD), ("cntThreads", wintypes.DWORD),
        ("th32ParentProcessID", wintypes.DWORD), ("pcPriClassBase", wintypes.LONG), ("dwFlags", wintypes.DWORD),
        ("szExeFile", wintypes.WCHAR * 260),
    ]


class ICONINFO(ctypes.Structure):
    _fields_ = [("fIcon", wintypes.BOOL), ("xHotspot", wintypes.DWORD), ("yHotspot", wintypes.DWORD),
                ("hbmMask", P), ("hbmColor", P)]


class BITMAP(ctypes.Structure):
    _fields_ = [("bmType", wintypes.LONG), ("bmWidth", wintypes.LONG), ("bmHeight", wintypes.LONG),
                ("bmWidthBytes", wintypes.LONG), ("bmPlanes", wintypes.WORD), ("bmBitsPixel", wintypes.WORD),
                ("bmBits", P)]


# --- prototypes ------------------------------------------------------------
kernel32.CreateToolhelp32Snapshot.argtypes = [wintypes.DWORD, wintypes.DWORD]
kernel32.CreateToolhelp32Snapshot.restype = P
kernel32.Process32FirstW.argtypes = [P, ctypes.POINTER(PROCESSENTRY32W)]
kernel32.Process32FirstW.restype = wintypes.BOOL
kernel32.Process32NextW.argtypes = [P, ctypes.POINTER(PROCESSENTRY32W)]
kernel32.Process32NextW.restype = wintypes.BOOL
kernel32.CloseHandle.argtypes = [P]
kernel32.CloseHandle.restype = wintypes.BOOL

user32.SetProcessDpiAwarenessContext.argtypes = [P]
user32.SetProcessDpiAwarenessContext.restype = wintypes.BOOL
WNDENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, P, LPARAM)
user32.EnumWindows.argtypes = [WNDENUMPROC, LPARAM]
user32.EnumWindows.restype = wintypes.BOOL
user32.GetWindowThreadProcessId.argtypes = [P, ctypes.POINTER(wintypes.DWORD)]
user32.GetWindowThreadProcessId.restype = wintypes.DWORD
user32.GetWindowTextLengthW.argtypes = [P]
user32.GetWindowTextLengthW.restype = ctypes.c_int
user32.GetWindowTextW.argtypes = [P, wintypes.LPWSTR, ctypes.c_int]
user32.GetWindowTextW.restype = ctypes.c_int
user32.IsWindowVisible.argtypes = [P]
user32.IsWindowVisible.restype = wintypes.BOOL
user32.IsWindow.argtypes = [P]
user32.IsWindow.restype = wintypes.BOOL
user32.GetDpiForWindow.argtypes = [P]
user32.GetDpiForWindow.restype = wintypes.UINT
user32.SendMessageW.argtypes = [P, wintypes.UINT, WPARAM, LPARAM]
user32.SendMessageW.restype = LRESULT
user32.GetIconInfo.argtypes = [P, ctypes.POINTER(ICONINFO)]
user32.GetIconInfo.restype = wintypes.BOOL
user32.GetWindowRect.argtypes = [P, ctypes.POINTER(RECT)]
user32.GetWindowRect.restype = wintypes.BOOL
user32.GetClientRect.argtypes = [P, ctypes.POINTER(RECT)]
user32.GetClientRect.restype = wintypes.BOOL
user32.ClientToScreen.argtypes = [P, ctypes.POINTER(POINT)]
user32.ClientToScreen.restype = wintypes.BOOL
user32.PrintWindow.argtypes = [P, P, wintypes.UINT]
user32.PrintWindow.restype = wintypes.BOOL
user32.GetDC.argtypes = [P]
user32.GetDC.restype = P
user32.ReleaseDC.argtypes = [P, P]
user32.ReleaseDC.restype = ctypes.c_int
user32.ShowWindow.argtypes = [P, ctypes.c_int]
user32.ShowWindow.restype = wintypes.BOOL
user32.SetForegroundWindow.argtypes = [P]
user32.SetForegroundWindow.restype = wintypes.BOOL
user32.GetForegroundWindow.restype = P
user32.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
user32.SetCursorPos.restype = wintypes.BOOL
user32.GetCursorPos.argtypes = [ctypes.POINTER(POINT)]
user32.GetCursorPos.restype = wintypes.BOOL
user32.PostMessageW.argtypes = [P, wintypes.UINT, WPARAM, LPARAM]
user32.PostMessageW.restype = wintypes.BOOL
user32.mouse_event.argtypes = [wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, wintypes.DWORD, ctypes.c_size_t]
user32.mouse_event.restype = None
user32.GetSystemMetrics.argtypes = [ctypes.c_int]
user32.GetSystemMetrics.restype = ctypes.c_int

gdi32.GetObjectW.argtypes = [P, ctypes.c_int, P]
gdi32.GetObjectW.restype = ctypes.c_int
gdi32.DeleteObject.argtypes = [P]
gdi32.DeleteObject.restype = wintypes.BOOL
gdi32.CreateCompatibleDC.argtypes = [P]
gdi32.CreateCompatibleDC.restype = P
gdi32.DeleteDC.argtypes = [P]
gdi32.DeleteDC.restype = wintypes.BOOL
gdi32.CreateCompatibleBitmap.argtypes = [P, ctypes.c_int, ctypes.c_int]
gdi32.CreateCompatibleBitmap.restype = P
gdi32.SelectObject.argtypes = [P, P]
gdi32.SelectObject.restype = P
gdi32.GetDIBits.argtypes = [P, P, wintypes.UINT, wintypes.UINT, P, ctypes.POINTER(vei.BITMAPINFO), wintypes.UINT]
gdi32.GetDIBits.restype = ctypes.c_int


WM_GETICON = 0x007F
WM_SETICON = 0x0080
ICON_SMALL, ICON_BIG, ICON_SMALL2 = 0, 1, 2
WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP = 0x0200, 0x0201, 0x0202
MK_LBUTTON = 0x0001
SW_RESTORE = 9
PW_RENDERFULLCONTENT = 2
TH32CS_SNAPPROCESS = 0x00000002
INVALID_HANDLE_VALUE = P(-1).value
MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP = 0x0002, 0x0004


def enable_dpi_awareness() -> None:
    try:
        user32.SetProcessDpiAwarenessContext(P(-4 & PTR_MASK))
    except Exception:
        pass


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def list_process_images() -> list[tuple[int, str]]:
    snap = kernel32.CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
    if not snap or snap == INVALID_HANDLE_VALUE:
        raise ctypes.WinError(ctypes.get_last_error())
    out: list[tuple[int, str]] = []
    try:
        pe = PROCESSENTRY32W()
        pe.dwSize = ctypes.sizeof(PROCESSENTRY32W)
        ok = kernel32.Process32FirstW(snap, ctypes.byref(pe))
        while ok:
            out.append((int(pe.th32ProcessID), str(pe.szExeFile)))
            ok = kernel32.Process32NextW(snap, ctypes.byref(pe))
    finally:
        kernel32.CloseHandle(snap)
    return out


def tracker_processes() -> list[dict]:
    found = []
    for pid, image in list_process_images():
        low = image.lower()
        if low in ("time-tracker.exe", "time_tracker.exe"):
            found.append({"pid": pid, "image": image})
    return found


def read_autostart_value() -> str | None:
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY, 0, winreg.KEY_QUERY_VALUE) as key:
            value, _kind = winreg.QueryValueEx(key, MUTEX_VALUE_NAME)
            return str(value)
    except FileNotFoundError:
        return None


def snapshot_tree(root: Path) -> dict[str, dict]:
    result = {}
    if root.exists():
        for path in sorted(root.rglob("*")):
            if path.is_file():
                st = path.stat()
                result[str(path.relative_to(root))] = {"bytes": st.st_size, "mtime_ns": st.st_mtime_ns}
    return result


def all_windows(pid: int) -> list[dict]:
    found: list[dict] = []

    @WNDENUMPROC
    def cb(hwnd, _lparam):
        wp = wintypes.DWORD(0)
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(wp))
        if wp.value == pid:
            n = user32.GetWindowTextLengthW(hwnd)
            buf = ctypes.create_unicode_buffer(n + 2)
            user32.GetWindowTextW(hwnd, buf, n + 1)
            rc = RECT()
            user32.GetWindowRect(hwnd, ctypes.byref(rc))
            found.append({
                "hwnd": int(hwnd or 0), "title": buf.value, "visible": bool(user32.IsWindowVisible(hwnd)),
                "rect": [rc.left, rc.top, rc.right, rc.bottom],
            })
        return True

    user32.EnumWindows(cb, 0)
    return found


def wait_for_main_window(proc: subprocess.Popen, expected_title: str, timeout: float = 25.0) -> dict:
    deadline = time.monotonic() + timeout
    seen: list[dict] = []
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"process exited before showing a window (exit code {proc.returncode})")
        seen = all_windows(proc.pid)
        matches = [w for w in seen if w["visible"] and w["title"].strip() == expected_title]
        if matches:
            matches.sort(key=lambda w: (w["rect"][2] - w["rect"][0]) * (w["rect"][3] - w["rect"][1]), reverse=True)
            return matches[0]
        time.sleep(0.1)
    raise TimeoutError(f"main window '{expected_title}' not found within {timeout}s; windows seen: {seen}")


def get_icon_message(hwnd: int, slot: int) -> int:
    raw = int(user32.SendMessageW(P(hwnd), WM_GETICON, WPARAM(slot), LPARAM(0)))
    return raw & PTR_MASK


def inspect_hicon(hicon: int, expected_size: int, frames: dict[int, bytes] | None) -> dict:
    info = ICONINFO()
    if not user32.GetIconInfo(P(hicon), ctypes.byref(info)):
        raise ctypes.WinError(ctypes.get_last_error())
    out: dict = {"hicon": hex(hicon), "expected_size": expected_size, "fIcon": bool(info.fIcon)}
    try:
        for key, hbm in (("color", info.hbmColor), ("mask", info.hbmMask)):
            if not hbm:
                out[key] = None
                continue
            bm = BITMAP()
            got = gdi32.GetObjectW(P(hbm), ctypes.sizeof(BITMAP), ctypes.cast(ctypes.byref(bm), P))
            if got != ctypes.sizeof(BITMAP):
                raise ctypes.WinError(ctypes.get_last_error())
            out[key] = {
                "width": int(bm.bmWidth), "height": int(bm.bmHeight), "width_bytes": int(bm.bmWidthBytes),
                "planes": int(bm.bmPlanes), "bits_pixel": int(bm.bmBitsPixel), "type": int(bm.bmType),
            }
        color = out["color"] or {}
        mask = out["mask"] or {}
        out["color_is_expected_32bpp"] = (
            color.get("width") == expected_size and color.get("height") == expected_size
            and color.get("planes") == 1 and color.get("bits_pixel") == 32
        )
        out["mask_is_expected_size"] = (mask.get("width") == expected_size and mask.get("height") == expected_size)
        bgra = vei.render_hicon(hicon, expected_size)
        out["pixels"] = vei.pixel_stats(bgra, expected_size, frames.get(expected_size) if frames else None)
    finally:
        for hbm in (info.hbmColor, info.hbmMask):
            if hbm:
                gdi32.DeleteObject(P(hbm))
    return out


def grab_window_printwindow(hwnd: int, rect: RECT) -> tuple[int, int, bytes, bool]:
    w, h = rect.right - rect.left, rect.bottom - rect.top
    screen_dc = user32.GetDC(None)
    mem_dc = gdi32.CreateCompatibleDC(screen_dc)
    bmp = gdi32.CreateCompatibleBitmap(screen_dc, w, h)
    old = gdi32.SelectObject(mem_dc, bmp)
    ok = bool(user32.PrintWindow(P(hwnd), mem_dc, PW_RENDERFULLCONTENT))
    gdi32.SelectObject(mem_dc, old)
    try:
        bmi = vei.BITMAPINFO()
        bmi.bmiHeader.biSize = ctypes.sizeof(vei.BITMAPINFOHEADER)
        bmi.bmiHeader.biWidth = w
        bmi.bmiHeader.biHeight = -h  # top-down
        bmi.bmiHeader.biPlanes = 1
        bmi.bmiHeader.biBitCount = 32
        bmi.bmiHeader.biCompression = 0
        buf = (ctypes.c_ubyte * (w * h * 4))()
        lines = gdi32.GetDIBits(screen_dc, bmp, 0, h, ctypes.cast(buf, P), ctypes.byref(bmi), 0)
        raw = bytes(buf)
    finally:
        gdi32.DeleteObject(bmp)
        gdi32.DeleteDC(mem_dc)
        user32.ReleaseDC(None, screen_dc)
    rgb = bytearray(w * h * 3)
    rgb[0::3] = raw[2::4]
    rgb[1::3] = raw[1::4]
    rgb[2::3] = raw[0::4]
    return w, h, bytes(rgb), (ok and lines == h)


def sample_unique(rgb: bytes, step_pixels: int = 17) -> int:
    colors = set()
    n = len(rgb) // 3
    for i in range(0, n, step_pixels):
        colors.add(rgb[i * 3 : i * 3 + 3])
    return len(colors)


def capture_window(hwnd: int, out_path: Path) -> dict:
    user32.ShowWindow(P(hwnd), SW_RESTORE)
    time.sleep(0.25)
    rect = RECT()
    if not user32.GetWindowRect(P(hwnd), ctypes.byref(rect)):
        raise ctypes.WinError(ctypes.get_last_error())
    w, h, rgb, ok = grab_window_printwindow(hwnd, rect)
    unique = sample_unique(rgb)
    method = "PrintWindow(PW_RENDERFULLCONTENT)"
    img = None
    if ok and unique > 4:
        img = Image.frombytes("RGB", (w, h), rgb)
    else:
        # Fallback: visible screen capture of this window's rectangle (we bring it to front first).
        user32.ShowWindow(P(hwnd), SW_RESTORE)
        user32.SetForegroundWindow(P(hwnd))
        time.sleep(0.5)
        if not user32.GetWindowRect(P(hwnd), ctypes.byref(rect)):
            raise ctypes.WinError(ctypes.get_last_error())
        w, h = rect.right - rect.left, rect.bottom - rect.top
        img = ImageGrab.grab(bbox=(rect.left, rect.top, rect.right, rect.bottom), all_screens=True).convert("RGB")
        rgb = img.tobytes()
        unique = sample_unique(rgb)
        method = "ImageGrab screen fallback"
    out_path.parent.mkdir(parents=True, exist_ok=True)
    img.save(out_path, format="PNG")
    back = Image.open(out_path).convert("RGB")
    identical = back.size == (w, h) and back.tobytes() == rgb
    # Crop the top-left title-bar area as extra evidence (not a deliverable).
    crop = img.crop((0, 0, min(260, w), min(64, h)))
    crop.resize((crop.width * 4, crop.height * 4), Image.Resampling.NEAREST).save(OUT_DIR / "window-titlebar-left-zoom.png")
    return {
        "path": str(out_path), "method": method, "bytes": out_path.stat().st_size,
        "width": w, "height": h, "window_rect_screen": [rect.left, rect.top, rect.right, rect.bottom],
        "unique_sampled_colors": unique, "png_roundtrip_identical": identical,
        "sha256": sha256_file(out_path),
    }


def try_ui_exit(hwnd: int, proc: subprocess.Popen, client_w: int, click_x: float, click_y: float) -> dict:
    k = client_w / 900.0
    origin = POINT()
    user32.ClientToScreen(P(hwnd), ctypes.byref(origin))
    sx = origin.x + int(round(click_x * k))
    sy = origin.y + int(round(click_y * k))
    lx = int(round(click_x * k))
    ly = int(round(click_y * k))
    lp = ((ly & 0xFFFF) << 16) | (lx & 0xFFFF)
    result: dict = {"logical_client": [click_x, click_y], "client_scale": k, "screen_px": [sx, sy], "client_px": [lx, ly]}

    user32.ShowWindow(P(hwnd), SW_RESTORE)
    user32.SetForegroundWindow(P(hwnd))
    time.sleep(0.3)
    user32.SetCursorPos(sx, sy)
    time.sleep(0.08)
    user32.SetCursorPos(sx + 1, sy)
    time.sleep(0.06)
    user32.SetCursorPos(sx, sy)
    time.sleep(0.08)
    user32.PostMessageW(P(hwnd), WM_MOUSEMOVE, WPARAM(0), LPARAM(lp))
    time.sleep(0.05)
    user32.PostMessageW(P(hwnd), WM_LBUTTONDOWN, WPARAM(MK_LBUTTON), LPARAM(lp))
    time.sleep(0.07)
    user32.PostMessageW(P(hwnd), WM_LBUTTONUP, WPARAM(0), LPARAM(lp))
    result["method"] = "UI quit button: real cursor move + PostMessage mouse down/up"
    try:
        result["exit_code"] = proc.wait(timeout=5.0)
        result["ui_click_worked"] = True
        return result
    except subprocess.TimeoutExpired:
        pass

    # Fallback UI attempt with real mouse buttons, only if our window is the foreground window
    # and the cursor still sits on the intended point.
    fg = int(user32.GetForegroundWindow() or 0) & PTR_MASK
    cur = POINT()
    user32.GetCursorPos(ctypes.byref(cur))
    if fg == hwnd and (cur.x, cur.y) == (sx, sy):
        result["fallback_real_click_attempted"] = True
        user32.mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0)
        time.sleep(0.08)
        user32.mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0)
        try:
            result["exit_code"] = proc.wait(timeout=6.0)
            result["method"] = "UI quit button: real mouse_event click (window foreground verified)"
            result["ui_click_worked"] = True
            return result
        except subprocess.TimeoutExpired:
            pass
    result["ui_click_worked"] = False
    return result


def stat_mtime(path: Path) -> str | None:
    try:
        return datetime.fromtimestamp(path.stat().st_mtime).isoformat(timespec="milliseconds")
    except OSError:
        return None


def main() -> int:
    ap = argparse.ArgumentParser(description="M03 runtime WM_GETICON verification in an isolated profile")
    ap.add_argument("--exe", default=str(DEFAULT_EXE))
    ap.add_argument("--click-x", type=float, default=846.0, help="logical client x of the top-bar Quit button")
    ap.add_argument("--click-y", type=float, default=28.0, help="logical client y of the top-bar Quit button")
    ap.add_argument("--startup-timeout", type=float, default=25.0)
    args = ap.parse_args()

    enable_dpi_awareness()
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    PICTURE_DIR.mkdir(parents=True, exist_ok=True)
    exe = Path(args.exe).resolve()
    lines: list[str] = []
    report: dict = {"started": datetime.now().isoformat(timespec="seconds"), "failures": [], "checks": {}}

    def emit(text: str = "") -> None:
        print(text, flush=True)
        lines.append(text)

    proc: subprocess.Popen | None = None
    exit_info: dict = {}
    try:
        if not exe.is_file():
            raise FileNotFoundError(f"exe not found: {exe}")
        exe_stat = exe.stat()
        exe_hash = sha256_file(exe)
        report["exe"] = {"path": str(exe), "bytes": exe_stat.st_size, "mtime": datetime.fromtimestamp(exe_stat.st_mtime).isoformat(timespec="seconds"), "sha256": exe_hash}
        emit(f"EXE    : {exe} ({exe_stat.st_size} bytes, mtime {report['exe']['mtime']})")
        emit(f"SHA256 : {exe_hash}")

        # --- preflight safety gates -----------------------------------------
        existing = tracker_processes()
        report["preexisting_tracker_processes"] = existing
        emit(f"PREFLIGHT running time-tracker.exe processes: {existing if existing else 'none'}")
        if existing:
            raise RuntimeError(f"refusing to launch: another time-tracker.exe is running: {existing}")
        autostart_before = read_autostart_value()
        report["autostart_TimeTrackerV4_before"] = autostart_before
        emit(f"PREFLIGHT HKCU Run\\{MUTEX_VALUE_NAME}: {autostart_before!r}")
        if autostart_before is not None:
            raise RuntimeError("refusing to launch: TimeTrackerV4 autostart value exists and startup::sync would rewrite it")
        for path in (SELFTEST_HOME, TEST_TMP):
            path.mkdir(parents=True, exist_ok=True)
        before_tree = snapshot_tree(SELFTEST_HOME)
        report["isolation"] = {"LOCALAPPDATA": str(SELFTEST_HOME), "TEMP": str(TEST_TMP), "TMP": str(TEST_TMP), "cwd": str(TEST_TMP)}
        emit(f"ISOLATION LOCALAPPDATA={SELFTEST_HOME}")
        emit(f"ISOLATION TEMP=TMP={TEST_TMP}")

        env = os.environ.copy()
        env["LOCALAPPDATA"] = str(SELFTEST_HOME)
        env["TEMP"] = str(TEST_TMP)
        env["TMP"] = str(TEST_TMP)
        launch_t = time.monotonic()
        proc = subprocess.Popen([str(exe)], cwd=str(TEST_TMP), env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, close_fds=True)
        report["pid"] = proc.pid
        emit(f"LAUNCH pid={proc.pid} argv=[{exe}] (no --silent; isolated env only)")
        win = wait_for_main_window(proc, EXPECTED_TITLE, args.startup_timeout)
        hwnd = win["hwnd"]
        report["window"] = win
        emit(f"WINDOW hwnd=0x{hwnd:X} pid={proc.pid} title={win['title']!r} visible={win['visible']} rect={win['rect']}")
        time.sleep(1.2)  # let first frames settle

        rc = RECT()
        user32.GetClientRect(P(hwnd), ctypes.byref(rc))
        cw, ch = rc.right - rc.left, rc.bottom - rc.top
        dpi = int(user32.GetDpiForWindow(P(hwnd))) or 96
        k = dpi / 96.0
        small_expected = max(16, min(96, int(math.floor(16.0 * k + 0.5))))
        big_expected = max(32, min(192, int(math.floor(32.0 * k + 0.5))))
        report["client"] = {"width": cw, "height": ch, "dpi": dpi, "scale": k, "expected_small_px": small_expected, "expected_big_px": big_expected}
        emit(f"CLIENT {cw}x{ch} dpi={dpi} scale={k:.3f} -> expected small={small_expected}px, big={big_expected}px")

        # --- read back live window icons ------------------------------------
        entries, frames = vei.load_ico_frames(ASSET_ICO)
        handles = {name: get_icon_message(hwnd, slot) for name, slot in (("ICON_SMALL", ICON_SMALL), ("ICON_SMALL2", ICON_SMALL2), ("ICON_BIG", ICON_BIG))}
        report["wm_geticon_handles"] = {kname: hex(v) for kname, v in handles.items()}
        emit("WM_GETICON handles: " + "  ".join(f"{kname}=0x{v:X}" for kname, v in handles.items()))
        for name, handle in handles.items():
            if handle == 0:
                report["failures"].append(f"{name}: WM_GETICON returned NULL")
        if handles["ICON_SMALL"] and handles["ICON_SMALL"] != handles["ICON_SMALL2"]:
            report["failures"].append("ICON_SMALL and ICON_SMALL2 handles differ (source reuses one small HICON)")
        if handles["ICON_BIG"] and handles["ICON_BIG"] == handles["ICON_SMALL"]:
            report["failures"].append("ICON_BIG handle equals ICON_SMALL handle (expected distinct native-size icons)")

        inspected: dict = {}
        for name, slot, expected in (("ICON_SMALL", ICON_SMALL, small_expected), ("ICON_SMALL2", ICON_SMALL2, small_expected), ("ICON_BIG", ICON_BIG, big_expected)):
            handle = handles[name]
            if not handle:
                continue
            if handle in inspected and name == "ICON_SMALL2":
                info = dict(inspected[handle])
                info["same_handle_as"] = "ICON_SMALL"
                report["checks"][name] = info
                emit(f"  {name:<11} -> same HICON as ICON_SMALL (0x{handle:X}); reuse verified")
                continue
            info = inspect_hicon(handle, expected, frames)
            inspected[handle] = info
            report["checks"][name] = info
            c = info["color"] or {}
            m = info["mask"] or {}
            p = info["pixels"]
            emit(f"  {name:<11} hIcon=0x{handle:X} GetIconInfo fIcon={info['fIcon']}: color {c.get('width')}x{c.get('height')} {c.get('planes')}plane {c.get('bits_pixel')}bpp; mask {m.get('width')}x{m.get('height')} {m.get('bits_pixel')}bpp")
            emit(f"              DrawIconEx {expected}x{expected}: visible {p['visible_pct']}% opaque {p['opaque_pct']}% dark-face {p['dark_face_pct']}% light-ink {p['light_ink_pct']}%" + (f" | vs asset: mask IoU {p.get('mask_iou_vs_asset')} alpha-exact {p.get('alpha_exact_pct_vs_asset')}% opaque-RGB-exact {p.get('opaque_rgb_exact_pct_vs_asset')}%" if "mask_iou_vs_asset" in p else ""))
            if not info["color_is_expected_32bpp"]:
                report["failures"].append(f"{name}: color bitmap is not {expected}x{expected} 32bpp (got {c})")
            if not info["mask_is_expected_size"]:
                report["failures"].append(f"{name}: mask bitmap not {expected}x{expected} (got {m})")
            if not (p["visible_pct"] >= 20 and p["dark_face_pct"] >= 5 and p["light_ink_pct"] >= 1):
                report["failures"].append(f"{name}: pixels do not resemble dark-face/light-ink clock icon: {p}")
            if "mask_iou_vs_asset" in p and (p["mask_iou_vs_asset"] < 0.95 or p["alpha_exact_pct_vs_asset"] < 95):
                report["failures"].append(f"{name}: rendered pixels differ from asset {expected}px frame: {p}")

        # --- screenshot ------------------------------------------------------
        shot = capture_window(hwnd, SHOT_PATH)
        report["screenshot"] = shot
        emit(f"SCREENSHOT {shot['path']} {shot['width']}x{shot['height']} {shot['bytes']} bytes via {shot['method']} unique-colors={shot['unique_sampled_colors']} roundtrip={shot['png_roundtrip_identical']}")
        emit(f"           sha256 {shot['sha256']}")
        if shot["unique_sampled_colors"] <= 4:
            report["failures"].append("screenshot appears blank/uniform")

        # --- exit via the UI Quit button (fallback: terminate ONLY our child)
        exit_info = try_ui_exit(hwnd, proc, cw, args.click_x, args.click_y)
        if not exit_info.get("ui_click_worked"):
            emit(f"UI click did not exit within timeout ({exit_info}); falling back to TerminateProcess on own child pid {proc.pid}")
            proc.kill()
            exit_info["exit_code"] = proc.wait(timeout=8.0)
            exit_info["method"] = "fallback: TerminateProcess on own child only"
            exit_info["ui_click_worked"] = False
        exit_info["elapsed_sec"] = round(time.monotonic() - launch_t, 2)
        report["exit"] = exit_info
        emit(f"EXIT method={exit_info['method']} target_logical_client=({args.click_x:g},{args.click_y:g}) screen_px={exit_info.get('screen_px')} exit_code={exit_info['exit_code']} elapsed={exit_info['elapsed_sec']}s ui_click={exit_info.get('ui_click_worked')}")

        time.sleep(0.5)
        remaining = tracker_processes()
        report["remaining_tracker_processes"] = remaining
        emit(f"POST-EXIT running time-tracker.exe processes: {remaining if remaining else 'none'}")
        if proc.poll() is None or remaining:
            report["failures"].append(f"isolated process still running after exit attempt: proc={proc.poll()} remaining={remaining}")

        # --- isolation / cleanup evidence -----------------------------------
        autostart_after = read_autostart_value()
        report["autostart_TimeTrackerV4_after"] = autostart_after
        emit(f"POST-EXIT HKCU Run\\{MUTEX_VALUE_NAME}: {autostart_after!r}")
        if autostart_after != autostart_before:
            report["failures"].append("autostart registry value changed during test")
        data_dir = SELFTEST_HOME / "TimeTracker" / "程序使用记录"
        pid_path = data_dir / "time-tracker.pid"
        after_tree = snapshot_tree(SELFTEST_HOME)
        changed = []
        for rel in sorted(set(before_tree) | set(after_tree)):
            b, a = before_tree.get(rel), after_tree.get(rel)
            if a is None:
                changed.append(f"removed {rel}")
            elif b is None:
                changed.append(f"created {rel} ({a['bytes']}B)")
            elif b["bytes"] != a["bytes"] or b["mtime_ns"] != a["mtime_ns"]:
                changed.append(f"modified {rel} ({b['bytes']}B -> {a['bytes']}B)")
        report["selftest_home_changes"] = changed
        report["pid_file_exists_after"] = pid_path.exists()
        emit(f"ISOLATED DATA DIR: {data_dir}")
        emit(f"ISOLATED PROFILE CHANGES: " + ("; ".join(changed) if changed else "none"))
        emit(f"PID FILE after exit: {'still present ' + str(pid_path) if pid_path.exists() else 'removed (clean shutdown)'}")
        if pid_path.exists():
            report["failures"].append("time-tracker.pid still present after process exit")
        log_path = data_dir / "time-tracker.log"
        try:
            log_tail = log_path.read_text(encoding="utf-8", errors="replace").splitlines()[-8:]
        except OSError as exc:
            log_tail = [f"<cannot read log: {exc}>"]
        report["isolated_log_tail"] = log_tail
        emit("ISOLATED LOG TAIL:")
        for line in log_tail:
            emit("  " + line)
        if not any("selftest-home" in line and "数据库" in line for line in log_tail):
            report["failures"].append("isolated log does not prove the DB path is under target/selftest-home")
    except Exception as exc:
        report["failures"].append(f"{type(exc).__name__}: {exc}")
        emit(f"ERROR: {type(exc).__name__}: {exc}")
    finally:
        if proc is not None and proc.poll() is None:
            emit(f"CLEANUP: terminating only own child pid={proc.pid}")
            try:
                proc.kill()
                proc.wait(timeout=8.0)
            except Exception as exc2:
                emit(f"CLEANUP ERROR: {exc2}")
            report.setdefault("exit", {})["method"] = "cleanup fallback: TerminateProcess own child"
            report["checks"]["cleanup_forced_own_child"] = True

    ok = not report["failures"]
    report["pass"] = ok
    exit_label = exit_info.get("method", "n/a") if exit_info else "n/a"
    emit(f"RESULT: {'PASS' if ok else 'FAIL'} - runtime window icons " + (f"verified; exit={exit_label}" if ok else f"failures={report['failures']}"))
    REPORT_TXT.write_text("\n".join(lines) + "\n", encoding="utf-8")
    REPORT_JSON.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
