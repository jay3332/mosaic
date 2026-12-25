# Messages of the checker, fourth round

Status: ready
Updated: 2026-12-25 09:08 UTC
Paths: in `crates/mosaic_check`: `src/suggest`, `src/body`, `src/codes`, `src/unused.rs`, `src/circles.rs`, `src/unheard.rs` (new), `src/problems` (new), `tests/cases` and `tests/certain.*`; `crates/mosaic_syntax/src/parser` and `src/format`; `crates/mosaic_tools/src/fix.rs` and `src/fix`; in `crates/mosaic_base` how messages are written for people; the lines about patterns in `language.md` and chapter 5; the rules of new codes in `spec/src/chapters`

On [the third machine](machine-3.md), from the state of [`messages-3`](messages-3.md), with the shared branch of 08:19 UTC (`8d041192`) in it. The numbers are those of [`site`](site.md) and [`ports-4`](ports-4.md).

## Done

Tried with small programs, and each has a case in `crates/mosaic_check/tests/cases`. Most of the messages are in the new `crates/mosaic_check/src/body/better.rs`.

| | What it says now | Where |
| --- | --- | --- |
| 48 | `names += ["Ana"]` gets the certain fix `names.push("Ana")`, and a list `names.append(more)` | `body/operands.rs` |
| 49 | See below | `src/problems` |
| 50 | A service in a `mutating` function: no fix, and the way out in words | `body/names.rs`, `not_consumed` |
| 51 | `TestRandom` has its members already | |
| 52 | `.wifi` without a type names the type that has it, as a proposal if there is one, or lists them | `with_type_before` |
| 53 | `Icon(.bike)` leads to `.person_cycling`, which was called so. For other words it names a few icons and `mosaic icons <word>` | `icon_with_old_name`, `icons_for` |
| 55 | Headlines, notes and the titles of fixes break at words where the terminal is narrow, as the text of `mosaic explain` does | `mosaic_tools/src/style.rs`, `fitting` |
| 56 | A file alone may have any name, such as `1.mos`. `assert` in a test is one message that proposes `expect` | `collect.rs`, `syntax` |
| 9 | `Progress(40%, label: "Bread")` is one message, with the certain fix `value: 40%` | `body/view/args.rs`, `for_another` |
| 155 | `[0].concat(bytes)` is one message at the list | `list_before_dot` |
| 157 | A call that doesn't fit a component of the library, but something with the same name that a module of the package exports: one message with the import as a proposal, and no fix inside of the call | `is_for_package` |
| 158 | `bind page.title` for a property `page` proposes `value: page.title, on change(v) => page_change(page.with(title: v))` | `body/view/bind.rs` |
| 159 | `text.chars.all(…)` says that `chars` is a function, with the certain fix `()` | `lacks_call` |
| 160 | `int.from(ms)` for an `int64` gets `ms.to_int()` | `instead_of_from` |
| 162 | The shared branch had it already | `body/optional.rs` |
| 163 | `width: min(560px, 90%)` gets `width: 90%, max_width: 560px`. The fix for `min(a, b, c, d)` is that of the shared branch, and mine is out again | `limit_of_size` |
| 164 | "here it is written as" only names what the component has, and `items` leads to `rows` for a `Table` | `body/view/args.rs`, `suggest` |
| 169 | A warning for an event in a `defer` of a `mount` or in `on disappear`, which nobody hears: `event.unheard` (new) | `src/unheard.rs` |
| L 33 | `use if c { A } else { B }` says that `use` has no condition, with `when c { use A }, when !c { use B }` | `parser/foreign/uses.rs` |
| L 34 | `none` among the options of `RadioGroup` proposes `RadioGroup<Light?>(…)` | `type_arg_with_none` |
| L 35 | A block of views as a value proposes `run(() => { … })`, without `return` | `parser/primary.rs` |
| L 36 | An `if` without `else` as a view that is passed on proposes the same | `body/expr.rs`, `missing_else` |
| L 37 | A type of the program that hides a component of the library: each message about it says so | `hides_component` |
| L 44 | `xs.sort_by(p => p.age)` without a type for `p` names the one struct that has all of these fields, as a proposal | `body/lambda.rs`, `unknown_param` |
| L 46 | Was fine already, except for what waits for the unit `b` (`background`) | |
| L 55 | `warm < target ?? 0.0` says that `??` takes all of this, with the parentheses as a fix | `coalesce` |
| L 61 | `render C().text` gets the certain fix `(render C()).text` | `body/view/render.rs` |
| `messages-3` | The board's yes: in a package without an `app`, what a module that exports something keeps for itself and doesn't use is `name.unused`, too. The library is left out, because the compiler asks for parts of it by name | `src/unused.rs` |
| `messages-3` | The three sentences are in chapters 4 (with 8), 6 and 15 | `spec/src/chapters` |

**49, what painting finds and the check could.** `src/problems` goes through the views of each component and knows what is around each view. It is told the values of all tokens in every theme that the program uses, and never says anything that a caller, a rule or another component can change.

