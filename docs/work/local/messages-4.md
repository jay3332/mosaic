# Messages of the checker, fourth round

Status: working
Updated: 2026-12-25 06:29 UTC
Paths: in `crates/mosaic_check`: `src/suggest`, `src/body`, `src/codes`, `src/unused.rs`, `src/circles.rs`, `src/unheard.rs` (new), `src/problems` (new), `tests/cases` and `tests/certain.*`; `crates/mosaic_syntax/src/parser` and `src/format`; `crates/mosaic_tools/src/fix.rs` and `src/fix`; in `crates/mosaic_base` how messages are written for people; the lines about patterns in `language.md` and chapter 5; the rules of new codes in `spec/src/chapters`

On [the third machine](machine-3.md), from the state of [`messages-3`](messages-3.md), with the shared branch of 05:54 UTC (`b5afeb9b`) in it. The numbers are those of [`site`](site.md) and [`ports-4`](ports-4.md).

## Done

Tried with small programs, and each has a case in `crates/mosaic_check/tests/cases`. Most of the messages are in the new `crates/mosaic_check/src/body/better.rs`.

| | What it says now | Where |
| --- | --- | --- |
| 48 | `names += ["Ana"]` gets the certain fix `names.push("Ana")`, and a list `names.append(more)` | `body/operands.rs` |
| 49, a part | See below | `src/problems` |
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
| 163 | `min(a, b, c, d)` gets `[a, b, c, d].min()`, and `width: min(560px, 90%)` gets `width: 90%, max_width: 560px` | `of_several`, `limit_of_size` |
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

Beside these, outdated cases of the shared branch are corrected: `components` (*a view without the value …*, *a state that is given like a property*, *a name that is made twice …*), `events` (*events that are given like properties*), `gestures_more` (*using gestures*), `members` (*functions that are called like members*, *members of a number, on a length*), `optional` (*a test with `none` …*), `state` (*a state that is changed as elsewhere*, *… with a function of its value*), `style` (*tokens for values that the theme has*), `tests` (*missing and wrong arguments*) and `vectors` (*Assignments*). Two of them had a mistake behind them: the proposal `let selected = selected else { return }` where `selected` is assigned afterwards, and the missing note about vectors for `+=`.

## To go on

- 49: `focus_ring: .clear` where nothing else shows the focus, and the contrast of colors that are written out on one view. The plan: `src/problems/rings.rs` and `src/problems/contrast.rs`, with what `around.rs` knows; `themes::contrast::nearest` gives the better color
- L 43 (`mosaic explain turn.endless`, and the message names the step and the view; `crates/mosaic_interp/src/trap.rs`) and L 45 (warnings for `label` inside of a button, `value_text` on a field for text, and `theme:` on a view)
- 56, the rest: whether what `layout.cyclic` proposes still leads into another mistake
- L 58 and the units `b` and `0b` wait for `background`

## How it was tested

On the third machine (4 cores, 16 GB), while a fuzzer round ran beside it, each test with 2 jobs. Compared with the shared branch at `8d7abc7e` in a folder and with a build folder of its own.

## Questions

1. In a program whose `app` names `terminal` among its `targets`, a control of 16px is high enough for `access.small_target`, because that is one line there. Without this, `examples/ports/jless` has an error now that the checker looks for it. Is that right? The rule in chapter 16 says so.

## For others

- `style.txt`, *what nobody can use needs no label*: `Box(inert: true) { Box(on click => …) }` gets `access.no_label` for the inner view, on the shared branch, too. `comps/rules/labels.rs` only looks whether the view itself is inert, and not what is around it. The expected output is right, so it stays red
- `whole`: `src/unused.rs` has a new part for packages without an `app`, `kept_for_nothing`. What the board says about services that are consumed and about tests, previews and `explore` belongs next to it
- `crates/mosaic_check/src/themes/check.rs` calls `problems` with the values of all themes, at the end of `evaluate_themes`
