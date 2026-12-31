# Native output

What `mosaic build` makes for desktop, mobile and terminals, and for `.exact` on the web. Meaning comes from [language.md](language.md), and order of effects, updates and the scene from [runtime.md](runtime.md).

```
program.mos ─▶ IR ─▶ one C file ─┐
              the core (C) ──────┼─▶ clang, gcc, MSVC or zig cc ─▶ one executable, no other files needed
              libmosaic_rt.a (Rust: scene, layout, text, painting, platform)
```

## Why C

Every platform has a C compiler that produces excellent code, C libraries are called without glue, and people who embed Mosaic in an existing app get a header and a library. The C file is readable, has `#line` marks so that debuggers and profilers show Mosaic source, and compiles without warnings.

### Later without C

C is the first way to machine code, and stays the way for targets that have nothing else, for libraries (`--lib`), and for people who want to read or keep the C file. Two generators are built beside everything else, with less weight, that write machine code themselves:

- **Cranelift**, for programs in development. It needs no C compiler on the computer and takes milliseconds. For x86-64 and arm64 on Linux, macOS and Windows.
- **LLVM**, for programs to ship. The core comes as LLVM's own code instead of C, so that it can still be inlined. LLVM is large, so it is fetched when it is first needed and isn't a part of `mosaic`.

Much of what `mosaic_c` does has nothing to do with C: the order of evaluation, who owns what, async functions as state machines, frames and their layout. This comes first, in a crate of its own that all generators read, so that they can't differ in it. What the core has only in headers also gets functions that can be called.

Each has to prove itself against the C version: the same results as the interpreter in all tests that compare, and numbers for the speed of programs, their size, and the time of a build. LLVM replaces C as the default for a target only where it is better there.

## Values

- Numbers, `bool`, `char`, `Color`, dimensions, structs, tuples and enums are plain C values. An enum without payloads is the smallest integer that fits. Optionals of pointers use null, optionals of enums use a spare number, and others carry a flag.
- `string`, `List`, `Map`, `Set`, closures, and enum or struct payloads that contain themselves are pointers to counted blocks. Counts are not atomic, because the program runs on one thread; kernels borrow their inputs. The empty string and list are static and never counted. Literals are static.
- **Who owns what.** Arguments are borrowed, or *given* where the function keeps them (`push`, `set`, `concat`), results are owned, and a value is given away at its last use instead of being copied and released. Changing a list whose count is 1 happens in place.
- **Circles.** Functions and views kept in cells can form circles through the frame they belong to. Counting never frees those, so a small collector looks through frames that were removed. The compiler writes a `visit` function for the kinds of frame that need it.
- **Order.** C leaves the order of arguments open, and compilers differ. Where more than one part of an expression can have an effect or stop the program, all but the last go into temporaries first.
- **Assignments.** For `xs[i].name = e`: first the indexes, then with an operator the old value, then `e`, and only then the path is followed, in the value as it is by then. All generated code does it in this order, or programs would differ from the interpreter.
- `list.map(f)`, `filter`, `for` over a range and similar are inlined with their closures, so they cost the same as a loop.
- Integer arithmetic uses the compiler's overflow builtins. A check is left out where ranges prove it can't fail. That helps most when a loop has no check left at all, because every check is an exit that keeps the C compiler from using vectors. So the optimizer works on loops: it reads list pointers and counts once before the loop, and looks for proofs that cover all of its accesses.
- Everything generic is specialized; functions with equal machine representation after specialization are shared when optimizing for size.

## Instances

- A component is a frame: a struct with a header (kind, dirty bits, parent, place among its siblings, scope), its cells, and what its `if`s and `match`es show. Items of a `for`, and blocks inside of view values, are frames of their own. Frames and other small blocks come from pools by size, which are faster than `malloc` and cost 500 bytes.
- `new`, `show`, `update`, `remove` and `drop` are generated for each component and block. Removing (what the program sees) and freeing cells (when nobody holds the frame any more) are separate steps. `update` tests bits and calls the scene only when a value really differs.
- Styles are static tables. A node starts with a pointer to its table, and gets memory of its own only for slots, animations or text layout.
- Async functions are state machines in a struct with the locals that live across an `await`; a task that finishes without waiting allocates nothing.

## The runtime library

