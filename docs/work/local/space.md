# `Scene3D` in the language
Taken over by the Mac, 2026-12-25 17:57 UTC

Status: ready
Updated: 2026-12-25 21:37 UTC
Paths: `docs/design/space.md`; then `std/ui/scene3d.mos`, the new crate `mosaic_space`, and the crates in its [steps](../../design/space.md#steps), as on the board

## Being built
**Step 1 is ready to be joined**: it has the shared branch of 21:00 UTC (`a43b25713`) in it and compiles. [After the merge](#after-the-merge) says what passes, what is red and what wasn't run.

**This merge replaces `docs/work/unfinished/space-resolve.py`** and what [`stopped.md`](../stopped.md) says about 21 collisions of this branch: the script has nothing to do any more. With the shared branch of 21:38 UTC (`bf016b058`), `git merge origin/local/space` has one collision, in `mosaic_lsp/tests/session/actions.rs`. Two new tests stand at the same place there, `things_in_space_get_a_group_and_lose_it` and `changes_have_the_line_breaks_of_the_file`: keep both, each with its `#[test]` and its last `}`. That merge wasn't compiled.

**What is left** is [below](#to-go-on): step 2 is mostly built on `local/space-3d` and has to take in the shared branch, step 3 is the rest of the library with motion, and painting beside the program. Of `space-spec.patch`, the chapters have what step 1 needs. The file keeps the rest for the later steps, and still fits.

**Step 2, the renderer, is on `local/space-3d`** and has a report of its own there, `space-3d.md`.

### Step 1, a thin way through everything
Everything but `mosaic_3d`. What [the plan](#step-1-a-thin-way-through-everything-1500-to-2000-lines-with-tests) names is built. [How it was tested](#step-1) says what passes and what is left.

- **Two kinds of views.** `mosaic_ir` has `Ty::ScenePart` beside `Ty::View`, and `ViewKind { Flat, Thing }`. Every component says in `shows` which one it is. After `mono`, every slot is a `View` again, so nothing behind it has to know the second type. `TextPart` adds a case to both, and a name in `lang.every`.
- **Which kind a component is** gets found from the names in its root statement, before any code is checked (`mosaic_check/src/comps/kinds.rs`). It takes one pass, from each component to those that show it, however long a chain of them is.
- **Numbers.** A place, a shape, a material, a camera and an environment are one kind of value, `ValueKind::Numbers`: the fields of a struct one after the other, for an enum the number of the case and then its parts, four numbers from 0 to 1 for a color, degrees for an angle. No layer between the language and `mosaic_space` knows what a material is.
- **`mosaic_space`**, new, keeps the things of a scene, finds the cylinder around them, and paints. `mosaic_scene` knows it by a trait in `mosaic_abi/src/space.rs`, and gets it from the interpreter with `Scene::use_space`. In `mosaic_scene` all of it stands behind the Cargo feature `space`, which is one of its defaults (`src/space/things.rs`). `mosaic_rt` and `mosaic_tui` take the crate without its defaults, so native programs and terminals have nothing of it: types that nobody can have a value of stand in its place there (`src/space/nothing.rs`).
- **`mosaic_scene`** keeps things as nodes like all others, but never lays them out, paints or hits them as boxes. `Scene::frame` paints a scene when something of it is new, at once and with the middle quality.
- **`scene3d` needs an import**, as the board has decided. It is a row in the table that `code` and `markdown` have (`IMPORTED` in `mosaic_check/src/library.rs`), which came to the shared branch with the pages. A name that is only known there gets the certain fix to import it, and everything else is checked as if the import was there, so that a program without it gets all of its messages at once. `Markdown` has the same now. What isn't a component in the other two gets a likely fix as before, because many programs have an `Item` of their own. People from other toolkits write a `Group` around flat views. Among those it gets the hint that nothing is needed, and no import.
- **Messages**: `space.outside`, `space.flat`, `space.mixed` and `space.argument`, with their fixes, in `tests/cases/space.txt`.
- **What can show it:** the interpreter. So `mosaic test`, `mosaic tree`, `mosaic render`, `mosaic try` and `mosaic run` in a window (`mosaic_preview`) have scenes.
- **What can't show it says so**: `mosaic_ir::first_scene` finds the first scene that a program shows. `mosaic build` and `mosaic run` refuse it for terminals, native programs, the web and libraries, and so does the playground, with `program.unsupported`. A library for C leaves out exported things, as it does with components that have type parameters.
- **`mosaic prove`** knows how large a scene is, where it stands and what it is called, for every size and value. From where it is seen changes nothing of that, so it isn't looked at. What things do by themselves, such as a task in a component that shows one, isn't followed, and every answer about states says so.
- **The language server** offers the names with their import, and a `Group` around a thing. **`mosaic docs`** says what to import, leads from a thing to what all things take, and finds a scene by the words of other toolkits, such as `three.js`, `WebGL` and `OrbitControls`.
- **The specification** has chapter 21 as far as this step goes, a table in appendix B that `spec/properties.py` makes from `std/ui/scene3d.mos`, and the sentences in the chapters 7, 8, 9, 11, 14 and 19.

**Not in step 1:** everything about hands, hits, pins, labels of things, motion, light, models, and a graphics card.

**Where it is**, for the steps that add to it:

| To add | Change |
| --- | --- |
| A property of things or of a scene | `PropId` in `mosaic_abi/src/lib.rs`, at the end and as `Numbers`; a property with the same name in `std/ui/scene3d.mos`, in `ScenePart` if all things take it; `describe` in `mosaic_space/src/lib.rs`. Then `python3 spec/properties.py`, and `python3 -I crates/mosaic_c/runtime/tools/abi.py` for the header, with `--names` for `runtime/tests/names.h` |
| Another thing, such as `Light` or `Model` | A `NodeKind` that `is_thing` in `mosaic_abi`, an `intrinsic component` with its name in the library, and what it is in `One` of `mosaic_space`. Layout, input, accessibility and the prover ask `is_thing` or don't look into a scene |
| A shape, or a light from all around | A case at the end of its enum in the library, and its name in `mosaic_space/src/made.rs`, where a test compares the two |
| Something that a scene tells the program | `Seen` in `mosaic_scene/src/event.rs`, `tell` in `src/space/things.rs` beside it, and `arguments` in `mosaic_interp/src/runtime/events.rs` |
| Another moment for a picture, or somebody else who paints it | `Step` in `mosaic_scene/src/space/mod.rs`, and `paint` in `things.rs` beside it. All of `mosaic_scene` goes through `in_space` there |
| What somebody writes who knows another library | `INSTEAD` in `mosaic_check/src/body/view/space.rs`, and `mosaic_tools/src/docs/words.rs` |
| Scenes in native programs and terminals (step 8) | A feature of `mosaic_rt`, such as `space = ["mosaic_scene?/space", "dep:mosaic_space"]`, that `features` in `mosaic_c/src/whole/library.rs` asks for if `first_scene` finds one. A program without a scene stays as it is |
| Another kind of views, such as `TextPart` | `Ty` and `ViewKind` in `mosaic_ir`, and an `intrinsic component` with its name for what all of them take. `Holds` in `body/view/space.rs` says what can stand where, and `comps/kinds.rs` finds the kind of a component |

**Decided while building, so that somebody can object:**

| What | Why |
| --- | --- |
| A `Layer` among things is `space.flat` for now | It needs the box of the picture of a thing, which comes with step 4 |
| A flat view among things gets the fix to stand in front of the scene, in a `Box` | `Pin(at: …)` takes this place in step 4 |
| A `ScenePart` as the root of a component is `component.root`, as a `View` is. `Group { children }` is right | It can hold several views or none |
| The lamp: from the upper left with a strength of 1.5 for `.studio` and `.even`, from the direction of the sun with 3 for `.sky` (`Surroundings::new` in `mosaic_space/src/made.rs`) | Chosen by looking at the pictures of the chart. In the studio, shadows and reflections come from the same side |
| Glass is the color mixed with white, as much as the color lets through | One color has to say both |
| `.stretch` and `.baseline` as an `origin` are errors where they are written, and the middle where a value brings them | A shape has no such places |
| A scene with a label has the role of an image | It is one, until things can be reached by themselves in step 4 |
| A scene is 320 px wide and 240 px high if nothing else says so, for `mosaic prove` too | As the design says for the picture |
| `space.argument` is the code for every argument, event and state that things don't have, and for `self.width`, `self.height`, `self.hovered`, `self.pressed` and `self.focused` | One text for `mosaic explain` says what things take. The first two are sizes of a box, and the others come with step 4 |
| Things in a scene are lines in `mosaic tree`, such as `Mesh in space`, without a box | Boxes of pictures come with step 4 |
| The cylinder around everything becomes smaller only when something comes or goes | So the design says it. It is forgotten then |
| A thing without a `material` has `Material(.white)` | The library says so, but only what a program writes gets to the scene. So `mosaic_space` knows the defaults itself, and a test compares both ways for all shapes |
| When the order of things changes, `mosaic_space` adds them all again | `mosaic_3d` gets a function for an order with step 2 ([below](#for-others)) |
| Padding that isn't equal: a larger picture is painted and cut | The same: step 2 adds `View::content` |
| A picture has at most 16 million pixels, and is stretched above that | A window of 8K has 33 million, which take seconds without a card |
| Each new picture is a new image. The plan says one image whose pixels are replaced | No image changes anywhere in `mosaic_scene`, and the old one goes as soon as nothing shows it. A painter on a card fills a new texture for each, so step 3 decides, when scenes move |
| The chart isn't in `examples/` | Terminals, C and JavaScript run every example in their tests |
| The guide and the skill don't know scenes yet | A program can't be built with one yet |

## Done
The design, [`space.md`](../../design/space.md), is corrected after two reviews and the answers on the board. One reviewer wrote four programs with it, the other one read it as somebody who has to build it. Beside it are:

- [`space-scene3d.mos`](space-scene3d.mos), the library as `std/ui/scene3d.mos` should become. The hands of the camera, its distance and what a drag computes are finished code, with tests.
- [`space-spec.patch`](space-spec.patch), the sentences for the specification that the later steps need: the rest of chapter 21, and changes in the chapters 9, 10, 11, 13 and 19, appendix B and `language.md`. What step 1 needs stands in the chapters already. `git apply docs/work/local/space-spec.patch` puts all of the rest in place, so each step takes its part.
- [Where to build what](#to-go-on), step by step with files and lines, and [what the renderer lacks](#what-the-renderer-lacks).

The answers on the board are in all of it: the names are imported from `scene3d`, `ScenePart` is made so that `TextPart` only adds a kind, chapter 3 of `gpu.md` is a link, and `additions.md` 15 says `ModelData`.

**What is different since the design was accepted**, so that somebody can object:

| Before | Now | Why |
| --- | --- | --- |
| `on click(hit, p)`, `on drag(over, d)` | One value: a `Hit` with `pointer`, or a `Drag3D` | Every event has exactly one value in the IR, the interpreter and C |
| A thing goes to `over` | `d.place`, `d.across(…)` and `d.along(…)` beside `d.over` | With `over`, a chair behind a table jumped by 0.92 m between two steps of 0.05 m |
| The camera looks at the middle of all things at each moment | At all that they took up since one last came or went | A ball that flies away took the camera with it |
| `distance`, `angle`, `Camera.from` | `shows: 3`, a ball that has to be seen, and `follow: "earth"` | Nobody could say 26 without trying |
| Hands turn and come closer | They move what is looked at, too: two fingers, or Shift | After coming closer, one couldn't get to the next detail |
| `clip` and `clip_time` | `clip`, and `poses: ["Open": 1]` for several at once | Two doors needed two files |
| `hit.part` | `Part("Left door", …)`, a thing with a name, a place and handlers | A part of a model can be a button for a screen reader |
| | `Line`, `.rod(from:, to:, radius:)`, `.disc(2, hole: 1)`, `fades: false`, `materials:` | Each stood in one of the four programs as a workaround |
| Walls that nobody sees darken the room | A flat shape is there only from its front, for the light too. `lit: false` casts no shadow | Two rules instead of a property for shadows |

### What wasn't followed
All other findings are in the design, or in the plan below.

| Wish | Why not |
| --- | --- |
| `counts: false` for what the camera shouldn't look at | `shows` says it in one place |
| A function that makes a `Map` from a list, for `poses` | A program that opens doors keeps the map itself: `open[door] = 1` |
| A double click that brings the camera back; the right button moves | Things have double clicks of their own, and it is one line. The right button is `context_menu` |
| Limits of the camera as properties | One line in the handler does it, and has more to choose from |
| `clear:` for a pin inside of a ball | A closed shape never hides what is in it, so nobody has to know about it |
| `hit.id` for one handler of many things | Each thing has its own handler. The reviewer measured it with flat boxes: 7,000 with names take 44 ms, and without 28 |
| `hide:` for parts | `opacity: 0%, inert: true` |
| A slot while a model is loaded | `Image` has none either. Both should get it together |
| `place:` for `drag` in tests | Tests move by px, as people do. The message names what is in the way |
| `material:` that takes a `Color`; a `ground:` | `Material(tint)` and `.shadow` are as short |
| An outline around what is chosen, `on drop` with a place, extruded outlines, an environment from a picture | Not at first. The list in the design has them |
| `part` in a `Hit` is the nearest named node | There is no `part` any more, because `Part` is a thing |

## How it was tested

### After the merge
On a Mac with ten cores, on which others built at the same time. The shared branch was first taken in twice: `bcc4f8c24` of 18:00 UTC, and `0b6718bac` of 19:20 UTC.

**The state that is handed in** has `a43b25713` in it, the shared branch of 21:00 UTC. Fifteen files collided on the way. The whole workspace compiles with its tests, without `mosaic_shell`, and with the features `show`, `web` and `check`. 862 tests pass and one fails:

| `cargo test` | Passed | Failed |
| --- | --- | --- |
| `mosaic_check`: the crate itself, `golden`, `certain` | 126 | `names_of_files` in `src/assets/tests.rs:167`: it writes `B.md` and `b.md` into one folder, which are the same file on most Macs. It comes from the shared branch, and this branch changes nothing there |
| `mosaic_interp` with `check`: the crate itself, `space` | 131 | None |
| `mosaic_space`, `scene`, `layout`: the crates themselves | 571 | None |
| `mosaic_prove` with `check`: the crate itself, `layout` | 34 | None |

`certain` and the last two rows ran just before the last correction, which changes `quietly` in `mosaic_check/src/body/call.rs` and two expected texts.

**Not run on this state**, only compiled: `mosaic_tools`, `lsp`, `preview`, `live`, `play`, `cli` (also `a_scene_in_a_terminal`, which passed with `004da028f`), `rt`, `c`, `js`, `tui`, `shader`, `fuzz`, the other tests of `prove` and `interp`, and clippy. `mosaic_shell` wasn't even compiled. In `tools`, `lsp` and `preview`, files collided, so begin there: `cargo test -p mosaic_tools -p mosaic_lsp -p mosaic_preview`, then `cargo test -p mosaic_cli --test terminal scene`.

**What was decided in the collisions**, beyond keeping both sides:
- `scene3d` is a row in the new table of `mosaic_check/src/library.rs`, and `written_path` takes the names from there.
- `quietly` checks handlers as the shared branch does. In a block it still tells unknown names, as this branch did.
- `mosaic preview` looks for scenes in a terminal before it loads the pictures.
- `mosaic_tools/src/fonts/letters.rs`, which is new, knows that a scene has no letters of its own.
- `rows` stands before the properties of things in `PropId`, and `abi.h` and `names.h` are made again.
- `space-spec.patch` has the new sentences about `kind` in chapter 13, and fits.

**Before that, `004da028f` of 20:24 UTC**, where seven files collided. Everything compiles, and 816 tests pass, none fails: the crates `mosaic_space`, `scene`, `layout`, `check`, `interp` and `prove` themselves, `golden`, `certain`, `mosaic_interp/tests/space.rs`, `mosaic_prove/tests/layout.rs` and `a_scene_in_a_terminal`. `mosaic why`, which is new, writes what things in space are given as a list of numbers. `space-spec.patch` is brought up to the new text of the chapters and fits.

**Before that, `0b6718bac`**, with the crates that touch scenes:

| `cargo test` | Passed | Failed |
| --- | --- | --- |
| `mosaic_abi`, `ir`, `space`, `layout`, `scene`, `live`, `check`, `interp` with its feature `check`, `tools`, `lsp`, `preview`, `play` with `show` and `web` | 1,810 | `golden` in `check` (`habits, percentages as text`), `what_nobody_uses_may_be_impossible` in `check`, `library numbers` in `interp`, `compiling` in `play` |
| `mosaic_prove` with `check`: `layout`, `agree`, `programs`, `messages` | 5 | `problems_are_told_in_these_words` |
| `mosaic_rt` with `test-host`: the crate itself, `core`, `layout` | 44 | None |
| `mosaic_cli`: `a_scene_in_a_terminal` | 1 | None |

**All five fail on the shared branch alone too**, built at `0b6718bac` in a folder of its own, at the same lines with the same reasons: the certain fix for `"50%"` is only a likely one, `export.private_type` in `charts/charts.mos`, a line that ends too early in `numbers.mos:59`, an empty part `css`, and no function `IconButton`. No case of `space.txt` fails, and all seven tests of `mosaic_interp/tests/space.rs` pass.

**With `bcc4f8c24`**, all crates that this branch changes. The shared branch alone was built beside it in a folder of its own, for what failed:

| `cargo test` | Passed | Failed | On the shared branch alone |
| --- | --- | --- | --- |
| `mosaic_abi`, `ir`, `space`, `layout`, `scene`, `live`, `check`, `interp` with its feature `check` | 1,396 | `golden` in `check`, with six cases: `gestures, keys`, four of `habits` (percentages, borders, fonts, tokens), and `an implementation that does more than its service says` | Fails with the same text in all six |
| `mosaic_tools`, `lsp`, `preview`, `play`, `shader`, `tui`, `fuzz`, `live` | 666 | None | |
| `mosaic_cli`, `prove`, `js`, `c` | 423 | `gallery::marked_things` in `cli` | Fails at the same line: no thumb of a slider is found |
| | | `rules_between_the_parts` in `js` | Fails with the same `type.optional` in `seams.mos:25` |
| | | `problems_are_told_in_these_words` in `prove` | Fails with the same text |
| `mosaic_play` with `show` and `web` | 31 | `compiling` | Didn't compile with `show` then. The part `css` is empty, as described under [For others](#for-others) |
| `mosaic_rt` with `test-host`, without `fronts`, which opens windows | 53 | None | |

`cargo fmt --check` is quiet for the whole workspace. Clippy (with `bcc4f8c24`) finds nothing in the lines of this branch, only one import that isn't used in `mosaic_c/tests/whole.rs:9`. `spec/check_grammar.py`, `properties.py --check` and `diagnostics.py --check` find nothing, and Typst makes the whole text without a warning.

With the command `mosaic` of `bcc4f8c24`, the chart has no problems, its test passes, `mosaic tree` has a line for each bar, and I looked at `mosaic render --size 700x480 --dark both`. `mosaic build` refuses it with `program.unsupported` for the web, terminals and macOS.

**Not repeated with `0b6718bac`**, only compiled: all of `mosaic_cli` but one test, the rest of `mosaic_prove`, `js`, `c`, `shader`, `tui`, `fuzz`, and clippy.

**Not measured after the merge:** how large and how fast programs without a scene are. The numbers [below](#step-1) are from before. Since then `space/nothing.rs` stands in the place of all code for scenes in native programs and terminals, which should make them smaller, but nobody has compared it.

**Not tried** after the merge: Linux, Windows, a window, `mosaic_shell`, and the playground in a browser.

### Step 1
What follows is from before this merge, with older states of the shared branch.

**The chart of boxes** is `crates/mosaic_interp/tests/space/chart.mos`: three cities with twelve bars each, in groups, and a button that turns the camera. It is the first program of the design as far as this step goes.

- `cargo test -p mosaic_interp --features check --test space` runs its test twice, without and with the optimizer: the first run makes two pictures, and the second one finds the same pixels. Six more tests: a picture follows the state, what isn't said has its default, colors come from the theme, things come from slots and functions, the camera sees everything, and the tree has the things.
- By hand, with the command that the workflow `Tool` made from `be178608a`, which has the shared branch of 14:55 UTC: `mosaic check` finds no problem, `mosaic test` passes twice (0.09 s each), `mosaic tree` has a line for each bar, and I looked at `mosaic render --size 700x480,390 --dark both`: the bars stand where they should, nothing is cut, and both looks are right.
- `mosaic run --target terminal` and `mosaic build` with `--target web`, `linux` and `terminal` refuse it with `program.unsupported` at the `Scene3D`, and leave no program. For the web an empty `dist/chart` stays, as after everything that a page can't have yet.
- `mosaic run --target web` refuses it too. When a scene comes into a page that is open, the page keeps the last program that worked, and the terminal says why (`live.rs`).
- `mosaic fix` puts five missing names into one import, after which the program has no problems. In a file that isn't formatted, it makes five imports, as it does for names of any module today.

**The messages** have 26 cases in `mosaic_check/tests/cases/space.txt`. Their fixes are applied by `golden.rs`, and those that are certain by `certain.rs`. Both pass for all of them.

**All crates that changed**, on GitHub. Whatever fails there fails on the shared branch without this one too:

| Run | What | Passed | Failed |
| --- | --- | --- | --- |
| 51805285519, arm64 | `mosaic_check`, `ir`, `interp`, `scene`, `space`, `layout`, `lsp`, `preview`, `abi`, with `dd9724077` taken in | 1,453 | In `check`: `golden` (three cases, none of `space.txt`), `certain_fixes_are_what_was_meant`, `components_with_two_ways_to_the_next` |
| 51809507477, arm64 | `mosaic_check` again, with the kinds of components found in one pass (`74416369b`) | 172 | The same three |
| 51805288656, x64 | `mosaic_tools`, `cli`, `prove`, `play`, the same state. Left out: `everything_in_the_library_fits`, `examples_do_what_they_say` and `every_example_runs`, which need more memory or time than GitHub's machines have | 487 | In `tools` `what_is_offered_is_proved` and `problems_are_told_where_they_are_written`; in `cli` `gallery::rows` |
| 51799601646, macOS | `mosaic_cli`, with `ab4539ea9` taken in | 141 | `shells::in_bash`, `shells::in_zsh`, `gallery::choices` |
| 51795224347, Windows | `mosaic_space`, `scene`, `interp`, with `de9f80a08` taken in | 860 | `json` in `interp` |
| 51795221725, x64 | `mosaic_c`, `rt`, `abi`, `fuzz`, the same state | 166 | `apps`, `blocks_of_the_library`, `blocks_of_the_model`, `programs_do_what_is_known_about_them` |
| 51802613494, arm64 | `mosaic_rt`, at `58f54cc4f`, so without the feature `space` | all | None |
| 51794209003, arm64 | `mosaic_shader`, with others, with `de9f80a08` taken in | 127 | None in `shader` |

I compared the messages, and not only the names. For the states before `dd9724077` with the shared branch's own runs (51792355986 and 51796421911). For `dd9724077`, which had no run of these tests yet, with its command `mosaic`: the three programs of `golden`, the one of `large.rs` and the one of `stage/tests.rs` get the same text from both commands, and the gallery writes the same 9,929 bytes to a terminal. On macOS the shared branch isn't tested, and this branch changes nothing in `mosaic_cli/src`.

`cargo fmt --check` and clippy find nothing, except in two crates, where clippy stops at lines that this branch hasn't changed: `mosaic_prove/src/states/plan.rs:175`, `tests/layout.rs:328` and `tests/agree.rs:137`, and six in `mosaic_c`.

**Pictures.** I looked at the chart, and at programs with all nine shapes, twenty materials, lights and cameras, and with scenes in boxes with borders, round corners, opacity, a turn and a scroll. That found two mistakes that no test had seen. A mesh without a `material` was black and see-through, and `material: Material(color.accent)` wasn't painted if it stood at the thing itself, because the scene has no place for such a value of a theme. Both are corrected and have tests: `what_is_not_said_has_its_default` and `colors_come_from_the_theme` in `mosaic_interp/tests/space.rs`, `a_token_for_numbers_has_a_slot` in `mosaic_ir/tests/style.rs`. In light, in dark and under `Box(theme: BaseDark)`, a thing with `lit: false` has exactly the color of a flat view with the same token.

**A program without a scene**

- For the web, `hello`, `counter`, `todo`, `dashboard`, `sketch` and `chat` of `examples/` are the same bytes as before, with `--optimize balanced` and `size` (`diff -r` of what both commands build, `dd9724077` and `be178608a`): 1,297 for hello world.
- `mosaic check` and `mosaic tree` take as long as before: between 0.6 % less and 3.1 % more processor time in five comparisons of 25 runs each, in turns, on 12 threads (hello world: 51.7 and 52.1 ms to check, 59.0 and 60.3 ms to draw). The least times lie between 3.5 % less and 2.2 % more, so nothing can be told from noise. The memory is the same but for 0.6 MB.
- The command itself has 40.48 MB instead of 40.03, because it can show scenes (`be178608a` and `dd9724077`, both built by `Tool`).
- **Native programs and terminals** have the same speed. With `--optimize balanced` their files are as large as before, and with `size` they have at most 400 bytes more. Compiled by turns with both commands from the same examples, on GitHub's x64 machine (run 51805345139, `dd9724077` and `be178608a`), in bytes:

  | Example | Optimized for | Before | Now |
  | --- | --- | --- | --- |
  | `hello`, terminal | size | 905,128 | 905,528 |
  | | balanced | 1,290,176 | 1,290,176 |
  | `hello`, Linux | size | 1,995,088 | 1,995,408 |
  | | balanced | 2,753,072 | 2,753,072 |
  | `dashboard`, terminal | size | 1,115,800 | 1,116,152 |
  | | balanced | 1,538,408 | 1,538,408 |
  | `dashboard`, Linux | size | 2,195,872 | 2,196,224 |
  | | balanced | 3,005,400 | 3,005,400 |

  A file grows by whole pages of 4 kB, so what is inside says more: 272 bytes of code and 152 of data in `hello` for Linux. These are the few more kinds of nodes and values that every program has to know how to copy and throw away. Without the feature `space` it was 1,136 bytes of code. A second version of `mosaic_scene/src/space.rs` that has nothing in it would take out about half of the rest. That didn't seem worth a file.
- **The first picture** of a program for Linux takes as many instructions as before, counted by valgrind in the same run: 254,932,872 and 254,933,318 for `hello`, 291,414,671 and 291,415,994 for `dashboard`, 269,997,504 and 269,998,963 for `todo`. The pictures are the same, and so is the memory (14.0 MB for `hello`).
- `build.yml` built all examples for the web, windows and terminals on Linux, macOS and Windows (51799681859 at `1b621051b`, against the shared branch's own run at `ab4539ea9`, and before there was the feature `space`). For the web all 32 have the same size. Of the others most do, and the rest have up to 5 kB more on Linux, 17 on macOS and 2 on Windows.

**The specification**: `spec/build.py --check` with Typst finds no reference that leads nowhere, and I looked at the two pages of chapter 21. `check_grammar.py` accepts all programs, `properties.py --check` and `diagnostics.py --check` find their files up to date, and `git apply --check docs/work/local/space-spec.patch` says that the rest still fits.

**Not tried:** a window. `mosaic run` of a scene was only tested up to there. Nor a scene in the playground of a real browser.

### The design
With programs in `~/mosaic-work/scratch/space/next/`. `mosaic` is 0.1.0, built before.

- `python3 spec/check_grammar.py` accepts the six programs as they stand in the document, and `mosaic fmt` changes nothing in them.
- `make.py` turns the library into one that the checker of today can read. It replaces the built-in components by boxes that lie where a camera would see them, `ScenePart` by `View`, and two things that only `language-3` has. For these, the programs get lines such as `has_drag: true`. Then `mosaic check` finds no problem in the six programs. In a file with everything that they don't use it finds two `style.literal` for the color of a `Light`, which is change 9 of the design.
- **All tests of the six programs pass** in the interpreter (`run.sh`), without `matches_picture`. With the first version, the one of the chair failed, because nothing turned.
- **The four programs of the first reviewer**, written with the corrected design (`four.py`), pass their seven tests, and the checker says only the same `style.literal`. They have 552 lines of code instead of 618. For the tests, some `for` got a `key`, because the stand-ins hold a state, and one pin `inert: true`, because `hit: .children` isn't built.
- The library's own tests pass: the distance of the camera against a search in five cases (and with `distance.py` in 1,000 random ones: never too near, and at most 0.001 % too far), the directions of a camera, that what was taken stays under the pointer, and that nothing jumps toward the horizon. Other tests drag a thing in a `Group` that is turned and 1.5 times as large, by 70px and -40px: it goes 70.002px and -40.004px. The hands are tested with a mouse, the arrows, `+` and Shift.
- The patch for the specification: `python3 spec/build.py --check` with Typst 0.15.2 finds no reference that leads nowhere, `spec/check_grammar.py` accepts its program, and I looked at the pages of the new chapter.
- Counted again: 1,728 atoms with a mesh for each length of a rod are 9,506 calls and 147 MB for a card that does nothing, and with one mesh 2 calls and 3.3 MB (`small ~/mosaic-work/target-space/release/space_user_facts calls 12` and `shared 12`). With `room`, the chair behind the table jumps by 0.92 m. With `walls`, walls that nobody sees darken the floor from 243 209 160 to 235 200 151.
- The library in its final form needs two things of `language-3`. The grammar of that branch (`spec/check_grammar.py` of `e2944e32`) accepts it, and I read that its rules allow the three places with `camera_change != none` and the three defaults. **Its checker hasn't seen the library.** `l3.sh` tries it, once `~/mosaic-work/scratch/space/runner` is built.

**Not tried:** any picture of these programs; two fingers; a screen reader; a terminal; the size on the web; a real `.glb` with these names.

## Questions
None is open. The board has answered all five:

1. **A handler for `wheel` may give a `bool`**: `true` means that it has used the wheel, and `false` lets the next view outside have it. A handler without a value has used it, as today. It is built for the checker, `mosaic_scene` and the interpreter with step 4, together with chapter 13 of the specification (`wheel` in `mosaic_scene/src/input/wheel.rs`, `onWheel` in `mosaic_js/runtime/src/event.js`).
2. **Nothing of the changed design has to go back.**
3. **The specification gets a chapter of its own**, 21. Whoever joins a step takes in the sections that it makes true.
4. **`float3` gets `cross`, `turn` and `tilt`, and its parts are 0 unless they are given**, in `std/core/vectors.mos`.
5. **A model has at most 256 MB and 5 million triangles while a program runs.** While a program is built, a model above them is an error that says how large it is. A picture that isn't there after 10 seconds is given up, and the log says so. Step 5 measures it: the renderer stops at 1 GB of memory, but not after some time, and 30,000 see-through triangles over each other, a file of less than 1 kB, took 25 seconds for 160 by 120 px.

## For others
- **No new `MOS_INTERFACE`.** The new nodes, properties and the event stand at the end of their lists, after `direction`, so no number that a program has already means something else. Whoever adds a property on another branch makes `abi.h` and `names.h` again after joining.
- **A place more in `mosaic_live`**: a view of a running program can be `"space"`, beside `"away"` and `"closed"` (`Spot::Space`), because `mosaic tree` has lines for things. `WORDS` is still 1, because no version with it is out. `live-2` changes the same files.
- **`spec/diagnostics.py`** took `space.js` in `gpu.md` for a code, as soon as there were codes that begin with `space`. Names that end in `.js` are left out now, as those with `.md` and `.mos` were.
- **`mosaic_c` and `mosaic_js`** refuse a scene now, before they are asked. Numbers never come to them as a token of a theme, always as a constant or in a slot (`given` in `mosaic_ir/src/style.rs`). To show one, they need: in `mosaic_c` a kind of value for lists of numbers (`by_pointer` in `src/views/nodes.rs`, `is_small` in `src/views/style.rs`), and in `mosaic_rt` the same (`src/convert.rs`). In `mosaic_js` a `<canvas>` for `SceneView` with the size 320 by 240, everywhere where `NodeKind::Canvas` has a case of its own (`src/css/form.rs`, `layout.rs`, `web.rs`, `finish.rs`, `src/code/view/element.rs`), and no elements for things. Steps 8 and 9 of the design say the rest.
- **Changed outside of the crates of this task**, each a line or two: `mosaic_c/src/testing.rs` says that its view is flat, and `src/types/layout.rs` knows the type; `mosaic_c/runtime/include/mosaic/abi.h` and `runtime/tests/names.h` are made again, with the new nodes, properties and the event of a scene; `mosaic_rt/src/events.rs` gives nothing with that event; `mosaic_shader/src/lower/mod.rs` knows the type, which never gets there; `mosaic_play/src/compile.rs` and `mosaic_preview/src/source.rs` refuse a scene, and so does `mosaic_tools/src/build/`.
- **`architecture.md`**: a row after `mosaic_3d`: `mosaic_space`, "The things in a scene: keeps them, finds how much room they take, and gives pictures of them", may depend on abi and 3d. `mosaic_interp` may depend on it, and it belongs to the list of runtime crates.
- **`.github/workflows`**, which can't be changed from here. `ci.yml:25`: `PARTS` gets `-p mosaic_space`, whose tests take a second. `try.yml:67` and `whole.yml:41`: `mosaic_play/show` and `mosaic_play/web` belong to the features there, and then `compiling` in `mosaic_play/tests/requests.rs` has to be corrected, which fails with `web`, because the part `css` of `examples/counter.mos` is empty (seen with `ab4539ea9` taken in). Without them, all tests that show programs in the playground are left out without a word, and nothing on GitHub runs them.
- **Clippy** stops at `mosaic_prove/src/states/plan.rs:175`, `tests/layout.rs:328` and `tests/agree.rs:137`, and at six places in `mosaic_c`. They were there before, and the shared branch has corrected them since.
- **`local/space-3d`**, step 2, and this branch change no common file but this report. Whoever joins the second of them writes `Mesh::disc(a, 0.0)` for `Mesh::disc(a)` in `mosaic_space/src/made.rs`, because a disc has a hole there. What this step wished for is there too: `set_before` for another order of things, `View::content` for padding that isn't equal, and a `remove` that takes the same time however many things there are. With them, `settle` in `mosaic_space/src/lib.rs` needn't add all things again, and `Larger` in `src/camera.rs` goes. That belongs to step 3.
- **Colored glass in front of nothing is gray**, which is the renderer's: `Mesh(.sphere(1), material: .glass(#20a050))` in a scene on a white page is #a3a3a3 in the middle, in front of a white wall #a7d9ba, and with `visible: true` #36a25e. A picture has one opacity for all three colors, and `Cover::Glass` in `mosaic_3d/src/surface.rs` takes the largest of the three shares that go through. Two ways out: the smallest share as the opacity and the rest as color, where nothing is behind it, which is exact on white. Or the scene paints over its own `background` if that is one color, which is always exact.
- **`language-3`**, which is handed in: step 3 needs `event != none` (`275be1ba`) and defaults in the cases of enums (`6b70c37d`). Only the pass that finds the kind of a component is shared with `TextPart`: a paragraph's parts have no arguments of their own list, no places and no hits.
- **`moments-2`**: `at`, angles, `scale`, `poses` and the camera answer to `place` in `Motions`; the numbers of a shape to `size`; materials and lights to `color`. `settle` doesn't wait for clips.
- **Assets**: `KINDS` in `crates/mosaic_check/src/assets.rs:22` gets `("ModelData", &["glb"])`. Step 5 also needs a way for the interpreter to get the bytes of an asset, and pictures in tests need the same.

## To go on
Steps 1 to 3 first, joined one by one; 2 can go on beside 1. Lines are those of `220253b0`; paths are in `crates/mosaic_…` if they don't begin with `std`. The numbers of lines are the reviewer's estimate: about 9,400 without tests.

With each step come its cases in `check/tests/cases`, what the skill and the guide say about it, the sections of the patch that it makes true, and the playground, where a scene is painted with `LOW` and 150,000 pixels.

### Step 1: a thin way through everything (1,500 to 2,000 lines with tests)
**Built**, as [above](#step-1-a-thin-way-through-everything), with about 6,300 new lines, of which 1,900 are tests, cases and documents in files of their own. This was the plan:

- **The type**, first of all. `ScenePart` is a type of its own beside `Ty::View` (`ir/src/types.rs:39`), and `mono` turns it into `Ty::View` (`ir/src/mono/types.rs:34`). The interpreter, the generators and the prover get programs after `mono`, so only the checker, the language server and the validator (`ir/src/validate/code.rs:566`, `validate/views.rs:491`) know it. As with `View`, its name means the type (`check/src/collect.rs:92, 347`). The checker and the language server ask for the type of a view in about 40 places; where that means a slot, it has to be both.
- **Kinds of views.** Which kind a component is gets found right after `component_signatures` (`check/src/signatures.rs:65`): the results of functions are known then, and no body was read yet. The pass goes through `if`, `match`, `provide` and calls to the root view, with the same rules as `body/view/root.rs:131`. A branch without a view says nothing, a circle is flat, two kinds are `space.mixed`. The kind is a field in `ViewSig` (`check/src/comps/mod.rs:38`), and in `Component` (`ir/src/view.rs:13`) for the validator.
- **The second list.** `intrinsic_component` (`check/src/comps/signature.rs:178`) takes each built-in component whose name isn't a kind of node for the list `View`, and the last one counts. So `ScenePart` needs a place beside `every_view` in `lang.rs:41`, and all others a kind of node with their name. `every_of` (`body/view/native.rs:29`) gives the list that fits. It is used in `args.rs:110, 456`, `root.rs:495`, `text.rs:70`, `template.rs:41`, `gesture.rs:177, 205`, `templates.rs:211, 306, 393`, `comps/gesture.rs:178`, `comps/platform.rs:137`, `themes/uses.rs:47`, `body/better.rs:413`.
- **The module.** `std/ui/scene3d.mos` with `Scene3D`, `SceneView`, `Camera`, `Environment`, `Group`, `Mesh`, `Shape` and `Material`. What needs `language-3` waits for step 3: the camera stands still.
- **`abi`** (`src/lib.rs:40, 76`): kinds of nodes for the scene, a group and a mesh. Where `NodeKind::Platform` is named, they need a line too: `ir/src/validate/views.rs:531`, `layout/src/widths.rs:254` and `heights.rs:251`, `scene/src/dump/sight.rs:347`, and in `prove` `scene/mod.rs:646`, `scene/text.rs:436`, `spec/color.rs:282` and `spec/facts.rs:232`. One new `ValueKind`, a list of `f32` with the number of a case in front, for places, cameras, shapes, materials, environments and lights. It saves an encoder for each (`interp/src/runtime/convert.rs:115, 169`, `ir/src/validate/views.rs:781`, `rt/src/scene_api.rs:381`). Give ids so that `color` of a `Light` and `clip` of a `Model` have their own: today the checker finds a property by its name alone (`check/src/body/view/style.rs:55`).
- **`mosaic_space`**, new: its own small tree, on `mosaic_3d` and `mosaic_abi` only. `mosaic_scene` knows it by a trait. `Node` has at most 176 bytes and one free flag (`scene/src/node.rs:54, 785`), so what a thing has goes behind one pointer.
- **The picture** is made in `Scene::frame`, where drawings are (`scene/src/frame.rs:476`), never in `paint`. Each scene has one number of an image, whose pixels are replaced, so that nothing grows while it turns. A switch in the scene waits for a new picture: `Memory`, `Offstage`, `tree` and `render` set it, and get `MEDIUM` at once.
- **What can't paint it yet** says so: one function in `ir` finds the first scene, and `run`, `test` and `build` give an error for terminals, C and JavaScript. Nothing refuses such a kind today: JavaScript would make an empty `<div>` of it (`js/src/css/form.rs:49`).
- **Done when** a chart of boxes passes `matches_picture`, the same twice, and a hello world has the size that it had.

### Step 2: the renderer (900 lines)
1 to 9 [below](#what-the-renderer-lacks), only in `mosaic_3d`.

**Built on `local/space-3d`** (`f2df9df13`), and stopped there with the other machines, before it was ready. Its report still says `working`. It has this branch at `9aee461f1` in it. `mosaic_3d` and `mosaic_space` pass all of their 130 tests on a Mac, with Metal, too, and the pictures of both painters look the same. What is left before it can be joined:
1. Take in this branch again.
2. Make `crates/mosaic_3d/src/gpu/packed.spv` again: `python3 ci/spirv.py <folder>`, with `glslang`, `spirv-opt` and `spirv-val` 1.4.370, which the Mac doesn't have. The list of modules in the script is up to date. Until then nothing can be painted with Vulkan on that branch, and `the_shaders_are_those_of_the_texts` fails. Metal and OpenGL don't use the file. Then try Vulkan.
3. Correct two tests in `crates/mosaic_3d/src/scene/slow.rs`, which fail with `SCENES=400 SEED=5000` by their own mistakes. `seen_places_are_what_every_triangle_says` makes places that are NaN in the scenes 5057 and 5331, where the box around everything is empty: leave those out. `hits_are_what_every_triangle_says` found no wrong ray, but wants more than half as many hits as misses, and had 5,273 to 10,727: a third is enough.
4. Run `mosaic_interp --features check --test space` with the new renderer, and clippy. Neither was done.

### Step 3: the rest of the library (3,000 to 3,500 lines)
- `std/ui/scene3d.mos` whole, `std/core/vectors.mos` with question 4. Messages: `space.outside` and `space.flat` with their fixes where a value is shown (`check/src/body/view/block.rs:200, 251`), two roots (`root.rs:45`), `must_have` for labels (`call.rs:539`), `space.argument` with the words of other libraries, `space.px`, and `Material(#ff0000)` and `float3(1, 0, 0)` as the fixes for a color and a tuple. A template with an argument that things don't have is an error where a thing uses it. `self.width` in a thing is found where `self.width` is. `lsp/src/actions.rs:180` and `completion/values.rs`.
- **Motion** in `mosaic_space`, with `scene/src/motion/curve.rs` and `flight.rs` moved to where both can use them. First each part gets its value, then the camera is put together, then the points of pins. The distance moves by its logarithm. Test the camera at 89, 90 and 91deg. The light of a new environment is computed beside the program, and its lamp is there at once. `PropId` says which part of `Motions` a property belongs to.
- **Beside the program**: a thread with a copy of the scene. After a change of the code, clips and `time` go on (`tools/src/run/source.rs`). The old picture stays, with its boxes, until the new one is there. 300,000 pixels and `LOW` while something moves, at most half of the threads, endless motion at most 10 times a second.
- **Layout**: 320 by 240 (`layout/src/wants.rs:42`), and things aren't its children (`tree.rs:134`). Box, contrast and hits in `tree` and `preview`; `prove` knows label, role and that a thing exists, and says that it doesn't know places.
- **Done when** the page passes its test, and a scene in a list of 10,000 rows takes no memory out of sight.

### Step 4: hits, pins, hands (1,300 to 1,800 lines)
- `EventData` gets a hit and a drag in space (`scene/src/event.rs:296`), the validator a second table of parameters for things (`ir/src/validate/views.rs:646`), and the interpreter their values (`interp/src/runtime/events.rs:85`).
- Hits after `scene/src/input/hit.rs:95`, presses in `press.rs:176, 465, 604`, focus groups by place without mirroring (`order.rs:222`), the ring around the picture's box (`scene/src/paint.rs`), the wheel (`wheel.rs:48`).
- One function finds the point where a thing is pressed, for keys, screen readers and tests (`interp/src/testing/hands.rs:100`).
- Roles in `scene/src/access/meaning.rs:132`; `testing/tree.rs:152` asks the scene instead of finding them again. `mosaic tree` has a line for each thing (`scene/src/dump/`).
- Pins are roots of the layout, as layers are. A pin also ends the search for what is behind a text (`check/src/problems/contrast.rs:125`).
- The label of a thing that is an image belongs to the name of the button around it, as that of a picture does (`scene/src/access/walk.rs:67`, `check/src/problems/silent.rs:41`).
- `p.position` on a `Hit` gets the fix `hit.pointer.position`.

### Step 5: models (900 to 1,200 lines)
- The checker reads the JSON at the beginning of a `.glb`, kept by date and length, with the same formula for `size` as when the program runs. `ModelData` is opaque like `image` in the interpreter (`interp/src/data.rs:77, 187`).
- `Platform` gives the bytes of an asset (`interp/src/platform/mod.rs`), and `Memory` and `Offstage` at once. `model_wanted` and `set_model` beside `image_wanted` (`scene/src/host.rs:53`, `scene.rs:845`), read on another thread.
- A `Part` is a place in `Model::stance` (`3d/src/model.rs:293`), about 40 lines.

### Step 6: the card (900 lines)
- A second runner beside the one for shaders, behind a static in `gpu`, painted where `programs.paint(None, …)` runs (`gpu/src/renderer.rs:386`). `Painter` gets one method, with four implementors (`paint/src/canvas.rs:782`, `parallel.rs:175`, `gpu/src/canvas.rs:1528`, `tui/src/draw/drawing.rs:189`).
- One canvas for all scenes in steps of 256 px, instead of one for each size for 120 frames (`3d/src/gpu/mod.rs:399, 803`). Measure hello world with `optimize = .size` before and after.

### Step 7: lines, land, `surface` (1,900 lines)
- `Source` gets a case for captured values (`shader/src/lib.rs:178`). Their numbers go into the texture `sheet`, because only 12 are left of the 16 groups of a call. On the processor, the painting thread has a `Runtime` of its own, and until then it is painted with `LOW` on the program's thread. Scenes with a `surface` belong into the test that compares both painters.

### Step 8: native programs and terminals (1,700 lines)
- `rt`, `tui`, and what the generators need. The code for scenes stands behind one static table, which the first call for a scene sets, so that a program without one doesn't have it (`rt/Cargo.toml`).

### What the renderer lacks
For steps 3 and 4:

1. A public way from a place to a point and a depth in the picture: `matrix` and `projection` are `pub(crate)` (`3d/src/view.rs:86, 117`). The projection also needs an offset, because the picture is larger than the content box.
2. The box of one object with all that is in it.
3. Hits that pass over chosen objects, and the place in the object. Many rays in one pass for pins and the 16 by 16 points: a tree over boxes, and the boxes of bones before their triangles (`scene.rs:439`).
4. The opacity of one object with all that is in it, without its inside showing through.
5. A material that shows only shadows.
6. A copy of the scene that another thread can paint, and a way to stop a picture: when a newer one is wanted, and for question 5.
7. An open shape with one side casts its shadow only from its front. Today both sides do (`paint.rs:172`, `gpu/mod.rs:858`).
8. Unit meshes with three scales, and fewer corners for what is small in the picture. `remove` for a list.
9. A light that doesn't fade, a disc with a hole, and a rod.

Later:

10. For step 5: the names of materials, others for them without reading the model again, and for a node its place, its opacity and its hits. Limits for files (question 5).
11. For step 6: one canvas for many views, and meshes that stay in memory for the next device.
12. For step 7: lines with a width in px, a mesh from heights, and functions as materials in both painters, on the processor for a row of places at once.
