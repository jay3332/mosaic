# Everything that waited to be joined

Status: working
Updated: 2026-12-28 11:26 UTC
Paths: wherever these branches changed something

The table in [mac-stopped.md](mac-stopped.md), from the top. `local/joins` has all but the last, on top of `local/red`. `local/joins-syntax` has the last one too, and since 28 December 09:10 UTC all of `local/green`. It is the one to join, after `green`.

## Done

| Branch | What had to be decided |
| --- | --- |
| `attack-9-10-fixes-2`, `attack-12-13-fixes-2`, `constants-4` | Nothing |
| `attack-2-3-check`, `attack-7-8-fixes-5` | One function for the closing brace, `closing` |
| `attack-fix-2` | `chunked` stops with the sentence of `constants-4`, whose test is the larger one. The braces behind a `$` are written by `finish.rs` for all fixes, so its own function for that is gone |
| `multiply-add` | `MOS_INTERFACE` 19. A `multiply_add` or `atan2` that a program adds itself isn't taken for the one of the library |
| `background-3` | Still 19. Storage is noticed before works arrive |
| `moments-2` | `MOS_INTERFACE` 20, and `loop`, `stagger` and `shared_at` come after `rows` and `direction`. A transition in CSS names each property, with the motion of its part. `animate` in a `when` can be `Motions` too |
| `attack-fix-syntax` | Commas and `lines` in the grammar for tree-sitter, whose files are made anew |

**A workflow for the grammar**, `.github/workflows/grammar.yml`: makes `src/parser.c`, runs its tests, which nothing did before, and says whether the files here are those of the grammar. Without Node, take them from the artifact `grammar`.

Not joined: `attack-2-3-check-rest`, a draft that was never compiled, and `space` and `space-3d`, which only the interpreter shows.

## How it was tested

Try 52253511958 (`mosaic_c mosaic_js mosaic_check` and others) and 52257045721 (`local/foreign`, which has this branch in it) failed in the same places. Grammar 52246062107 passed. What they found, all corrected here, and not yet confirmed by a run:

- A lambda that is given to a function that changes a value in place saw the changes on the web. `local/green` had corrected this already, and its version is in here.
- A context of the program with the name of a setting of the window, such as `dark`, was taken for the setting by C and the web. `Context::setting` tells them apart.
- The value of a rule only runs while its condition holds, but buttons then asked while running whether a color of the theme is there. So every page with a `Button` needed a script. The optimizer takes the question away again when the value is a constant or a token.
- An empty optional of a struct is written `{.has = false}`, because gcc wants more braces around `{0}` in a struct in a struct.
- `computed_paths` stopped as too deep in the browser alone, at 7957 calls inside each other. Up to three such calls are left out of the comparison now.

- A page computed the value of a rule once more, only to ask whether there is one, so what it prints came twice.
- Tests that lower a program themselves had to say where a context is declared, or `dark` of the library was taken for one of the program.

Two programs in `mosaic_fuzz/tests/facts/open.txt` that never ended are refused by the checker now, rightly, and are taken out.

Try 52280592556 (on `local/web-presses`, which has this branch in it; `mosaic_js mosaic_syntax mosaic_check mosaic_interp`): 885 tests pass, and one fails, `test_blocks` at `guarded.mos` in finished pages. That is the second half of the value of a rule that ran only for a question; corrected, not confirmed yet.

## Questions

None.

## For others

`presses.mos` runs in the interpreter and in C. Pages still differ in five things, so it isn't in the tests of `mosaic_js`: each press begins with `down`; a drag that disables its own view is cancelled; nobody can use what is behind an inert dialog; a gesture moves the focus in the component that attaches it; a link that gets the focus is scrolled into sight.
