#!/usr/bin/env python3
"""Tests all of Mosaic, one part after the other, and says what is new.

    python3 ci/whole.py                          everything, or what is left of it after it was stopped
    python3 ci/whole.py rust:mosaic_ir check     only the parts whose names begin so
    python3 ci/whole.py --again rust:mosaic_ir   also what has a result already
    python3 ci/whole.py --show golden rust:      all that these tests said

Results are kept for the last states of the files that a part depends on, in `whole/` of the target directory, so a run goes
on where the last one stopped, and a new state only runs what can come out differently. What fails is run a second time when
nothing else runs any more: if it passes then, it is called unsteady. At the end everything is compared with the table in
`docs/work/local/whole.md`, which has the names of what is known to fail. It ends with 1 if something is new.

It never changes the checkout, and leaves out what needs something that this computer doesn't have. If `ci/left_out.txt` doesn't
have what is missing, that counts as a failure.
With `WHOLE=<folder>` it tests another checkout than its own, such as an older state.
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from glob import glob
from pathlib import Path

from left_out import left_out, may_be_missing

HERE = Path(__file__).resolve().parent.parent
REPORT = HERE / "docs/work/local/whole.md"
# The checkout to test, if it isn't the one that this file is in.
ROOT = Path(os.environ.get("WHOLE", HERE)).resolve()
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
KEPT = TARGET / "whole"
MOSAIC = TARGET / "debug" / ("mosaic.exe" if os.name == "nt" else "mosaic")

# Parts of crates that are only there with a feature. Without them, whole files of tests wouldn't be built.
FEATURES = ["mosaic_interp/check", "mosaic_prove/check", "mosaic_rt/test-host", "mosaic_shell/gpu", "mosaic_tui/pictures"]

ENVIRONMENT = {
    **os.environ,
    "CARGO_TARGET_DIR": str(TARGET),
    "CARGO_INCREMENTAL": "0",
    "CARGO_TERM_COLOR": "never",
    "CARGO_PROFILE_DEV_DEBUG": "0",
    "CARGO_PROFILE_TEST_DEBUG": "0",
    # Without optimizing, deep programs need more than a thread has.
    "RUST_MIN_STACK": "16777216",
    "NO_COLOR": "1",
}

# Crates whose tests also run with optimizations, where numbers and the order of memory can come out differently.
OPTIMIZED = ["mosaic_paint", "mosaic_layout", "mosaic_text", "mosaic_solver", "mosaic_interp"]

# How long a part may take before it is stopped, in seconds.
PATIENCE = 3600


# The processes that run now. Each leads a group with all that it has started.
RUNNING = set()

# How much memory a command may take with all that it has started. Beyond it the system would end something, perhaps another part.
MEMORY = os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES") // 2 if os.path.exists("/proc/self/stat") else None


def memory_of(group):
    """What the processes of a group have in memory. Not what they have asked for: programs with AddressSanitizer reserve
    terabytes that they never use, so a limit of the system doesn't do."""
    pages = 0
    for stat in Path("/proc").glob("[0-9]*/stat"):
        try:
            fields = stat.read_text("utf-8", "replace").rpartition(")")[2].split()
        except OSError:
            continue
        if int(fields[2]) == group:
            pages += int(fields[21])
    return pages * os.sysconf("SC_PAGE_SIZE")


def finish(process, patience):
    """Waits for a process. Gives the number that it ends with, or none, and why it didn't come to its end."""
    end = time.time() + patience
    while time.time() < end:
        try:
            return process.wait(2), ""
        except subprocess.TimeoutExpired:
            if MEMORY and memory_of(process.pid) > MEMORY:
                return None, f"\nstopped, because it took more than {MEMORY >> 30} GB of memory"
    return None, f"\nstopped, because it took longer than {patience} s"


def end_group(process):
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass


def run(command, folder=ROOT, more=None, patience=PATIENCE):
    """Runs a command to its end: the number that it ends with, or none if it was stopped, and all that it said."""
    with tempfile.TemporaryFile() as said:
        process = subprocess.Popen(
            [str(word) for word in command], cwd=folder, env={**ENVIRONMENT, **(more or {})}, stdin=subprocess.DEVNULL,
            stdout=said, stderr=subprocess.STDOUT, start_new_session=True,
        )
        RUNNING.add(process)
        try:
            code, why = finish(process, patience)
        finally:
            # Programs that a test has started and forgotten would go on forever.
            end_group(process)
            process.wait()
            RUNNING.discard(process)
        said.seek(0)
        return code, said.read().decode("utf-8", "replace") + why


