# What the playground found in styles and proofs
Status: working
Updated: 2026-12-25 14:48 UTC
Paths: `crates/mosaic_ir/src/style.rs` and `src/proofs`, what follows from it in `mosaic_interp`, `mosaic_scene` and `mosaic_c`, `crates/mosaic_js/src/css`, `spec/model/scenarios`

## Done

### The engine

- **A rule about `self.width` is about the component in which it is written, wherever its view is shown.** The scene takes the width of the nearest node outward that is watched. That was wrong for a view that is given to another component, if that one or something in it watches a size around the place where it shows the view. It was also wrong for a node whose own layout, drawing or gesture reads its size, and for what is in it. `Styles::new` now walks through the views of the program (`mosaic_ir/src/style/passed.rs`) and finds these places. There, and only there, the condition becomes the slot that `outer` had already, and the program tells the scene when the width has changed. Where the walk can't follow a view, as through a function, it takes the slot, which is always right.
- **Interpreter and C** needed no change for that, because both know these slots. `self.height` can't be in such a condition by itself: a rule with it is code already, and was right.
- **On the web** it stays the container query with the name of the component. For this there is `Styles::for_queries`, in which a condition is always about the component in which it is written. `mosaic_js` uses it, so its sheets shouldn't change; they weren't compared.
- **No example gets a slot from this**: the C of all 37 examples that have an app is the same as before, letter by letter. So none was wrong either.
- **`examples/ports/glow` in release needs 2 s of the processor, and not 38.** That is the whole way from the source to the C. The proofs now forget a value with more than 200 parts when it is put into another one (`MOST_PARTS` in `mosaic_ir/src/proofs/value.rs`). `glow` reads a text into blocks with blocks in them, so what is known about them was several times as large after each round of a loop.

| Most parts | C of the 37 examples |
| --- | --- |
| 1000, 200 | as without a limit |
| 150 to 70, only `puzzles` tried | as without a limit |
| 60 | `puzzles` has one check more |
| 20 | `puzzles`, `drawing_board` and `jless` are different |

### The sheets of the web

All of it is in `crates/mosaic_js/src/css`. The generator itself has one more error, and the tests are in `tests/programs/sizes.mos` and `tests/css/sheet.rs`.

- **A text without letters is as high as one line.** `css` now sees by itself which texts can be empty, and gives those the class `e`, on the element that holds the letters. Texts of `Span`s get `es`, because they are empty only when each part is. A constant with letters gets neither, and neither does a text with letters around a value, as `"$count left"`. A page with such a text grows by 33 to 86 bytes for the rules and by a few for each text: the sheet of `examples/album.mos` has 7,005 bytes and not 6,972. `Css::element("e")` isn't needed any more. Fields were right already.
- **A rule about the widths of two components has one query for each**, in each other. Before, only the first one was asked. A view that is given to a component that scrolls sideways when it is narrow was 0 px high and not 100 px.
- **A view can have more than twelve conditions about its size.** Before, the 13th and later ones counted as never true for everything around the view, and from about 1,500 sets of conditions on rules were missing. Now, where there are too many sets, `css` only looks at those in which every condition still changes something (`cascade.rs`, `shown`), and at what is said about each property instead of at all conditions (`cases.rs`). Fifteen conditions that have nothing to do with each other are 32,768 sets, and 540 of these in the test. The rules are longer then: each also takes back what weaker ones may have set.
- **What is still too much is an error with words**, `a style with so many conditions for the size of one view`, at the place of the view. In the test 40 conditions are fine and 200 are not.
- **One case is only told in the sheet, and not as an error.** A single condition can have so many alternatives that some are left out. A build for release allows 4,096 and then ends with the error. A build for development allows 256, as before, and leaves out rules, as before, but the sheet now begins with a comment that says so. That is so in `examples/dashboard.mos`, `ports/drawing_board` and `ports/fluid`, only with `--dev`. With 4,096 the first is still not whole, the second is and grows from 1.61 to 1.83 MB, and the third took more than 110 s.
- **`a_ring_can_be_clear_in_one_theme_only` was wrong, and the sheet right.** The test now looks at the ring in the browser, around and inside of the view, in light and dark.

## How it was tested

Container with 4 cores, with ten other builds at the same time, so times are the processor's.

