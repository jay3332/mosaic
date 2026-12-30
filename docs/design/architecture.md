# Mosaic architecture

How the toolchain is put together, and the contracts between its parts. The language itself is in [language.md](language.md).

## From source to pixels

```
.mos ──lexer/parser──▶ syntax tree ──checker──▶ typed IR ──mono, opt──▶ IR ─┬─▶ interpreter ──▶ scene ──▶ window, PNG, terminal
                          │                        │                        ├─▶ JavaScript + HTML + CSS ──▶ browser
                          ├─▶ formatter            ├─▶ prover (specs)       ├─▶ C ──clang/gcc──▶ native program ─┐
                          └─▶ editors              └─▶ diff, why, docs      └─▶ C ──clang wasm──▶ canvas module ─┴─▶ scene (same runtime)
```

- **The interpreter defines behavior.** Tests, previews, specs' measured parts and hot reload use it. Other backends are compared with it by differential tests.
- **One runtime.** `mosaic_scene` and what it uses (layout, text, paint) are shared by the interpreter, native programs, terminal programs and the exact web mode. The DOM backend is the only other renderer, and its layout is tested against `mosaic_layout`.
- **Release programs are C.** Every platform has a C compiler, C libraries link without glue, and `-O3`/`-Oz` give the speed and size choices. The generated C calls the runtime through a C ABI (`mosaic_rt`), a static library built once per target.

## Crates

| Crate | Job | May depend on |
|---|---|---|
| `mosaic_base` | Spans, symbols, diagnostics, JSON | nothing |
| `mosaic_abi` | Node kinds, properties, events, encodings. `no_std` | nothing |
| `mosaic_syntax` | Lexer, parser, tree, formatter | base |
| `mosaic_ir` | IR, `mono`, `opt`, printer, validator | base, abi |
| `mosaic_package` | Packages from folders and repositories, versions, `mosaic.lock`, changes of `mosaic.toml` | base, syntax |
| `mosaic_check` | Names, types, effects, style flattening, dependencies → IR | base, abi, syntax, ir, package, solver; 3d without its painter for cards, to read models |
| `mosaic_solver` | Linear arithmetic decision procedure with models | nothing |
| `mosaic_prove` | Specs → goals, counterexamples, fixes, state graph, refinement obligations | syntax (tokens, for fixes), ir, layout, interp, solver |
| `mosaic_layout` | The layout model | abi |
| `mosaic_text` | Fonts, shaping, line breaking, paragraphs, editing geometry | small font crates |
| `mosaic_font` | Fonts that a package brings: WOFF2, and fewer letters. Only for tools | text, `skera`, `brotli` |
| `mosaic_paint` | Software rasterizer, kernels, PNG | nothing |
| `mosaic_gpu` | The same painter on graphics cards | paint |
| `mosaic_3d` | Scenes in space: meshes, glTF, materials, lights, particles, on graphics cards and without | paint; gpu, base and image as features |
| `mosaic_space` | The things of a `Scene3D`, how much room they take, and pictures of them | abi, 3d |
| `mosaic_motion` | How numbers move: curves, springs, repeats and transitions, for flat views and for things in space | abi |
| `mosaic_stage` | Scenes in space for web pages, as a WebAssembly module that a page loads with its first scene | motion, space; gpu as a feature |
| `mosaic_shader` | Functions as GLSL, WGSL, Metal, HLSL and CUDA, and which can't be | base, ir |
| `mosaic_spirv` | The same as SPIR-V for Vulkan, made from the text in WGSL, with what NVIDIA's compiler needs to be right | shader |
| `mosaic_vulkan` | The loader of Vulkan, cards, a device, memory and submissions, for the painter and for kernels | |
| `mosaic_image` | Image decoding | small decoders |
| `mosaic_live` | What a running program and a tool say to each other, how they find each other, and who may | base, abi |
| `mosaic_locale` | Numbers, dates, plural, lists and units as people write them in 118 languages, in Rust and JavaScript | nothing |
| `mosaic_scene` | Retained tree, style, layout and paint scheduling, animation, hit testing, focus, accessibility tree | abi, layout, text, paint |
| `mosaic_secrets` | Small texts that the system keeps for a program, and taking them out of what others read | base |
| `mosaic_interp` | Runs IR on a scene | ir, scene, secrets |
| `mosaic_tui` | Scene → terminal cells, terminal input | scene |
| `mosaic_shell` | Windows, input, clipboard, GPU presentation per platform | scene |
| `mosaic_bundle` | Packages for every system. Contains the Java files of `mosaic_shell/android` | image |
| `mosaic_rt` | C ABI over scene and shell, strings, lists, tasks, services | scene, shell, tui |
| `mosaic_c` | IR → C, building with the system compiler | ir |
| `mosaic_low` | IR → a low form with every owner and check written out, for machine code without C | ir, c, locale |
| `mosaic_cranelift` | The low form → machine code in memory, or a program for the command line, with Cranelift. Only in `mosaic` with the feature `quick` | low, `cranelift-*` |
| `mosaic_js` | IR → JavaScript, HTML, CSS | ir |
| `mosaic_watch` | The system tells when files change: inotify, FSEvents, `ReadDirectoryChangesW` | nothing |
| `mosaic_tools` | What the commands do: render, tree, try, test, build, bind, docs, diff, why, explore, bench | all of the above |
| `mosaic_preview` | `mosaic run`: a program in a window or a terminal, which goes on while it is edited | tools, shell, tui |
| `mosaic_play` | The compiler as a WebAssembly module, for the playground and for editors | tools, js, interp |
| `mosaic_bind` | Declarations for libraries in C and packages from npm | syntax |
| `mosaic_lsp`, `mosaic_mcp` | Editor and agent servers | tools |
| `mosaic_cli` | The `mosaic` command | tools |
| `mosaic_fuzz` | Random programs that compare the parts with each other | all of the above |

