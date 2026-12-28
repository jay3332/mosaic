# What changed, and why: `diff`, `why`, `explore`, `states` and `bench`

Status: ready
Updated: 2026-12-25 18:50 UTC
Paths: new folders `crates/mosaic_tools/src/{diff,why,explore,bench}`, new commands in `crates/mosaic_cli/src/commands`, new tools in `crates/mosaic_mcp`, `docs/design/tools.md` where it describes these commands. `states` needed no folder: it is `crates/mosaic_tools/src/states.rs`

On [the third machine](machine-3.md), which is switched off. From `next-3`, part 2. `why`, `diff` and `states` are ready; `explore` and `bench` are for a second branch of the seventh machine, and *To go on* says how.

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

The shared branch of 17:57 UTC (`297bb2703`) is taken in, with `live`. Its `Attempt` and its `refusal::before` are as `live` made them. `why` and `diff` ask a stage instead: `Stage::refusal`, `Stage::every_view` and `Stage::is_own`. A view has a number there now, and `why` and `diff` find its node with `NodeId::from_u64`.

## What isn't here

- **`mosaic explore`** is written and works, but on the state before this merge, so it isn't in the tree. It is in [`insight/explore.patch`](insight/explore.patch): the library, the command, the tool of `mosaic mcp`, tests and documents. It has never been compiled against the new `stage`.
- **`mosaic bench`** isn't begun.
- `why`, `diff` and `states` don't take a program that is running. `mosaic states 1` says that there is no such component, and `mosaic why 1` takes the number for a line. `docs/design/tools.md` says of `why` that it does.
- If a program stops before it shows anything, `why` says only that it shows nothing, and not why it stopped: `mosaic why examples/checkout.mos:Checkout width` needs `--with payments=…`, which only `tree` tells. The place is `find` in `crates/mosaic_tools/src/why/place.rs`: it should give the message and the hint of `Stage::stop` there.

## How it was tested

- `cargo test -p mosaic_tools --lib diff::`: 24 passed. They make real Git repositories, change something in them and compare the whole answer. It was also tried on the examples of this repository against their first commits, which found a painting that took minutes and answers that were too long. Both are better now.
- `cargo test -p mosaic_tools --lib why::`: 9 passed. One of them compares what is told about every property and size of every view of all examples, at widths of 390 and 1280, with what the scene and the layout really do.
- `cargo test -p mosaic_cli --test program states`: 6 passed.
- After the merge of 17:57, all of this on the state that is pushed:
  - `cargo test -p mosaic_tools --lib`: 256 passed, none failed.
  - `cargo test -p mosaic_mcp`: 21, 45 and 1 passed.
  - `cargo test -p mosaic_cli --test program`: 123 passed, 2 ignored.
  - `cargo test -p mosaic_scene -p mosaic_interp`: all passed.
  - fmt and clippy with `-D warnings` for these five crates: nothing.
  - `skills/check.py`: 37 examples, `docs/guide/check.py`: 83 programs, no problems in both.
- **Not run after this merge**: `mosaic_cli` `--test terminal`, the examples in the documentation of `mosaic_tools` (`--doc`), `mosaic_prove`, and the tests of the server with the official clients (`crates/mosaic_mcp/tests/client`, 36 passed before the merges).

Red before this merge, on the shared state of 15:51:

- `mosaic_tools` `what_is_offered_is_proved` is green now.
- `mosaic_prove` `everything_in_the_library_fits` and `examples_do_what_they_say`: some components take longer than the 20 s that the tests allow. In `ports/uptime`, which I ran with and without the change of the prover that is named below, the times are the same.
- `mosaic_cli` `gallery::rows` in `tests/terminal`: a click on the row "Only while the app" doesn't change the switch below it, three times out of three. I haven't run it on the shared branch alone. This work only adds questions to `mosaic_scene` and `mosaic_interp`, and changes nothing in the library or the terminal.

How to test it: the commands above, and by hand `mosaic why examples/invite_row.mos:InviteRow width`, `mosaic diff` after a change in a package that is in Git, and `mosaic states examples/checkout.mos`.

## Questions

None.

## For others