def stop(*_):
    """Ends all that runs. The results so far are kept."""
    for process in list(RUNNING):
        end_group(process)
    os._exit(1)


def end_of(text, lines=30):
    return "\n".join(text.rstrip().splitlines()[-lines:])


class Part:
    """Something to test: a name, what decides whether it has to run again, and a function that gives the cases."""

    def __init__(self, name, key, work, again=None):
        # `work` gives a map from the name of a case to "ok", "left out: …" or what went wrong.
        # `again` runs one case alone and gives the same. Without it, the whole part runs a second time.
        self.name, self.key, self.work, self.again = name, key, work, again


def fails(result):
    if result.startswith("left out: "):
        return not may_be_missing(result.removeprefix("left out: "))
    return not result.startswith(("ok", "unsteady"))


def file_of(name):
    return re.sub(r"[^\w.-]", "_", name)


class Kept:
    """The results of a part for the last states of the files, in a file of its own."""

    LAST = 12

    def __init__(self, part):
        self.key = part.key
        self.path = KEPT / (file_of(part.name) + ".json")
        self.all = json.loads(self.path.read_text("utf-8")) if self.path.exists() else {}

    def get(self):
        return self.all.get(self.key)

    def set(self, result):
        self.all.pop(self.key, None)
        self.all[self.key] = result
        while len(self.all) > self.LAST:
            self.all.pop(next(iter(self.all)))
        KEPT.mkdir(parents=True, exist_ok=True)
        new = self.path.with_suffix(".new")
        new.write_text(json.dumps(self.all, ensure_ascii=False, indent=1), "utf-8")
        new.replace(self.path)


def first_time(part):
    """Runs a part beside others. What fails has to be tried once more."""
    began = time.time()
    cases = part.work()
    result = {"seconds": round(time.time() - began, 1), "cases": cases, "tried": 1}
    if not any(map(fails, cases.values())):
        result["tried"] = 2
    Kept(part).set(result)
    return result


def second_time(part, result):
    """Runs what failed once more, with nothing beside it."""
    cases = result["cases"]
    wrong = [case for case, of in cases.items() if fails(of)]
    second = {} if part.again else part.work()
    for case in wrong:
        now = part.again(case) if part.again else second.get(case, "ok")
        if not fails(now):
            cases[case] = f"unsteady: passed alone. Before that:\n{cases[case]}"
    result["tried"] = 2
    Kept(part).set(result)


# What the files are


def git(*words):
    return subprocess.run(["git", *words], cwd=ROOT, capture_output=True, encoding="utf-8", check=True).stdout


class Files:
    """The files as they are now, with changes that aren't committed."""

    def __init__(self):
        self.of = {}
        for line in git("ls-tree", "-r", "HEAD").splitlines():
            about, name = line.split("\t", 1)
            self.of[name] = about.split()[2]
        changed = git("ls-files", "-m", "-d", "-o", "--exclude-standard").splitlines()
        for name in changed:
            path = ROOT / name
            if path.is_file():
                self.of[name] = hashlib.sha1(path.read_bytes()).hexdigest()
            else:
                self.of.pop(name, None)

    def key(self, *folders):
        """A short name for the contents of folders. Reports of others change all the time and are never tested."""
        chosen = sorted(
            (name, sha) for name, sha in self.of.items()
            if name.startswith(folders or "") and not name.startswith("docs/work/")
        )
        return hashlib.sha1(json.dumps(chosen).encode()).hexdigest()[:16]


# Rust


class Binary:
    """A program with tests that Cargo has built."""

    def __init__(self, message, folder):
        self.crate, self.folder = folder.name, folder
        self.path = Path(message["executable"])
        target = message["target"]
        self.kind, self.target = target["kind"][0], target["name"]
        self.name = f"rust:{self.crate}" + ("" if self.kind in ("lib", "staticlib") else f":{self.target}")


