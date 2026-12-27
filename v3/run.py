"""Time Tracker 入口。"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))


def _selftest(out_path):
    r"""打包后自检：把结果写到文件（windowed exe 没有控制台）。

    用法：AppTimer.exe --selftest D:patheport.txt
    """
    import tempfile
    import traceback
    from pathlib import Path

    lines = []
    try:
        from app import db, export, icons, import_v2, store, theme  # noqa: F401
        from app.ui import (category, chart, cumulative, history,  # noqa: F401
                            overview, pages, settings, shell, trend)
        lines.append("页面模块导入: ok (%d 个)" % len(pages.MODULES))

        conn = store.connection()
        lines.append("SQLite: ok，应用 %d 个" % len(db.cumulative(conn)))

        img = icons.extract(os.path.join(os.environ.get("SystemRoot", r"C:\Windows"),
                                         "System32", "notepad.exe"), 32)
        lines.append("图标提取: %s" % ("ok %s" % (img.size,) if img else "失败"))

        ok, info = export.export_pdf(os.path.join(tempfile.gettempdir(), "v3_selftest.pdf"))
        lines.append("PDF 导出: %s (%s)" % (ok, info))

        lines.append("scan 旧版数据: %s" % (import_v2.scan(store.data_root()),))
        try:
            from app import window
            window._write_pid()
            paths = [str(p) for p in window._pid_paths() if p.exists()]
            lines.append("pid 文件写入: ok（%d 处可写）" % len(paths))
        except Exception as exc:
            lines.append("pid 文件写入失败: %s: %s" % (type(exc).__name__, exc))
        # 配置写入（切换主题/预算都依赖它）：必须能在打包环境里落盘
        try:
            from app import config
            before = config.get_theme()
            ok_write = config.set_theme("dark")
            after = config.get_theme()
            lines.append("配置写入: set=%s, 读回=%s, 期望=dark, 错误=%s"
                         % (ok_write, after, config.last_error or "无"))
            lines.append("配置落点: %s" % " | ".join(str(p) for p in config._candidates()))
            config.set_theme(before)
        except Exception as exc:
            lines.append("配置写入异常: %s: %s" % (type(exc).__name__, exc))
        # 逐项探测注册表/启动文件夹的权限，定位到底哪一步被拦
        try:
            import winreg
            from pathlib import Path as _P
            detail = []
            try:
                k = winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Run", 0, winreg.KEY_SET_VALUE)
                detail.append("OpenKey=ok")
                try:
                    winreg.SetValueEx(k, "AppTimerProbe", 0, winreg.REG_SZ, "x")
                    detail.append("SetValue=ok")
                    winreg.DeleteValue(k, "AppTimerProbe")
                except OSError as e:
                    detail.append("SetValue=%s" % e)
                winreg.CloseKey(k)
            except OSError as e:
                detail.append("OpenKey=%s" % e)
            try:
                k2 = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Run")
                detail.append("CreateKey=ok")
                winreg.CloseKey(k2)
            except OSError as e:
                detail.append("CreateKey=%s" % e)
            try:
                startup_dir = _P(os.environ.get("APPDATA", "")) / "Microsoft" / "Windows" / "Start Menu" / "Programs" / "Startup"
                probe = startup_dir / "_apptimer_probe.txt"
                probe.write_text("x", encoding="utf-8")
                probe.unlink()
                detail.append("启动文件夹=ok")
            except OSError as e:
                detail.append("启动文件夹=%s" % e)
            lines.append("权限探测: " + " | ".join(detail))
        except Exception as exc:
            lines.append("权限探测异常: %s" % exc)
        # 开机自启：关→开→关 能否往返（打包环境里注册表写入可能被拦）
        try:
            from app import startup
            was = startup.is_enabled()
            ok_off, err_off = startup.set_enabled(False)
            ok_on, err_on = startup.set_enabled(True)
            ok_off2, err_off2 = startup.set_enabled(False)
            lines.append("开机自启往返: 关=%s 开=%s 再关=%s 错误=%s 命令=%s"
                         % (ok_off, ok_on, ok_off2, err_on or err_off or "无",
                            startup._command()))
            if not ok_on:
                lines.append("  → 写入被拒：以管理员身份运行本程序后可解决")
            if was:
                startup.set_enabled(True)
        except Exception as exc:
            lines.append("开机自启异常: %s: %s" % (type(exc).__name__, exc))
        # 进程身份：完整性级别/会话/是否提权——托盘注册被拒时最常是这些差异
        try:
            import ctypes as _ct
            import ctypes.wintypes as _wt
            k32 = _ct.windll.kernel32
            advapi = _ct.windll.advapi32
            sid = k32.WTSGetActiveConsoleSessionId()
            pid_sess = _wt.DWORD()
            k32.ProcessIdToSessionId(k32.GetCurrentProcessId(), _ct.byref(pid_sess))
            tok = _wt.HANDLE()
            advapi.OpenProcessToken(k32.GetCurrentProcess(), 0x0008, _ct.byref(tok))
            size = _wt.DWORD(0)
            advapi.GetTokenInformation(tok, 25, None, 0, _ct.byref(size))   # TokenIntegrityLevel
            buf = _ct.create_string_buffer(size.value or 64)
            advapi.GetTokenInformation(tok, 25, buf, size, _ct.byref(size))
            sid_ptr = _ct.cast(buf, _ct.POINTER(_ct.c_void_p))[0]
            count = _ct.cast(sid_ptr, _ct.POINTER(_ct.c_ubyte))[1]
            rid = _ct.cast(sid_ptr + 8 + 4 * (count - 1), _ct.POINTER(_ct.c_uint))[0]
            lines.append("进程身份: 会话=%s(控制台=%s) 完整性RID=0x%X 管理员=%s"
                         % (pid_sess.value, sid, rid, bool(_ct.windll.shell32.IsUserAnAdmin())))
        except Exception as exc:
            lines.append("进程身份探测失败: %s" % exc)
        # 托盘图标（内存 HICON）+ 气泡通知：打包版最容易退化或失效的两处
        try:
            from app import tray as tray_mod
            ic = tray_mod.hicon_from_image(tray_mod.icon_image(32))
            lines.append("托盘图标: hicon=%s" % ("ok" if ic else "失败"))
            probe = tray_mod.Tray(lambda: None, lambda: None)
            started = probe.start()
            lines.append("托盘注册: %s (ok=%s)" % (started, probe.ok))
            sent = probe.notify("Time Tracker · 自检", "如果你看到这条，通知是通的")
            lines.append("气泡通知: %s" % sent)
            lines.append("托盘诊断: " + " | ".join(tray_mod.diagnose()))
            import time as _t
            _t.sleep(0.6)
            probe.stop()
        except Exception as exc:
            lines.append("托盘探测异常: %s: %s" % (type(exc).__name__, exc))
            lines.append(traceback.format_exc()[-700:])
        # 诊断 0：令牌里有没有沙箱组（这一步能判断"是环境限制还是程序问题"）
        try:
            import subprocess as _sp
            out = _sp.run(["whoami", "/groups"], capture_output=True, text=True,
                          encoding="mbcs", errors="replace").stdout
            sandboxed = "CodexSandbox" in out
            lines.append("令牌沙箱组: %s" % ("有（当前进程被沙箱限制）" if sandboxed else "无"))
        except Exception as exc:
            lines.append("令牌检查失败: %s" % exc)
        # 诊断：进程身份 + 三处关键写入（定位到底是谁在拦）
        try:
            import ctypes as _ct
            import ctypes.wintypes as _wt
            k32 = _ct.windll.kernel32
            adv = _ct.windll.advapi32

            # 完整性级别
            h = _wt.HANDLE()
            _TOKEN_QUERY = 0x0008
            adv.OpenProcessToken(k32.GetCurrentProcess(), _TOKEN_QUERY, _ct.byref(h))
            size = _wt.DWORD(0)
            adv.GetTokenInformation(h, 25, None, 0, _ct.byref(size))   # TokenIntegrityLevel
            buf = _ct.create_string_buffer(size.value)
            ok_ti = adv.GetTokenInformation(h, 25, buf, size, _ct.byref(size))
            rid = -1
            if ok_ti:
                sid = _ct.cast(buf, _ct.POINTER(_ct.c_void_p))[0]
                n = _ct.cast(sid, _ct.POINTER(_ct.c_ubyte))[1]
                rid = _ct.cast(sid + 8 + 4 * (n - 1), _ct.POINTER(_ct.c_uint))[0]
            sess = _wt.DWORD()
            k32.ProcessIdToSessionId(k32.GetCurrentProcessId(), _ct.byref(sess))
            lines.append("进程身份: 完整性RID=0x%X 会话=%s 管理员=%s"
                         % (rid, sess.value, bool(_ct.windll.shell32.IsUserAnAdmin())))

            # 三处关键写入
            import tempfile, os as _os
            for label, path in (
                    ("%TEMP%", _os.path.join(tempfile.gettempdir(), "_apptimer_probe.txt")),
                    ("LOCALAPPDATA", _os.path.join(_os.environ.get("LOCALAPPDATA", ""), "_apptimer_probe.txt")),
                    ("数据目录", _os.path.join(str(store.data_root()), "_apptimer_probe.txt"))):
                try:
                    with open(path, "w", encoding="utf-8") as f:
                        f.write("x")
                    _os.remove(path)
                    lines.append("写入 %s: ok (%s)" % (label, path))
                except OSError as exc:
                    lines.append("写入 %s: 失败 %s (%s)" % (label, exc, path))
        except Exception as exc:
            lines.append("身份/写入诊断异常: %s: %s" % (type(exc).__name__, exc))
        lines.append("frozen: %s" % getattr(sys, "frozen", False))
    except Exception:
        lines.append("异常:\n" + traceback.format_exc())
    Path(out_path).write_text("\n".join(lines), encoding="utf-8")
    return 0


def _clean_stale_mei():
    """单文件版会把运行时解压到 exe 旁边的 _MEIxxxx；被强杀就会留下，这里顺手清掉旧的。"""
    import shutil
    import time
    from pathlib import Path

    if not getattr(sys, "frozen", False):
        return
    try:
        current = Path(getattr(sys, "_MEIPASS", "")).resolve()
        base = Path(sys.executable).resolve().parent
    except OSError:
        return
    for path in base.glob("_MEI*"):
        try:
            if not path.is_dir() or path.resolve() == current:
                continue
            if time.time() - path.stat().st_mtime < 120:   # 2 分钟内的可能还在用
                continue
            shutil.rmtree(path, ignore_errors=True)
        except OSError:
            pass


def main():
    _clean_stale_mei()
    if len(sys.argv) > 2 and sys.argv[1] == "--selftest":
        sys.exit(_selftest(sys.argv[2]))
    from app.window import main as run_app
    run_app(silent="--silent" in sys.argv)


if __name__ == "__main__":
    main()