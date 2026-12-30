# Machine code without a C compiler, brought back

Status: ready
Updated: 2026-12-30 01:48 UTC
Paths: `crates/mosaic_low`, `crates/mosaic_cranelift`, `crates/mosaic_c/src/whole/line.rs`, `crates/mosaic_tools/src/build/quick.rs`, `docs/design/machine-code.md`

By the eighth machine, on `local/machine-code`, from `local/joined`. It brings back [`machine.patch`](../unfinished/machine.patch), which was made on 47f2c00dc and stopped on 25 December, and goes one step further: `mosaic build --quick` makes a program for the command line without a C compiler, on Linux. The generator for C stays the main one.

## Done

- **The patch is joined** and follows today's typed IR and runtime. Only `Cargo.lock` collided. New since then: files as lists of bytes, sums that wrap or stay in range, conditions of types that stop (they count as not true), names and dates in JSON, `Json`, defaults of parts of cases, dates, bits, lent parts of places.
- **Refused with a reason, never compiled wrongly**: works in the background, services with a state, async functions, views, `Image`, kernels with lanes, zones of time, measuring text, values of specs.
- **A mistake repaired**: a lambda saw a list that the same expression changed after it (`own_jobs`).
- **`mosaic build --quick`**: how it works is in [the design](../../design/machine-code.md#programs-without-a-c-compiler). It is only there when `mosaic` is built with `--features quick`.

## How it was tested

Everything is compared with the interpreter: values, prints, stops with their lines, and blocks that are left.

| | Functions that agree | Only compiled | Can't be compiled |
| --- | --: | --: | --: |
| Examples | 3,070 | 235 | 32 |
| Library, with `std.mos` | 1,797 | 298 | 174 |
| Tests of the library | 300 | 247 | 3 |
| Numbers at the ends of their types | 2,028 | | |
| Random programs, random functions, random owners | 200, 44 and 159 | | |

None was wrong in the last run. All tests of the two crates pass, one by one, and so do those of `command_line` in `mosaic_cli`. They ran before the last merge; after it, `cargo check --workspace --tests`, the short ones, the fuzzer, the owners, the tests of the library and `command_line::builds_without_a_compiler` ran again. The other suites of `mosaic_c` and `mosaic_tools` weren't run here: this branch only adds to these crates.

**The number of 25 December said too much.** "3,075 of the 3,082 functions of all examples" left out, without a word, every function that the test had no arguments for or no time. Now it says so. The examples have 3,337 functions that need no component: 3,070 are compared and none is wrong, 235 are only compiled, 32 can't be compiled. The minimum in the test went from 3,075 to 3,070. I couldn't name the five: today's checker refuses 28 of the old example programs. The examples have changed since (19 names of functions are gone, 12 are new), which would explain it, but that isn't shown.

`mosaic build --quick` was tried with three programs written for this, on x86-64. They print the same as through C and end with the same code, also after a stop. One was built with nothing but `ld` in `PATH` and a finished `mosaic_rt`. `command_line::builds_without_a_compiler` compares a program with `mosaic run`. It is ignored by default, because it builds `mosaic_rt` the first time.

## Measured

Build and speed are in [the design](../../design/machine-code.md#programs-without-a-c-compiler): 2,708 lines build in 0.8 s instead of 10.5 s, and programs are 1.2 to 1.5 times slower than through gcc, `bodies` 2.3 times. These programs were written for the measurement.

What Cranelift costs whom:

| | |
| --- | --- |
| `mosaic` without the feature | Nothing: neither crate is compiled for it |
| `mosaic` with it | 6.5 MB more (58.7 to 65.2), 1.4 MB compressed |
| Building it | 1 min 46 s more in a development build with 2 jobs, 1 min 3 s released |
| `cargo … --workspace` | Pays for all of it, and 1 min 22 s more for the part that runs in memory |

**Licenses.** There is no list of allowed ones in the repository; the only rule is the line on dependencies in [`README.md`](../README.md). Cranelift, `regalloc2`, `target-lexicon` and the two `wasmtime-internal-*` are under Apache-2.0 with LLVM's exception. `region` is MIT, all others are MIT or Apache-2.0. None of them gets into programs that Mosaic makes.

## Decided here

- `--quick` is a feature that is off, so that nobody pays for it who doesn't ask.
- The core in C is compiled when `mosaic` is, and is inside of it. So a program needs only a linker. None comes with `mosaic`.
- Only for the computer that builds, and only Linux with glibc on x86-64 and arm64. Elsewhere it is refused.

## For the owner to decide

1. Should released `mosaic` have the feature? It costs 6.5 MB.
2. Should a linker and a finished `mosaic_rt` come with it? Without them, a computer without any tools still can't build: `ld` is needed, and cargo for `mosaic_rt` when it isn't in the cache.
3. `mosaic_cranelift` needs Rust 1.97, and the workspace says 1.90. Is that all right for a crate in the workspace?

## Open

- **A function in `run` that waits.** Most useful programs for the command line wait: `tally` and `later` in the examples are refused for it. It needs async functions, which are the next step in the design.
- arm64 has the code, but nobody has run it. macOS and Windows have none.
- Lists that a loop opens once: `bodies` would win most.
- Views, `Image`, foreign C functions, works.
- The large runs with more seeds from 25 December weren't done again.
- `cargo clippy -D warnings` stops in `mosaic_syntax` with Rust 1.101 (`ItemKind`, one large case). That isn't from this branch.
- CI doesn't test the two crates: they aren't in `PARTS` of `ci.yml`.
