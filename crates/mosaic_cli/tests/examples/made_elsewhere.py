#!/usr/bin/env python3
"""Makes programs for Windows on another system, and starts them on Windows.

    cargo build -p mosaic_cli && python3 crates/mosaic_cli/tests/examples/made_elsewhere.py make <folder>
    python crates/mosaic_cli/tests/examples/made_elsewhere.py start <folder>

One shows a text. The other one asks a server, keeps a secret and a file, and says in its title what came of that.
"""

import http.server
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
PORT = 8765

TEXT = """app Plain {
  id = "org.example.plain"
  window Main(title: "Plain text") { Text("Hello") }
}
"""

SERVICES = """import std.secrets.{secrets}

component Home {
  consume http, secrets, storage
  state said = "waits"
  page(title: "Services: $said")
  Text(said)
  mount {
    storage.set("a", "stored")
    let _ = await secrets.set("a", "secret")
    let kept = if let .ok(text) = await secrets.get("a") { text ?? "nothing" } else { "no secret" }
    let got = if let .ok(answer) = await http.get("http://127.0.0.1:PORT/") { answer.text } else { "no answer" }
    said = "${storage.get("a") ?? "nothing"}, $kept, $got"
  }
}

app Served {
  id = "org.example.served"
  window Main(title: "Services") { Home() }
}
"""

# Each program, and the title that its window has in the end.
ALL = {"text": (TEXT, "Plain text"), "services": (SERVICES.replace("PORT", str(PORT)), "Services: stored, secret, answered")}


def make(folder):
    mosaic = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug/mosaic"
    for name, (text, _) in ALL.items():
        place = folder / name
        place.mkdir(parents=True)
        source = place / f"{name}.mos"
        source.write_text(text)
        subprocess.run([mosaic, "build", source, "--target", "windows", "--out", place / "out", "--color", "never"], check=True)


class Server(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Length", "8")
        self.end_headers()
        self.wfile.write(b"answered")


def titles(process):
    """Those of the windows of a process that can be seen."""
    import ctypes
    from ctypes import wintypes

    user = ctypes.windll.user32
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def look(window, _):
        owner, text = wintypes.DWORD(), ctypes.create_unicode_buffer(500)
        user.GetWindowThreadProcessId(window, ctypes.byref(owner))
        if owner.value == process and user.IsWindowVisible(window):
            user.GetWindowTextW(window, text, 500)
            found.append(text.value)
        return True

    user.EnumWindows(look, 0)
    return found


def start(folder):
    server = http.server.HTTPServer(("127.0.0.1", PORT), Server)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    wrong = []
    for name, (_, title) in ALL.items():
        programs = [path for path in (folder / name / "out").rglob("*.exe")]
        assert len(programs) == 1, programs
        print(f"{name}: {programs[0].stat().st_size:,} bytes")
        process = subprocess.Popen([programs[0]])
        end = time.monotonic() + 30
        while title not in (seen := titles(process.pid)) and process.poll() is None and time.monotonic() < end:
            time.sleep(0.2)
        # It also has to stay.
        time.sleep(2)
        print(f"  windows: {seen}, ended: {process.poll()}")
        if title not in seen or process.poll() is not None:
            wrong.append(name)
        process.kill()
    if wrong:
        sys.exit(f"wrong: {', '.join(wrong)}")


{"make": make, "start": start}[sys.argv[1]](Path(sys.argv[2]).resolve())