- The scenario `spec/model/scenarios/a_rule_in_a_view_that_is_given.mos` has a rule, code and a call beside each other in a view that is given. Before, the interpreter printed 260, 280 and 260 for them, and now 280 for all three. The model says the same.
- `cargo test -p mosaic_ir`: all pass. New are `tests/passed.rs`, with 4,000 random programs in which every condition is compared with the node that a scene would take, and `values_inside_of_themselves` in `tests/proofs.rs`. In the random programs 3,889 conditions get a slot, 47 of them without need, and 6,185 stay with the scene.
- `crates/mosaic_interp/tests/library/views.mos` has two tests with the real checker: a box in `SidebarLayout { Page { … } }` with a rule and an `if` beside each other in five widths of the window, and a component that gives a view to another one of its kind. Both failed with a build from before.
- The scenario passes in the interpreter, in C and in the browser, in builds for development and for release. In the scenario the code comes last, because on the web it hears of a new width after the style sheet did: with the code between the two rules, the browser printed the same lines in another order. `scenarios_in_node` leaves it out, because no query about a container is ever true there.
- After taking in the shared branch: `cargo test -p mosaic_ir`, and `library` and `model` of `mosaic_interp` with `--features check`, pass. `blocks_of_the_library` of `mosaic_c` passes for `views` and `focus`; the other programs in it weren't tried again. `cargo clippy -p mosaic_ir -p mosaic_interp -p mosaic_c -p mosaic_js --all-targets` says nothing.
- `tests/programs/sizes.mos` runs in Chromium in both kinds of builds, and its prints are compared with the interpreter. It has eleven empty texts and two empty fields one below the other, and more in a `Row` that is aligned to the first line; a rule about two components in eight pairs of widths; a view with 15 conditions about one width in 16 widths; one with 15 conditions about a value; and 60 states of a view with 15 independent conditions. With the generator from before, empty texts are 0 px high, and rules about two components and the 13th and later conditions give 0 px where 100 px and more are right.
- All programs in `examples`, `playground/programs` and `std/ui` were built with the generator from before and with this one, both from the same state of the shared branch: without the rules for `e` and `es` the sheets are the same letter by letter. That was before the last step, which only changes something where there are too many sets of conditions. After it the shared branch had changed the sheets of all examples, so the comparison wasn't done again.
- `cargo test -p mosaic_js` once as a whole: 123 pass, 4 fail, and 3 are left out as always. The four were two mistakes in new tests, two expected files that didn't have the class `e` yet, and the scenario above without a browser. After correcting these, `--lib --test css --test golden --test views` pass (55, 22, 1 and 9). `cargo clippy -p mosaic_js --all-targets --no-deps -- -D warnings` and `cargo fmt -p mosaic_js --check` say nothing.

## For others

- **On the web, a rule in a view that a component gives to another one of its kind is still wrong.** Tried in the browser: `Card` is 600 px wide and shows a second `Card` of 300 px with a view of its own in it. There `when self.width < 500px` applies, and the `if` beside it doesn't. A container query takes the nearest container with the name, which is the inner `Card`. A class that the runtime sets would be right (`What::SelfWidth`). `queries` in `mosaic_js/src/css/setting.rs` would have to leave out components that use themselves, also through others: only there can another one of the same kind be between a view and the component in which it is written. Those files belong to the other half of this task, so it isn't done.
- **`blocks_of_the_model` of `mosaic_c` fails for `sizes_that_never_settle` and `watch_never_settles`.** The interpreter got new words for `turn.endless` on the shared branch, and the runtime of C has the old ones. All other scenarios pass.
- `docs/design/runtime.md` could say at `Cond::SelfWidth` that it is only for places where the nearest watched node is the root of the component that has the condition, and that a slot is used elsewhere. It is a contract, so it wasn't changed.
- **`examples/ports/uptime` stops the generator** in a build with checks: "a condition that no selector can say" in `css/selector.rs`. So do `apps/player`, `ports/ray_weekend` and `ports/syncups` with `--dev`, and `std/ui/lists.mos` with `--tests`. `ports/piano_roll` and `ports/uptime` with `--dev` need more than 300 s. All of that was the same before, and wasn't looked into.
- **Sheets for development are large**: 6.0 MB for `examples/dashboard.mos`, 1.6 MB for `ports/drawing_board`, 0.9 MB for `ports/fluid`. Rules with that many alternatives should ask something else, for example a class that the runtime sets.

## To go on

- **Finished**: both parts of the engine and the four about sheets, as above.
- **Half done**: conditions with too many alternatives are only told in the sheet in builds for development.
- **Next**: the web for components inside of their own kind (see "For others").
- **Nobody tried**: a text that ends in a line break, and empty texts in Firefox and Safari. the ports in C (`blocks_of_the_ports`), and the tests of the examples in C (`blocks_of_the_examples`). For these there is only the comparison of the generated C, which was made before the shared branch was taken in. The memory that the walk of `Styles::new` needs, and its time by itself, weren't measured.
