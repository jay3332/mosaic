# The runtime library

Every native Mosaic program is linked with this library. The program itself is one C file that the compiler writes. With it come the small core in `crates/mosaic_c/runtime`, and `libmosaic_rt.a` from here: windows, layout, text, painting, and the services of the platform.

`mosaic.h` in the runtime of `mosaic_c` is the contract. The program calls its functions, which are here. This library calls the program through the tables and functions that the program gives. [runtime.md](../../docs/design/runtime.md) says in which order.

## Building a program

```sh
python3 crates/mosaic_rt/tools/build.py libmosaic_rt.a --optimize size --features desktop,x11,wayland,accessibility
clang -Oz -flto -fuse-ld=lld -ffp-contract=off -fno-asynchronous-unwind-tables -ffunction-sections -fdata-sections \
   -Icrates/mosaic_c/runtime/include app.c crates/mosaic_c/runtime/src/*.c \
   libmosaic_rt.a -lm -lpthread -ldl -Wl,--gc-sections -Wl,--icf=all -s -o app
```

`--optimize` is one of `balanced`, `speed`, `size` and `memory`, as in `mosaic build`, or `develop`, which `mosaic build --develop` takes: a third of the time to build, for a program that is several times larger and a bit slower. `cargo rustc -p mosaic_rt --lib --crate-type staticlib` makes a library too. That one is larger, because it contains tables for unwinding, which nothing uses, and because the standard library of Rust can write down where a panic came from. `tools/build.py` takes out the tables, about 180 kB of a program for Linux. For `size` it also builds the standard library anew without that.

`--gc-sections` matters. (`-dead_strip` for macOS; Windows does it on its own.) The library reaches the code for HTTP, pictures, files and so on only from the functions of `mosaic.h` that need it. What the program never calls isn't in it.

What a linker needs besides, by system:

| | |
|---|---|
| Linux, BSD | `-lm -lpthread -ldl` |
| Windows | `kernel32 ntdll userenv ws2_32 dbghelp`. All others are named in the library itself |
| macOS | the frameworks `AppKit`, `CoreFoundation`, `CoreGraphics`, `Foundation`, `IOSurface`, `QuartzCore`, with `gpu` also `Metal`, and `-lobjc -liconv` |
| iOS | the same with `UIKit` for `AppKit` |
| Android | `-landroid -llog -ldl -lm`, as a shared library |
| Web | see below |

`cargo rustc … -- --print native-static-libs` says it for other features and versions.

For the web, `web/link.txt` has the options of the linker: what the page calls, and the functions that it gives. The headers of C come from `web/include`, because there is no system to bring any. The library needs `bundled-fonts` there: a page can't read the fonts of the system.

```sh
python3 crates/mosaic_rt/tools/build.py web.a --target wasm32-unknown-unknown --optimize size --features runtime,bundled-fonts
clang --target=wasm32-unknown-unknown -Oz -flto -nostdlib -ffp-contract=off -ffunction-sections -fdata-sections \
   -Icrates/mosaic_rt/web/include -Icrates/mosaic_c/runtime/include app.c crates/mosaic_c/runtime/src/*.c web.a \
   -Wl,@crates/mosaic_rt/web/link.txt -Wl,-s -o app.wasm
```

`web/mosaic.js` runs it: `await start(canvas, fetch("app.wasm"))`. The program paints into the canvas, and is not in the accessibility tree of the browser. This is for programs that must look the same to the last pixel. Only emoji come from the browser, unless a font of the program has them. For all others the compiler makes real elements.

## Features

Nobody pays for what is left out.

| Feature | |
|---|---|
| `desktop` | windows. On Linux and BSD together with `x11`, `wayland` or both |
| `terminal` | the program runs in a terminal |
| `command-line` | programs with `run`, which have no views: the words, the pipes, and how they end. Alone, such a program for Linux has 460 to 630 kB |
| `headless` | the program runs without a display, for tests |
| `accessibility` | screen readers |
| `gpu` | painting with the graphics processor |
| `kernels` | kernels with `impl gpu` on a graphics card, for works in the background: Metal, or Vulkan on Linux and Windows. It is only in programs that call it |
| `space` | things in space: `Scene3D`, and models from files. It is only in programs that have one |
| `microphone` | recordings with the microphone. It is only in programs that make some |
| `sound` | players and short sounds, with `wav`, `flac`, `mp3`, `vorbis` and `system-sound` for the kinds of files. It is only in programs that play something |
| `shaping` | Arabic, Hindi and others, ligatures, text from right to left |
| `picture-emoji` | emoji of fonts that have them as pictures, as on Linux and Android |
| `locale` | numbers, dates, units and lists in the languages of the program. Always there with the others; by itself it is what tests of functions need |
| `images` | all formats of pictures: `png`, `jpeg`, `webp`, `gif`, `svg` |
| `bundled-fonts` | Inter and JetBrains Mono inside of the program |
| `test` | for a program that runs its `test` blocks: `render`, `find`, `click` and the rest of `mosaic/test.h`. The hands of a person are those of `mosaic_interp`, so a test means the same in both |
| `embed` | for a library that is used by a program in C: `mosaic/library.h`. With `desktop`, it can open windows too |
| `test-host` | only for the tests of this crate |