def build(optimized=False):
    """Builds everything once. Gives the programs with tests, and what couldn't be built."""
    print("Building everything" + optimized * " that is tested with optimizations", flush=True)
    chosen = ["--workspace", "--features", ",".join(FEATURES)]
    if optimized:
        chosen = ["--release", "--features", "mosaic_interp/check,mosaic_paint/png"]
        chosen += [word for crate in OPTIMIZED for word in ("-p", crate)]
    process = subprocess.run(
        ["cargo", "build", *chosen, "--all-targets", "--keep-going", "--message-format=json"],
        cwd=ROOT, env=ENVIRONMENT, capture_output=True, encoding="utf-8", errors="replace",
    )
    binaries, broken, outputs = [], {}, {}
    for line in process.stdout.splitlines():
        if not line.startswith("{"):
            continue
        message = json.loads(line)
        if message["reason"] == "compiler-message" and message["message"]["level"] == "error":
            crate = Path(message["manifest_path"]).parent.name
            target = message["target"]
            name = f"build:{crate}" + ("" if target["kind"][0] == "lib" else f":{target['name']}")
            broken.setdefault(name, message["message"]["rendered"])
        elif message["reason"] == "build-script-executed":
            outputs[message["package_id"]] = message["out_dir"]
        elif message["reason"] == "compiler-artifact" and message.get("executable") and message["profile"]["test"]:
            folder = Path(message["manifest_path"]).parent
            if folder.parent == ROOT / "crates" and message["target"]["kind"][0] != "example":
                binary = Binary(message, folder)
                binary.name += optimized * " optimized"
                binary.out = message["package_id"]
                binaries.append(binary)
    for binary in binaries:
        binary.out = outputs.get(binary.out)
    if process.returncode and not broken:
        broken["build:workspace"] = end_of(process.stderr)
    return sorted(binaries, key=lambda binary: binary.name), broken


RESULT = re.compile(r"^test (.+?) \.\.\. (?:.*?)(ok|FAILED|ignored(?:, .*)?)$")
SECTION = re.compile(r"^---- (.+?) stdout ----$")


def read_tests(code, text):
    """The results that a program of `libtest` has printed."""
    cases, words, now = {}, {}, None
    for line in text.splitlines():
        if found := RESULT.match(line):
            cases[found[1]] = f"left out: {found[2]}" if found[2].startswith("ignored") else found[2]
        elif found := SECTION.match(line):
            now = words.setdefault(found[1], [])
        elif line in ("failures:", "successes:"):
            now = None
        elif now is not None:
            now.append(line)
    summary = re.findall(r"^test result: (\w+)\. (\d+) passed; (\d+) failed", text, re.M)
    for name, result in cases.items():
        if result == "FAILED":
            cases[name] = "failed:\n" + "\n".join(words.get(name, [])[:60]).strip()
    # What a test prints can stand between its name and its result, so the lists at the end are asked as well.
    for name in words:
        if cases.get(name, "ok") == "ok" and summary and int(summary[-1][2]):
            cases[name] = "failed:\n" + "\n".join(words[name][:60]).strip()
    # A test that leaves out several things has the worst of them here.
    for name, whys in left_out(text).items():
        name = "(the program)" if name == "a test" else name
        if cases.get(name, "ok") == "ok":
            cases[name] = "left out: " + min(whys, key=may_be_missing)
    if code is None:
        cases["(the program)"] = f"didn't end:\n{end_of(text)}"
    elif not summary:
        if code:
            cases["(the program)"] = f"ended with {code}:\n{end_of(text)}"
        elif not cases:
            cases["(the program)"] = "ok"
    return cases


def browser():
    """A Chromium that tests can start."""
    names = "google-chrome", "chromium", "chromium-browser"
    return next(filter(None, map(shutil.which, names)), None) or next(iter(glob("/opt/pw-browsers/chromium")), None)


def in_other_ways(binary):
    """Other ways to run a program with tests: what they are called, more variables and more words."""
    older = "with OpenGL ES 2", {"MESA_GLES_VERSION_OVERRIDE": "2.0"}, []
    of = {
        ("mosaic_gpu", "device"): older,
        ("mosaic_gpu", "programs"): older,
        ("mosaic_compute", "functions"): older,
        ("mosaic_compute", "lists"): older,
        ("mosaic_compute", "painting"): older,
    }
    if shutil.which("tmux"):
        of["mosaic_tui", "terminal"] = "in tmux", {"MOSAIC_REAL": "tmux"}, ["others_show_the_same"]
    if path := browser():
        of["mosaic_text", "chromium"] = "in a browser", {"CHROMIUM": path}, []
        alone = "in a browser", {"MOSAIC_CHROME": path, "MOSAIC_SOFTWARE": "1"}, ["--ignored", "--test-threads=1"]
        of["mosaic_shader", "browser"] = of["mosaic_compute", "browser"] = alone
    return ("", {}, []), *filter(None, [of.get((binary.crate, binary.target))])


