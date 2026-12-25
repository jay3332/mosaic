# Messages of the checker, second round

Status: ready
Updated: 2026-12-25 00:37 UTC
Paths: in `crates/mosaic_check`: `src/suggest`, `src/body`, `src/codes`, `src/effects.rs`, `src/idle.rs` (new), `tests/cases`; `crates/mosaic_syntax/src/parser` and `src/format`; `crates/mosaic_tools/src/fix.rs`; the rules of the codes below in chapters 3, 4, 6, 8 and 10 of the specification; `docs/design/language.md` for `watch` with `=>` and for names in `when`

**All of it is done**: numbers 1, 2, 8 to 18 and 23 of [`ports`](ports.md), and the hint of 50. The third warning, for a call that nobody waits for, was there already, with one gap that is a question below.

## Done

The numbers are those of [`ports`](ports.md). Each has cases in `crates/mosaic_check/tests/cases` that fail without the change.

| | What happens now | Codes |
| --- | --- | --- |
| 1 | `1.0 - 0.85 * ((n - i) / n)` says that the division has no fraction, "between `int`s, 2 / 3 is 0", and proposes `float(n - i) / float(n)`. The division itself is never proposed for a conversion any more. The same where a `Ratio` or a `float32` is expected. Who means the whole number writes `float(a / b)`, as the message says | `type.whole_division` (new) |
| 2 | `when hovered`, `when pressed` and `when focused` with a state, property or variable of the same name get a warning: "`hovered` is a state of `A` here, and not whether the pointer is on this view". `selected`, `checked` and `disabled` stay silent, as decided. If the name isn't a `bool`, the error says the same, and shows `when selected == i` instead of proposing `!= none` | `style.own_name` (new, warning), `type.mismatch` |
| 8 | `on_dismiss: close` is an argument like any other if there is a field or parameter with this name. Only if there is none, it is a handler that was written wrong | `syntax.handler` |
| 9 | All arguments that follow one with a name are in one message, with one fix that names them all. Also for components | `call.order` |
| 10 | `c in ",.()"` with a `char` becomes `",.()".contains("$c")` | `type.operator` |
| 11 | `parts[0]?.clamp(0, 15)` where an `int` is expected says that `(parts[0]?).clamp(0, 15)` leaves the function with `none`, if the function can | `type.optional` |
| 12 | `.ok()` on a `Result` becomes `.value`, as a certain fix. `.error` and `.err()` say that `if let .error(reason) = … { … }` takes the error out | `type.unknown_member` |
| 13 | `watch size => save()`, as in handlers. The formatter, the grammar of the specification and the one for the editors know it | |
| 14 | `float32(x)` says `x.to_float32()`, with a fix, and so does a `float` wherever a `float32` is expected | `type.conversion`, `type.mismatch` |
| 15 | `a ?? none` is right where `a` is a `T??`, and gives a `T?` | |
| 16 | A `needs` that loses its last name goes away as a whole. `mosaic fix` removes what a function doesn't need before it asks for what is missing, so it doesn't add to the callers what goes away in the next round | `needs.unused` |
| 17 | `render A() at 300px * 200px` breaks at the arguments and last at its size | |
| 18 | `total += await …` and `total = total + await …` get a warning, with the wait on a line of its own as the likely fix. Only for states, because nothing else can change a `var` meanwhile. `total = await … + total` is right, and so is a wait in a branch that doesn't use the old value. Several in one block get different names, so `mosaic fix --all` can make them at once | `async.old_value` (new, warning) |
| 23 | A `watch` with a `while` in its block that asks for what is watched gets a warning if the condition is `true` from the start. This is computed from the first values of the states and the defaults of the properties, so `state running = false` with `watch running { while running { … } }`, which is right, stays silent. It also does if a `mount` reads or writes the same states. The likely fix adds `state on_screen = false` and `mount { on_screen = true }` | `watch.never_starts` (new, warning) |
| 50 | `.window_bottom_start` and `.window_top_start`, also with `left`, say how a layer gets there now: `anchor: .window_bottom, width: 100%`, and in it a view with `align_self: .bottom_start` | `type.unknown_implied`, `type.unknown_member` |
| | A call of an `async` function that nobody waits for, whose result says whether it has failed: `statement.lost_error` has it, in handlers, `watch` and `mount`, on a service and elsewhere. There is a case for `watch` and `mount` now | |

One sentence of an example in chapter 8 had just this mistake: `property running: bool = true` with a loop in a `watch`. The property has no default there now, and the text is as before.

