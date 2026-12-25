# Messages of the checker, third round

Status: working
Updated: 2026-12-25 04:46 UTC
Paths: in `crates/mosaic_check`: `src/suggest`, `src/body`, `src/codes`, `src/unused.rs` and `src/circles.rs` (new), `tests/cases` and `tests/certain.*` (new); `crates/mosaic_syntax/src/parser` and `src/format`; `crates/mosaic_tools/src/fix.rs` and `src/fix`; the lines about patterns in `language.md` and chapter 5

On [the third machine](machine-3.md). Both parts are done, everything that the board lists for this task. The numbers are those of [`ports-2`](ports-2.md) and [`ports-3`](ports-3.md).

## Done

### The certain fixes

Every certain fix was looked at with the new rule: it is certain only if whoever wrote the line would make it without thinking.

| | What happens now | Codes |
| --- | --- | --- |
| 76 | A word that hides or forbids something is only proposed for removal: `private` in front of a field, `internal`, `protected`, `readonly`, `final`. `public` still goes by itself, and so does `private` where a declaration is private to its module anyway | `syntax.visibility`, `syntax.modifier` |
| 84 | `case null` is the case `null` if the enum has one, and the fix writes the dot. For an optional it becomes `none` by itself. For anything else the message says that the value is never `none` | `match.missing_dot`, `match.pattern_type`, `syntax.none` |
| 85 | While the name of a service isn't known in a file, nothing is said about the need for it, so `mosaic fix` writes the import first and `consume outbox` once | `needs.missing`, `context.not_consumed` |
| 119 | `names[i] ?? x`, `if let n = names[i]` and `names[i]?` say that `names[i]` stops the program if there is no such place, and that `names.get(i)` is `none` then. `.get(i)` is the certain fix. To take away the other value or the `else` is a proposal | `type.not_optional`, `match.always`, `try.type` |
| | The same for `numbers.max() ?? 0`: `max()` stops the program if the list is empty. The certain fix is `.max_by(x => x)`, which is `none` then | the same |
| 120 | No certain fix adds a unit, converts a number or makes a text out of a value any more. `10f` becomes `10.0` and not `10`, so it stays a number with a fraction | `type.mismatch`, `type.operator`, `syntax.unit` |
| 124 | `if let name = name && !done` says that a comma joins conditions behind a `let`, and the fix writes it. Also for `while let`, `let … else` and more than one `&&` | `match.always`, `syntax.operator` |
| 126 | Names from other libraries are only offered where the place fits: a view where a view can stand, a property among arguments, and so on. They are certain only if they mean the same here. So a forgotten `title` is no `Heading` any more. A small name in front of children, such as `column { … }`, becomes large by itself only for ten views such as `Row`, `Column` and `Button` | `name.unknown`, `component.unknown_argument`, `event.unknown`, `syntax.children` |
| 11 | `read(t)?.count ?? 0` gets its parentheses for a `Result`, too | `type.not_optional` |
| | No fix for `x += y` writes something in place of `x` that can't stand there, as `float(n) += 0.5` did. For an `int` and a fraction the message says that `n` keeps none, and proposes `n = (float(n) + 0.5).round()`. `items += more` proposes `items = items.concat(more)`, and `items += 1` proposes `items.push(1)` | `type.operator` |
| | A number where an angle is wanted gets two proposals, `deg(x)` and `deg.radians(x)`. With `float.pi` in it only the second | `type.mismatch`, `type.operator` |

What else was certain and is a proposal now:

- To take away `try`, an `else`, the value behind `??`, or `static` in front of a `var`
- To replace a name by `_`, where the name may be a mistake for another one
- To change a copy of a value, or what a parameter holds
- To choose another color because of the contrast, and to say that a kernel gets no other form
- Notations of other languages that have two meanings here, such as `&mut x`, `*x` and `onMouseEnter`

**Two tests keep it like this:**

- `crates/mosaic_check/tests/certain.rs` makes each certain fix of every program in `tests/cases` by itself. Its message must be gone, there must be no new error, and it must add no unit and convert no number. After a warning, the program must be compiled to the same code as before. Each kind of certain fix stands in `certain.txt`, so a new one is seen in a review. The test found the `static` in front of a `var`
- `certain_fixes_do_no_harm_together` in `crates/mosaic_tools/src/fix/tests.rs` runs `mosaic fix` over all of these programs, as a user does, and looks at what comes out after all rounds

The doc of `FixStatus::Certain` says the rule, for whoever adds a fix.

