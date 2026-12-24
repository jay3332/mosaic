# Native output

What `mosaic build` makes for desktop, mobile and terminals, and for `.exact` on the web. Meaning comes from [language.md](language.md), and order of effects, updates and the scene from [runtime.md](runtime.md).

```
program.mos ─▶ IR ─▶ one C file ─▶ clang, gcc, MSVC or zig cc ─┐
                                    libmosaic_rt.a (Rust) ─────┴─▶ one executable, no other files needed
```

## Why C

Every platform has a C compiler that produces excellent code, C libraries are called without glue, and people who embed Mosaic in an existing app get a header and a library. The C file is readable, has `#line` marks so that debuggers and profilers show Mosaic source, and compiles without warnings.

## Values

- Numbers, `bool`, `char`, `Color`, dimensions, structs, tuples and enums are plain C values. An enum without payloads is the smallest integer that fits. Optionals of pointers use null, optionals of enums use a spare number, and others carry a flag.
- `string`, `List`, `Map`, `Set`, closures, and enum or struct payloads that contain themselves are pointers to counted blocks. Counts are not atomic, because the program runs on one thread; kernels borrow their inputs. The empty string and list are static and never counted. Literals are static.
- **Who owns what.** Arguments are borrowed, results are owned, and a value is given away at its last use instead of being copied and released. Changing a list whose count is 1 happens in place.
- `list.map(f)`, `filter`, `for` over a range and similar are inlined with their closures, so they cost the same as a loop.
- Integer arithmetic uses the compiler's overflow builtins. A check is left out where ranges prove it can't fail.
- Everything generic is specialized; functions with equal machine representation after specialization are shared when optimizing for size.

## Instances

- A component is a struct: a header (kind, dirty bits, parent, scope, lists of children), its cells, and its blocks. Block instances are structs inside it when they can exist at most once and are small, and separate allocations otherwise. `for` items come from a pool per loop.
- `create`, `update(dirty)` and `destroy` are generated for each component and block. `update` tests bits and calls the scene only when a value really differs.
- Styles are static tables. A node starts with a pointer to its table, and gets memory of its own only for slots, animations or text layout.
- Async functions are state machines in a struct with the locals that live across an `await`; a task that finishes without waiting allocates nothing.

## The runtime library

`mosaic_rt` has the C interface (`mosaic.h`, generated from the Rust source) over the scene, shell, strings, collections, tasks and platform services. It is built per target and per goal:

| `--optimize` | Program | Runtime |
|---|---|---|
| `balanced` | `-O2` | speed for painting, layout and text; size for the rest |
| `speed` | `-O3`, link-time optimization, vector versions for newer processors chosen at start | speed everywhere |
| `size` | `-Oz`, link-time optimization, equal functions merged | size everywhere, one version of each kernel |
| `memory` | `-Os` | small glyph and layer caches, text layouts dropped when off-screen, 16-bit indexes where they fit |

Parts that a program doesn't use are not in it: image formats, HTTP, the GPU renderer, bidirectional text tables, the terminal, and each control's code are linked only when referenced. `mosaic build --explain-size` lists what each part costs.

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

`mosaic build --lib` gives a static or shared library with a C header: create a view for an exported component, set properties, receive events through function pointers, and either let it own a window or a native child view, or drive it by hand: send input, ask for a frame, get pixels.

## Development

`mosaic run` uses the interpreter with hot reload. Release builds are compared with it: the same recorded events must give the same trees, text and pictures.
