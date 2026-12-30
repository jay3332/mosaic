# What the third round as a newcomer proposed

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 05:29 UTC
Paths: crates/mosaic_{check,interp,ir,js,c,mcp,play,tools,tui,cli}, std/{core,ui}, spec, docs/guide, skills

The eight proposals of [newcomer-3](newcomer-3.md), one commit each. **Nothing in Rust, JavaScript or C has been compiled or run yet**, and the expected texts of new cases are written by hand.

## Done

| What | How it is now |
| --- | --- |
| Names after `with` | In `test "…" with { clock: TestClock() }`, `clock.advance(1s)` works, also in what stands in the test's own block. The name means the service first, and only what the service lacks goes to what stands in for it. Tested functions still see the service. Specification 19, guide 11 and 14 |
| The difference of two texts | `TextChange.between(old, new)`, and `History.step_text(old, new)`: undo of a `TextArea` is `on change(new) { text.step_text(text.value, new); text.value = new }`. Emoji and combined characters stay whole. Guide 10 |
| Programs of a terminal | `mosaic render`, `tree` and `try` show them in cells, and any other program with `--terminal`. The screen of `mosaic_tui` had what it takes. Guide 19 |
| `max_width: 85%` in a column that hugs | `mosaic why` says what the percentage is a part of, and that this is too little there. **Not in the audit:** it lists criteria of WCAG, and none is about this |
| `Select(clear: …)` | As in `DateField`: a "Clear" at the end of the list, reached with Tab |
| `Instant` is `Comparable` | It was the only one. `Duration`, `Date`, `Time`, `ByteSize`, `Ratio` and lengths already are, and there is no `Version`. `Weekday` isn't, because its order depends on where a week begins |
| `cli.show` without an answer | `await cli.show(close => Report(lines, on done => close()))`, without a type. It ends with `close()` or Escape, and gives `false` where there is nobody to show it to. Guide 21, specification 20 |
| The coloring of code | Left out where all texts that a `Markdown` can get stand in the program and none has code with a language |

**Breaking changes: none in the language or the library.** Two things of the tools behave differently: programs with only `targets { terminal }` or `run = main` are shown in cells by all tools that show something, and `mosaic render` of them gives another picture. Tests still run in a window.

## The size of a blog

Two posts without code, and a page for each. The first line is a real build before the change. The other two were made with copies of the library's files for Markdown: one as they are, one in which the block of code gets no language, which is what the new pass does.

| | `app.js` | compressed |
| --- | --- | --- |
| Before, with `markdown.files` | 103.5 kB | |
| Before, with copies | 103.2 kB | 37.9 kB |
| After, with copies | 70.2 kB | 27.6 kB |

So 33 kB less is **expected, and not measured with the pass itself**. Programs in which the pass finds nothing go through the same steps as before, so no page should grow by a byte. That isn't measured either: it needs a build of both states.

A text that comes while the program runs still brings the coloring along. Loading it later would need a second script, and a page has only one today. That is a step of its own.

## How it was tested

- With the command of `all-1`, on copies of the library: the tests of `editing.mos` and `pickers.mos`, the order of moments, a field with undo, and pictures of the `Select` in light and dark.
- 100 differences in a text of 100,000 letters take 1.35 s.
- The ten programs of the new test `colors_of_code` check without errors, and all of them have the coloring today where they were built.
- `rustfmt --check`, `dup-methods.py` (33, as before), `jsnames.py`, and `mosaic fmt --check` for the library.

## Not confirmed

- Everything in `crates/` of all eight.
- The examples in guides 14 and 21 that need the new checker. With the command of today, each of them is the only error of its chapter.
- `Select(clear: …)` with a real screen reader.
- Chinese letters and emoji can't be read in pictures of cells, because the fonts that come along lack them.

## Questions

None.

## For others

- New: `crates/mosaic_ir/src/opt/languages_of_code.rs`, `crates/mosaic_tui/src/screen/shown.rs`, `crates/mosaic_tools/src/stage/render/cells.rs`.
- `Lang::MARKDOWN_STYLE` names a struct in `std/ui/markdown_look.mos`. Who renames it, or `language` of `Code`, has to change both. The test `colors_of_code` says so.
