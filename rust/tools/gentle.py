"""gentle.py <cwd> <command...>: run it at idle priority inside a job capped at 3 GB, and end it
if the PC's free commit drops under 2.5 GB. Refuses to start under 4 GB. For building while VRChat runs."""
import ctypes
import subprocess
import sys
import time
from ctypes import wintypes

k = ctypes.WinDLL("kernel32", use_last_error=True)


class MEM(ctypes.Structure):
    _fields_ = [("len", wintypes.DWORD), ("load", wintypes.DWORD)] + [(n, ctypes.c_uint64) for n in (
        "phys", "phys_free", "commit", "commit_free", "virt", "virt_free", "ext")]


class BASIC(ctypes.Structure):
    _fields_ = [("a", ctypes.c_int64), ("b", ctypes.c_int64), ("flags", wintypes.DWORD), ("c", ctypes.c_size_t),
                ("d", ctypes.c_size_t), ("e", wintypes.DWORD), ("f", ctypes.c_size_t), ("prio", wintypes.DWORD), ("g", wintypes.DWORD)]


class EXT(ctypes.Structure):
    _fields_ = [("basic", BASIC), ("io", ctypes.c_uint64 * 6), ("proc_mem", ctypes.c_size_t), ("job_mem", ctypes.c_size_t),
                ("peak_proc", ctypes.c_size_t), ("peak_job", ctypes.c_size_t)]


def free_gb():
    m = MEM()
    m.len = ctypes.sizeof(m)
    k.GlobalMemoryStatusEx(ctypes.byref(m))
    return m.commit_free / 2**30


KILL_ON_CLOSE, JOB_MEMORY, PRIORITY = 0x2000, 0x200, 0x20
IDLE = 0x40
if free_gb() < 4:
    sys.exit(f"only {free_gb():.1f} GB free: not started")
k.CreateJobObjectW.restype = wintypes.HANDLE
job = wintypes.HANDLE(k.CreateJobObjectW(None, None))
x = EXT()
x.basic.flags = KILL_ON_CLOSE | JOB_MEMORY | PRIORITY
x.basic.prio = IDLE
x.job_mem = 3 << 30
if not k.SetInformationJobObject(job, 9, ctypes.byref(x), ctypes.sizeof(x)):
    sys.exit(f"no job: {ctypes.get_last_error()}")
if not k.AssignProcessToJobObject(job, wintypes.HANDLE(-1)):       # this process and all it starts
    sys.exit(f"not in the job: {ctypes.get_last_error()}")
t, low = time.time(), 99.0
p = subprocess.Popen(sys.argv[2:], cwd=sys.argv[1])
while p.poll() is None:
    low = min(low, free_gb())
    if free_gb() < 2.5:
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(p.pid)], capture_output=True)
        sys.exit(f"STOPPED: free memory fell to {low:.1f} GB")
    time.sleep(0.3)
k.QueryInformationJobObject(job, 9, ctypes.byref(x), ctypes.sizeof(x), None)
print(f"[exit {p.returncode}, {time.time() - t:.0f} s, peak {x.peak_job / 2**30:.1f} GB, free never under {low:.1f} GB]", flush=True)
sys.exit(p.returncode)
