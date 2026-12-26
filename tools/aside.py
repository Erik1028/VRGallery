"""Starts a program on a desktop of its own, which nobody sees: its windows do not come up in front of
whatever is being done on this PC, and take no keys from it. DevTools reaches them all the same."""
import ctypes
import os
import subprocess
from ctypes import wintypes as w

NAME = "Default" if os.environ.get("GITHUB_ACTIONS") else "vrg-tests"      # nobody is disturbed there, and it can be pictured
_k, _u = ctypes.WinDLL("kernel32", use_last_error=True), ctypes.WinDLL("user32", use_last_error=True)
_u.CreateDesktopW.restype = w.HANDLE
_u.CreateDesktopW.argtypes = [w.LPCWSTR, w.LPCWSTR, w.LPVOID, w.DWORD, w.DWORD, w.LPVOID]


def windows():
    """Title, class and whether it shows, of every window on that desktop that has a title."""
    found = []

    @ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def each(h, _):
        title, kind = ctypes.create_unicode_buffer(200), ctypes.create_unicode_buffer(100)
        _u.GetWindowTextW(h, title, 200)
        _u.GetClassNameW(h, kind, 100)
        if title.value:
            found.append((title.value, kind.value, bool(_u.IsWindowVisible(h))))
        return True

    _u.EnumDesktopWindows(w.HANDLE(_desktop), each, 0)
    return found


class _Start(ctypes.Structure):
    _fields_ = [("cb", w.DWORD), ("r", w.LPWSTR), ("desktop", w.LPWSTR), ("title", w.LPWSTR), ("a", w.DWORD * 8), ("show", w.WORD), ("n", w.WORD), ("p", w.LPVOID), ("h", w.HANDLE * 3)]


class _Made(ctypes.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("pid", w.DWORD), ("tid", w.DWORD)]


_k.CreateProcessW.argtypes = [w.LPCWSTR, w.LPWSTR, w.LPVOID, w.LPVOID, w.BOOL, w.DWORD, w.LPVOID, w.LPCWSTR, ctypes.POINTER(_Start), ctypes.POINTER(_Made)]
_k.WaitForSingleObject.argtypes = [w.HANDLE, w.DWORD]
_k.GetExitCodeProcess.argtypes = [w.HANDLE, ctypes.POINTER(w.DWORD)]
_k.TerminateProcess.argtypes = [w.HANDLE, w.UINT]
_desktop = None


class Popen:
    """As much of subprocess.Popen as the tests use."""

    def __init__(self, args, env=None):
        global _desktop
        # it lasts as long as somebody holds it
        _desktop = _desktop or _u.CreateDesktopW(NAME, None, None, 0, 0x10000000, None)
        if not _desktop:
            raise ctypes.WinError(ctypes.get_last_error())
        start, made = _Start(cb=ctypes.sizeof(_Start), desktop="WinSta0\\" + NAME), _Made()
        block = ctypes.create_unicode_buffer("".join(f"{k}={v}\0" for k, v in sorted((env or os.environ).items(), key=lambda x: x[0].upper())) + "\0")
        if not _k.CreateProcessW(None, subprocess.list2cmdline([os.path.normpath(args[0]), *args[1:]]), None, None, False, 0x400, block, None, start, made):
            raise ctypes.WinError(ctypes.get_last_error())
        self.h, self.pid, self.returncode = made.process, made.pid, None

    def poll(self):
        return self.wait(0)

    def wait(self, timeout=None):
        if self.returncode is None and _k.WaitForSingleObject(self.h, 0xFFFFFFFF if timeout is None else int(timeout * 1000)) == 0:
            code = w.DWORD()
            _k.GetExitCodeProcess(self.h, code)
            self.returncode = code.value
        elif self.returncode is None and timeout:
            raise subprocess.TimeoutExpired("the app", timeout)
        return self.returncode

    def kill(self):
        _k.TerminateProcess(self.h, 1)
