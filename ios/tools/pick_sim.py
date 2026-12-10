"""Picks an iPhone simulator on the newest iOS runtime (a Pro model when there is one).
stdin: `xcrun simctl list devices available -j`; stdout: the device UDID."""
import json
import sys

devices = json.load(sys.stdin)["devices"]
best = None
for runtime, devs in devices.items():
    if ".iOS-" not in runtime:
        continue
    version = tuple(int(x) for x in runtime.split(".iOS-")[-1].split("-") if x.isdigit())
    for dev in devs:
        name = dev.get("name", "")
        if not name.startswith("iPhone"):
            continue
        score = (version, "Pro" in name and "Max" not in name, name)
        if best is None or score > best[0]:
            best = (score, dev["udid"], name, runtime)
if best is None:
    sys.exit("no iPhone simulator available")
print(f"{best[2]} / {best[3]}", file=sys.stderr)
print(best[1])