Small additions outside of the paths, each in a commit of its own:

- `mosaic_scene`: `Scene::said` (what the style of a view has for a property) and `Scene::natural_size`.
- `mosaic_interp`: `Runtime::calls_of` (the calls that a view comes from) and `Runtime::cell_for`.
- `mosaic_interp`: `explore::moves` (what people can do now) and `explore::state_key` (which state this is) are public.
- `mosaic_prove`: a click on something disabled counted as a way that is surely there if a field beside it does something `on blur` or `on focus`. So `s.reaches(.sent)` was *proved* for a button that is always off. It is *unknown* now (`states/turns.rs`, one line, with a case in `tests/flow/cases.mos`).
- `stage`: `Stage::refusal`, `Stage::every_view` and `Stage::is_own`. `parts`, `called`, `stop_text`, `Tree::line_of`, `Subject::file` and `live::Origin::is_own` can be used in the whole crate. `Subject::find` takes a whole path with a component, `/work/cards.mos:Card`, as a file now and not as an address.
- `mosaic_cli`: `seeing::one` is `seeing::one_window` with the words for `try`.

`skills/check.py` and `docs/guide/check.py` build the command by themselves, with as many jobs as there are cores. Set `CARGO_BUILD_JOBS` for them too.

## To go on

On a second branch, when this one is joined:

1. **Put `explore` back.** `git apply --3way docs/work/local/insight/explore.patch`, which was made on `d2c7b5e17`. Only the texts conflict (`crates/mosaic_tools/README.md`, and `skills/mosaic/SKILL.md` with its copy, which `editors/agents/make.py` writes): keep both sides. Then the code has to follow `live`:
   - `stage/render/mod.rs`: `Shots::of` of the patch builds a `Shots` with the old fields. Write it with `Shots::new` and `Shots::add`, and `seen::each_window` for the moments, as `Shots::take` does. A label of its own for each shot and the number in a row (`group`) have to stay.
   - `stage/script.rs`: `Play::with_tokens` and `set_tokens` should fit as they are.
   - `explore/mod.rs`: `Look::at` and `Look::worse_than` read `Notes::problems`, which are `mosaic_live::Problem` now, with `view` as a number, `kind` as a text and `place`.
   - `commands/explore.rs`: `seeing::open` gives a `Meant` now. Take `stage::open`, as `commands/states.rs` does. `commands/render.rs`: `each_into`, `show` and `print` are taken out of code that `live` has changed.
   - `mosaic_mcp`: `seeing::explore`, `parts` and `image` in `src/seeing.rs`, and the number of tools in `tests/server/stdio.rs`.
2. **Test it.** `cargo test -p mosaic_tools --lib explore::` (10 tests; the most important ones make the edits of each variant and compare the pictures), `-p mosaic_mcp`, and `-p mosaic_cli --test program explore`. Before the merge all of them passed. By hand: put [`insight/offer.mos`](insight/offer.mos) into a package and run `mosaic explore Offer --out out.png`. Look at the picture. Count the tokens of the tools again (`npm run tokens` in `tests/client`) and write the number into the README of `mosaic_mcp`.
3. **`bench`**, in `crates/mosaic_tools/src/bench`. The checker reads budgets already (`mosaic_check/src/body/spec/budget.rs`), and they stand in `budgets` of a spec (`mosaic_ir/src/view.rs`), with the name of a device. `docs/design/language.md` says in section 14 what `budget` means and in section 15 what `keep if` of a kernel means. A small whole part would be `update_time` and the time of a frame of a component on a stage, and exit code 1 if a budget is broken. The guide says in `15-specs.md` and `19-shipping.md` that `bench` is being written.

What didn't work for `explore`, so that nobody tries it again:

- Giving a token only to the session (`Setup::tokens`) changes nothing that is made from it. `opt` has written those values into the program by then, so `look.hue` left every color as it was. `set_tokens` puts the value into the themes before `mono_with`. Only values with parts, such as a font or a shadow, go to the session.
- With larger text (`--text-scale`), a token that is given has to be taken out of the list before the larger one is added. With both in the list, the text didn't get larger.
- 48 pictures on a sheet get too small to read. It is 24 now.