What they cost, on Linux for x86-64, with `--optimize size` and the command above. The program is `examples/hello.c` of the core:

| Library | Program, stripped |
|---|---:|
| `desktop,x11` | 1,094 kB |
| `desktop,x11,wayland,accessibility` | 1,351 kB |
| the same and `images`, in a program without pictures | + 1 kB |
| the same and `gpu` | + 104 kB |
| the same and `terminal` | + 320 kB |
| the same and `shaping,picture-emoji` | + 489 kB |

The second one needs 8.1 MB of memory at most on X11 and 7.6 MB on Wayland, and 15 ms from its start to its end if it ends after its first picture (Xvfb, 960 × 640, median of 30). `-no-pie` saves another 52 kB. `examples/todo.c`, with text fields and storage, has 1,419 kB.

On macOS for ARM 64, with `desktop,accessibility`, the same program has 1,045 kB, and 1,145 kB with `gpu`. `todo.c` has 1,112 kB. Most of the time and
memory is AppKit's there. A window of 960 × 640 with 2 pixels per point, on an M1 Max with macOS 26.3 that did other work too:

| | Memory at most | Instructions until the end |
|---|---:|---:|
| the smallest program with an empty window, in Objective-C | 20.0 MB | 739 million |
| `hello.c` | 27.7 MB | 693 million |
| `hello.c`, with `gpu` | 49.2 MB | 715 million |

Of what Mosaic adds, 9.8 MB are the picture of the window: the painter writes straight into the memory that is shown. While something moves there are up to three of them that take turns, because the display still reads the last one. When nothing moves any more, macOS gets the memory of the others back.

Without any of them only `mosaic_rt::notices` is left, for tools: `notices(target, features, has_icons)` lists the licenses of everything that ends up in a program, and `as_text` writes them as one text. `tools/notices.py` makes the list from what Cargo knows. Run it after a change of the dependencies; `--check` only looks.

## Where a program runs

The library tries what it has, in this order: a window, a terminal. If there is no display, a program with both runs in the terminal. The program starts only when the window or terminal is there, so nothing of it ever starts twice. If there is neither, it writes `platform.none` and why, and ends with 1. If its output goes into a pipe or a file, a program for terminals writes the text of its first picture there.

The graphics processor paints if the program has `gpu` and the machine offers one, unless the program was made for little memory: drivers alone take more than the whole program. If something is wrong with it, the processor paints.

A place in the program that begins with `/` goes to `router.push`, as when a link to it is followed: `notes /notes/7` starts with it. The same is done for an address with a scheme that the package of the program has registered, `notes:/notes/7` or `notes://notes/7`, when the system starts the program for it, or gives it to the one that runs (macOS, iOS, Android). Files that the system wants opened are left out: the standard library has no way to hear of them.

Environment variables, for tests and measurements:

| | |
|---|---|
| `MOSAIC_PICTURE=file.png` | writes the first picture into a file, without a display |
| `MOSAIC_SCRIPT=file` | plays a user, without a display. `-` is the standard input; the command `help` lists the others |
| `MOSAIC_SIZE=800x600@2` | the size in px, and the pixels in each px, for these two |
| `MOSAIC_DARK=1` | the dark theme, for these two |
| `MOSAIC_FONTS=folder` | the fonts for these two: Inter and JetBrains Mono. Without it those of the system |
| `MOSAIC_DATA=folder` | where files and storage are |
| `MOSAIC_RUN=window`, `terminal` | only there |
| `MOSAIC_RENDERER=cpu`, `gpu` | who paints, from the first picture on. Without it that is the processor until the graphics processor is ready |
| `MOSAIC_KERNELS=processor`, `card`, `both` | who computes kernels with `impl gpu`. `card` waits until it is open, takes one that is only software too, and says on the error stream which kernel it hasn't done. With `both`, a program built with `--develop` compares all items, and not only the first 1,000 of each call. Without it, whoever is faster |
| `MOSAIC_ONCE=1` | ends after the first picture in a window |

