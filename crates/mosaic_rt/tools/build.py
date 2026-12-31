#!/usr/bin/env python3
"""Builds the library that programs are linked with.

    tools/build.py OUT --optimize size --features desktop,x11,wayland,accessibility [--target aarch64-unknown-linux-gnu]

Levels: balanced (fast painting, layout and text, the rest small), speed, size, memory. They are those of `mosaic build --optimize`. For
`mosaic build --develop` there is one more, develop: it takes a fraction of the time, and the program is larger and a bit slower. It keeps what it has
compiled for the next time, so that after a change only what depends on it is compiled again.

The standard library of Rust is built too, without the part that lists the functions around a panic, which nobody sees in a finished program: about
240 kB less. This needs the component rust-src, and without it the finished one is taken. For `size` nothing is left in it that explains a panic:
another 160 kB less, and a panic of the library, which is always a mistake in it, then ends the program without a word.
"""
import argparse
import contextlib
import errno
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).absolute().parents[3]
LEVELS = {"balanced": '"s"', "speed": "3", "size": '"z"', "memory": '"s"', "develop": "1"}
# What a program waits for while it draws.
FAST = ["mosaic_layout", "mosaic_paint", "mosaic_text", "read-fonts"]
# The finished standard library is made for speed as well.
FAST_RUST = ["core", "alloc"]


def said(*command):
    return subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True).stdout


def without_tables(library, host):
    """Takes out the tables for unwinding. The standard library of Rust is built with them, and with `lto = "fat"` all functions then keep theirs."""
    sysroot = Path(said("rustc", "--print", "sysroot").strip())
    folder = sysroot / "lib/rustlib" / host / "bin"
    objcopy = next(path for path in (folder / "rust-objcopy", folder / "rust-objcopy.exe") if path.exists())
    # In some versions of Rust, such as 1.97, it doesn't find the library of LLVM that is beside it.
    paths = {name: str(sysroot / "lib") for name in ("LD_LIBRARY_PATH", "DYLD_FALLBACK_LIBRARY_PATH")}
    subprocess.run([objcopy, "--remove-section=.eh_frame", library], env=dict(os.environ, **paths), check=True)


@contextlib.contextmanager
def alone(folder):
    """Until the end of the block, no other run of this script goes on that uses the folder. The system ends that by itself if a run is stopped."""
    folder.mkdir(parents=True, exist_ok=True)
    with open(folder / "mosaic_rt.lock", "a") as file:
        # Some file systems have no locks, and there it goes on without.
        if os.name == "nt":
            import msvcrt
            while True:
                try:
                    msvcrt.locking(file.fileno(), msvcrt.LK_LOCK, 1)
                    break
                except OSError as error:
                    # It gives up after ten seconds.
                    if error.errno != errno.EDEADLOCK:
                        break
        else:
            import fcntl
            with contextlib.suppress(OSError):
                fcntl.flock(file, fcntl.LOCK_EX)
        yield


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out", type=Path)
    parser.add_argument("--optimize", choices=LEVELS, default="balanced")
    parser.add_argument("--features", required=True)
    parser.add_argument("--target")
    options = parser.parse_args()
    version = dict(line.split(": ", 1) for line in said("rustc", "-vV").splitlines() if ": " in line)
    target = options.target or version["host"]
    is_quick = options.optimize == "develop"
    env = dict(os.environ, CARGO_INCREMENTAL="1" if is_quick else "0")
    sysroot = said("rustc", "--print", "sysroot").strip()
    has_source = not is_quick and Path(sysroot, "lib/rustlib/src/rust/library/Cargo.lock").exists()
    profile = "release"
    settings = {"lto": '"fat"', "codegen-units": "1", "panic": '"abort"', "opt-level": LEVELS[options.optimize]}
    if is_quick:
        # In a folder of its own, so that neither throws away what the other one has compiled.
        profile = "quick"
        settings |= {"inherits": '"release"', "lto": '"off"', "codegen-units": "16", "incremental": "true"}
        settings |= {f"package.{name}.opt-level": "2" for name in FAST}
    if options.optimize == "balanced":
        settings |= {f"package.{name}.opt-level": "3" for name in FAST + FAST_RUST * has_source}
    flags = []
    # Tables for unwinding, 10 to 15 % of a program: nothing unwinds. Windows and Apple need them for other things.
    has_tables = is_quick or any(part in target for part in ("windows", "apple", "wasm"))
    if not has_tables:
        flags.append("-Cforce-unwind-tables=no")
    command = ["cargo", "rustc", "-p", "mosaic_rt", "--profile", profile, "--lib", "--crate-type", "staticlib", "--target", target]
    command += ["--no-default-features", "--features", options.features]
    for name, value in settings.items():
        command += ["--config", f"profile.{profile}.{name}={value}"]
    if has_source:
        env["RUSTC_BOOTSTRAP"] = "1"
        command += ["-Zbuild-std=std,panic_abort", "-Zbuild-std-features="]
    elif options.optimize == "size":
        sys.exit("the sources of the standard library are missing: rustup component add rust-src")
    elif not is_quick:
        print("Programs get smaller with the sources of the standard library: rustup component add rust-src", file=sys.stderr)
    if options.optimize == "size":
        flags += ["-Zunstable-options", "-Cpanic=immediate-abort"]
    if "musl" in target:
        # The one of GCC is for the other C library of Linux, and doesn't fit together with musl.
        folder = Path(said("rustc", "--print", "sysroot").strip(), "lib/rustlib", target, "lib/self-contained")
        command += ["--", "-L", f"native={folder}", "-l", "static:+bundle=unwind"]
    # Messages about mistakes have paths, and where somebody builds is nobody's business. The last one that fits counts.
    cargo_home = env.get("CARGO_HOME") or Path.home() / ".cargo"
    places = [(Path.home(), "~"), (cargo_home, "cargo"), (sysroot, "rust"), (ROOT, "mosaic")]
    flags += [f"--remap-path-prefix={place}={name}" for place, name in places]
    # Its parts are kept apart by a character that no path has. Paths can have spaces.
    encoded = env.get("CARGO_ENCODED_RUSTFLAGS")
    own = encoded.split("\x1f") if encoded else env.get("RUSTFLAGS", "").split()
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join([*own, *flags])
    folder = Path(ROOT, env.get("CARGO_TARGET_DIR") or "target", target, profile)
    options.out.parent.mkdir(parents=True, exist_ok=True)
    # Cargo gives the library the same name for all features, and its own lock ends before it is copied.
    with alone(folder):
        subprocess.run(command, cwd=ROOT, env=env, check=True)
        built = next(path for path in (folder / "libmosaic_rt.a", folder / "mosaic_rt.lib") if path.exists())
        shutil.copyfile(built, options.out)
    if not has_tables:
        without_tables(options.out, version["host"])
    print(f"{options.out}: {options.out.stat().st_size} bytes")


if __name__ == "__main__":
    main()
