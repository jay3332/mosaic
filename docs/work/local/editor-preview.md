# A program beside its source
Status: ready
Updated: 2026-12-25 18:51 UTC
Paths: `editors/vscode`, `crates/mosaic_lsp`, `crates/mosaic_play`, `playground/compiler`

The first half, Visual Studio Code, works, but often takes more than 100 ms from a key to its picture. The second, a window for all other editors, is only [proposed](#to-go-on). The shared branch is in it up to `073eb0eec`.

**The next merge collides** in `crates/mosaic_play/src/show.rs`, seen with `0b6718bac`. This branch is right in both places: the program and its setup come from `mosaic_tools::stage` now, so `runnable` and `Setup { … }` of the other side go. Its `spirv: None` belongs into our `options()`. Its `defaults: true` comes with `stage/script.rs` by itself.

## Done
- **The panel** ([README](../../../editors/vscode/README.md)) shows the component at the cursor, or stays with one. State stays after a change. With errors the last picture stays, and a line says so. Size, dark, theme, language, properties and who plays a service can be chosen. Alt+click leads to the line. Stand-ins and questions that nobody answers are named.
- **`show.wasm`** (the requests: `crates/mosaic_play/src/lib.rs`) takes only the files that are different, and checks of the others only what the shown one needs (`mosaic_check::check_shown`).
- **`mosaic lsp`** ([README](../../../crates/mosaic_lsp/README.md#a-program-beside-its-source)) answers `mosaic/preview`, and tells of changes on the disk with `mosaic/previewChanged`.
- **Corrected in the last look**, each with a test: an error that was corrected at once was still announced; a panel that stayed with the app left it; one whose component or file was gone had no way out; after a loop without an end the corrected program waited 10 s, now about 2; optional texts needed quotes; the server didn't notice folders that were renamed or deleted.

Changed: `playground/compiler` gives up a question after 2 s, or twice the slowest one before, if there is a newer one of its kind. Paths of other packages begin with `widgets:/`. `show` says `error` for an unknown theme or stand-in.

## How it was tested
Linux, 4 cores that others used too, 25 December. **At `e2a5c426d`, before the last two merges with the shared branch:**

| Command | What came out |
|---|---|
| `cargo test -p mosaic_play --features show,web`; `-p mosaic_lsp`; `-p mosaic_tools --lib` | 36, 115 and 223 passed, none failed |
| `cargo test -p mosaic_check --test shown --test library` | 7 of 7 |
| `cargo test -p mosaic_check --test golden` | **Ten cases failed.** The merge after it brought new expected texts for all seven files that they are in, and GitHub is green for `603096592`, which is in it. Not run again |
| `cargo clippy --all-targets --no-deps -- -D warnings` for `lsp`, `check`, `tools`, `interp`, `play` | One finding, in `mosaic_check/src/body/css.rs`, which isn't from here. Same as above |
| In `editors/vscode`, with `NODE_PATH=$(npm root -g)`: `npm run check`, `node --test test/{panel,feed,panels,sources}.test.mjs` | Clean, 33 of 33 |
| With `MOSAIC_PROGRAM=<mosaic>` too: `node --test test/{desk,server}.test.mjs`, the real server with the page in Chromium | 7 of 7 |
| `node --test playground/test/*.test.mjs` | 118 passed, 1 skipped, which needs Prism |

**At the last state**, `c882fb67e`:

- `cargo check` with the tests of `mosaic_play` (`show,web`), `mosaic_tools` and `mosaic_lsp`: no errors, no warnings.
- `show.wasm --fast` is built from it: 18,203 kB, with brotli 4,516.
- With this module, all tests of `editors/vscode` in the table: 40 of 40. The `mosaic` for them was still that of `e2a5c426d`. `stage` and `compiler` of `playground/test`: 25 of 25.
- **`cargo test` of `mosaic_play`, `mosaic_lsp` and `mosaic_tools`, clippy and `golden` were not run again.** Do that first, after the next merge.

**Not run at all:** `test/manifest.test.mjs` as it is, which needs the program `tree-sitter` (without the grammar it passes); the other tests of `mosaic_check`; anything in Visual Studio Code itself, on Windows or macOS, or with a screen reader.

**In a real editor**, OpenVSCode Server 1.109.5, with the packaged extension and the real server: following, F2, changes outside, folders, Alt+click, two panels, loading again. The scripts are in [`editor-preview/`](editor-preview/editor.mjs), whose first lines say how. `code-server` and `@vscode/test-web` weren't tried.

**From the key to the picture** there, in ms, 47 files, a debug build of `mosaic`:

| Load | Best | Median | Until `show` is asked, `show`, painted (medians) |
|---|---|---|---|
| 7 | 91 | **137** | 20 to 30 until it is asked, answered after 82 to 126 |
| 26 | 257 | 602 | 145, 444, 26 |
| 40 | 426 | 975 | 194, 709, 28 |

**So 100 ms is reached at best, not at the median.** Without the editor it was 80 at the median with a load of 7: `MOSAIC_PROGRAM=<mosaic> node playground/preview-speed.mjs 30`. Nobody has measured on a computer that does nothing else.

Sizes at `e2a5c426d`: `show.wasm --fast` 18,090 kB (brotli 4,484), `mosaic.wasm` 6,793 kB (1,575), the extension 6.29 MB.

## Questions
1. May the door take files, as in step 1 below, in place of the one place that [`live`](live.md) proposed? Nobody has agreed yet. Meanwhile nothing is built for it.

## To go on
1. **`mosaic run --follow`, a window for all other editors.** The door gets what `mosaic/preview` answers: `{"act": {"show": "cards.row.Row", "files": [{"path", "text"}], "gone": []}}`. So all unsaved files count, and `what_to_show` in `mosaic_lsp/src/preview.rs` alone decides. A question may have 1 MB, so a large package needs several at first. `mosaic lsp` finds the window with `mosaic_live::apps`, by the folder and a new field `follows`, and sends the newest place after each answer. Editors don't say where the cursor is: take the place of the last change, or of the last `documentHighlight`, `hover` or `codeAction`, and try that first, in Zed, Neovim, Helix and JetBrains. The window uses `stage::Play::quickly`. The way back, from a click to `window/showDocument`, needs `wait` of `live-2`. `live` estimates 190 lines; this is more.
2. **Pictures and fonts of a package in the panel.** Now `unanswered` names them. The server would send where they are, the extension read them, and `show` take their bytes. `fonts` has the same on its list: talk to it first.
3. **`editor-preview-2`** goes on from this branch, and has all of its code but the scripts. It merges without a conflict. Join this one first.

Then the speed: 40 to 55 % of `show` is checking, mostly the library and other files, then constants. Both are done again after each letter. Checked functions of files that didn't change could stay in `mosaic_check`, and values of constants in `mosaic_ir::opt`.

**Tried, without a gain:** painting at once after `show`, not at the next picture of the display. **Seen and left:** before the first picture the error line changes with each letter; a shown component that is renamed begins with new state; a panel behind another tab goes on running.

**Good to know:** `cargo check` doesn't notice when `show.wasm` stops compiling, so run `node playground/build.mjs --show --fast` after each merge. `npm run package` needs its result.

## For others
- `mosaic_check`: `check_shown`, and `Project` tells its packages. A service that plays one of the library was told wrongly that it may have no effects.
- `mosaic_tools`: `Workspace::in_memory_with` and `change_modules`, `stage::Play::quickly`. `mosaic_interp`: `Session::reload_with`.
- `playground/build.mjs --fast`, `playground/many.mjs` and `playground/preview-speed.mjs` are new.
