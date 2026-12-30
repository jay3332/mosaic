#!/usr/bin/env python3
"""Builds what an installed `mosaic` links native programs with, and what paints scenes on pages, so that nobody needs Rust or the source of Mosaic for them.

    tools/libraries.py FOLDER [--target aarch64-unknown-linux-gnu]

FOLDER gets `<target>/libmosaic_rt.a` for programs with windows and `<target>/libmosaic_rt_terminal.a` for those in terminals: with both in one, a
program for terminals would be twice as large. `libmosaic_rt_line.a` is for programs of the command line, which show nothing, and `libmosaic_rt_asks.a` for those that show something below the prompt with `cli.show`. `libmosaic_rt_gpu.a` is for windows that need the renderer for graphics cards. All of them can let a graphics card compute kernels, which only programs with `impl gpu` have in them, and all can play sounds, which only those that do so have in them.

`wasm32-unknown-unknown/scene.wasm` paints scenes on pages with WebGL, and `soft.wasm` with the processor. Those with `_models` can read models too. They are
the same for all systems. The tool looks for them in `../lib/mosaic`, and in `lib/mosaic` beside itself.
"""
import argparse
import subprocess
import sys
from pathlib import Path

CRATES = Path(__file__).absolute().parents[1] / "crates"
BUILD = CRATES / "mosaic_rt/tools/build.py"
SCENES = CRATES / "mosaic_stage/tools/build.py"
# As in `features` of crates/mosaic_c/src/whole/library.rs, where a test compares them.
WINDOW = "images,shaping,desktop,accessibility,kernels,space,camera,microphone,picture,sound,flac,mp3,system-sound,vorbis,wav"
WINDOW_LINUX = "images,shaping,picture-emoji,desktop,accessibility,x11,wayland,kernels,space,camera,microphone,picture,sound,flac,mp3,system-sound,vorbis,wav"
TERMINAL = "images,terminal,kernels,camera,microphone,picture,sound,flac,mp3,system-sound,vorbis,wav"
LINE = "command-line,kernels,camera,microphone,picture,sound,flac,mp3,system-sound,vorbis,wav"
ASKS = "images,terminal,command-line,kernels,camera,microphone,picture,sound,flac,mp3,system-sound,vorbis,wav"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--target")
    options = parser.parse_args()
    target = options.target
    if not target:
        lines = subprocess.run(["rustc", "-vV"], check=True, capture_output=True, text=True).stdout.splitlines()
        target = next(line.removeprefix("host: ") for line in lines if line.startswith("host: "))
    window = WINDOW_LINUX if "linux" in target else WINDOW
    libraries = {"libmosaic_rt.a": window, "libmosaic_rt_gpu.a": window + ",gpu", "libmosaic_rt_terminal.a": TERMINAL, "libmosaic_rt_line.a": LINE, "libmosaic_rt_asks.a": ASKS}
    for name, features in libraries.items():
        out = options.folder.absolute() / target / name
        subprocess.run([sys.executable, BUILD, out, "--features", features, "--target", target], check=True)
    pages = {"scene": "card", "scene_models": "card,models", "soft": "", "soft_models": "models"}
    for name, features in pages.items():
        out = options.folder.absolute() / "wasm32-unknown-unknown" / f"{name}.wasm"
        subprocess.run([sys.executable, SCENES, out, "--features", features], check=True)


if __name__ == "__main__":
    main()
