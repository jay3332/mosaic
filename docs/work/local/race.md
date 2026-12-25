# Against Slint, number by number
Status: working
Updated: 2026-12-25 09:05 UTC
Paths: `bench/large` (new), `bench/native`

## Done
**Large projects**, `bench/large`. [Its README](../../../bench/large/README.md) says what is measured and how, and what differs between both versions.

- `generate.mjs` writes one interface in both languages, with as many components as asked for, each in a file of its own and each used by others. `mosaic check` and Slint's compiler have no remark, and both look the same.
- `measure.mjs` measures the preview, the language servers, the compilers alone, and builds for development and for release, with the same steps for both. `--add` puts more rounds to those that are there.
- `mosaic run`, which this measures, is the one of `local/seeing` (`95c186f7`). `make/` builds native programs in the place of `mosaic build`.

**Small programs**, `bench/native`:

- The counter, the to-do list and the 10,000 rows are written in Mosaic, in `apps/mosaic`, and become native programs. There is no `mosaic build` yet, so `apps/mosaic/make` calls the functions that it will call: `mosaic_c::whole` with the library of `mosaic_rt`. `run.mjs` builds and measures them like every other toolkit, at the levels `balanced`, `speed` and `size`.
- The to-do list needs a correction in `mosaic_c` that isn't on this branch: see *For others*, 1.
- Slint 1.19.1, the newest version, in every way that its documentation offers: its default, each renderer alone, each style, X11 alone, and the two levels for size.
- `run.mjs` takes single parts (`--only start,idle`) and adds rounds to those that are there (`--add`), so that a computer that others use is only kept quiet for a few minutes at a time.
- Programs on a virtual display can't reach the desktop of the computer any more: no Wayland, no message bus with services, Mesa instead of the driver of the card.

There are numbers, but they aren't here: first somebody checks whether the comparison is fair.

## How it was tested
Large projects: `node bench/large/generate.mjs <number> <folder>` with 100, 1,000 and 5,000 components. `mosaic check` finds no problem, and `slint-viewer --check` says nothing with 100 and 1,000. With 5,000 it needs more than the 4 GB that one program may have on this computer. The pictures of the previews and of the built programs with 100 components were looked at: they are the same interface. Mosaic's built program is the same as its preview, pixel by pixel. `node bench/large/measure.mjs <folder>` was tried with all three numbers.

Small programs: `node run.mjs --virtual --only check --toolkits mosaic,mosaic-speed,mosaic-size`. All nine do what they should. The to-do lists were made with the correction.

## Questions
None yet.

## For others
1. `crates/mosaic_c/src/views/gesture.rs`, line 307: what `child.measure()` gives is written as `*(Size *)&t13`, and with a field behind it that becomes `(Size *)&t13->height`, which no C compiler takes. The library does this in `ListRow` and in other layouts, and `Checkbox`, `Switch` and `Disclosure` have a `ListRow` inside, so no program with one of them can be built. `*((Size *)&t13)` is right, that is `format!("*(({c_type} *)&{temp})")`. To see it: `cargo run --release --manifest-path bench/native/apps/mosaic/make/Cargo.toml -- bench/native/apps/mosaic/todo.mos todo cache`.
2. `crates/mosaic_tools/src/watch.rs`, line 127: the pause between two looks at the files is 50 times as long as a look. That is meant to save processor time, but with 1,000 files `mosaic run` begins up to half a second after a file was saved, and with 5,000 files 2 to 6 seconds after it. The new picture itself takes 0.3 and 1.7 seconds. `inotify` tells it at once on Linux, and other systems have something like it; looking again and again is still right for network disks. To see it: `node bench/large/measure.mjs <folder> preview --only mosaic --rounds 1` with 5,000 components.
3. `crates/mosaic_lsp`: the problems of a document come with those of the whole package, which is checked from the beginning 25 ms after the last key. The larger the project, the longer it takes: about 0.1 s after a key with 100 components, 0.2 s with 1,000 and 1 s with 5,000. A check of the document alone, which answers requests (`Package::near` in `packages.rs`, line 144), takes 12 to 19 ms with 100 and with 1,000. If its problems were published first, those that somebody is typing at would be there after that time, whatever the size of the project.
4. The same server needs about 67 MB before it knows anything of a project, which is probably the library. Nobody has looked at what it consists of.
5. `crates/mosaic_lsp/src/rename.rs`, line 159: renaming checks all files that have the name twice, as they are and as they will be. What they are is known already when the whole package was checked, and both checks can run at the same time. It takes 0.2 s when 375 files change and 1.2 s when 1,861 do.