def rust(files, binaries):
    folders = {name.split("/")[0] for name in files.of if "/" in name} - {"crates", "docs"}
    folders = sorted(folders | {"docs/guide", "docs/design"})
    for binary in binaries:
        # Many tests read programs of the library, examples or chapters. They run again when these have changed.
        code = "".join(path.read_text("utf-8", "replace") for path in sorted(binary.folder.rglob("*.rs")))
        reads = [folder for folder in folders if re.search(rf"\b{re.escape(folder)}[/\"]", code)]
        key = hashlib.sha1(binary.path.read_bytes()).hexdigest()[:16]
        key += files.key(f"crates/{binary.crate}/", *(f"{folder}/" for folder in reads))
        about = {"CARGO_MANIFEST_DIR": str(binary.folder), "CARGO_PKG_NAME": binary.crate}
        about["CARGO"] = shutil.which("cargo") or "cargo"
        if binary.out:
            about["OUT_DIR"] = binary.out
        for way, more, words in in_other_ways(binary):
            # Tests that open windows and count what happens there disturb each other.
            alone = ["--test-threads=1"] if binary.crate == "mosaic_shell" else []
            more = {**about, **more}

            def work(binary=binary, more=more, words=(*alone, *words)):
                return read_tests(*run([binary.path, *words], binary.folder, more))

            def again(case, binary=binary, more=more, words=tuple(words)):
                if case == "(the program)":
                    return read_tests(*run([binary.path, *words, "--test-threads=1"], binary.folder, more)).get(case, "ok")
                code, text = run([binary.path, *words, "--exact", case], binary.folder, more)
                return read_tests(code, text).get(case, f"it isn't there any more:\n{end_of(text)}")

            yield Part(f"{binary.name} {way}".strip(), key, work, again)


def documentation(files):
    """Examples in the comments of public items. Cargo has to build these itself, one crate at a time."""
    for folder in sorted((ROOT / "crates").iterdir()):
        if not (folder / "src/lib.rs").exists():
            continue
        code = "".join(path.read_text("utf-8", "replace") for path in folder.glob("src/**/*.rs"))
        if not re.search(r"^\s*//[/!] *```", code, re.M):
            continue

        def work(folder=folder):
            return read_tests(*run(["cargo", "test", "-q", "--doc", "-p", folder.name, "--", "--format=pretty"]))

        yield Part(f"doc:{folder.name}", files.key("crates/", "Cargo"), work)


# Programs in Mosaic


def programs():
    """Every package and every program of a single file, by its name."""
    found = {"std": [ROOT / "std"]}
    for path in sorted((ROOT / "examples").glob("*.mos")):
        found[f"examples/{path.name}"] = [path]
    for manifest in sorted(path for folder in ("examples", "site", "bench", "packages") for path in (ROOT / folder).rglob("mosaic.toml")):
        if "node_modules" not in manifest.parts and ".mosaic" not in manifest.parts:
            found[manifest.parent.relative_to(ROOT).as_posix()] = [manifest.parent]
    return found


def answer(*words):
    """What the command says with `--json`: its value, or what went wrong."""
    code, text = run([MOSAIC, *words], patience=600)
    if code is None:
        return None, f"didn't end:\n{end_of(text)}"
    try:
        return json.loads(text), None
    except ValueError:
        return None, f"ended with {code} and without an answer:\n{end_of(text)}"


def describe(problem):
    return "{file}:{line}: {severity}[{code}]: {message}".format_map(problem)


def check_program(paths):
    value, wrong = answer("check", "--limit", "all", "--json", *paths)
    if wrong:
        return wrong
    problems = sorted(value.get("diagnostics", []), key=lambda problem: problem.get("severity") != "error")
    problems = list(map(describe, problems))
    return "ok" if not problems else f"{len(problems)} problems:\n" + "\n".join(problems[:40])


def format_program(paths):
    if paths == [ROOT / "site"]:
        # Its first page shows a program with a mistake.
        paths = [ROOT / "site/src", ROOT / "site/shots"]
    code, text = run([MOSAIC, "fmt", "--check", *paths], patience=600)
    return "ok" if code == 0 else f"ended with {code}:\n{end_of(text)}"