`Short.from(text) == "abcde"` was corrected in the shared branch already, with a case. I tried nine forms of it, and all are right.

### The messages

| | What it says now | Codes |
| --- | --- | --- |
| 81 | A list that is taken apart by a pattern gets the same with `get`: for `["users", name]` it is `if items.count == 2, items.get(0) == "users", let name = items.get(1) { … }`, and for `[first, ...rest]` the first by `get(0)` and the others by `drop(1)` | `syntax.pattern` |
| 88 | A `draw` or `layout` with type parameters says that it has none. `computed speed: float { … }` says that a value stands after `=`, and proposes the value without braces, or `run(() => …)` for several statements. `Border(2px, color)` is one message instead of two: "`Border` takes `color` before `width`", with the certain fix that puts them in order. The same goes for each function whose arguments fit in exactly one other order | `syntax.unexpected`, `syntax.block_value`, `type.mismatch` |
| 121 | Computed values of a type that need each other in a circle are an error, with the way from one to the next, as in a component | `computed.cycle` |
| 123 | A line that begins with `.ball(…)`, where `ball` is a case of the result, gets one message: a line that begins with a dot goes on with the line above. The fix writes `return` | `type.unknown_member` |
| 125 | A block for `run` that gives a value in one place and `none` in another says that `run<int?>(…)` can give both, and proposes it. The same for other functions with such a type parameter | `type.mismatch` |
| 127 | `count(3)` in a type with a member `count` says that the member hides the function of this module, so one of the two needs another name | `call.not_callable` |
| 128 | A wrong `float(…)` in a type with a method `float` says that this always means the built-in type, and proposes `self.float(…)`. The declaration stays allowed: chapter 7 allows such names behind a dot | those of the call |
| 130 | In a package that has an `app` and that no other package depends on: declarations that nothing uses, properties with a default that no call gives, and tokens that only get a value. Only when there are no errors | `name.unused` |
| 131 | `spawn` in code that can't wait proposes to leave it out, and in a `draw` or `layout` says that nothing starts there. An import of a name that has moved says which module exports it now. `int.max` and `int64.MIN_VALUE` lead to `greatest` and `least`, and a number in base 16 that needs 32 bits to `uint32` | `async.no_wait`, `import.unknown_item`, `type.unknown_member`, `number.range` |
| 102 | An address that is written out and leads nowhere is a warning, for `href` and `window.open_url`. `"about"` gets `"/about"`, `"example.org"` gets `"https://example.org"`, `"ana@example.org"` gets `mailto:`. `"#"` says that a `Button` is what is meant if nothing is opened | `link.nowhere` (new) |
| 145 | `mosaic fmt` lets the items of a list share lines when most of them are short | |
| | `let _ = store.save()` may stand for a task that nobody waits for. So a call that may fail now also warns where nothing can wait, and `let _ =` says that it doesn't matter | `async.forgotten`, `statement.lost_error` |

87 is left, because `crates/mosaic_check/src/comps/services.rs` belongs to others. It takes two changes there: the note writes the line of the service with `func_signature`, which leaves out the defaults, so it looks like the line of the implementation. And the fix is only offered if the service has no defaults (`b.params.iter().all(|p| !p.has_default)`). With the defaults as they are written in the service (`= []`, `= false`) in both, the message says what is missing, and the fix can always be given.

## How it was tested

On the third machine (Linux, 4 cores, 2 of them for this), while random tests of other tasks ran beside it. In all of these: `cargo fmt --check` and `cargo clippy --all-targets --no-deps -- -D warnings` for `mosaic_check`, `mosaic_syntax` and `mosaic_tools` are clean, `tests/certain.rs` passes, and `spec/diagnostics.py --check`, `build.py --check` and `check_grammar.py` find nothing.

All tests ran on `2490f13a`, which has the shared branch of 04:21 UTC (`145ef2eb`) in it. The run was at `mosaic_fuzz` when this was written. In `mosaic_check`, `mosaic_cli`, `mosaic_lsp`, `mosaic_syntax` and `mosaic_tools` these twelve fail:

| Package | Tests |
| --- | --- |
| `mosaic_check` | `examples`, `golden`, `components_become_what_the_ir_says`, `a_list_of_all_tokens` |
| `mosaic_cli` | `find::documentation_with_and_without_a_package`, `seeing::every_example` |
| `mosaic_lsp` | `completion::colors_have_squares`, `completion::what_is_usual_comes_early`, `theme::tests::every_color_of_the_library_is_known` |
| `mosaic_tools` | `docs::tests::a_component_has_everything_about_it`, `docs::tests::a_package_comes_before_the_library`, `docs::tests::every_component_can_be_shown` |

