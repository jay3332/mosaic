# The second part of the library
Status: stopped
Updated: 2026-12-25 08:45 UTC
Paths: `std/ui`, and `std/core` for what isn't in `core-2`. For the layout of `Grid`, also `crates/mosaic_layout`, its part of `crates/mosaic_js`, chapter 11 and `docs/design/css-mapping.md`. For `asset.text` and `asset.names`, a module of its own in `crates/mosaic_check`

**Joined at `4214722`.** What the full tests found in it afterwards is corrected in [`library-3`](library-3.md).

On [the sixth machine](machine-6.md). What is decided for each part stands in [the parts](library-2-parts.md), and what became of each entry of the site and the look in [the entries](library-2-entries.md).

## Done

This branch hands in the components. The four parts below them, which go deeper than the library, come afterwards on `local/library-3`, together with pictures of the new components for the site.

- **Several rows can be chosen**: `RowList` and `Table` with `chosen: bind picked`, a set of keys. Each row has a box, and a table has one at its head. Shift takes everything in between, with the pointer and the arrow keys, and Escape gives all back.
- **`TileList`**: the same for pictures and cards side by side. **`SelectionBar`**: how many are chosen, what can be done with them, and a way out.
- **`Steps`** with numbers, across or below each other, and back to steps that are done. **`Countdown`** to a moment or for a time. **`PhotoViewer`**: one photo large and all in a strip, with arrow keys, swiping and zoom.
- **`SplitPane(keep:)`**: which part keeps its size when the window changes. And what is in it can scroll: before, the pane was as high as its longest part.
- **`Menu`** and **`Popover`** are as high as the window allows and never touch its edges. **`Badge`** goes on in another line and never loses words. A busy **`Button`** keeps its name, and "Loading" is said beside it.
- **A view in a variable can be called**: a `() -> View` that was kept in a state stopped the program with "a view was called". The interpreter knows now that such a block is already its result.
- The mail archives, moves and marks several letters at once.

[The entries](library-2-entries.md) say for all 32 of the site, and those of the look, what is right now and who has the rest.

## To go on

| Branch | What | How far |
| --- | --- | --- |
| `local/library-2-grid` | `rows`, `.fill`, `most`, `column_span: .all`, what `align` means in a `Grid` | In the engine, the model, the proofs and the generator of CSS. Being fitted to the newest shared branch |
| `local/library-2-core` | Rounding, sets, `Random(seed:)`, `Url`, HTTP, base64, formats of dates | Mostly built |
| `local/library-2-platform` | `font.body.measure(…)`, `storage.problem`, `clipboard.write_text`, `notifications.ask()`, `PointerKind`, tests | `measure` is in all runtimes, the rest is being built |
| `local/library-2-asset` | `asset.text`, `asset.names`, all icons, the colors of charts | Mostly built |

These branches are saved every ten minutes as they are, also in the middle of a change. So the newest commit of one may not compile.

