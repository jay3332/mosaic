#!/usr/bin/env python3
"""Builds a WebAssembly module that keeps and paints the scenes of web pages.

    tools/build.py OUT.wasm [--features card,models]

With `card` it paints with WebGL, and otherwise with the processor. With `models` it can read files with models too, and is half as large again.

As in crates/mosaic_rt/tools/build.py, the standard library of Rust is built too if the component rust-src is there, and then nothing is left that explains a
panic. The module works the same without it, and is a sixth larger.
"""
import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).absolute().parents[3]
TARGET = "wasm32-unknown-unknown"


def said(*command):
    return subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True).stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out", type=Path)
    parser.add_argument("--features", default="")
    options = parser.parse_args()
    sysroot = said("rustc", "--print", "sysroot").strip()
    if not Path(sysroot, "lib/rustlib", TARGET, "lib").is_dir():
        sys.exit(f"Rust can't build for web pages yet: rustup target add {TARGET}")
    env = dict(os.environ, CARGO_INCREMENTAL="0")
    # In a folder for each choice of features. In a common one, two builds at the same time could take the module of each other.
    features = sorted(filter(None, options.features.split(",")))
    profile = "-".join(["scenes", *features])
    settings = {"inherits": '"release"', "lto": '"fat"', "codegen-units": "1", "panic": '"abort"', "opt-level": '"z"', "strip": "true"}
    command = ["cargo", "rustc", "-p", "mosaic_stage", "--profile", profile, "--lib", "--crate-type", "cdylib", "--target", TARGET, "--no-default-features"]
    command += ["--features", ",".join(features)]
    for name, value in settings.items():
        command += ["--config", f"profile.{profile}.{name}={value}"]
    flags = []
    if Path(sysroot, "lib/rustlib/src/rust/library/Cargo.lock").exists():
        env["RUSTC_BOOTSTRAP"] = "1"
        command += ["-Zbuild-std=std,panic_abort", "-Zbuild-std-features="]
        flags += ["-Zunstable-options", "-Cpanic=immediate-abort"]
    # Messages about mistakes have paths, and where somebody builds is nobody's business. The last one that fits counts.
    cargo_home = env.get("CARGO_HOME") or Path.home() / ".cargo"
    places = [(Path.home(), "~"), (cargo_home, "cargo"), (sysroot, "rust"), (ROOT, "mosaic")]
    flags += [f"--remap-path-prefix={place}={name}" for place, name in places]
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    out = options.out.absolute()
    out.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(command, cwd=ROOT, env=env, check=True)
    made = Path(env.get("CARGO_TARGET_DIR", ROOT / "target")) / TARGET / profile / "mosaic_stage.wasm"
    shutil.copyfile(ROOT / made, out)


if __name__ == "__main__":
    main()
