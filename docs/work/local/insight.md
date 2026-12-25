# What changed, and why: `diff`, `why`, `explore`, `states` and `bench`

Status: working
Updated: 2026-12-25 17:18 UTC
Paths: new folders `crates/mosaic_tools/src/{diff,why,explore,bench}`, new commands in `crates/mosaic_cli/src/commands`, new tools in `crates/mosaic_mcp`, `docs/design/tools.md` where it describes these commands. `states` needed no folder: it is `crates/mosaic_tools/src/states.rs`

On [the third machine](machine-3.md). From `next-3`, part 2.

## Done

**`mosaic why`** is finished: the command, JSON, the tool of `mosaic mcp`, tests and documents.

- `mosaic why App '#save' background` lists all that is said about a property, the strongest first, with places: arguments, `when`, templates (also those that a theme uses for a component), the root of the component, defaults. For properties that views have from those around them it says from which. Under it stands what the value is made from: tokens, properties, states.
- For `width` and `height` it lists the steps of the layout. A rule is only named if it gives the size that the view really has.
- `mosaic why src/app.mos:41:12` finds the view, the component that shows it, and the property by itself. Without a property it lists all of them in short.
- `mosaic why App --updates 'click button "More"'` lists the states that changed, the code that wrote them, and the views that were updated because of them.
- It takes `--size`, `--dark`, `--props`, `--after` and the other options of `tree`.

**`mosaic diff`** is finished too: the command, JSON, the tool of `mosaic mcp`, tests and documents.

- `mosaic diff [commit]` takes the older version out of Git into a private temporary folder, runs both versions next to each other, and says what is different, each thing once and with its place. First comes what nobody has changed, with the reason: `Basket, because of Look`.
- It compares the interface of everything that can be used from elsewhere, and says what breaks. It compares views, words, looks, sizes, problems and pictures at three widths in light and dark, with other values of properties, and after what people can do, up to three steps deep. It finds specs that promise less, and says how much larger the program for the web is.
- `--component Entry` is about one component, with everything.
- `mosaic mcp` only reads what was in its own folder, also in older versions. A test in `tests/server/outside.rs` checks that, and fails without the guard.

What it doesn't see: a fault that needs more than three steps, states that only `test` blocks reach, and what people can do at addresses of an app other than its start. What has another source is always named under `also changed`.

Times of a development build with other builds running: 0.8 s for the mail example without changes, 4 to 6 s after a change of its theme. `examples/glass.mos`, where a function computes each pixel, takes 11 s, and its problems are only looked for at the first width.

**`mosaic states`** lists the states that a component can be in, and what leads from one to another, as the prover finds them. It names the states out of which nothing leads, and says what the prover couldn't follow. `--as mermaid` and `--as dot` draw it. It has no tool in `mosaic mcp`, because each one is in every request, and the skill names the command.

It gives an answer for 16 of the 18 components in `examples/*.mos`, in 10 of them without a gap. Nothing is known of the `App` in `settings.mos`, and for the one in `files.mos` I stopped after 60 s. `album.mos`, `sketch.mos` and `todo.mos` take 14 to 22 s in a development build.

The shared branch of 15:51 UTC (`f71a7a58f`) is taken in.

## How it was tested

- `cargo test -p mosaic_tools --lib diff::`: 24 passed. They make real Git repositories, change something in them and compare the whole answer. It was also tried on the examples of this repository against their first commits, which found a painting that took minutes and answers that were too long. Both are better now.
- `cargo test -p mosaic_tools --lib why::`: 9 passed. One of them compares what is told about every property and size of every view of all examples, at widths of 390 and 1280, with what the scene and the layout really do.
- `cargo test -p mosaic_cli --test program states`: 6 passed.
- After the merge: `mosaic_tools` 242 passed, 1 failed (below), and all 14 examples in its documentation. `mosaic_cli` `program` 118 passed, 2 ignored, and `terminal` 34 passed, 1 failed (below), 1 ignored. `mosaic_mcp` 67 passed. `mosaic_prove`: all passed but the two in `tests/library.rs` (below).
- Before the merge, and not again after it: `cargo test -p mosaic_scene -p mosaic_interp`, all passed, and the tests of the server with the official clients (`tests/client`), 36 passed.
- fmt and clippy of `mosaic_tools` and `mosaic_cli`: nothing. In `mosaic_prove`, clippy says something about `tests/layout.rs:326`, which this work hasn't touched.

Red, and not from here as far as I can tell:

- `mosaic_tools` `what_is_offered_is_proved`: one fix is offered where the test wants two. The same without the change of the prover that is named below.
- `mosaic_prove` `everything_in_the_library_fits` and `examples_do_what_they_say`: some components take longer than the 20 s that the tests allow. In `ports/uptime`, which I ran with and without the change of the prover, the times are the same.
- `mosaic_cli` `gallery::rows` in `tests/terminal`: a click on the row "Only while the app" doesn't change the switch below it, three times out of three. I haven't run it on the shared branch alone. This work only adds questions to `mosaic_scene` and `mosaic_interp`, and changes nothing in the library or the terminal.

## Questions

None.

## For others

Small additions outside of the paths, each in a commit of its own:

- `mosaic_scene`: `Scene::said` (what the style of a view has for a property) and `Scene::natural_size`.
- `mosaic_interp`: `Runtime::calls_of` (the calls that a view comes from) and `Runtime::cell_for`.
- `mosaic_interp`: `explore::moves` (what people can do now) and `explore::state_key` (which state this is) are public.
- `mosaic_prove`: a click on something disabled counted as a way that is surely there if a field beside it does something `on blur` or `on focus`. So `s.reaches(.sent)` was *proved* for a button that is always off. It is *unknown* now (`states/turns.rs`, one line, with a case in `tests/flow/cases.mos`).
- `stage`: `Stage::every_view` and `parts`, for `diff`. `refusal`, `called`, `Play::is_own` and `Subject::file` can be used in the whole crate. `Subject::find` takes `/home/me/cards.mos:Card` as a file now and not as an address.

`docs/design/tools.md` says that `why` also takes a program that is running. It doesn't yet: that needs the branch `live`.

## To go on

`explore` is next, then `bench`.
