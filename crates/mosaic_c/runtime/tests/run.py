#!/usr/bin/env python3
"""Builds and runs every test and example with each compiler and for each target, and compares what they print.

    tests/run.py                 everything that is installed
    tests/run.py --only clang    builds whose name contains "clang"
    tests/run.py --only threads  all builds for several threads, and one that counts wrong and has to fail
    tests/run.py --test tasks    programs whose name contains "tasks"
    tests/run.py --accept        writes what the first build prints to tests/expected
"""
import argparse
import concurrent.futures
import copy
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

TESTS = Path(__file__).resolve().parent
RUNTIME = TESTS.parent
ROOT = RUNTIME.parents[2]
UNITS = ["numbers", "text", "json", "ownership", "keyed", "tasks", "views", "circles", "roots", "edges", "turns", "flow", "places", "threads", "works", "foreign"]
CASES = ["order", "stops"]  # one process for each case
EXAMPLES = ["hello", "counter", "rows", "todo", "compute"]
STRICT = ["-std=c11", "-Wall", "-Wextra", "-Werror", "-ffp-contract=off"]
CHECKED = ["-g", "-O1", "-fsanitize=address,undefined", "-fno-sanitize-recover=all", "-DMOS_COUNT_BLOCKS"]
# Wrong alignment and overflow end the program without a message, because the other targets have no library for one.
TRAPS = ["-O1", "-static", "-fsanitize=undefined", "-fsanitize-undefined-trap-on-error", "-DMOS_COUNT_BLOCKS"]
THREADS = ["-DMOS_THREADS", "-pthread"]
RACES = ["-g", "-O1", "-fsanitize=thread", *THREADS]
WASI = "wasm32-wasi"
# Node 22.24 itself crashes now and then in the functions of `node:wasi` when they are called the fast way.
WASM = ["node", "--no-turbo-fast-api-calls", str(TESTS / "wasm.mjs")]


class Build:
    def __init__(self, name, cc, flags, run=(), env=None, exe="", libs=("-lm",)):
        self.name, self.cc, self.flags, self.run, self.exe, self.libs = name, cc, flags, list(run), exe, list(libs)
        self.env = {**os.environ, **(env or {})}

    def missing(self):
        for tool in [self.cc[0], *self.run[:1]]:
            if not shutil.which(tool):
                return tool
        if self.cc[1:2] == ["-m"] and subprocess.run([*self.cc[:3], "version"], capture_output=True).returncode:
            return self.cc[2]


def builds(scratch):
    sanitizers = {"ASAN_OPTIONS": f"detect_leaks={int(sys.platform == 'linux')}:allocator_may_return_null=1:detect_stack_use_after_return=1", "UBSAN_OPTIONS": "print_stacktrace=1", "TSAN_OPTIONS": "allocator_may_return_null=1"}
    cache = {"ZIG_GLOBAL_CACHE_DIR": f"{scratch}/zig", "ZIG_LOCAL_CACHE_DIR": f"{scratch}/zig"}
    cache.update({name: os.environ[name] for name in cache if name in os.environ})
    wine = {"WINEPREFIX": os.environ.get("WINEPREFIX", f"{scratch}/wine"), "WINEDEBUG": "-all"}
    yield Build("clang -O1 checked", ["clang"], CHECKED, env=sanitizers)
    yield Build("gcc -O1 checked", ["gcc"], CHECKED, env=sanitizers)
    yield Build("clang -O1 checked develop without builtins", ["clang"], [*CHECKED, "-DMOS_DEVELOP", "-DMOS_NO_BUILTINS"], env=sanitizers)
    for cc in ["clang", "gcc"]:
        for level in ["-O0", "-O2", "-Oz"]:
            yield Build(f"{cc} {level}", [cc], [level])
        yield Build(f"{cc} -O3 lto", [cc], ["-O3", "-flto"])
    yield Build("clang -O2 without builtins and pools", ["clang"], ["-O2", "-DMOS_NO_BUILTINS", "-DMOS_PLAIN_MALLOC"])
    yield Build("clang -O2 threads", ["clang"], ["-O2", *THREADS])
    yield Build("gcc -O2 threads", ["gcc"], ["-O2", *THREADS])
    yield Build("clang -O1 checked threads", ["clang"], [*CHECKED, *THREADS], env=sanitizers)
    yield Build("clang -O1 races of threads", ["clang"], RACES, env=sanitizers)
    yield Build("aarch64 threads", ["aarch64-linux-gnu-gcc"], ["-O2", "-static", *THREADS], ["qemu-aarch64"])
    yield Build("aarch64", ["aarch64-linux-gnu-gcc"], ["-O2", "-static"], ["qemu-aarch64"])
    yield Build("armv7", ["arm-linux-gnueabihf-gcc"], ["-O2", "-static"], ["qemu-arm"])
    yield Build("armv7 checked", ["arm-linux-gnueabihf-gcc"], [*TRAPS, "-mno-unaligned-access"], ["qemu-arm"])
    yield Build("riscv64 checked", ["riscv64-linux-gnu-gcc"], [*TRAPS, "-mstrict-align"], ["qemu-riscv64"])
    yield Build("riscv64", ["riscv64-linux-gnu-gcc"], ["-O2", "-static"], ["qemu-riscv64"])
    yield Build("windows", ["x86_64-w64-mingw32-gcc"], ["-O2", "-static", "-D__USE_MINGW_ANSI_STDIO=1"], ["wine"], wine, ".exe")
    yield Build("wasm32", [sys.executable, "-m", "ziglang", "cc"], ["-O2", "-target", WASI, "-Wl,--stack,1048576"], WASM, cache, ".wasm")


