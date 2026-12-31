"""What the programs that try something on an emulator for Android have in common."""

import os
import re
import subprocess
import sys
from pathlib import Path


def adb(*command):
    tool = Path(os.environ["ANDROID_HOME"]) / "platform-tools/adb"
    done = subprocess.run([tool, *map(str, command)], capture_output=True, timeout=120)
    return (done.stdout + done.stderr).decode(errors="replace")


def close_launcher(screen):
    """Its own launcher can be slow after the start, and the dialog about it is in front of everything. Nothing is done about other programs."""
    button = re.search(r'resource-id="android:id/aerr_close"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', screen)
    if button and "Launcher isn't responding" in screen:
        left, top, right, bottom = map(int, button.groups())
        adb("shell", "input", "tap", (left + right) // 2, (top + bottom) // 2)


def trouble(log, id):
    """Where the system says that this program has crashed, in Java or elsewhere, or didn't answer."""
    id = re.escape(id)
    return re.findall(rf".*(?:ANR in {id}\b|AndroidRuntime: Process: {id}\b|>>> {id} <<<).*", log)


def check_program(id):
    """`emulator.sh` turns off the dialogs that would say so on the screen."""
    log = adb("logcat", "-d")
    found = trouble(log, id)
    if found or not adb("shell", "pidof", id).strip():
        lines = [line for line in log.splitlines() if re.search(r" [EF] (AndroidRuntime|DEBUG|ActivityManager)\b|mosaic", line)]
        sys.exit("\n".join([f"{id} has crashed, or didn't answer:" if found else f"{id} has ended by itself", *found, *lines[-40:]]))
