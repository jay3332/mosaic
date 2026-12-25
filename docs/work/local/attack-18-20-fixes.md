# Corrections: interop, tests, apps, chapter 1 and the appendices
Status: ready
Updated: 2026-12-25 19:15 UTC
Paths: `spec/src/chapters` 01, 18, 19, 20 and the appendices C, D and E, single rows in 04, 07, 08, 11 and 15, `spec/diagnostics.py`, `docs/design/choices.md`, `crates/mosaic_check/src` in `apps/explore.rs`, `externs/border.rs`, `body/view/style.rs` and `codes`, `crates/mosaic_tools/src/test`, `std/core/services.mos` (`router`), and `expanded` in `std/ui`

**Taken over by the seventh machine at 18:20 UTC**, and joined into `local/join` with the shared branch `88340004`.

These are corrections of findings in [`chapter-18-20.md`](../findings/chapter-18-20.md), with the answers of the board. "18-20.21" is finding 21 of that file. The parser's (18-20.22, 23, 65, 66, 67 and half of 68) are on `local/attack-18-20-syntax`, which starts from `local/attack-fix-syntax`.

## Done

| Finding | What was wrong | Now |
| --- | --- | --- |
| 18-20.8 | Five errors had no rule | `json.same_name` in chapter 4, `component.endless` in 8, `asset.missing` and `asset.kind` in 7, with a paragraph about pictures. `asset.constant` is left to `local/pages-*`, which describe the files of a package |
| 18-20.25 | Appendix C had 176 codes without a rule, 120 of them names from the design, and marked no warning | It has the 30 that the crates give and explain, 3 of them as warnings. `mosaic explain syntax.parens` says "warning" now, as `check` does, and a test compares this for each code with what its example gives |
| 18-20.33 | The rules for `platform.impl`, `test.with`, `explore.target` and `app.provide` lacked a case that the checker refuses | They have it |
| 18-20.34 | "the result is `false`" isn't true of `share.send` in a test | It gives `.cancelled` |
| 18-20.35 | One `•` for each character of a `secure` field | One for each grapheme cluster |
| 18-20.36 | `language.md` and chapter 20 differed in what a file without an `app` shows, and in the theme of a dark terminal | `language.md` says what the program does: `App`, or else the only exported component |
| 18-20.37 | Chapter 19 left out `inert`, and that a `Layer` isn't part of a label | It says both |
| 18-20.38 | Chapter 19 lacked `across theme in […]`, and an empty list after `vary` was accepted | It is there. `[]` is `explore.target`: "this list is empty, so there is nothing to try" |
| 18-20.39 | WebAssembly was given handles, which it has nowhere to keep | `extern.type`, as the board decided. The chapter names the dimensions |
| 18-20.40 | The rule for `out` lacked dimensions and `Color` | It has them |
| 18-20.42 | What a struct, a function value and a `Result` can't do at the border stood in no sentence | Two sentences in chapter 18 |
| 18-20.46 | "`.generic` counts as none" could be read in two ways | "any with a `role` other than `.generic`" |
| 18-20.48 | A `window` was compared with the body of a component | Its content is a block that shows one thing |
| 18-20.49 | Which functions a call of a trait's function reaches | All implementations count |
| 18-20.51 | Nobody could know how long a test may take, and the time counted too. Two stops had no rule | Only steps count: 500 million, a limit in appendix D. Rules and explanations for `program.interrupted` and `program.unsupported` |
| 18-20.53 | `bounds` has the offsets, `scale` and `rotate` | The chapter says so |
| 18-20.54 | The rule for `test.gone` named `hidden`, which a test doesn't mind | "a `layout` hides it" |
| 18-20.55 | A view that a test has found can be read behind a modal layer | The chapter says so |
| 18-20.56 | "the lower box" could be the one further down | "the less high box" |
| 18-20.58 | Which clock counts if the test and the `render` have one | That of the `render`. The chapter said the opposite |
| 18-20.59 | `expanded: .mixed` was accepted and spoken as "expanded" | `expanded` is a `bool?`, as the board decided. The scene and the generators get the same value as before |
| 18-20.60 | `router.push("?sort=name")` led to a place without a `/`, for which no route fits | A text that doesn't begin with `/` is relative to the current place, as a link in a browser |
| 18-20.62 | No document said what was chosen where the specification leaves a choice, and 13 functions that programs can use were in no chapter | [`choices.md`](../../design/choices.md) with a row for each of the 46 choices, a table of the canvas in chapter 11, and `files.read_bytes` and `files.write_bytes` in chapter 15 |

The shared branch at `f71a7a58f` can't build its specification: chapter 15 defined the term "out of date", which chapter 14 defines. It is one word here.