def each(kind, does, files, chosen):
    """A part with a case for each program."""

    def work():
        with ThreadPoolExecutor(os.cpu_count()) as pool:
            names = list(chosen)
            return dict(zip(names, pool.map(lambda name: does(chosen[name]), names)))

    return Part(kind, files.key(), work, lambda case: does(chosen[case]))


def look_at_program(paths):
    """The tree of the app of a package, as it is when it starts."""
    code, text = run([MOSAIC, "tree", *paths], patience=600)
    if code == 0:
        return "ok"
    # What needs a service that the program doesn't have, or a function in C, can't be shown without more words.
    cannot = r"has no `app`|has no component to show|nothing provides the service|is a C function of .*can't run here"
    if found := re.search(rf"^.*(?:{cannot}).*$", text, re.M):
        return f"left out: {found[0].strip()}"
    if re.search(r"^\s*\d+ errors?\b.* in .*files?$", text, re.M) and check_program(paths) != "ok":
        return "left out: `check` finds errors in it"
    return f"ended with {code}:\n{end_of(text)}"


def mosaic(files):
    # The library is no package, and is checked with every program. Its files are formatted.
    packages = {name: paths for name, paths in programs().items() if name != "std"}
    yield each("check", check_program, files, packages)
    yield each("fmt", format_program, files, programs())
    yield each("tree", look_at_program, files, packages)


# Everything else


def script(name, files, command, folder=ROOT, more=None, gap=None):
    """A script that ends with 0 when all is well. `gap` says what is missing here, if something is."""

    def work():
        if missing := gap and gap():
            return {"(all)": f"left out: {missing}"}
        code, text = run(command, folder, more)
        return {"(all)": "ok" if code == 0 else f"ended with {code}:\n{end_of(text, 80)}"}

    return Part(name, files.key(), work)


def packages_of_node(folder):
    """What `npm ci` puts into a folder, if it isn't there or older than the list. Gives what went wrong."""
    lock, there = folder / "package-lock.json", folder / "node_modules/.package-lock.json"
    if there.exists() and there.stat().st_mtime >= lock.stat().st_mtime:
        return None
    code, text = run(["npm", "ci", "--no-audit", "--no-fund"], folder, {"PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD": "1"})
    return None if code == 0 else f"`npm ci` doesn't work here:\n{end_of(text, 8)}"


def pages(name, files, command, folder):
    """A script that writes `page.md:12: what is wrong`. Each page is a case."""

    def work():
        code, text = run(command)
        cases = {path.relative_to(ROOT).as_posix(): [] for path in sorted((ROOT / folder).rglob("*.md"))}
        for line in text.splitlines():
            if found := re.match(r"(\S+?\.md)(?::\d+)?: ", line):
                cases.setdefault(found[1], []).append(line)
        cases = {page: "\n".join([f"{len(lines)} problems:", *lines[:30]]) if lines else "ok" for page, lines in cases.items()}
        if code and not any(map(fails, cases.values())):
            cases["(all)"] = f"ended with {code}:\n{end_of(text)}"
        return cases

    return Part(name, files.key(), work)


def read_tap(code, text):
    """The results that tests of Node have printed with `--test-reporter=tap`. A test with tests in it is only their sum."""
    cases, inner = {}, {}
    lines = text.splitlines()
    for i, line in enumerate(lines):
        if not (found := re.match(r"( *)(ok|not ok) \d+ - (.*?)(?: # (?:SKIP|TODO) ?(.*))?$", line)):
            continue
        depth = len(found[1])
        is_sum = inner.pop(depth + 4, False)
        inner[depth] = True
        if is_sum:
            continue
        name = found[3].replace("`", "'")
        if found[4] is not None:
            cases[name] = f"left out: {found[4] or 'skipped'}"
        elif found[2] == "ok":
            cases.setdefault(name, "ok")
        else:
            end = next((k for k, line in enumerate(lines[i:i + 60]) if line.strip() == "..."), 40)
            cases[name] = "failed:\n" + "\n".join(line[depth:] for line in lines[i + 1:i + end])
    if code is None or code and not any(map(fails, cases.values())) or not cases:
        cases["(all)"] = f"ended with {code}:\n{end_of(text)}"
    return cases


