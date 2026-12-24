# The computer at home
Status: ready
Updated: 2026-12-24 18:56 UTC
Paths: docs/work/local/machine.md

## Done

| | |
| --- | --- |
| System | macOS 26.3.1 (25D2128), arm64 |
| Processor | Apple M1 Max: 8 fast cores and 2 slow ones |
| Memory | 32 GB |
| Disk | About 300 GB free |
| Graphics | Apple M1 Max, 32 cores, Metal 4. No card from NVIDIA or AMD, so no CUDA |
| Display, built in | Liquid Retina XDR, 3024 x 1964 pixels, scale 2 |
| Display, second | LG UltraGear, 2560 x 1440, 144 Hz, scale 1 |
| Display, third | LG HDR 4K, drawn at 5120 x 2880 for 2560 x 1440 points, 60 Hz, scale 2 |
| Phones and tablets | iPhone 17 Pro and iPad Air 11-inch (M4) are paired, but weren't connected when I looked. No Android device |
| Emulators | iOS 26.5 and 26.3 are installed as simulator runtimes, without a simulator made yet. One virtual Android device, system image android-33 |

| Tool | Version |
| --- | --- |
| Rust | stable 1.98.1, 1.99.0, nightly 1.100.0 (2026-09-15) |
| Targets of Rust, on nightly | macOS on arm64 and x86_64, Windows (gnu and msvc), Linux x86_64 (gnu), wasm32 (unknown and wasip1). None for iOS or Android |
| C | Homebrew clang 23.1.2, Apple clang 21.0.0, MinGW-w64 for x86_64 |
| Xcode | 26.6 with the SDKs of macOS, iOS, tvOS, watchOS and visionOS 26.5. There is one identity for signing |
| Android | SDK with platforms 29, 30 and 33, build tools 30.0.3 to 34.0.0, emulator. No NDK |
| Java | OpenJDK 24.0.2 |
| Node, Python | 26.8.2, 3.12.0 |
| Others | CMake, Ninja, Docker, wasmtime, Typst, the command of tree-sitter |
| Editors | Neovim, VS Code. Not installed: Helix, Zed, Sublime Text |
| Browsers | Safari, Chrome, Firefox |

## How it was tested

With `sw_vers`, `sysctl`, `system_profiler`, `rustup`, `xcodebuild`, `xcrun` and `adb`. The displays' rates are what the system says, not measured. Whether the emulators start is not tried.

## Questions

1. How many cores may be used, and does the computer have to stay usable? Jay hasn't said. It is in use: the load was 13 when I looked. Meanwhile I use at most 6 cores and assume that it has to stay usable.

## For others

- It isn't a quiet machine. Numbers for `measure` need a time at which nobody works on it.
- `real-gpu` can't be done here, because it needs Linux or Windows on a real card.
- I begin with `metal`.
