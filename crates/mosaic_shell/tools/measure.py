"""Builds `examples/hello.rs` as small as it gets, and measures it on this machine: size, start to end after the first frame, memory, and what an idle
window costs. Prints lines for the tables in the README.

    python3 crates/mosaic_shell/tools/measure.py                        # from the root of the repository
    python3 crates/mosaic_shell/tools/measure.py aarch64-apple-ios …    # only builds for these targets, and prints sizes
"""

import ctypes
import os
import pathlib
import shutil
import statistics
import subprocess
import sys
import time

TIMES = 20
# macOS itself looks at every program many times a second at first, to measure its start.
SETTLED = 10
IDLE = 10
SMALL = {"OPT_LEVEL": "s", "LTO": "fat", "CODEGEN_UNITS": "1", "PANIC": "abort", "STRIP": "symbols"}

target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve() / "small"
suffix = ".exe" if os.name == "nt" else ""


def cargo(*arguments):
    small = {f"CARGO_PROFILE_RELEASE_{k}": v for k, v in SMALL.items()}
    subprocess.run(["cargo", "build", "-q", "--release", "--target-dir", target, *arguments], check=True, env=os.environ | small)


def build(*features, triple="."):
    here = [] if triple == "." else ["--target", triple]
    cargo("-p", "mosaic_shell", "--example", "hello", *here, *features)
    return target / triple / "release" / "examples" / f"hello{suffix}"


def library(triple, accessibility):
    """The same for Android, which wants a library."""
    shell = pathlib.Path(__file__).resolve().parents[1]
    folder = target / "hello"
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "Cargo.toml").write_text(f"""
[package]
name = "hello"
version = "0.0.0"
edition = "2024"
[lib]
crate-type = ["cdylib"]
path = "{shell}/examples/hello.rs"
[dependencies]
mosaic_shell = {{ path = "{shell}", default-features = {str(accessibility).lower()} }}
[workspace]
""")
    shutil.copy("Cargo.lock", folder)
    cargo("--manifest-path", folder / "Cargo.toml", "--target", triple)
    return target / triple / "release" / "libhello.so"


def sizes(triples):
    for triple in triples:
        subprocess.run(["rustup", "-q", "target", "add", triple], check=True)
        for accessibility in (False, True):
            if "android" in triple:
                program = library(triple, accessibility)
            else:
                program = build(*([] if accessibility else ["--no-default-features"]), triple=triple)
            print(f"{triple}, {'with' if accessibility else 'without'} accessibility: {program.stat().st_size:,} bytes", flush=True)


def empty():
    """A Rust program that does nothing, for comparison."""
    target.mkdir(parents=True, exist_ok=True)
    source, program = target / "empty.rs", target / f"empty{suffix}"
    source.write_text("fn main() {}\n")
    flags = ["-Copt-level=s", "-Clto=fat", "-Ccodegen-units=1", "-Cpanic=abort", "-Cstrip=symbols"]
    subprocess.run(["rustc", "--edition=2024", *flags, source, "-o", program], check=True)
    return program


def bare():
    """A window made with nothing but the system, where there is one way to do that."""
    here = pathlib.Path(__file__).resolve().parent
    program = target / f"window{suffix}"
    if sys.platform == "darwin":
        command = ["clang", "-Os", "-fobjc-arc", here / "window.m", "-framework", "Cocoa"]
    elif os.name == "nt":
        command = ["clang", "-Os", here / "window.c", "-luser32", "-lgdi32"]
    else:
        return None
    return program if subprocess.run([*command, "-o", program]).returncode == 0 else None


def used(child):
    """Processor time in ms, wake-ups if known, memory now and at most in MB."""
    if os.name == "nt":
        times = [ctypes.c_uint64() for _ in range(4)]
        handle = ctypes.c_void_p(int(child._handle))
        assert ctypes.windll.kernel32.GetProcessTimes(handle, *map(ctypes.byref, times))
        memory = (ctypes.c_size_t * 10)()
        size = ctypes.sizeof(memory)
        ctypes.cast(memory, ctypes.POINTER(ctypes.c_uint32))[0] = size
        assert ctypes.windll.psapi.GetProcessMemoryInfo(handle, memory, size)
        # After two numbers of 32 bits: the most ever in memory, now in memory, …, and what belongs to it alone.
        return (times[2].value + times[3].value) / 1e4, None, memory[2] / 1e6, memory[1] / 1e6, memory[9] / 1e6
    if sys.platform == "darwin":
        info = (ctypes.c_uint64 * 64)()
        assert ctypes.CDLL(None).proc_pid_rusage(child.pid, 4, ctypes.byref(info)) == 0
        timebase = (ctypes.c_uint32 * 2)()
        ctypes.CDLL(None).mach_timebase_info(timebase)
        work = (info[2] + info[3]) * timebase[0] / timebase[1] / 1e6
        return work, info[4] + info[5], info[8] / 1e6, info[30] / 1e6, info[9] / 1e6
    folder = pathlib.Path(f"/proc/{child.pid}")
    stat = (folder / "stat").read_text().rsplit(")", 1)[1].split()
    status = dict(line.split(":", 1) for line in (folder / "status").read_text().splitlines())
    kilo = lambda name: int(status[name].split()[0]) * 1024 / 1e6
    ticks = os.sysconf("SC_CLK_TCK")
    switches = int(status["voluntary_ctxt_switches"])
    own = kilo("RssAnon") + kilo("RssShmem")
    return (int(stat[11]) + int(stat[12])) / ticks * 1000, switches, kilo("VmRSS"), kilo("VmHWM"), own


def measure(name, program):
    print(f"{name}: {program.stat().st_size:,} bytes")
    once = os.environ | {"HELLO_ONCE": "1"}
    times = []
    # The first one is slower: the system looks at a new program, and reads it from the disk.
    for i in range(TIMES + 1):
        start = time.perf_counter()
        subprocess.run([program], env=once, check=True)
        times.append((time.perf_counter() - start) * 1000)
    first, times = times[0], times[1:]
    print(f"{name}: start to first frame to end {statistics.median(times):.1f} ms, at best {min(times):.1f}, the first time {first:.1f}")


def main():
    nothing = empty()
    print(f"empty program: {nothing.stat().st_size:,} bytes")
    times = []
    for _ in range(TIMES):
        start = time.perf_counter()
        subprocess.run([nothing], check=True)
        times.append((time.perf_counter() - start) * 1000)
    print(f"empty program: start to end {statistics.median(times):.1f} ms")
    if window := bare():
        measure("only the system", window)
    without = build("--no-default-features", "--features", "x11,wayland")
    measure("without accessibility", without)
    program = build()
    measure("hello", program)
    child = subprocess.Popen([program])
    try:
        time.sleep(SETTLED)
        before = used(child)
        time.sleep(IDLE)
        after = used(child)
        assert child.poll() is None
    finally:
        child.kill()
        child.wait()
    wakes = "" if before[1] is None else f", {after[1] - before[1]} wake-ups"
    print(f"hello: {after[0] - before[0]:.2f} ms of work{wakes} in {IDLE} s of waiting")
    print(f"hello: {after[2]:.1f} MB of memory, {after[4]:.1f} its own, {after[3]:.1f} at most")


sizes(sys.argv[1:]) if sys.argv[1:] else main()
