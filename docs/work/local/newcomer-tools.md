# What a new reader of the guide has found in the tools
Status: working
Updated: 2026-12-29 16:58 UTC
Paths: `crates/mosaic_interp`, `crates/mosaic_tools`, `crates/mosaic_scene/src/dump`, `crates/mosaic_text/src/paragraph/lines.rs`, `crates/mosaic_ir/src/shape.rs`, `std/core/cli.mos`, `std/core/cli_options.mos`

## Done
1. **A stop names the program first.** `computed total = bills.sum()` with a sum that is too large is reported at `bills.sum()`, and a note says which line of the library stopped: in `mosaic test`, `run`, `try`, `tree`, `render`, `diff`, the preview, and `problem.place` of `on stop`.
2. **`expect` with a call tells what the call was given**: the value before the dot and the arguments, unless they stand there as they are. Long texts are cut around what is nearly found. In a test with a `TestCli` the output and the complaints are shown too. Both are also in `--json`: `given`, `written`, `complaints`.
3. **What a layer covers has no contrast.** Outlines and focus rings are only judged where they can be seen, and not where the shadow of an open layer falls. A problem inside a component of the library is told where the program uses that component.
4. **A broken word is a problem** (`broken word`), if a text wraps and a word of at most 24 letters goes on in the next line. Longer ones are addresses and keys. Hyphens, soft hyphens and languages without spaces are no problem, and neither is `overflow: .ellipsis` or `wrap: .off`. There is no property that asks for breaking inside words.
5. **Options say what they take**: `<date>`, `<time>`, `<moment>`, `<duration>`, `<color>`, `<character>`. A mistake repeats the word: "`--until`: expected a day such as 2026-12-25, and not `friday`". Inside a subcommand the option is now called `--until` and not `<until>`.
6. **`mosaic docs`** has a page for the type `Words` with the plural forms, takes `type Words`, `component Button` and `func save`, shows `save` and `load` with `storage`, and finds `List.reversed` for "sort descending" and `AmountField` for "field for a price".
7. **`mosaic audit`** writes `audit.md` on purpose: people answer in it, and the answers count. It now says which files it has written, and to keep `audit.md` with the code. `mosaic new` writes a `.gitignore` with `dist` and `audit.json`, which are made anew each time. `audit.md` isn't in it, because the answers would be lost.

## How it was tested

- **Tests of the crates:** `mosaic_tools` and `mosaic_cli` have passed with the newest code (894fbd3a1, Try 52567215522), and `mosaic_scene`, `mosaic_text` and `mosaic_ir` in Try 52445323191 (3f9a4f95d). In Try 52465872845 (b78f7f269) `mosaic_preview`, `mosaic_play` and `mosaic_interp` passed but for one test, `a_stop_knows_who_called`: its program gave `print` a number. That is corrected on `local/newcomer` (22b8113c0), and hasn't run since.
- **By hand:** the Tool run 52436324339 of `local/newcomer` (652164fab) has everything but the changes after it, about shadows and about the name of what a service has. All programs that showed the faults were tried with it.
- **Popovers:** nine kinds were opened above fields and boxes, light and dark. Before, 12 of these 18 gave wrong warnings about contrast, and now one does: a field beside a calendar, on which its shadow falls. The last change is for that.
- **Audits of the examples and the gallery**, before and after: contrast 33 and 33, focus rings 24 and 22, other problems in a narrow window 26 and 26, and with large text 71 and 71. Broken words are new: 1 in a narrow window and 7 with large text. `ports/fluid` took too long for the second count. The two rings are of `ports/jetsnack`, where fixed bars at the bottom cover the buttons, as far as the pictures of these tests show.
- **As the examples and the gallery begin**, at 390 and 1280 px and with text at 100%, 150% and 200%: 26 broken words, and all else as before. One of them is there with text at 100%: an event of `apps/calendar` in a narrow window. Pictures of `pomodoro.mos` and `apps/calendar` show them: `25:0` / `0`, and the days of the month as `1` / `1`.

## Questions

## For others
- Native programs (`mosaic_rt/src/stop.rs`) say only the line of the library, `at std/core/num.mos:49`, and nothing about the caller. The code would have to know the calls, or the C compiler give the line of the caller.
- Pages have the code and the message, and no place (`runtime/src/stop.js`): `$place` of `on stop` is always empty. Only the browser shows the calls.
- The examples have broken words with large text: `pomodoro.mos:49`, `apps/calendar/src/week.mos:80`, `ports/seven_guis/src/cells.mos:84`, `ports/drawing_board/src/ui/toolbar.mos:113`, `ports/syncups/src/meeting_card.mos:103` and `ports/compass/src/search.mos:121`. In the library it is `Countdown` with `tiles: true`: "seconds" and "minutes" lose their last letter to the next line at 200%.