**The router.** Only a text that begins with `/` is taken as it is. Everything else is relative, also `https://…`, so `router.path` always begins with `/`. 540 pairs of places and texts give the same as `URL` in Node.

**`expanded`.** Whoever wrote `.on` and `.off` writes `true` and `false` now, and `none` for `.unset`. Changed for this: `Tree` in `std/ui/lists.mos`, `examples/ports/glow`, `examples/ports/jless`, `examples/ports/uptime` and the programs of `mosaic_fuzz`.

**A part of a finding was wrong.** 18-20.51 also wanted a stop rule for `service.cycle`. Chapter 15 makes such a program an error, so it can't be a stop. That `check` doesn't find all of them is 7-8.23.

## How it was tested
On Linux, with the shared branch `88340004`: all tests of `mosaic_check`, `mosaic_interp`, `mosaic_tools`, `mosaic_cli`, `mosaic_fuzz` and `mosaic_prove`. Two of `mosaic_prove` fail, as they do on the shared branch. The four codes that got a rule here have a program with the mistake in `mosaic_fuzz`, or a reason why not.

## What is left open
- An empty list that comes from a constant or a function (18-20.38) isn't found. No command runs explorations yet.
- `test.inside` as a code of its own (18-20.50) after `local/library-2-core`. Until then both runtimes stop with `program.unsupported`, which is explained now.
- Nothing notices when a `#choice` has no row in `choices.md`. `spec/diagnostics.py --check` could count them for each chapter.

## Questions
None.

## For others
**Whoever joins this.** `spec/src/generated/codes.typ` and `properties.typ` are made (`make -C spec tables`). In the table of the services in chapter 19, `local/library-4` and this branch change the row of `share`: take mine, it is also right for `ask`. In chapter 18, `local/foreign` and this branch change the sentences about `wasm` and about structs; both belong there.

**Rows for `choices.md`**, when these are joined, because each adds a `#choice`: `local/attack-12-13-fixes` (13, scroll bars), `local/attack-fix-layout` (11, for which programs an error is found), `local/look-syntax-2` (2, the version of Unicode for warnings), `local/space` (21, the colors of a picture).

**`attack`** (`local/attack-fix-syntax`):

- 18-20.21. A certain `?` in place of `try` is right only in a function whose result is a `Result`. So the parser has to know what the function around it gives: a field `failure` that a function sets from its written type and that a test, a handler and the body of a lambda take away. In a function with an optional result the fix is likely. Where nothing takes an error, it is "remove `try`", also likely, with a note that shows `match`. A draft that nothing has compiled is in `~/mosaic-work/scratch/attack-18-20-fixes/18-20.21-try.patch`.
- 18-20.64. `test("adds", () => { … })`, `it("adds", …)` and `test("adds") { … }` at the top level can be read as `test "adds" { … }`: the text, then the block of the function or the one behind the `)`. The fix is certain without parameters and further arguments, and likely with them and for `test.skip` and `test.only`, with the note that `mosaic test adds` runs only what has this in its name. For `describe("a list") { … }`: tests don't stand in groups, a likely fix that takes the wrapper away, and what is inside is read as declarations.

**`attack-fix`** (`body/meant.rs`), 18-20.68: for `route "/e/:x" => Place(a: route)`, `meant_in_route` should propose `route.x` and not `router`. In `render { … }`, the parser's half is on `local/attack-18-20-syntax`.

**`attack-14-15`**: `router` in `std/core/services.mos` and one word in chapter 15 are changed here (18-20.60, and "out of date").

**`pages-*`**: the rule for `asset.constant`, and joining the paragraph "Pictures" of chapter 7 with the section about the files of a package.

**`library-2-core`**: 18-20.50 gets a code of its own, `test.inside`, for what only the body of a test can do. `runtime/tests.rs` is yours.

**After `local/foreign`**: 18-20.43, which the board has decided. An `async` function value in an `extern` block is `extern.type`: three lines in `externs/block.rs`, where the parameters of a function value are looked at.

**`mosaic_js`**, two things that I found on the way, in Chrome:

- Calls that go too deep end with the browser's `RangeError: Maximum call stack size exceeded` and not with `program.too_deep` (14-execution.typ, "Stopping"). `func deep(n: int) -> int = if n == 0 { 0 } else { 1 + deep(n - 1) }` with 10,000,000 in a handler shows it.
- A page that stops writes the code and the message, but not the place, which the same section asks for: `Error: list.index: 7 is outside of a list with 2 items`.

**Not corrected, because they weren't part of this task**: 18-20.1, 2, 4, 6, 9, 11, 12, 15, 16, 17, 26, 27, 32, 47 and 61.
