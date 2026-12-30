#!/usr/bin/env python3
"""Builds every program in `examples` with `mosaic build`, and starts what came out.

    cargo build -p mosaic_cli && python3 crates/mosaic_cli/tests/examples/run.py

Pages are opened in Chromium without a window, if `playwright` is there for Node. Programs for terminals run in a terminal that nobody sees, and
have to end with Ctrl+C. Programs with windows are only started with `--windows`, because they appear on the screen.
"""

import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
SYSTEM = {"darwin": "macos", "win32": "windows"}.get(sys.platform, "linux")
# A program that isn't for this target, or has nothing to show, such as a file with components.
NOT_MEANT = re.compile(r"isn't made for|has no command line on|app\.missing|there is nothing to show|error\[app\.")
# How long a program has to stay alive, in seconds.
ALIVE = 4
# How long a build may take, in seconds. The first one compiles the parts of Mosaic in Rust.
PATIENCE = 900


def examples():
    folder = ROOT / "examples"
    single = [*folder.glob("*.mos"), *folder.glob("command_line/*.mos")]
    packages = [path.parent for path in folder.glob("**/mosaic.toml")]
    grouped = [path for group in ("apps", "ports") for path in (folder / group).iterdir() if path.is_dir()]
    others = [path for path in folder.iterdir() if path.is_dir() and path.name not in ("apps", "command_line", "ports") and any(path.glob("*.mos"))]
    return sorted({*single, *packages, *grouped, *others})


def name_of(path):
    """`counter`, `apps-chat`"""
    return "-".join(path.relative_to(ROOT / "examples").with_suffix("").parts)


def build(tool, path, target, out, options):
    begun = time.monotonic()
    command = [tool, "build", path, "--target", target, "--out", out, "--color", "never", *options]
    # Files, because whoever waits for the end of a pipe also waits for what a program has started and left alone.
    with tempfile.TemporaryFile() as said:
        try:
            code = subprocess.run(command, stdout=said, stderr=said, stdin=subprocess.DEVNULL, cwd=ROOT, timeout=PATIENCE).returncode
        except subprocess.TimeoutExpired:
            return 1, f"error: it isn't built after {PATIENCE} s", PATIENCE
        said.seek(0)
        text = said.read().decode("utf-8", "replace")
    return code, text, time.monotonic() - begun


def in_terminal(program, home):
    import fcntl
    import pty
    import select
    import struct
    import termios

    pid, terminal = pty.fork()
    if pid == 0:
        os.chdir(home)
        env = dict(os.environ, TERM="xterm-256color", HOME=home, XDG_DATA_HOME=home)
        os.execve(program, [program], env)
    fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
    begun, shown, asked, code = time.monotonic(), 0, 0, None
    while time.monotonic() - begun < ALIVE * 5:
        if select.select([terminal], [], [], 0.1)[0]:
            try:
                shown += len(os.read(terminal, 65536))
            except OSError:
                pass
        ended, status = os.waitpid(pid, os.WNOHANG)
        if ended:
            code = os.waitstatus_to_exitcode(status)
            break
        # A program can use Ctrl+C to copy. Twice in a second always ends it, so the later ones come faster.
        if time.monotonic() - begun > ALIVE + (asked and 1 + 0.3 * asked):
            asked += 1
            try:
                os.write(terminal, b"\x03")
            except OSError:
                pass
    else:
        os.kill(pid, signal.SIGKILL)
        os.waitpid(pid, 0)
        return "it doesn't end with Ctrl+C"
    if not asked:
        return f"it ended by itself with {code}"
    if code:
        return f"it ended with {code}"
    return "" if shown > 100 else "it shows nothing"


def in_window(program, home):
    env = dict(os.environ, HOME=home, USERPROFILE=home, APPDATA=home, LOCALAPPDATA=home, XDG_DATA_HOME=home)
    with tempfile.TemporaryFile() as said:
        running = subprocess.Popen([program], cwd=home, env=env, stdout=said, stderr=said, stdin=subprocess.DEVNULL)
        try:
            code = running.wait(ALIVE)
        except subprocess.TimeoutExpired:
            running.kill()
            running.wait()
            return ""
        said.seek(0)
        text = said.read().decode("utf-8", "replace").strip().replace("\n", " ")
        return f"it ended by itself with {code}: {text[:200]}"


def in_line(program, home):
    """A program for the command line says how it is used, and ends."""
    try:
        ran = subprocess.run([program, "--help"], cwd=home, capture_output=True, stdin=subprocess.DEVNULL, timeout=ALIVE * 5)
    except subprocess.TimeoutExpired:
        return "it doesn't end"
    return "" if ran.returncode == 0 and b"Usage: " in ran.stdout else f"it ended with {ran.returncode}: {ran.stderr[:200]}"


def the_program(folder):
    if apps := list(folder.glob("*.app")):
        return next((apps[0] / "Contents/MacOS").iterdir())
    ends = [".exe"] if SYSTEM == "windows" else [""]
    return next((path for path in folder.iterdir() if path.suffix in ends and path.is_file() and os.access(path, os.X_OK)), None)


def start(target, folder, windows):
    """What is wrong, nothing, or `None` if it wasn't started."""
    if target == SYSTEM and folder.name.startswith("command_line-"):
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as home:
            program = the_program(folder)
            return in_line(str(program), home) if program else "there is no program"
    if target == "terminal" and SYSTEM == "windows" or target == SYSTEM and not windows or target not in ("terminal", SYSTEM):
        return None
    program = the_program(folder)
    if program is None:
        # An installer.
        return None
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as home:
        return (in_terminal if target == "terminal" else in_window)(str(program), home)