def call(command, build, stdin=b"", timeout=1800):
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as errors:  # not pipes, which services of Wine can keep open for longer
        code = subprocess.run(command, input=stdin, stdout=out, stderr=errors, env=build.env, timeout=timeout).returncode
        out.seek(0), errors.seek(0)
        return code, out.read().replace(b"\r\n", b"\n").decode("utf-8", "replace"), errors.read().decode("utf-8", "replace")


def compile_one(build, source, out, link):
    command = [*build.cc, *STRICT, *build.flags, f"-I{RUNTIME}/include", f"-I{TESTS}", str(source), "-o", str(out)]
    if link:
        command += [*map(str, link), *build.libs]
    else:
        command += ["-c"]
    code, _, errors = call(command, build)
    if code:
        raise RuntimeError(f"{source.name} does not compile:\n{errors[:3000]}")
    return out


def output_of(build, folder, name, objects):
    """What the program prints, with the exit code when it isn't 0."""
    source = (RUNTIME / "examples" if name in EXAMPLES else TESTS) / f"{name}.c"
    exe = compile_one(build, source, folder / (name + build.exe), objects)
    command = [*build.run, str(exe)]
    if name in CASES:
        if name == "stops" and "ASAN_OPTIONS" in build.env:  # a program that stops frees nothing
            build = copy.copy(build)
            build.env = {**build.env, "ASAN_OPTIONS": build.env["ASAN_OPTIONS"].replace("detect_leaks=1", "detect_leaks=0")}
        out = ""
        for case in range(1000):
            code, text, errors = call([*command, str(case)], build)
            if text == "end\n":
                return out
            out += f"# {case}\n{text}" + (f"exit {code}\n{errors[:3000]}" if code else "")
        return out
    script = (TESTS / "scripts" / f"{name}.txt").read_bytes() if name in EXAMPLES else b""
    code, text, errors = call(command, build, script)
    text = re.sub(r"(?m)^view\.duplicate_key: .*\n", "", text)
    return text + (f"exit {code}\n{errors[:3000]}" if code else "")


def first_difference(want, got):
    a, b = want.splitlines(), got.splitlines()
    for i in range(max(len(a), len(b))):
        x, y = a[i] if i < len(a) else "(nothing)", b[i] if i < len(b) else "(nothing)"
        if x != y:
            return f"line {i + 1} is\n      {y}\n    and should be\n      {x}\n" + "\n".join("      " + line for line in b[i + 1:i + 12])


def scenarios(printed):
    """The programs of the specification must print what stands at their end."""
    for part in re.split(r"(?m)^# \d+\n", printed)[1:]:
        name, _, got = part.partition("\n")
        path = ROOT / "spec/model/scenarios" / f"{name}.mos"
        if not path.exists():  # the program ended early, which the comparison with tests/expected shows
            continue
        source = path.read_text()
        want = re.search(r"/\* log\n(.*)\*/\s*$", source, re.S)[1]
        got = re.sub(r"(?m)^stopped: (\S+): .*$", r"stops: \1", got)
        if got != want:
            yield f"{name}: {first_difference(want, got)}"


def wrong_counts(scratch):
    """Counting without atomics must be found, or the test of threads is worth nothing."""
    # It ends at the first race: later, lists of free blocks can lead back to themselves, and it would go round for ever.
    build = Build("wrong counts", ["clang"], [*RACES, "-DMOS_WRONG_COUNTS"], env={"TSAN_OPTIONS": "halt_on_error=1"})
    if build.missing():
        return
    sources = [TESTS / "fake_scene.c", *sorted((RUNTIME / "src").glob("*.c"))]
    exe = compile_one(build, TESTS / "threads.c", scratch / "wrong", sources)
    code, _, errors = call([str(exe)], build, timeout=300)
    if code == 0 or "data race" not in errors:
        yield "tests/threads.c", f"doesn't notice when the counts are wrong:\n{errors[:1000]}"