After them: what [the entries](library-2-entries.md#what-needs-the-engine) need from the engine, and choosing several entries of a `Tree`.

## How it was tested

The first two lines and the run 51748905261 on GitHub are from the state with the shared branch of 25 December, 07:05 UTC. After it came the shared branch of 07:55, without a conflict, and three small corrections in `lists.mos` and `panes.mos`, whose tests ran again.

| What | Result |
| --- | --- |
| Tests of all examples, apps, the 17 ports and the site, with the new library in the interpreter | 1,959 pass, none fails |
| Tests in the files of `std/ui` that changed | 63 pass: dates 11, lists 19, overlays 5, panes 20, pickers 6, basics 1, buttons 1 |
| `CI` on GitHub, Linux: format and lint, the crates that `ci.yml` names under `PARTS`, the runtimes in C and JavaScript, the guide and the skills, the editors | Everything is green, run 51748905261 for `dad11d0f` |
| The same with the shared branch of 07:55, run 51750762494 | Four jobs fail in the same places as in the shared branch's own run 51750425650: `from_json` in `mosaic_ir/src/opt/eval.rs` for clippy, `json_is_read` and `deep_json_is_read` in the tests, `circles` in the C runtime, `moments.page.js` in browsers. Of its 1,627 tests of crates, only those two fail. All other jobs are green |
| The other crates, among them the checker, the generators and the tools, as `Whole` tests them | Not run before this was handed in. The run of the shared branch `8d041192` (51754207011) then showed three mistakes of this branch, which made 59 tests fail: 47 of the checker, and 4 each of the tools, the previews and the random programs. I had taken `CI` for a test of all crates |
| The site with this library | 1,211 pages, `site/check.mjs` finds no problems. Its tests in browsers didn't run for this branch |
| Every new and changed component, painted and looked at | In light, dark, narrow, from right to left and in a terminal |
| 64 programs and previews, painted with the library before and after, 390 and 1,100 pixels wide | Only `steps` and the mail differ, where they should. These are first screens in light, with nothing opened. `album` and `checkout` can't be painted this way |
| Every component had a second look by somebody who hadn't built it | The mistakes that this found are corrected, each in a commit of its own |

**Not tested**: macOS and Windows, a real finger on a real screen, a screen reader. In a browser, only what the tests of the crates do there.

## Questions

1. What is chosen is `checked`, and `selected` stays for the row that is open. Is that right?
2. `size`, `greatest` and `change` of a `SplitPane` are about the part that keeps its size, because nobody knows the size of the other one before the window is there. Right?
3. A menu that has room neither above nor below its button lies over it, as on the desktops. Wanted?
4. `PhotoViewer` has the colors of the app and isn't always dark. `theme: BaseDark` makes it dark, but replaces the whole theme of the app. A theme that is only dark, with the colors of the app, would be right here and for a player of films. Is that something for the look?

## For others

- **The cloud, and Jay: the site isn't online yet.** The run of `Site` on `main` built and tested it, but publishing failed with "404, ensure GitHub Pages has been enabled". Somebody with the rights has to choose *Settings, Pages, Source: GitHub Actions* and run `Site` on `main` again. No machine can do that.
- **The interface of the library**: new are `Photo`, `PhotoViewer`, `Countdown`, `TileList`, `SelectionBar` and the enum `SplitKeep`. `SplitPane.size` is `px?`. No numbers of the ABI changed.
- **The checker**: `led_away` in `crates/mosaic_check/src/body/view/call.rs` asks for a `click` without parameters. Without that, `click` of `Button`, `IconButton` and `MenuItem` can bring its `Pointer`, with one line in each.
- **`language-3`**: `min_width: .hug`, and `back != none` for an event that isn't handled. `Table` needs it, so that `on select` works without `selectable: true`.
- **The cloud, for the layout**: `min_width: .hug` is needed for step 6 of [the web sites](../../design/websites.md#21-in-which-order) as well. A `Bar` as a `Flow` has to say "my buttons are never narrower than they want to be, and the title gets the rest". Without it, it stays a `layout`.
- **`languages`**: new English words in the library are "Clear", "Actions", "All 40", "Choose …", "Back to …", "1 of 8", "Zoom in", "Previous photo", "days", "left" and "The time is up".

## Findings

- `site/shots/painter`, which paints the previews of the site, doesn't compile since the shared branch of 07:55: `Window`, `App` and `Key` have new fields. The correction comes with the new pictures on `local/library-3`, and nothing else needs the painter.
- **In a browser, `clicks` of a pointer event is 1 for each press**, also for the second one of a double click: `event.js:268` in `crates/mosaic_js/runtime/src` takes `e.detail`, which is 0 for pointer events. `PhotoViewer` looks at the time between two presses itself. A program that waits for `p.clicks == 2` in a `gesture` waits forever there.
- No property says to assistive technology that several can be chosen. `mosaic_shell` on Linux reads it already, but the scene never sets it.
- `focus_group: .both` moves Up and Down to the neighbor at the side. `TileList` works around it.
- Tab into a focus group goes to the chosen one, not to the one that had the focus last.
- `focus.to` shows the ring also after a press with the mouse.
- A component can't ask for `can_hover`. (Here stood that it can't ask for the writing direction either. That was wrong: `direction` is there.)
- Nothing scrolls a view into the middle, only as far as it has to.
- With `Base` in a dark terminal, a chosen radio is a white block (`draw_mark` in `crates/mosaic_tui/src/draw/border.rs`). With `TerminalTheme` it is right.
