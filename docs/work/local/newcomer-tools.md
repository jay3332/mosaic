# What a new reader of the guide has found in the tools
Status: working
Updated: 2026-12-29 02:21 UTC
Paths: `crates/mosaic_interp`, `crates/mosaic_tools`, `crates/mosaic_scene/src/dump`, `crates/mosaic_text/src/paragraph/lines.rs`, `crates/mosaic_ir/src/shape.rs`, `std/core/cli.mos`, `std/core/cli_options.mos`

## Done
1. **A stop names the program first.** `computed total = bills.sum()` with a sum that is too large is reported at `bills.sum()`, and a note says which line of the library stopped: in `mosaic test`, `run`, `try`, `tree`, `render`, `diff`, the preview, and `problem.place` of `on stop`.
2. **`expect` with a call tells what the call was given**: the value before the dot and the arguments, unless they stand there as they are. Long texts are cut around what is nearly found. In a test with a `TestCli` the output and the complaints are shown too. Both are also in `--json`: `given`, `written`, `complaints`.
3. **What a layer covers has no contrast.** Outlines and focus rings are only judged where they can be seen. A problem inside a component of the library is told where the program uses that component.
4. **A broken word is a problem** (`broken word`), if a text wraps and a word of at most 24 letters goes on in the next line. Longer ones are addresses and keys. Hyphens, soft hyphens and languages without spaces are no problem, and neither is `overflow: .ellipsis` or `wrap: .off`. There is no property that asks for breaking inside words.
5. **Options say what they take**: `<date>`, `<time>`, `<moment>`, `<duration>`, `<color>`, `<character>`. A mistake repeats the word: "`--until`: expected a day such as 2026-12-25, and not `friday`". Inside a subcommand the option is now called `--until` and not `<until>`.
6. **`mosaic docs`** has a page for the type `Words` with the plural forms, takes `type Words`, `component Button` and `func save`, shows `save` and `load` with `storage`, and finds `List.reversed` for "sort descending" and `TextField` for "field for a price".
7. **`mosaic audit`** writes `audit.md` on purpose: people answer in it, and the answers count. It now says which files it has written, and to keep `audit.md` with the code. `mosaic new` writes a `.gitignore` with `dist` and `audit.json`, which are made anew each time. `audit.md` isn't in it, because the answers would be lost.

## How it was tested

## Questions

## For others
- Native programs (`mosaic_rt/src/stop.rs`) say only the line of the library, `at std/core/num.mos:49`, and nothing about the caller. The code would have to know the calls, or the C compiler give the line of the caller.
- Pages have the code and the message, and no place (`runtime/src/stop.js`): `$place` of `on stop` is always empty. Only the browser shows the calls.
- How a `ListRow` gives room to a price beside a button is a matter of the library.
