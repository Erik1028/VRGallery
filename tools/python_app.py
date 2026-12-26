"""The Python app the tests hold this one against, VR Gallery 2.24.0: `import python_app`, and `vrgallery` is there.

It is taken out of this repository's own history, once, into target/python-2.24.0.
"""
import io
import os
import subprocess
import sys
import tarfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TAG = "v2.24.0"
HOME = os.path.join(ROOT, "target", "python-" + TAG[1:])

if not os.path.isdir(os.path.join(HOME, "vrgallery")):
    got = subprocess.run(["git", "-C", ROOT, "archive", TAG, "vrgallery", "assets"], capture_output=True)
    if got.returncode:
        sys.exit(f"The tests need the tag {TAG} (git fetch --tags): {got.stderr.decode(errors='replace').strip()}")
    os.makedirs(HOME, exist_ok=True)
    tarfile.open(fileobj=io.BytesIO(got.stdout)).extractall(HOME, filter="data")
sys.path.insert(0, HOME)
