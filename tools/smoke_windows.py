"""Exercise the release EXE on a private Windows desktop. Standard library only."""
import ctypes as c
from ctypes import wintypes as w
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

user = c.WinDLL("user32", use_last_error=True)
kernel = c.WinDLL("kernel32", use_last_error=True)


def api(lib, name, result, *args):
    fn = getattr(lib, name)
    fn.restype, fn.argtypes = result, args
    return fn


class Startup(c.Structure):
    _fields_ = [("size", w.DWORD), ("reserved", w.LPWSTR), ("desktop", w.LPWSTR),
                ("title", w.LPWSTR), *[(n, w.DWORD) for n in
                ("x", "y", "width", "height", "chars_x", "chars_y", "fill", "flags")],
                ("show", w.WORD), ("reserved_len", w.WORD), ("reserved_ptr", c.c_void_p),
                ("stdin", w.HANDLE), ("stdout", w.HANDLE), ("stderr", w.HANDLE)]


class Process(c.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE),
                ("pid", w.DWORD), ("tid", w.DWORD)]


def check(result):
    if not result:
        raise c.WinError(c.get_last_error())
    return result


def until(test, label):
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        value = test()
        if value:
            return value
        time.sleep(.04)
    raise AssertionError(label)


def smoke(exe, temp, style):
    api(user, "SetProcessDpiAwarenessContext", w.BOOL, w.HANDLE)(-4)
    name = f"TinyHand-test-{os.getpid()}"
    create = api(user, "CreateDesktopW", w.HANDLE, w.LPCWSTR, c.c_void_p, c.c_void_p, w.DWORD, w.DWORD, c.c_void_p)
    desktop = check(create(name, None, None, 0, 0x01FF, None))
    tid = api(kernel, "GetCurrentThreadId", w.DWORD)()
    original = api(user, "GetThreadDesktop", w.HANDLE, w.DWORD)(tid)
    switch_thread = api(user, "SetThreadDesktop", w.BOOL, w.HANDLE)
    check(switch_thread(desktop))
    find = api(user, "FindWindowW", w.HWND, w.LPCWSTR, w.LPCWSTR)
    post = api(user, "PostMessageW", w.BOOL, w.HWND, w.UINT, w.WPARAM, w.LPARAM)
    wait = api(kernel, "WaitForSingleObject", w.DWORD, w.HANDLE, w.DWORD)
    close = api(kernel, "CloseHandle", w.BOOL, w.HANDLE)
    create_process = api(kernel, "CreateProcessW", w.BOOL, w.LPCWSTR, w.LPWSTR, c.c_void_p,
                         c.c_void_p, w.BOOL, w.DWORD, c.c_void_p, w.LPCWSTR,
                         c.POINTER(Startup), c.POINTER(Process))
    si, proc = Startup(), Process()
    si.size, si.desktop = c.sizeof(si), name
    os.environ["LOCALAPPDATA"] = temp
    settings = Path(temp, "TinyHand Windows", "settings.txt")
    settings.parent.mkdir()
    settings.write_text(f"audible=0\nstyle={style}\n", encoding="utf8")
    overlay = lambda: find("TinyHand.Windows.Overlay.v1", None)
    try:
        check(create_process(str(exe), c.create_unicode_buffer(subprocess.list2cmdline([str(exe)])),
                             None, None, False, 0, None, None, c.byref(si), c.byref(proc)))
        owner = until(lambda: find("TinyHand.Windows.Controller.v1", None), "controller startup")
        window = until(overlay, "initial presenter overlay")
        until(lambda: api(user, "IsWindowVisible", w.BOOL, w.HWND)(window), "presenter visibility")
        # Allow the toolbar to retract, then exercise partial redraws at rest.
        time.sleep(3.4)
        assert overlay() == window, "animated overlay exited while idle"
        rect = w.RECT()
        check(api(user, "GetWindowRect", w.BOOL, w.HWND, c.POINTER(w.RECT))(window, c.byref(rect)))
        assert rect.right > rect.left and rect.bottom > rect.top
        xy = lambda x, y: (round(y) << 16) | (round(x) & 65535)
        check(post(window, 0x201, 1, xy(120, 120)))
        time.sleep(.13)
        if style in (25, 26):
            # Exercise a held stroke past the original timed tap and wait at rest.
            for i in range(1, 21):
                check(post(window, 0x200, 1, xy(120 + i * 4, 120 + i * 2)))
                time.sleep(.025)
            time.sleep(.3)
            check(post(window, 0x202, 0, xy(200, 160)))
        else:
            check(post(window, 0x202, 0, xy(120, 120)))
        time.sleep(.4)
        assert overlay() == window, "animated overlay exited on tap"
        # Choose the second hand through the real dock and the seventh style
        # through the gallery, then read the preference written by the app.
        scale = api(user, "GetDpiForWindow", w.UINT, w.HWND)(window) / 96
        width, height = rect.right - rect.left, rect.bottom - rect.top
        scale = max(.25, min(scale, (width - 8) / 382))
        left, top = (width - 382 * scale) / 2, height - 70 * scale

        def click(x, y):
            pos = xy(left + x * scale, top + y * scale)
            check(post(window, 0x201, 1, pos))
            check(post(window, 0x202, 0, pos))

        # On multi-monitor machines the first window may be on an inactive display.
        if rect.left <= 0 < rect.right and rect.top <= 0 < rect.bottom:
            check(post(owner, 0x312, 1, 0))
            until(lambda: not overlay(), "hide the animated pointer")
            check(post(owner, 0x312, 1, 0))
            window = until(overlay, "restore the toolbar")
            click(67, 27)
            until(lambda: "style=1\n" in settings.read_text(), "dock selection")
            click(7 + 6 * 41 + 19, 27)
            click(7 + 6 * 46 + 23, -241 + 23)
            until(lambda: "style=6\n" in settings.read_text(), "gallery selection")
        # Send a press, a dragging path and release to the actual window procedure.
        check(post(window, 0x201, 1, xy(120, 120)))
        for i in range(1, 20):
            check(post(window, 0x200, 1, xy(120 + i * 4, 120 + i * 3)))
        check(post(window, 0x202, 0, xy(200, 180)))
        check(post(owner, 0x312, 3, 0))  # Clear
        check(post(window, 0x100, 27, 0))  # Escape
        until(lambda: not overlay(), "Escape should destroy the presentation windows")
        check(post(owner, 0x312, 1, 0))  # Same message as the registered toggle
        until(overlay, "toggle should restore the overlay")
        check(post(owner, 0x10, 0, 0))
        assert wait(proc.process, 5000) == 0, "clean exit"
        code = w.DWORD()
        check(api(kernel, "GetExitCodeProcess", w.BOOL, w.HANDLE, c.POINTER(w.DWORD))(proc.process, c.byref(code)))
        assert code.value == 0, f"exit code {code.value}"
    finally:
        if proc.process:
            if wait(proc.process, 0) == 258:
                api(kernel, "TerminateProcess", w.BOOL, w.HANDLE, w.UINT)(proc.process, 1)
                wait(proc.process, 5000)
            close(proc.thread)
            close(proc.process)
        check(switch_thread(original))
        api(user, "CloseDesktop", w.BOOL, w.HANDLE)(desktop)


if __name__ == "__main__":
    for style in (27, 25, 26):  # Lava, Monster, Water
        with tempfile.TemporaryDirectory() as temp:
            smoke(Path(sys.argv[1]).resolve(), temp, style)
    print("Windows desktop smoke test passed.")
