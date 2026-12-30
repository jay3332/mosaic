# Programs made by Mosaic

`counter.mos`, `todo.mos` and `rows.mos` are the three programs. `run.mjs` builds the `mosaic` of this repository and calls `mosaic build`, which checks the source, translates it to C, builds the library of [`mosaic_rt`](../../../../crates/mosaic_rt) once for each level, and links both. That needs Rust, Python and a C compiler, best `clang` with `ld.lld`: without them, the levels `speed` and `size` can't optimize across the program and its library. Every level also builds the standard library of Rust if its sources are there (`rustup component add rust-src`), which makes a program about 240 kB smaller. The report says nothing about it, so add them before measuring.

```sh
cargo run --release -p mosaic_cli -- build bench/native/apps/mosaic/counter.mos --target linux --optimize size --out counter
```

It also puts the licenses of everything in a program beside it, and makes packages of it for people. Neither counts towards the size, because the other toolkits leave both to whoever makes a program. `run.mjs` builds with `--offline`, which leaves out the package that needs a download.

| Name | Level |
| --- | --- |
| `mosaic` | `balanced`, which people get if they say nothing |
| `mosaic-speed` | `speed` |
| `mosaic-size` | `size`. It can't be made without the sources of the standard library |

## Programs from elsewhere

To measure what was made in another way, put it here. It goes before the sources.

```
apps/mosaic/<program>/<program>     on Linux: the executable file, with everything next to it that it needs
apps/mosaic/<program>/<name>.app    on macOS
apps/mosaic/version                 a line of text for the report, such as a commit
```

All of a program's folder counts towards its size, so put nothing else there. Git ignores it.

[The README](../../README.md#the-programs) says exactly what programs do and where things are in their window. This says whether they are right:

```sh
node run.mjs --only check --toolkits mosaic
node run.mjs --toolkits mosaic,qt --programs rows    # measures them against another
```