They were not compared with the shared branch alone yet, see *To go on*.

## To go on

Everything that the board lists is done and pushed. The code is finished, and all of it up to `11d9df43` is in the shared branch. After that there are only two commits for the examples (`sonner`, `sqlime`) and this report. What is missing before `ready`:

1. Run the twelve tests above, and those of `mosaic_fuzz`, `mosaic_c`, `mosaic_interp`, `mosaic_ir`, `mosaic_js` and `mosaic_prove`, on the shared branch alone and compare the names. An earlier run on `edf2ee6e` had 26 failing tests. Those that I looked at came from the new look of the library and from other tasks, for example `kept.rs:94` (index out of bounds in `components_become_what_the_ir_says`), and none from these messages.
2. Set `ready`, or correct what only fails here.

Nothing is half done, and no test is red on purpose.

## Questions

1. In a package without an `app`, nothing is said about a declaration without `export` that nothing in its module uses. That is as certain as in a program. Should it be a warning, too?

## For others

**For the specification**, which I have only changed where a rule says when a code comes up (`match.always`, `name.unused`, `link.nowhere`):

- Chapters 4 and 8 should say that computed values of a type can't need each other in a circle for the same value, as those of a component, and that every use in the text counts, also one that is never reached
- Chapter 15: the call of an `async` function may also stand in `let _ = f()`, and then nobody waits for it
- Chapter 6 says of `statement.lost_error` "if `await` could stand there". It now comes up everywhere, because `let _ = f()` can stand everywhere

**Changed outside of my paths**, each in a commit of its own or with the rule that it belongs to: `crates/mosaic_base/src/diagnostic.rs` (only the doc); in `crates/mosaic_check` `src/kernels.rs`, `members.rs`, `names.rs`, `effects.rs`, `checker.rs`, `finish.rs`, `collect.rs`, `templates.rs` (one note) and `themes/contrast.rs`; `crates/mosaic_fuzz/src/mistake/rules_views.txt`; the call of `HttpChats` in a test of `examples/apps/chat`, which nothing used; two lists in `examples/ports/conduit` and `seven_guis`, for 145.

- **`mosaic check` said nine times that nothing in `ChartPlot` uses a function**, for every program, since only what a program uses of the library is checked. Corrected in `primitives.rs`, with a test for the library alone
- **Fixes that lead back to their own message**, found by `golden`: "call `other` so" for `layout.function` (`components.txt`, layouts and drawings without what they need)
- `golden` fails in the shared branch in cases of other tasks whose expected output isn't written yet: `components`, `consts`, `events`, `files`, `gestures`, `gestures_more`, `style` and `themes`. I wrote mine and left theirs alone
- `site/src/theme.mos:50`: nothing uses `color.on_indigo`. It is the first find of 130 there, and a true one
- `examples/ports/sonner` never gave ten properties of its `Toaster`, and `examples/ports/sqlime` one of its `CodeEditor`, so `tests/examples.rs` failed with the new `name.unused`. The first has a test with these properties now, and in the second it is a constant
- Not formatted in the shared branch: `std/core/drawing.mos` (`=>` in front of a block) and two programs in `site/tutorials/02-weather.md`, whose line got too long with `href`
- Errors in examples of the shared branch, seen at 03:30 UTC: `Date` has no member `short` (`examples/mail`), `tag_of` twice (`examples/apps/notes/src/shelf.mos:32`), `layout.cyclic` for `SearchBar` and `-` on a `Point` (`examples/ports/compass`), `Link` has no `to` (`examples/ports/conduit/src/people.mos:31`), `-` on a `Point` (`examples/ports/jetsnack/src/swiping.mos:75`)
- The interpreter can't run a view that a function gives ("a view was called"). A test of `examples/ports/sonner` fails with it: "ReactNode description is rendered"
- `docs/design/tools.md` shows the fix "Write 320px" with `"certain": true`. By the new rule it is a proposal. `docs/design/languages.md` promises certain fixes in three places, which should be asked the same question
- The certain fixes in `src/comps/rules` I only read. All of them pass the test for the programs in `cases`
- The call of an `async` function in `paint` of a `draw` gives no error, although it starts a task in the middle of painting
- A service that is made before a test's `with { … }` keeps the real `http`, and one that is made inside of it uses the given one. `with { http: …, chats }` looks as if both were the same
- Only `int` and `int64` have `greatest` and `least`. For `uint8`, `uint32` and the others the message can only say the numbers