- `access.small_target` was an error that only `mosaic_prove` looked for, and `mosaic check` never asks that. It has moved to the checker, also sees `Button(height: 16px)`, and has a proposal. Nobody gets it twice
- `access.small_view` (new, a warning): a view of one's own with `on click` that is always too small. Nothing sticks out of it, and nothing around it takes the click
- `access.in_picture` (new, a warning): a control inside of `role: .image`. It finds one in `examples/apps/stack`
- `layout.no_size` (new, a warning): a `Divider` with the length 0, such as a horizontal one in a `Row`
- `access.focus_ring` (new, a warning): a view that can be pressed, or a control of the library, whose `focus_ring` is always `.clear`, and nothing in it, around it or in what uses it changes with the focus. A view that is only `focusable` is left out: an editor or a board of a game often shows by what is in it where the keys go (`examples/ports/jless`, `examples/ports/drawing_board`)
- `access.contrast` (new, a warning): a text whose color or background is written out, and which can't be read in any theme. It needs 3, or 4.5 if its font is written out and small. The proposal is the nearest color that can be read. What the tokens of a theme are next to each other stays with `theme.contrast`
- `access.no_effect` (new, a warning, L 45): a `label` inside of a control that is called by its texts, and `value_text` on a `TextInput`


`examples/apps/stack` had its button inside of a picture, and has it in a group now. `examples/ports/jless` and all others have no finding.

## To go on

Nothing is half done. From the list, this isn't begun:

- L 43: `mosaic explain turn.endless`, and the message names the step and the view (`crates/mosaic_interp/src/trap.rs`, `crates/mosaic_rt/src/turns.rs` and `test_host.rs`). Most other codes with which a program stops, such as `int.overflow` and `list.index`, have no text for `mosaic explain` either; `spec/diagnostics.py` lists them
- L 45, the rest: `href: "#part"` as additions 21 decides it needs the runtimes first. Until then, `link.nowhere` says that such a link leads nowhere. `theme:` on a view does something by chapter 10, so there is no warning
- 56, the rest: whether what `layout.cyclic` proposes still leads into another mistake
- L 58: `size / 1b` and `0b` work on the shared branch now. `data.size: ByteSize` isn't in the library yet, so `data.count > 10mb` only gets "`>` can't compare an `int` with a `ByteSize`". The message can propose `data.size` once it is there

## How it was tested

On the third machine (4 cores, 16 GB), one test command at a time with 2 jobs, on this branch with the shared branch of 08:19 UTC (`8d041192`) in it. What fails was tried on that shared branch, too, in a folder and with a build folder of its own.

| Command | Result |
| --- | --- |
| `cargo fmt -p … --check` for `mosaic_check`, `mosaic_syntax`, `mosaic_tools`, `mosaic_prove` and `mosaic_fuzz` | Fine |
| `cargo clippy -p … --all-targets --no-deps -- -D warnings` for `mosaic_check`, `mosaic_syntax`, `mosaic_tools` and `mosaic_fuzz` | Fine. `mosaic_prove` had findings before the last join, in files that this branch doesn't touch |
| `cargo test -p mosaic_check` | Three fail: `every_name_is_there_once`, `certain_fixes_are_what_was_meant` and `golden`, see below. All others pass |
| `cargo test -p mosaic_syntax` | Passes |
| `cargo test -p mosaic_tools` | Three fail: `everything_with_other_words_exists`, `certain_fixes_do_no_harm_together` and `components_of_the_library_are_whole`. They fail on the shared branch, too |
| `cargo test -p mosaic_prove --lib --test messages --test spec` | `messages` and `spec` fail, on the shared branch, too. The other tests of this crate passed on the state before `d20460e6` |
| `cargo test -p mosaic_fuzz --test codes` | Passes |
| `cargo test -p mosaic_interp --features check --test blocks -- examples` | Passes: the tests in all examples |
| `diagnostics.py --check`, `build.py --check` and `check_grammar.py` in `spec/` | Fine |
| `mosaic check` for each program in `examples/apps` and `examples/ports`, `examples/mail` and each file in `examples` | No message |

Outdated cases that are corrected here: *members of a number, on a length* in `members`, whose program had lost its parameter `h`, and *a view without the value that it shows and changes* in `components`, where a second message about `T` is gone.

**What is red in `mosaic_check` is corrected on `local/hunt`:** `LinearGradient` twice in `suggest/values.rs`; in `golden`, *a member hides a function that is imported* (`files`), *a link with href* (`habits`) and *labels* (`style`); in `certain`, *a link with href* and `0.5` that becomes `50%` in *colors in all forms*. On the shared branch alone, `golden` and `certain` can't run at `8d041192`: they stop at a warning in `std/ui/overlays.mos`, which is corrected here and on `local/hunt` in the same way.

`messages` of the prover fails for everybody, because the files with the expected words aren't in the repository.

## Questions

1. In a program whose `app` names `terminal` among its `targets`, a control of 16px is high enough for `access.small_target`, because that is one line there. Without this, `examples/ports/jless` has an error now that the checker looks for it. Is that right? The rule in chapter 16 says so.

## For others

- `docs/design/proving.md`, the table of what is always checked: `access.small_target` is found by the checker now, and no longer by the prover. I propose to say so there
- `whole`: `src/unused.rs` has a new part for packages without an `app`, `kept_for_nothing`
- `crates/mosaic_check/src/themes/check.rs` calls `problems` with the values of all themes, at the end of `evaluate_themes`
- `src/body/meant.rs` of the shared branch and `src/body/better.rs` of this one are about the same kind of mistakes. No message or fix comes twice, but they could be one file
- Small changes outside of the paths: `skills/mosaic/references/state.md` (`export` before `CartButton`), `examples/apps/stack` (what a new warning found), `std/ui/overlays.mos` (one word), and the prover's sample `targets.mos`, which was about the check that has moved
