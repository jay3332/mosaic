# What the playground found in styles and proofs
Status: ready
Updated: 2026-12-25 18:53 UTC
Paths: `crates/mosaic_ir/src/style.rs`, `src/style/` and `src/proofs`, what follows from it in `mosaic_interp`, `mosaic_scene` and `mosaic_c`, `crates/mosaic_js/src/css`, `spec/model/scenarios`

## Done

- **A rule about `self.width` is about the component in which it is written, wherever its view is shown.** `mosaic_ir/src/style/passed.rs` walks through the views and finds where the scene would take the width of another node. Only there the condition becomes a slot, which the interpreter and C knew already. Where the walk can't follow a view, it takes the slot, which is always right.
- **On the web it stays the container query**, except where a component can be in another one of its own kind and gets a view from outside. There the query would ask the inner one, so `Styles::for_queries` makes a slot and the runtime sets a class. **This case works now**, also through a function, and has a test.
- **A text without letters is as high as one line** (classes `e` and `es`), and an empty `Span` with a larger font doesn't make its line higher (`ep`).
- **A rule about the widths of two components** has one query for each, in each other.
- **A view can have more than twelve conditions about its size.** With too many sets of conditions `css` looks at properties that have nothing to do with each other one after the other (`find_parts` in `cascade.rs`), and only at sets in which every condition still changes something (`sets_to_see` in `when.rs`). What is still too much is an error with its place. Of 24 views with 20 conditions at random, 2 end with it.
- **`ports/glow` in release is a page after 7 s**, and wasn't after 100 s: `MOST_PARTS` in `mosaic_ir/src/proofs/value.rs` limits what proofs know about one value.
- **`a_ring_can_be_clear_in_one_theme_only`**: the test was wrong, and looks at the browser now.

## What doesn't work

- **Builds for development leave out rules of a condition with more than 256 alternatives** (`MOST_READABLE` in `when.rs`), and only a comment at the start of the sheet says so. The board says that a rule is never left out in silence, so this isn't enough. Of the examples it is `ports/drawing_board`, at `UnlockButton`. Builds for release allow 4,096 and end with an error. An error isn't possible here, or the example couldn't be developed any more.
- **`ports/uptime` with `--dev`** stops a compiler with checks: "a condition that no selector can say", in `css/selector.rs`. It is a `debug_assert`, so from the code a compiler without checks leaves the rule out in silence. The shared branch does the same. The release build of `uptime` is fine.

## How it was tested

- **After the last merge**: all tests of `mosaic_ir` (200), and `--lib --test css --test golden --test views` of `mosaic_js` (57, 23, 2 and 9, in Chromium and in Node) pass. So do clippy for both, and the format of all four crates. `mosaic_interp` and `mosaic_c` compile with their tests. That state has the shared branch of 18:20 UTC in it (`073eb0eec`). A newer one (`0b6718bac`) can be joined without conflicts, and nobody has tried it.
- **With the shared branch of 17:05 UTC**: all of `mosaic_ir` (199), `library` and `model` of `mosaic_interp` (48 and 41), `--lib --test css --test golden --test views` of `mosaic_js` (57, 22, 2 and 9), and clippy for these and `mosaic_c`. All passed.
- **222 small programs**, which the scripts beside this report write: a rule, code and a call in 29 places a view can come from, in seven or eight widths one after the other, with `self.height`, with a width from a value, and with both; texts that become empty; 20 conditions at random. **In C all are as in the interpreter**, with the shared branch of 15:57 UTC. **In Chromium 217 are**, with that of 17:05 UTC: two end with the error above, one is a rounding, and two are under *For others*.
- **All 51 programs in `examples` and `playground/programs`**, for release and for development: four have no app to show, and `uptime` fails with `--dev`. The sheets are those of the shared branch and the classes `e`, `es` and `ep`, which are 33 to 159 bytes.
- **Not run after the last merge**: `library` and `model` of `mosaic_interp`, clippy for `mosaic_interp` and `mosaic_c`, `programs` of `mosaic_c`, `spec/model/check_turns.py`, the 222 programs and the examples. **Never run**: `blocks_of_the_ports`, Firefox and Safari. Before the merges, `blocks_of_the_model` of `mosaic_c` failed for `sizes_that_never_settle` and `watch_never_settles`, because the interpreter had new words for `turn.endless`.

To test it again: `cargo test -p mosaic_js --test views` has `sizes.mos` in it. In an empty folder, `places.py`, then `variants.py`, `empty.py` and `many.py 24` from `docs/work/local/playground-2/` write the programs. `FILE=<paths with commas> cargo test -p mosaic_js --test views -- --ignored --exact test_blocks_of_a_file` compares them in Chromium, and `FILE=<path> cargo test -p mosaic_c --test programs -- --ignored --exact blocks::blocks_of_a_file` in C.

## To go on

1. **Say aloud what a build for development leaves out.** `Page::write` in `css/finish.rs` knows the views (`web.lost`) and writes the comment. Give them to `Sheet` as a list of its own beside `too_much`, through `Plan` (`code/view/plan.rs`) and `Gen::plan` (`code/view/mod.rs`) to `Output` in `output.rs`, beside `empty`, as warnings with a place, which `mosaic run` and `mosaic build` print. Better after that: a class from the runtime for such a condition, so that nothing is missing.
2. **`uptime --dev`**: find the condition in `compound` of `css/selector.rs`. It is a `Parent` around several `Content` in each other. Until selectors can say it, the `None` should go the way of `give_up` in `web.rs`, and not of `debug_assert`.
3. **The programs of C again** on the newest state, first `blocks_of_the_model`.

**What didn't work**: leaving hidden conditions out while sets are looked for, because a hidden one can make another one hold. Keeping all properties in one set, which made 12 of the 24 views an error. 4,096 alternatives for development: `fluid` took more than 110 s then, before the sheets became smaller.

**Good to know**: few random pages have many conditions. To try that path, let `find_parts` and `context_in` in `cascade.rs` always take it, and run `states_look_as_if_written_down` with `MOSAIC_PAGES` and `MOSAIC_SEED`. 270 pages were as right as without.

## For others

- **Custom layouts on the web**: `child.place(x, y)` without a width makes a child with a fixed width and nothing in it 0 px wide. `by('max-content')` in `mosaic_js/runtime/src/arrange.js` overrides its width.
- **A line break alone in a `Span` with a larger font** makes the line 41 px high in browsers and 24 px in the interpreter, where `mosaic_text` takes the font of the text. `Row(align: .baseline)` is up to 0.6 px different in Chromium.
- **Three pages of `states_look_as_if_written_down` are wrong**, also with the shared branch: `MOSAIC_PAGES=1` with `MOSAIC_SEED` 1021 and 5092 (the place of a gradient) and 5147 (`--ring` is missing).
- `docs/design/runtime.md` could say at `Cond::SelfWidth` that a slot is used where the nearest watched node isn't the root of the component that has the condition.
