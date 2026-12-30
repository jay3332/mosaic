#!/usr/bin/env python3
"""Builds a program for phones with `mosaic build`, starts it on a simulated one, and looks at whether it is there.

    python3 crates/mosaic_cli/tests/examples/phone.py ios|android [folder for the pictures] [name of one program]

iOS needs a Mac with Xcode; the simulator has no window. Android needs $ANDROID_HOME with an NDK, a JDK, and a device or emulator that adb sees.
"""

import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
# With what a screen reader finds in it.
PROGRAMS = [
    ("todo", ROOT / "examples/todo.mos", "New item"),
    ("album", ROOT / "examples/album.mos", None),
    ("secrets", Path(__file__).parent / "secrets.mos", "All secrets are fine"),
    ("unlock", Path(__file__).parent / "unlock", "Nothing is set up"),
]


def run(*command, **more):
    done = subprocess.run([str(part) for part in command], capture_output=True, timeout=900, **more)
    if done.returncode:
        text = (done.stdout + done.stderr).decode(errors="replace")
        sys.exit(f"{' '.join(map(str, command))} ended with {done.returncode}\n{text[-4000:]}")
    return done.stdout


def build(system, path, out):
    shutil.rmtree(out, ignore_errors=True)
    mosaic = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug/mosaic"
    print(run(mosaic, "build", path, "--target", system, "--out", out).decode(), end="")


def launch(device, id, *options):
    """Right after a program was installed, the simulator sometimes finds no process for it. The program hasn't run then, and starts the next time."""
    for _ in range(3):
        done = subprocess.run(["xcrun", "simctl", "launch", *options, device, id], capture_output=True, timeout=900)
        text = (done.stdout + done.stderr).decode(errors="replace")
        if not done.returncode:
            return
        if "domain=NSPOSIXErrorDomain, code=3" not in text:
            break
        print(f"{id} had no process yet")
        time.sleep(3)
    sys.exit(f"{id} doesn't start\n{text[-4000:]}")


def on_ios(name, _, out, pictures):
    device = os.environ.get("MOSAIC_PHONE") or next(
        phone["udid"]
        for system, all in sorted(json.loads(run("xcrun", "simctl", "list", "devices", "available", "-j"))["devices"].items(), reverse=True)
        if "iOS" in system
        for phone in all
        if "iPhone" in phone["name"]
    )
    run("xcrun", "simctl", "bootstatus", device, "-b")
    project = next(out.glob("*/*.xcodeproj"))
    made = out.parent / f"{name}-app"
    # The keychain of the simulator is only there for an app that is signed, if only by this computer.
    signed = ["CODE_SIGN_STYLE=Manual", "CODE_SIGN_IDENTITY=-"] if name == "secrets" else ["CODE_SIGNING_ALLOWED=NO"]
    # As the store wants it, and for the simulator.
    for sdk in ("iphoneos", "iphonesimulator"):
        run("xcodebuild", "-quiet", "-project", project, "-alltargets", "-configuration", "Release", "-sdk", sdk, f"SYMROOT={made}", *(signed if sdk == "iphonesimulator" else ["CODE_SIGNING_ALLOWED=NO"]))
    app = next(made.glob("Release-iphonesimulator/*.app"))
    id = run("plutil", "-extract", "CFBundleIdentifier", "raw", app / "Info.plist").decode().strip()
    run("xcrun", "simctl", "install", device, app)
    said = pictures / f"ios-{name}.log"
    launch(device, id, f"--stderr={said}")
    time.sleep(8)
    run("xcrun", "simctl", "io", device, "screenshot", pictures / f"ios-{name}.png")
    # It follows the size of text of the person while it runs, if its `app` says so.
    run("xcrun", "simctl", "ui", device, "content_size", "accessibility-large")
    time.sleep(3)
    run("xcrun", "simctl", "io", device, "screenshot", pictures / f"ios-{name}-large.png")
    run("xcrun", "simctl", "ui", device, "content_size", "large")
    there = run("xcrun", "simctl", "spawn", device, "launchctl", "list").decode()
    if f"UIKitApplication:{id}[" not in there:
        sys.exit(f"{name} has ended by itself\n{said.read_text() if said.exists() else ''}")
    run("xcrun", "simctl", "terminate", device, id)


def on_android(name, words, out, pictures):
    package = next(out.glob("*.apk"))
    if not list(out.glob("*.aab")):
        sys.exit("there is no .aab")
    adb = Path(os.environ["ANDROID_HOME"]) / "platform-tools/adb"
    before = set(run(adb, "shell", "pm", "list", "packages", "-3").decode().split())
    run(adb, "install", "-r", package)
    id = (set(run(adb, "shell", "pm", "list", "packages", "-3").decode().split()) - before).pop().removeprefix("package:")
    run(adb, "logcat", "-c")
    run(adb, "shell", "monkey", "-p", id, "-c", "android.intent.category.LAUNCHER", "1")
    seen = ""
    for _ in range(20):
        time.sleep(3)
        dump = subprocess.run([adb, "exec-out", "uiautomator", "dump", "/dev/tty"], capture_output=True, timeout=60)
        seen = dump.stdout.decode(errors="replace")
        if id in seen and (words is None or words in seen):
            break
    (pictures / f"android-{name}.png").write_bytes(run(adb, "exec-out", "screencap", "-p"))
    log = run(adb, "logcat", "-d").decode(errors="replace")
    (pictures / f"android-{name}.log").write_text(log)
    if not subprocess.run([adb, "shell", "pidof", id], capture_output=True).stdout.strip():
        lines = [line for line in log.splitlines() if "mosaic" in line or "AndroidRuntime" in line or "DEBUG" in line]
        sys.exit("\n".join([f"{name} has ended by itself", *lines[-40:]]))
    if words and words not in seen:
        sys.exit(f"{name} doesn't say {words!r}:\n{seen[:3000]}")
    run(adb, "uninstall", id)


def main():
    system = sys.argv[1]
    pictures = Path(sys.argv[2] if len(sys.argv) > 2 else ROOT / "target/phones").resolve()
    pictures.mkdir(parents=True, exist_ok=True)
    for name, path, words in PROGRAMS:
        if sys.argv[3:] and name not in sys.argv[3:]:
            continue
        out = pictures / f"{system}-{name}"
        build(system, path, out)
        {"ios": on_ios, "android": on_android}[system](name, words, out, pictures)
        print(f"fine: {name} on {system}")


main()