def node(name, files, folder, command, more=None, before=()):
    """Tests of Node in a folder with what they need from npm. `before` are commands that come first."""

    def work():
        if wrong := packages_of_node(ROOT / folder):
            return {"(all)": f"left out: {wrong}"}
        for first in before:
            code, text = run(first, ROOT / folder, more)
            if code:
                return {f"`{' '.join(map(str, first))}`".strip("`"): f"ended with {code}:\n{end_of(text)}"}
        bin = ROOT / folder / "node_modules/.bin"
        code, text = run(command, ROOT / folder, {"PATH": f"{bin}:{os.environ['PATH']}", **(more or {})})
        if "--test" in command:
            return read_tap(code, text)
        return {"(all)": "ok" if code == 0 else f"ended with {code}:\n{what_failed(text)}"}

    return Part(name, files.key(), work)


def what_failed(text):
    """The lines about what failed, if they can be told from the others."""
    lines = text.splitlines()
    first = next((i for i, line in enumerate(lines) if re.match(r"\s*(FAILED|WRONG|failing)", line)), None)
    return end_of(text, 60) if first is None else "\n".join(lines[first:first + 60])


def commands(name, files, folder, chosen, gap=None):
    """Several commands that test something each. Each is a case."""

    def does(case):
        code, text = run(chosen[case], ROOT / folder)
        return "ok" if code == 0 else f"ended with {code}:\n{end_of(text, 60)}"

    def work():
        if missing := gap and gap():
            return {"(all)": f"left out: {missing}"}
        return {case: does(case) for case in chosen}

    return Part(name, files.key(), work, does)


def format_of_rust(files):
    def work():
        code, text = run(["cargo", "fmt", "--all", "--check"])
        wrong = {}
        for piece in re.split(r"^(?=Diff in )", text, flags=re.M):
            if found := re.match(r"Diff in (.+?):\d+", piece):
                name = Path(found[1]).relative_to(ROOT).as_posix()
                wrong.setdefault(name, "isn't formatted:\n" + "\n".join(piece.splitlines()[:20]))
        if code and not wrong:
            wrong["(all)"] = f"ended with {code}:\n{end_of(text)}"
        return wrong or {"(all)": "ok"}

    return Part("rustfmt", files.key("crates/", "rustfmt"), work)


def clippy(files):
    """What Clippy says about each crate. Not with `-D warnings`, which would leave out all that need a crate with one."""

    def work():
        chosen = ["--workspace", "--all-targets", "--features", ",".join(FEATURES)]
        code, text = run(["cargo", "clippy", *chosen, "--keep-going", "--message-format=json"])
        said = {folder.name: [] for folder in sorted((ROOT / "crates").iterdir()) if folder.is_dir()}
        for line in text.splitlines():
            if not line.startswith("{"):
                continue
            message = json.loads(line)
            if message["reason"] == "compiler-message" and message["message"]["spans"]:
                rendered = message["message"]["rendered"]
                own = said.setdefault(Path(message["manifest_path"]).parent.name, [])
                if rendered not in own:
                    own.append(rendered)
        cases = {crate: f"{len(own)} times:\n" + "\n".join(own[:12]) if own else "ok" for crate, own in said.items()}
        if code and not any(said.values()):
            cases["(all)"] = f"ended with {code}:\n{end_of(text)}"
        return cases

    return Part("clippy", files.key("crates/", "Cargo", "clippy"), work)


def site():
    """Builds the site, looks at its pages, and opens them in a browser."""
    if not shutil.which("typst"):
        return {"(all)": "left out: `typst` isn't installed"}
    code, text = run(["node", "site/build.mjs", "--data", "--mosaic", MOSAIC])
    if code != 0:
        return {"build": f"ended with {code}:\n{end_of(text)}"}
    cases = {"build": "ok"}
    code, text = run(["node", "site/check.mjs"])
    for line in text.splitlines():
        if found := re.match(r"(\S+\.(?:html|css|js)): (.+)$", line):
            # Sizes change with each state, so the number isn't part of the name.
            cases[f"{found[1]}: {re.sub(r'[0-9]+ bytes', 'too much', found[2])}"] = found[2]
    if code and len(cases) == 1:
        cases["check"] = f"ended with {code}:\n{end_of(text)}"
    if wrong := packages_of_node(ROOT / "site"):
        return {**cases, "in a browser": f"left out: {wrong}"}
    test = ["node", "--test", "--test-reporter=tap", "--test-concurrency=1", "test/*.test.mjs"]
    return {**cases, **read_tap(*run(test, ROOT / "site", {"BROWSERS": "chromium"}))}


