#!/usr/bin/env python3
"""Presses keys on a Mac in a finished program whose settings are in front of its first window.

    cargo build -p mosaic_cli && python3 crates/mosaic_cli/tests/examples/front_window.py [folder]

The window in front hears a key first, and what it doesn't use is for the menus of the first one. The windows say in their titles what they have heard.
"""

import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
PROGRAM = """import std.input.{Command, Shortcut}
import std.ui.{BarMenu, MenuBar}

app Two {
  id = "org.example.two"
  window Main(title: "Main") { Home() }
  window Side(title: "Side", width: 300px, height: 200px) { Settings() }
}

component Home {
  consume window
  state saved = 0
  state opened = 0
  page(title: "Main $saved $opened")
  mount { window.open(.side) }
  Column {
    MenuBar(
      menus: [BarMenu("File", [Command("Save", keys: Shortcut("s"), run: () => saved += 1)])],
      settings: Command("Settings", keys: Shortcut(","), run: () => opened += 1),
    )
    Text("Main")
  }
}

component Settings {
  state heard = 0
  page(title: "Side $heard")
  Column(commands: [Command("Mine", keys: Shortcut(","), run: () => heard += 1)]) { Text("Side") }
}
"""


def script(text):
    done = subprocess.run(["osascript", "-e", f'tell application "System Events" to {text}'], capture_output=True, text=True, timeout=60)
    return done.stdout.strip() or done.stderr.strip()


def main():
    folder = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/front-window").resolve()
    folder.mkdir(parents=True, exist_ok=True)
    source = folder / "two.mos"
    source.write_text(PROGRAM)
    mosaic = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug/mosaic"
    subprocess.run([mosaic, "build", source, "--target", "macos", "--out", folder / "out", "--color", "never"], check=True)
    program = next(path for path in (folder / "out").rglob("*.app/Contents/MacOS/*") if path.is_file())
    process = subprocess.Popen([program])
    its = f"(first process whose unix id is {process.pid})"

    def titles(wanted):
        """Those of the windows, the one in front first."""
        end = time.monotonic() + 30
        while (seen := script(f"get name of every window of {its}")) != wanted:
            if time.monotonic() > end or process.poll() is not None:
                sys.exit(f"{seen!r} instead of {wanted!r}, ended: {process.poll()}")
            time.sleep(0.2)
        print(f"  {seen}")

    try:
        titles("Side 0, Main 0 0")
        script(f"set frontmost of {its} to true")
        for key, wanted in (
            # Both have it.
            (",", "Side 1, Main 0 0"),
            # Only the menus have it.
            ("s", "Side 1, Main 1 0"),
            # This closes the window in front.
            ("w", "Main 1 0"),
            (",", "Main 1 1"),
        ):
            print(f"Command and {key}")
            script(f'keystroke "{key}" using command down')
            titles(wanted)
        time.sleep(1)
        # Nothing was heard twice.
        titles("Main 1 1")
    finally:
        process.kill()


main()
