"""Run the whole test suite, each file in a process of its own, a few at a time.

    python tools/run_tests.py [-j 4] [name ...]      names: parts of file names, e.g. phone home

Two reasons not to hand pytest the lot at once: some of the window tests, run one after
another in ONE process, end in a heap corruption inside Qt that none of them causes alone;
and the files do not depend on each other, so side by side they take a quarter of the time.
"""
import argparse
import glob
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def run(path):
    t = time.monotonic()
    try:
        r = subprocess.run([sys.executable, "-m", "pytest", "-q", "-p", "no:cacheprovider", path],
                           cwd=ROOT, capture_output=True, text=True, encoding="utf-8",
                           errors="replace", timeout=600)
        code, out = r.returncode, r.stdout + r.stderr
    except subprocess.TimeoutExpired:
        code, out = -1, "timed out after 10 minutes"
    return path, code, out, time.monotonic() - t


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("-j", type=int, default=min(4, os.cpu_count() or 2))
    ap.add_argument("names", nargs="*")
    a = ap.parse_args()
    files = sorted(glob.glob(os.path.join(ROOT, "tests", "test_*.py")), key=os.path.getsize, reverse=True)
    if a.names:
        files = [f for f in files if any(n in os.path.basename(f) for n in a.names)]
    if not files:
        sys.exit("no test files match")
    passed, bad, t = 0, [], time.monotonic()
    with ThreadPoolExecutor(a.j) as pool:
        for path, code, out, took in pool.map(run, files):
            m = re.search(r"(\d+) passed", out)
            passed += int(m.group(1)) if m else 0
            name = os.path.basename(path)
            print(f"{'ok  ' if code == 0 else 'FAIL'}  {name:32} {m.group(0) if m else '-':>12}  {took:5.1f} s", flush=True)
            if code != 0:
                bad.append(name)
                print(out[-6000:], flush=True)
    print(f"\n{passed} passed in {len(files)} files, {time.monotonic() - t:.0f} s")
    if bad:
        sys.exit("failed: " + ", ".join(bad))


if __name__ == "__main__":
    main()