def playground():
    """Builds both modules of the playground, and tests them and its page in a browser."""
    if wrong := packages_of_node(ROOT / "site"):
        return {"(all)": f"left out: {wrong}"}
    for more in ["--show"], []:
        code, text = run(["node", "playground/build.mjs", *more])
        if code != 0:
            return {" ".join(["build", *more]): f"ended with {code}:\n{end_of(text)}"}
    test = ["node", "--test", "--test-reporter=tap", "--test-concurrency=1", *sorted(ROOT.glob("playground/test/*.test.mjs"))]
    return {"build": "ok", **read_tap(*run(test, more={"NODE_PATH": str(ROOT / "site/node_modules")}))}


def others(files):
    python = sys.executable
    yield format_of_rust(files)
    yield clippy(files)
    yield pages("guide", files, [python, "docs/guide/check.py", "--mosaic", MOSAIC], "docs/guide")
    tutorials = sorted((ROOT / "site/tutorials").glob("*.md"))
    yield pages("tutorials", files, [python, "docs/guide/check.py", "--mosaic", MOSAIC, *tutorials], "site/tutorials")
    yield pages("skills", files, [python, "skills/check.py", "--mosaic", MOSAIC], "skills")

    def typst():
        found = subprocess.run([python, "-c", "import typst"], capture_output=True).returncode == 0
        return None if found else "the package `typst` of Python isn't installed"

    grammar = [python, "check_grammar.py"]
    yield commands("specification", files, "spec", {
        "grammar": grammar,
        "grammar of the scenarios": [*grammar, *sorted((ROOT / "spec/model/scenarios").glob("*.mos"))],
        "turns": [python, "model/check_turns.py"],
        "layout": [python, "model/check_layout.py"],
        "properties": [python, "properties.py", "--check"],
        "diagnostics": [python, "diagnostics.py", "--check"],
    })
    yield commands("text of the specification", files, "spec", {
        "build": [python, "build.py", "--check", "--output", KEPT / "specification.pdf"],
    }, typst)
    # These come first, because `npm run build` would write anew what is out of date.
    yield commands("files of the editors", files, "editors", {
        name: ["node", name, "--check"]
        for name in ("textmate/build.mjs", "sublime/build.mjs", "tree-sitter-mosaic/scripts/port-queries.mjs")
    })
    test = ["node", "--test", "--test-reporter=tap"]
    server = {"MOSAIC_PROGRAM": str(MOSAIC), "MOSAIC": str(MOSAIC)}
    yield node("editors: tree-sitter", files, "editors", ["npm", "test", "--workspace", "tree-sitter-mosaic"])
    yield node(
        "editors: vscode", files, "editors", [*test, "vscode/test/*.test.mjs"], server,
        [["npm", "run", "check", "--workspace", "vscode"], ["npm", "run", "build", "--workspace", "vscode"]],
    )
    yield node("editors: others", files, "editors", [*test, "{textmate,sublime,highlightjs,prism,neovim}/**/*.test.mjs"])
    yield script("runtime in C", files, [python, "crates/mosaic_c/runtime/tests/run.py"])
    yield script("notices", files, [python, "crates/mosaic_rt/tools/notices.py", "--check"])
    yield node("runtime in browsers", files, "bench/web", ["node", ROOT / "crates/mosaic_js/runtime/tests/run.mjs"])
    yield node(
        "benchmark in browsers", files, "bench/web", ["node", "run.mjs", "--only", "size,check", "--out", KEPT / "benchmark"],
        before=[["mkdir", "-p", KEPT / "benchmark"], ["node", ROOT / "crates/mosaic_js/runtime/build.mjs"]],
    )
    yield node("client of the server for agents", files, "crates/mosaic_mcp/tests/client", [*test, "client.test.mjs"], server)
    yield script("css", files, ["node", "tests/css/compare.js"])
    yield script("css of other views", files, ["node", "tests/css/other-views.js"])
    yield Part("site", files.key(), site)
    yield Part("playground", files.key(), playground)


# What comes out


def known():
    """The names in the table of the report: `part` and `case` in the first two columns, with the rest of the line."""
    if not REPORT.exists():
        return {}
    rows = re.findall(r"^\| `([^`]+)` \| `([^`]+)` \|(.*)\|$", REPORT.read_text("utf-8"), re.M)
    return {(part, case): rest.strip() for part, case, rest in rows}