def other_checks(scratch):
    """Names of failed checks that don't belong to a build, with what they said."""
    made = subprocess.run([sys.executable, str(RUNTIME / "tools/abi.py")], capture_output=True, text=True).stdout
    if made != (RUNTIME / "include/mosaic/abi.h").read_text():
        yield "include/mosaic/abi.h", "is not what tools/abi.py makes from crates/mosaic_abi"
    made = subprocess.run([sys.executable, str(RUNTIME / "tools/abi.py"), "--names"], capture_output=True, text=True).stdout
    if made != (TESTS / "names.h").read_text():
        yield "tests/names.h", "is not what tools/abi.py --names makes from crates/mosaic_abi"
    header = scratch / "header.cpp"
    header.write_text('#include "mosaic.h"\nint main() { return 0; }\n')
    for cc in ["clang++", "g++"]:
        if shutil.which(cc):
            done = subprocess.run([cc, "-std=c++17", "-Wall", "-Wextra", "-Wpedantic", "-Werror", "-fsyntax-only", f"-I{RUNTIME}/include", str(header)], capture_output=True, text=True)
            if done.returncode:
                yield f"mosaic.h as C++17 with {cc}", done.stderr[:3000]
    if shutil.which("node") and shutil.which("clang"):
        build = Build("node", ["clang"], ["-O2"], env={"PRINT_NUMBERS": "1", "PRINT_JSON": "1"})
        sources = [TESTS / "fake_scene.c", *sorted((RUNTIME / "src").glob("*.c"))]
        for name in ["numbers", "json"]:
            exe = compile_one(build, TESTS / f"{name}.c", scratch / f"{name}_node", sources)
            printed = subprocess.run([str(exe)], capture_output=True, env=build.env).stdout
            done = subprocess.run(["node", str(TESTS / f"{name}.mjs")], input=printed, capture_output=True, text=False)
            print(f"  {name} against node: {done.stdout.decode().strip()}")
            if done.returncode:
                yield f"{name} against node", done.stderr.decode()[:3000]


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("--only", default="")
    options.add_argument("--test", default="")
    options.add_argument("--accept", action="store_true")
    options.add_argument("--jobs", type=int, default=os.cpu_count())
    options = options.parse_args()
    names = [name for name in [*UNITS, *CASES, *EXAMPLES] if options.test in name]
    failed = 0
    with tempfile.TemporaryDirectory(prefix="mosaic-") as scratch, concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        scratch = Path(scratch)
        for number, build in enumerate(build for build in builds(scratch) if options.only in build.name):
            if tool := build.missing():
                print(f"{build.name}: left out, because there is no {tool}")
                continue
            folder = scratch / str(number)
            folder.mkdir()
            sources = [TESTS / "fake_scene.c", *sorted((RUNTIME / "src").glob("*.c"))]
            try:
                objects = list(pool.map(lambda source: compile_one(build, source, folder / f"{source.stem}.o", None), sources))
            except RuntimeError as error:
                print(f"{build.name}: {error}")
                failed += 1
                continue
            running = {name: pool.submit(output_of, build, folder, name, objects) for name in names}
            wrong = []
            for name, result in running.items():
                expected = TESTS / "expected" / f"{name}.txt"
                try:
                    printed = result.result()
                except (RuntimeError, subprocess.TimeoutExpired) as error:
                    wrong.append(f"  {name}: {error}")
                    continue
                if options.accept and number == 0:
                    expected.parent.mkdir(exist_ok=True)
                    expected.write_text(printed)
                want = expected.read_text() if expected.exists() else ""
                if printed != want:
                    wrong.append(f"  {name}: {first_difference(want, printed)}")
                if name == "order":
                    wrong += [f"  the specification says otherwise of {text}" for text in scenarios(printed)]
            failed += len(wrong)
            print(f"{build.name}: " + (f"{len(wrong)} of {len(names)} are wrong" if wrong else f"{len(names)} programs print what they should"), *wrong, sep="\n", flush=True)
            shutil.rmtree(folder)
        checks = []
        if not options.test and options.only in ["", "threads"]:
            checks = [*wrong_counts(scratch), *([] if options.only else other_checks(scratch))]
        for name, said in checks:
            print(f"{name}: {said}")
            failed += 1
    print("everything is right" if not failed else f"{failed} things are wrong")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
