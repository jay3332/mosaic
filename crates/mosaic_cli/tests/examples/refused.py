#!/usr/bin/env python3
"""Says no when a program for Android asks for the microphone and the camera, and looks whether it goes on.

    cargo build -p mosaic_cli && python3 crates/mosaic_cli/tests/examples/refused.py [folder]

Needs what `mosaic build --target android` needs, and an emulator with Android 10 or newer that adb sees. The first time somebody chooses "Don't
allow". The second time the system says no without a question, as after "Don't allow" twice.
"""

import os
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
ID = "org.example.refused"
PROGRAM = """import std.media.{camera, microphone}

component Home {
  consume camera, microphone
  state heard = "waits"
  state seen = "waits"
  Column {
    Text("Microphone $heard")
    Text("Camera $seen")
  }
  mount {
    let recorded = await microphone.record(at_most: 1s)
    heard = if let .error(why) = recorded {
      if why == .refused { "refused" } else { why.message }
    } else {
      "recorded"
    }
    let problem = await camera.follow()
    seen = if problem == .refused { "refused" } else { problem.message }
  }
}

app Refused {
  id = "org.example.refused"
  microphone_reason = "To hear you."
  camera_reason = "To see you."
  window Main(title: "Refused") { Home() }
}
"""


def adb(*command):
    tool = Path(os.environ["ANDROID_HOME"]) / "platform-tools/adb"
    done = subprocess.run([tool, *command], capture_output=True, timeout=120)
    return (done.stdout + done.stderr).decode(errors="replace")


def screen_with(wanted):
    """What is on the screen, as soon as this is there."""
    text = ""
    for _ in range(30):
        text = adb("exec-out", "uiautomator", "dump", "/dev/tty")
        if re.search(wanted, text):
            return text
        # The launcher of the emulator can be slow after the start, and its dialog is in front of everything.
        button = re.search(r'resource-id="android:id/aerr_close"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', text)
        if button and "Launcher isn't responding" in text:
            left, top, right, bottom = map(int, button.groups())
            adb("shell", "input", "tap", str((left + right) // 2), str((top + bottom) // 2))
        time.sleep(1)
    print(adb("logcat", "-d", "-t", "200"))
    sys.exit(f"{wanted} isn't there: {text[:6000]}")


def start():
    print(adb("shell", "am", "start", "-W", "-n", f"{ID}/dev.mosaic.MosaicActivity"))


def goes_on(when):
    screen_with("Microphone refused")
    screen_with("Camera refused")
    if not adb("shell", "pidof", ID).strip():
        sys.exit(f"{when}: the program has ended")
    print(f"{when}: refused, and the program goes on")


def main():
    folder = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/refused").resolve()
    folder.mkdir(parents=True, exist_ok=True)
    source = folder / "refused.mos"
    source.write_text(PROGRAM)
    mosaic = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug/mosaic"
    subprocess.run([mosaic, "build", source, "--target", "android", "--out", folder / "out", "--color", "never"], check=True)
    adb("uninstall", ID)
    print(adb("install", str(next((folder / "out").rglob("*.apk")))))

    start()
    for name in ("RECORD_AUDIO", "CAMERA"):
        # The question for the camera comes after the answer for the microphone.
        if name == "CAMERA":
            screen_with("Microphone refused")
        question = screen_with(r"permission_deny\w*button")
        node = next(node for node in re.findall(r"<node[^>]*>", question) if re.search(r"permission_deny\w*button", node))
        left, top, right, bottom = map(int, re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', node).groups())
        adb("shell", "input", "tap", str((left + right) // 2), str((top + bottom) // 2))
    goes_on("somebody said no")

    adb("shell", "am", "force-stop", ID)
    for name in ("RECORD_AUDIO", "CAMERA"):
        print(adb("shell", "pm", "set-permission-flags", ID, f"android.permission.{name}", "user-fixed"), end="")
    start()
    goes_on("the system said no by itself")


main()