None of the programs in `std/`, `examples/`, `skills/` and `spec/` has a new problem because of this.

## How it was tested

On a container with 4 cores and Linux, while others were building there. The shared branch is taken in up to `d8222c1`. What fails here I ran there, too, in a worktree of its own.

- **All tests** of `mosaic_syntax`, `mosaic_ir`, `mosaic_check`, `mosaic_tools`, `mosaic_cli`, `mosaic_lsp`, `mosaic_prove`, `mosaic_interp`, `mosaic_fuzz` and `mosaic_c`, and those of `mosaic_js` in `tests/`. What fails is what fails in the shared branch:
  - The 10 tests that the report [`messages`](messages.md) names, for the same reasons. In `mosaic_fuzz`, `mosaic-fuzz run pure --count 200` finds 2 programs here, and in the shared branch the same 2 and two more, one of them with a `?? none` as in number 15
  - `mosaic_c`: 12 tests in `externs`, `kernels`, `random`, `rust_js`, `std` and `tasks`, because this container has no library for the address sanitizer of clang. So they say nothing about this branch. Its other tests pass
  - `mosaic_js`: `text` in `tests/library.rs`, see *For others*. Its unit tests don't compile in the shared branch: two calls in the tests of `src/css/motion.rs` have an argument too few
- The run found one mistake of mine: while an argument without a name is written after one with a name, the language server no longer said which parameter it is for (`signatures_say_which_argument_is_next`). It does again. After that I ran the tests of `mosaic_check`, `mosaic_lsp`, `mosaic_tools` and `mosaic_cli` once more, and those of `mosaic_shader` and `mosaic_compute`, and all but the known ones pass.
- Clippy with `-D warnings` for `mosaic_syntax`, `mosaic_ir`, `mosaic_check`, `mosaic_tools` and `mosaic_fuzz`: clean. `cargo fmt --check`: clean in the files of this task.
- `mosaic-fuzz rules` finds what it found before. The new codes are in its tables.
- In `spec/`: `diagnostics.py --check`, `build.py --check` and `check_grammar.py` are fine.
- The grammar for the editors: all 83 cases of its corpus pass, and it reads all 155 sources that `test/sources.mjs` looks at.
- `mosaic fmt --check std examples` finds nothing. Of the programs in `examples/`, only `mail` and `player` have an error, the missing `Router`. Those in `skills/` have none.
- The programs in the report `ports` with a number of this task, checked again: each gets the message of the table above, or none where it is right.

## Questions

1. **A failure that is lost where nothing can wait.** `func go() { store.save() }` and `Press(press: () => store.save())` start a task whose result may be an error, and say nothing. I built the warning there and took it out again, because nobody could answer it: `spawn` and `await` can't stand there, and `let _ = store.save()` is the error `async.task_value`. If `let _ = …` could name a task that nobody waits for, the warning could stand there as well: `let _ = store.save()` says that it doesn't matter, and an `async` function can look. Work of a service will belong to the service (additions 17, number 19), so such calls will be common. Shall I?
2. **`type.whole_division` is an error**, as section 3 of `additions.md` has it. Only the part that number 1 needed is there: a division of whole numbers in arithmetic with a `float`, or where a `float`, `float32` or `Ratio` is expected. `Ratio.of`, `Quantity` and the rest of that section aren't.

## For others

**Changes outside of my paths**, each in a commit of its own or with the rule that it belongs to:

- `crates/mosaic_ir/src/opt/evaluate.rs` has one more function, `holds_at_first`: whether a condition surely holds in a new instance of a component that is given nothing. Nothing else in it has changed.
- `editors/tree-sitter-mosaic` knows `watch x => …`. After merging `d8222c1`, `src/parser.c` is made anew from the grammar of both, with tree-sitter 0.27.3.
- `crates/mosaic_fuzz/src/mistake`: the tables of mistakes know the new codes.
- `docs/design/language.md`: `watch` with `=>`, and a sentence about names in `when`.

**A refined type in an optional can't be compared.** With `type Short = string where self.count <= 5`, the line `Short.from(text) == "abcde"` says "this is a `Short?`, which can be `none`, and a `string?` is expected", in the shared branch too. `Short` alone can be compared with a `string`. This is why `text` in `crates/mosaic_js/tests/library.rs` fails. Either it should be right, or the message should name what is different.

**In the shared branch, not from this task:** the files that aren't formatted and the two complaints of clippy in `mosaic_lsp` are those that the report [`messages`](messages.md) names.