Runtime crates (`abi layout text paint image scene tui shell rt gpu 3d`) end up in people's apps: they stay small, avoid dependencies, avoid `format!` and panicking paths in hot code, and never depend on compiler crates.

## Conventions

- Rust 2024, stable toolchain. Safe Rust everywhere except `mosaic_shell`, `mosaic_rt`, `mosaic_watch`, and SIMD in `mosaic_paint`; each `unsafe` block says why it is sound.
- Public items have doc comments. Comments explain why, not what. No commented-out code, no TODOs left behind: finish it or record it in [`docs/work/board.md`](../work/board.md).
- `cargo fmt`, and `cargo clippy` without warnings, for every crate.
- Errors for people are `Diagnostic`s with a stable code, a precise span, and a fix whenever one is evident. A code is `area.problem`, for example `type.mismatch`.
- Every crate has unit tests next to the code and, where it processes `.mos` files, golden tests in `tests/`.
- Determinism: output never depends on hash order, time or thread timing.

## Numbers that must agree everywhere

- `int` arithmetic is checked. `float` is binary64 with no contraction (`-ffp-contract=off`), and standard-library math is written in Mosaic so that every target computes the same bits.
- `float` prints as in JavaScript's `Number.prototype.toString`: shortest digits that read back the same.
- Dimensions are `f64` in the language and `f32` in the scene. Durations are in milliseconds.
- Text positions are Unicode scalar values. Maps keep insertion order. Sorting is stable.

## Scene contract

The scene is a tree of nodes with a kind ([`NodeKind`]), properties ([`PropId`]) and handlers ([`EventId`]).

- Identical static styles are shared: a node starts from an interned style and gets its own copy when a property changes.
- `rules` (hover and similar) are evaluated by the scene, without calling program code, unless they contain code.
- After changes the scene does the least it can: `Affects::Meaning` nothing visual, `Affects::Paint` repaints the node's old and new area, `Affects::Layout` relays out from the nearest ancestor whose size can't change.
- Painting goes through the `Painter` trait of `mosaic_paint`, implemented by the software renderer and by the GPU renderer.
- Time is passed in (`tick(now)`), never read, so animations can be tested and recorded.

## Performance budgets

`bench/` will check them in CI, where regressions over 10% fail.

| What | Budget |
|---|---|
| Lex and parse | 1M lines/s per core |
| Check a 100,000-line program from scratch | 1 s |
| Recheck after a one-line edit in a 1,000-component app | 20 ms |
| Prove one typical component | 10 ms |
| Create 1,000 rows natively | 5 ms |
| Update one text in a 10,000-node scene, to pixels | 1 ms |
| Hello-world program, Linux, `--optimize size` | 1.5 MB |
| Hello-world memory | 14 MB |
| Web runtime for hello world, compressed | 3 kB |
| Web updates | within 5% of hand-written DOM code |
