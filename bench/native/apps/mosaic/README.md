# Programs made by Mosaic

`counter.mos`, `todo.mos` and `rows.mos` are the three programs. There is no `mosaic build` yet, so [`make`](make/src/main.rs) does the same with the functions that it will call: it checks the source, translates it to C with [`mosaic_c`](../../../../crates/mosaic_c), builds the library of [`mosaic_rt`](../../../../crates/mosaic_rt), and links both. `run.mjs` builds it and calls it. That needs Rust, Python and a C compiler, best `clang` with `ld.lld`: without them, the levels `speed` and `size` can't optimize across the program and its library.

```sh
cargo run --release --manifest-path make/Cargo.toml -- counter.mos counter cache --optimize size
```

| Name | Level |
| --- | --- |
| `mosaic` | `balanced`, which people get if they say nothing |
| `mosaic-speed` | `speed` |
| `mosaic-size` | `size`. It builds the standard library of Rust too, and needs its sources: `rustup component add rust-src` |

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
