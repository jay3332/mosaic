# Against Slint, number by number
Status: working
Updated: 2026-12-25 08:20 UTC
Paths: `bench/large` (new), `bench/native`

## Done
**Large projects**, `bench/large`. [Its README](../../../bench/large/README.md) says what is measured and how, and what differs between both versions.

- `generate.mjs` writes one interface in both languages, with as many components as asked for, each in a file of its own and each used by others. `mosaic check` and Slint's compiler have no remark, and both look the same.
- `measure.mjs` measures the preview, the language servers, the compilers alone, and builds for development and for release, with the same steps for both. `--add` puts more rounds to those that are there.
- `mosaic run`, which this measures, is the one of `local/seeing` (`95c186f7`). `make/` builds native programs in the place of `mosaic build`. It needs the generator for C of the shared branch, `d20460e6` or later: the one on this branch makes C that doesn't compile. So take in the shared branch before you build it.

**Small programs**, `bench/native`:

- The counter, the to-do list and the 10,000 rows are written in Mosaic, in `apps/mosaic`, and become native programs. There is no `mosaic build` yet, so `apps/mosaic/make` calls the functions that it will call: `mosaic_c::whole` with the library of `mosaic_rt`. `run.mjs` builds and measures them like every other toolkit, at the levels `balanced`, `speed` and `size`.
- The to-do list needs a correction in `mosaic_c` that isn't on this branch: see *For others*, 1.
- Slint 1.19.1, the newest version, in every way that its documentation offers: its default, each renderer alone, each style, X11 alone, and the two levels for size.
- `run.mjs` takes single parts (`--only start,idle`) and adds rounds to those that are there (`--add`), so that a computer that others use is only kept quiet for a few minutes at a time.
- Programs on a virtual display can't reach the desktop of the computer any more: no Wayland, no message bus with services, Mesa instead of the driver of the card.

There are numbers, but they aren't here: first somebody checks whether the comparison is fair.

## How it was tested
Small programs: `node run.mjs --virtual --only check --toolkits mosaic,mosaic-speed,mosaic-size`. All nine do what they should. The to-do lists were made with the correction.

## Questions
None yet.

## For others
1. `crates/mosaic_c/src/views/gesture.rs`, line 307: what `child.measure()` gives is written as `*(Size *)&t13`, and with a field behind it that becomes `(Size *)&t13->height`, which no C compiler takes. The library does this in `ListRow` and in other layouts, and `Checkbox`, `Switch` and `Disclosure` have a `ListRow` inside, so no program with one of them can be built. `*((Size *)&t13)` is right, that is `format!("*(({c_type} *)&{temp})")`. To see it: `cargo run --release --manifest-path bench/native/apps/mosaic/make/Cargo.toml -- bench/native/apps/mosaic/todo.mos todo cache`.