def tell(parts, whole):
    """Says what fails, and what of it is new."""
    results = {part.name: Kept(part).get() for part in parts}
    wrong = {
        (name, case): text for name, result in results.items() if result
        for case, text in result["cases"].items() if fails(text)
    }
    before = known()
    print(f"\n{sum(len(r['cases']) for r in results.values() if r)} cases in {len(results)} parts, {len(wrong)} fail")
    for state, title in ("left out", "Left out"), ("unsteady", "Failed beside others and passed alone"):
        lines = {}
        for name, case, text in ((n, c, t) for n, r in results.items() if r for c, t in r["cases"].items() if t.startswith(state)):
            why = text.splitlines()[0].partition(": ")[2] if state == "left out" else ""
            lines.setdefault(why, []).append(f"{name} {case}")
        if lines:
            print(f"\n{title}: {sum(map(len, lines.values()))}")
        for why, names in lines.items():
            print("\n".join([f"  {why}:" if why else "", *(f"    {name}" for name in names)]).lstrip("\n"))
    for title, chosen in ("Known", wrong.keys() & before.keys()), ("New", wrong.keys() - before.keys()):
        if chosen:
            print(f"\n{title}: {len(chosen)}")
        for name, case in sorted(chosen):
            lines = wrong[name, case].splitlines()
            print(f"  {name} {case}: " + " / ".join(line.strip() for line in lines[:4] if line.strip())[:300])
    if whole:
        for name, case in sorted(before.keys() - wrong.keys()):
            print(f"  Works again, or is gone: {name} {case}")
    return wrong.keys() - before.keys()


def show(parts, wanted):
    """Shows what the cases whose names have a text in them have said last, without running anything."""
    names = [file_of(part) for part in parts] or [""]
    for path in sorted(KEPT.glob("*.json")):
        if path.name.startswith(tuple(names)):
            result = list(json.loads(path.read_text("utf-8")).values())[-1]
            for case, text in result["cases"].items():
                if wanted in case or wanted in path.stem:
                    print(f"{path.stem} {case}: {text}\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("parts", nargs="*", help="only parts whose names begin so")
    parser.add_argument("--again", action="store_true", help="also run what has a result for these files")
    parser.add_argument("--optimized", action="store_true", help="also test some crates with optimizations")
    parser.add_argument("--jobs", type=int, default=3, help="how many parts run beside each other (3)")
    parser.add_argument("--show", metavar="CASE", help="only show all that a case of the chosen parts said")
    arguments = parser.parse_args()
    if arguments.show is not None:
        return show(arguments.parts, arguments.show)
    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGINT, stop)

    began = time.time()
    if wrong := packages_of_node(ROOT / "crates/mosaic_bind/tests/packages"):
        print(wrong)
    files = Files()
    binaries, broken = build()
    if arguments.optimized:
        more, wrong = build(optimized=True)
        binaries += more
        broken |= {f"{name} optimized": text for name, text in wrong.items()}
    print(f"Built in {time.time() - began:.0f} s, {len(broken)} without success", flush=True)
    parts = [Part(name, files.key(), lambda text=text: {"(the program)": text}) for name, text in broken.items()]
    parts += [*mosaic(files), *others(files), *rust(files, binaries), *documentation(files)]
    parts = [part for part in parts if not arguments.parts or part.name.startswith(tuple(arguments.parts))]
    if not parts:
        sys.exit("There are no such parts")
    left = [part for part in parts if arguments.again or not Kept(part).get()]
    # Those that took longest come first, so that one of them isn't alone at the end.
    left.sort(key=lambda part: -max([result["seconds"] for result in Kept(part).all.values()], default=1e9))
    print(f"{len(left)} of {len(parts)} parts have to run", flush=True)
    with ThreadPoolExecutor(arguments.jobs) as pool:
        runs = {pool.submit(first_time, part): part for part in left}
        for done in as_completed(runs):
            part, result = runs[done], done.result()
            count = sum(map(fails, result["cases"].values()))
            print(f"{part.name}: {result['seconds']} s, {len(result['cases'])} cases, {count} failed", flush=True)
    for part in parts:
        result = Kept(part).get()
        if result["tried"] < 2:
            second_time(part, result)
    new = tell(parts, whole=not arguments.parts)
    print(f"\n{(time.time() - began) / 60:.0f} minutes")
    sys.exit(1 if new else 0)


if __name__ == "__main__":
    main()