Without a display the clock stands still between commands, it is always the same day, and random numbers are always the same. So a script always gives the same result.

## Services

| | Linux, BSD | Windows | macOS, iOS | Android | Web |
|---|---|---|---|---|---|
| `http` | libcurl | WinHTTP | NSURLSession | HttpURLConnection | `fetch` |
| `notifications` | D-Bus | a toast, or a balloon from a terminal | UserNotifications | NotificationManager | `Notification` |
| `notifications.request` | always `true` | always `true` | the system asks | the system asks | the browser asks, only right after a press |
| `share` | clipboard | clipboard | share sheet (iOS), clipboard | share sheet | `navigator.share`, clipboard |
| `storage` | one file | one file | one file | one file | `localStorage`, with the `id` of the app in front of each key |

The libraries of the system know its proxies, certificates and protocols, and cost a program a few kB. libcurl and libdbus are opened when they are first used. If they aren't there, requests fail and say so, and nothing else changes.

Fonts of the system are mapped, not read (`fonts.rs`): a text with Chinese, Korean and an emoji takes 38 MB on a Mac instead of 352. Those that users
have installed are read, because a mapped file that somebody shortens would end the program.

Storage is a file to which changes are only added, with a checksum for each. A crash in the middle of a write loses only that write. A change for which there is no room is dropped, and `storage.problem` is `.full`. If the file can't be written at all it is `.refused`: changes wait in memory, and go into the file as soon as that works. Files of the app live in one folder, and no path leads out of it.

What takes time runs on another thread: files, HTTP, decoding of pictures. The result comes to the program in a turn of its own.

## What is where

| | |
|---|---|
| `abi.rs` | the types of `mosaic.h`. `tests/layout.rs` compares them with the C compiler |
| `core.rs` | the functions of the core, and strings and lists for it |
| `scene_api.rs`, `styles.rs`, `nodes.rs`, `canvas.rs` | what the program does with its views |
| `host.rs`, `events.rs` | what the scene asks of the program |
| `carry.rs` | what views carry and take, and which items a target has |
| `turns.rs` | windows, input, frames, timers and results, always in the same order |
| `ops.rs` | what goes on while the program does something else |
| `foreign.rs` | async functions of foreign libraries, on threads of their own |
| `images.rs`, `services/` | pictures, and the platform |
| `front/` | windows, terminals, scripts, browsers |
| `testing/` | what a `test` block does with its windows |
| `embed.rs`, `front/desktop/library.rs` | components in the program of somebody else: their pictures, sizes and input; and windows for them |
| `web/mosaic.js`, `web/include` | the page around a program for WebAssembly, and the headers of C that it needs |
| `android/java` | the part of an Android app that must be Java |

There is one state, used by one thread. It is never borrowed while the program runs, because the program calls back.

## Tests

```sh
cargo test -p mosaic_rt --features test-host
```

They build C programs with the first of `clang`, `cc` and `gcc`. They use `valgrind`, `Xvfb`, `xdotool` and the Python bindings of AT-SPI when these are installed, and say so when not. With `test-host` the tests of the core in `mosaic_c` run with the real scene behind them, and must print the same as with the one that they bring along. `MOSAIC_ACCEPT=1` writes the files in `tests/expected` anew.

The web needs a browser and a library for WebAssembly, so its test is a script of its own, which *Build* runs on GitHub (alone with `-f only=page`). It types and clicks in a page, and compares what it shows with the picture of the same program and script for Linux:

```sh
crates/mosaic_rt/tests/web.sh /path/to/chrome
```

What has run where, up to now:

| | |
|---|---|
| Linux, x86-64 | everything |
| Linux, ARM 64 | the examples in `qemu-aarch64`, with the same output and the same pixels |
| Windows, x86-64 | the examples and all services in Wine, without a display and in a window |
| Web | `todo.c` in Chromium, with the same pixels |
| macOS, ARM 64 | everything but the terminal in a real one, a screen reader and input methods |
| macOS, x86-64 | the example `hello.c`, on ARM 64 with Rosetta |
| iOS | `todo.c` is linked for the simulator, and hasn't run |
| Android | only compiled |