There are two parts. The **core** is C (`crates/mosaic_c/runtime`): strings, collections, tasks, turns and updates, most of it in headers so that the compiler can inline it. `mosaic_rt` is Rust: scene, layout, text, painting, platform services, Unicode and colors. `mosaic.h` is written by hand and is the contract between them;
the numbers of properties and events in `abi.h` are generated from `mosaic_abi`. What a generated program frees, the library allocates with `mos_alloc`. JSON is checked as a whole first and then read by typed functions, which the compiler generates from the type. WebAssembly is linked with `--stack-first`, so that recursion that is too deep stops the program instead of writing over its data. [The README of the core](../../crates/mosaic_c/runtime/README.md) has every rule for generated code.

Both are built per target and per goal:

| `--optimize` | Program | Runtime |
|---|---|---|
| `balanced` | `-O2` | speed for painting, layout and text; size for the rest |
| `speed` | `-O3`, link-time optimization, vector versions for newer processors chosen at start | speed everywhere |
| `size` | `-Oz`, link-time optimization, equal functions merged | size everywhere, one version of each kernel |
| `memory` | `-Os` | small glyph and layer caches, text layouts dropped when off-screen, 16-bit indexes where they fit |

Parts that a program doesn't use are not in it: image formats, HTTP, the GPU renderer, bidirectional text tables, the terminal, and each control's code are linked only when referenced. `mosaic build --explain-size` lists what each part costs.

A program with a window has the GPU renderer if something in it has `pixel` or `backdrop_blur`, or shows a `Scene3D`, after what only other targets show was left out. It makes a program 100 to 200 kB larger, and its memory up to three times as large, while texts and boxes aren't painted much sooner. `renderer = "gpu"` at the top of `mosaic.toml` puts it in all the same, and `renderer = "software"` leaves it out. `--explain-size` says why it is there. A program that finds no card, or only one that is emulated, paints without it. Programs for Android, for the web and for terminals never have it.

## Platforms

| | Window and input | Text | Pictures and sound of the system |
|---|---|---|---|
| Linux | X11 and Wayland in one program | Fonts found through fontconfig | portals over D-Bus for file dialogs and dark mode |
| Windows | Win32 | DirectWrite's font files | |
| macOS, iOS | AppKit, UIKit | Core Text's font files | |
| Android | an activity in a small prebuilt `.dex`, everything else native | system font files | |
| Terminal | ANSI with 24-bit color, Kitty keyboard when available, plain otherwise | the terminal's | |
| Web `.exact` | canvas and WebAssembly | fonts from the page | the browser |

Shaping, line breaking and rasterizing are the same code everywhere. `.exact` uses only fonts that come with the program.

Packaging makes an executable, `.app` with ad-hoc signature, `.exe` with icon and version, `.deb` and AppImage-like single files, `.apk`/`.aab`, or `.ipa` project, depending on what tools the machine has; what is missing is named with the command that installs it.

## Library builds

`mosaic build --lib` gives a static or shared library with a C header: create a view for an exported component, set properties, receive events through function pointers, and either let it own a window, or drive it by hand: send input, ask for a frame, get pixels. Whoever drives it also gets the accessibility tree, the text field with the caret, the pointer and the natural size, and Tab leaves it at its ends. A native child view, as a control of the system, isn't there yet.

For Android, `--lib --target android` puts the same library into an `.aar`, for `arm64-v8a` and `x86_64`, with a class for each component. `MosaicView` is a `View` that drives an instance by hand with the functions of `view.h`: it is written in Java (`crates/mosaic_bundle/android/java/mosaic/library`), because every app can use that and nothing has to be added. The compiler writes the classes of the components, structs and enums, and the C between Java and the header; what is the same in every library is in `mosaic/java.h`. Values cross as boxes, and structs and lists as `Object[]`, so the C knows no names of classes, and R8 may shorten them. All classes are in a package named after the library, `mosaic.books`, so two libraries in one app don't meet.

For iOS, `--lib --target ios` makes an `.xcframework` with a static framework for the device and one for the simulator: the library, its header, a module map that says what is linked with it, and the reasons that Apple's store wants for functions of the system. It is a folder with a list, so it is written without `xcodebuild`. `MosaicView.swift` (`crates/mosaic_bundle/ios`) is beside it as source: Swift calls C by itself, so nothing is generated for each component, and a compiled view would need a version for each version of Swift.

## Development

`mosaic run` uses the interpreter with hot reload. Release builds are compared with it: the same recorded events must give the same trees, text and pictures.