def pages(names, out):
    node = shutil.which("node")
    if not node or not names:
        return {}
    # Files here too: on Windows a browser that is left alone keeps pipes open, and then the time limit has no end.
    with tempfile.TemporaryFile() as said, tempfile.TemporaryFile() as complained:
        try:
            command = [node, HERE / "pages.mjs", out, *names]
            code = subprocess.run(command, stdout=said, stderr=complained, stdin=subprocess.DEVNULL, timeout=PATIENCE).returncode
        except subprocess.TimeoutExpired:
            code = None
        said.seek(0)
        complained.seek(0)
        # Each page is a line as soon as it is finished.
        there = dict(json.loads(line) for line in said.read().decode("utf-8").splitlines() if line.endswith("]"))
        wrong = complained.read().decode("utf-8", "replace")
    if code is None:
        return {name: there.get(name, "the browser doesn't answer") for name in names}
    if code:
        if "playwright" in wrong and "Cannot find" in wrong:
            print("The pages weren't opened, because `playwright` isn't there for Node.")
            return {}
        reason = (wrong.strip().splitlines() or ["?"])[-1]
        return {name: there.get(name, f"no browser: {reason}") for name in names}
    return there


def from_elsewhere(out):
    """Starts the programs for this system that another one has built with `--out`."""
    wrong = 0
    for folder in sorted((out / SYSTEM).iterdir()):
        # They were on their way without the right to be started.
        for file in folder.iterdir():
            if not file.suffix:
                file.chmod(0o755)
        problem = start(SYSTEM, folder, True)
        wrong += problem != ""
        print(f"{folder.name}: {'there is no program' if problem is None else problem or 'fine'}")
    return 1 if wrong else 0


def main():
    # Windows writes files and pipes with an old set of letters, which has none for some messages.
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("only", nargs="*", help="parts of the paths of examples")
    parser.add_argument("--target", action="append", help="web, terminal, or the name of a system. Without it, the first two and this system")
    parser.add_argument("--windows", action="store_true", help="also start programs with windows")
    parser.add_argument("--tool", default=ROOT / "target/debug" / ("mosaic.exe" if SYSTEM == "windows" else "mosaic"), type=Path)
    parser.add_argument("--out", type=Path, help="keep the results in this folder")
    parser.add_argument("--jobs", type=int, default=min(4, os.cpu_count() or 1))
    parser.add_argument("--develop", action="store_true")
    parser.add_argument("--made", type=Path, help="build nothing, and start what another system has built for this one with `--out`")
    options = parser.parse_args()
    if options.made:
        return from_elsewhere(options.made.resolve())
    targets = options.target or ["web", "terminal", SYSTEM]
    known = {}
    for line in (HERE / "known.txt").read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            name, target, reason = line.split(" ", 2)
            for target in targets if target == "*" else [target]:
                known[name, target] = reason
    all_of_them = [path for path in examples() if not options.only or any(part in str(path) for part in options.only)]
    out = options.out or Path(tempfile.mkdtemp(prefix="mosaic-examples-"))
    out.mkdir(parents=True, exist_ok=True)
    tool = options.tool.resolve()
    rows, wrong = [], 0
    messages = {}

    def one(job):
        row = try_one(job)
        print(f"{row[1]} {name_of(row[0])}: {row[3]:.1f} s", file=sys.stderr, flush=True)
        return row

    def try_one(job):
        path, target = job
        folder = out / target / name_of(path)
        code, text, took = build(tool, path, target, folder, ["--develop"] if options.develop else [])
        if code:
            if NOT_MEANT.search(text):
                return path, target, "not meant for it", took, None
            first = next((line for line in text.splitlines() if line.startswith("error")), text[:200])
            messages[name_of(path), target] = text
            return path, target, first[:220], took, None
        size = sum(file.stat().st_size for file in folder.rglob("*") if file.is_file() and file.suffix != ".dmg")
        problem = None if target == "web" else start(target, folder, options.windows)
        return path, target, problem, took, size

    # The first one of each target compiles what all of them share.
    jobs = [(path, target) for target in targets for path in all_of_them]
    with ThreadPoolExecutor(options.jobs) as pool:
        first = [next((job for job in jobs if job[1] == target), None) for target in targets if target != "web"]
        done = list(map(one, filter(None, first)))
        done += pool.map(one, [job for job in jobs if job not in first])
    opened = pages([name_of(path) for path, target, _, _, size in done if target == "web" and size], out / "web")
    for path, target, problem, took, size in sorted(done, key=lambda row: (targets.index(row[1]), str(row[0]))):
        name = name_of(path)
        if target == "web" and size:
            problem = opened.get(name)
        reason = known.get((name, target))
        if problem == "not meant for it":
            state = "-"
        elif problem and reason:
            state = "known"
        elif problem:
            state, wrong = "WRONG", wrong + 1
        elif problem is None:
            state = "built"
        else:
            state = "fine"
            if reason:
                problem = f"works now: take its line out of known.txt ({reason})"
        rows.append((state, target, name, f"{size / 1e3:.0f} kB" if size else "", f"{took:.1f} s", problem or ""))
    for row in rows:
        print("{:6} {:9} {:18} {:>9} {:>8}  {}".format(*row))
    # A line of the table has room for the first line of a message, which often doesn't say why.
    for state, target, name, *_ in rows:
        if state == "WRONG" and (name, target) in messages:
            print(f"\n{target} {name}:\n{messages[name, target].strip()[-4000:]}\n")
    count = {state: sum(row[0] == state for row in rows) for state in ("fine", "built", "known", "WRONG", "-")}
    print(f"{count['fine']} fine, {count['built']} built and not started, {count['known']} known, {count['WRONG']} wrong, {count['-']} not meant for the target")
    if options.out is None:
        shutil.rmtree(out, ignore_errors=True)
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
