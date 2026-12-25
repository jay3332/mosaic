# Messages of the checker, third round

Status: working
Updated: 2026-12-25 02:56 UTC
Paths: in `crates/mosaic_check`: `src/suggest`, `src/body`, `src/codes`, `tests/cases` and `tests/certain.*` (new); `crates/mosaic_syntax/src/parser` and `src/format`; `crates/mosaic_tools/src/fix.rs` and `src/fix`; the lines about patterns in `language.md` and chapter 5

On [the third machine](machine-3.md). **The first part, the certain fixes, is done and tested on the state `9372352b`.** The shared branch has moved since, so I take it in and test again before I set this ready. The second part, numbers 87, 88, 121, 123, 125, 127, 128, 130, 131, 81, 145 and the links of 102, comes on top of it.

## Done

Every certain fix was looked at with the new rule: it is certain only if whoever wrote the line would make it without thinking. The numbers are those of [`ports-2`](ports-2.md) and [`ports-3`](ports-3.md).

| | What happens now | Codes |
| --- | --- | --- |
| 76 | A word that hides or forbids something is only proposed for removal: `private` in front of a field, `internal`, `protected`, `readonly`, `final`. `public` still goes by itself, and so does `private` where a declaration is private to its module anyway | `syntax.visibility`, `syntax.modifier` |
| 84 | `case null` is the case `null` if the enum has one, and the fix writes the dot. For an optional it becomes `none` by itself. For anything else the message says that the value is never `none` | `match.missing_dot`, `match.pattern_type`, `syntax.none` |
| 85 | While the name of a service isn't known in a file, nothing is said about the need for it, so `mosaic fix` writes the import first and `consume outbox` once | `needs.missing`, `context.not_consumed` |
| 119 | `names[i] ?? x`, `if let n = names[i]` and `names[i]?` say that `names[i]` stops the program if there is no such place, and that `names.get(i)` is `none` then. `.get(i)` is the certain fix. To take away the other value or the `else` is a proposal | `type.not_optional`, `match.always`, `try.type` |
| 120 | No certain fix adds a unit, converts a number or makes a text out of a value any more. `10f` becomes `10.0` and not `10`, so it stays a number with a fraction | `type.mismatch`, `type.operator`, `syntax.unit` |
| 124 | `if let name = name && !done` says that a comma joins conditions behind a `let`, and the fix writes it. Also for `while let`, `let … else` and more than one `&&` | `match.always`, `syntax.operator` |
| 126 | Names from other libraries are only offered where the place fits: a view where a view can stand, a property among arguments, and so on. They are certain only if they mean the same here. So a forgotten `title` is no `Heading` any more. A small name in front of children, such as `column { … }`, becomes large by itself only for ten views such as `Row`, `Column` and `Button` | `name.unknown`, `component.unknown_argument`, `event.unknown`, `syntax.children` |
| 11 | `read(t)?.count ?? 0` gets its parentheses for a `Result`, too | `type.not_optional` |
| | `Short.from(text) == "abcde"` was corrected in the shared branch already, with a case. I tried nine forms of it, and all are right | |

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

None of the programs in `std/`, `examples/`, `skills/` and `spec/` has a new problem because of this.

## How it was tested

On a container with 4 cores and Linux, while others were building and testing there. The shared branch is taken in up to `9372352b`.

- **All tests** of `mosaic_syntax`, `mosaic_check`, `mosaic_tools`, `mosaic_cli`, `mosaic_lsp`, `mosaic_fuzz`, `mosaic_prove`, `mosaic_interp`, `mosaic_ir`, `mosaic_locale`, `mosaic_shader`, `mosaic_compute`, `mosaic_c` and `mosaic_js` (`cargo test -p … --no-fail-fast`). 48 tests fail. **The same 48 fail in the shared branch alone**, which I ran in a worktree of its own, and they say the same there. The only difference are 19 fixes that are proposals now
- 17 of them were in `mosaic_c`, only because the library for the address sanitizer of clang was missing. It was there later, so I ran all of `mosaic_c` once more on both: now two tests fail, `programs_of_the_fuzzer` (18 of 25 programs) and `functions_of_the_library` (`Base.tone`, `decode_text`, `int.padded` and `palette`), with the same output in the shared branch
- The others: in `mosaic_check` `examples` (2), `golden`, `library` (1), `look` (1) and two of `codes::tests::checked`; in `mosaic_cli` `new_packages_have_no_problems`; in `mosaic_fuzz` `parts` (3); in `mosaic_js` `css` (1), `fuzz` (2), `library` (7) and `runtime` (1); in `mosaic_prove` two; in `mosaic_syntax` `corpus::examples` and four of `format`; in `mosaic_tools` `every_template_is_right`
- `golden` fails in the shared branch in 41 cases of other tasks whose expected output isn't written yet. I wrote mine and left theirs alone. Three fixes there don't help, see *For others*
- `mosaic-fuzz rules` says exactly what it says in the shared branch
- Clippy with `-D warnings`: clean for `mosaic_syntax` and `mosaic_tools`. For `mosaic_check` it has 5 complaints, all in the shared branch: `apps/mod.rs:120`, `body/view/fit.rs:557`, `themes/contrast.rs:144` and `:322`, `body/moments.rs:18`. `cargo fmt --check` is clean for the crates of this task
- In `spec/`: `diagnostics.py --check`, `build.py --check` and `check_grammar.py` are fine

## Questions

None for this part.

## For others

**Changed outside of my paths**, each in a commit of its own or with the rule that it belongs to: `crates/mosaic_base/src/diagnostic.rs` (only the doc), `crates/mosaic_check/src/kernels.rs`, `members.rs`, `names.rs`, `effects.rs` and `themes/contrast.rs` (whether a fix is certain, and number 85).

- **Fixes that lead back to their own message**, found by `golden`: "call `other` so" for `layout.function` (`components.txt`, layouts and drawings without what they need), "use `sse4`" for `kernel.target` (names after impl) and "use the speedup" for `kernel.keep` (conditions to keep a version)
- `docs/design/tools.md` shows the fix "Write 320px" with `"certain": true`. By the new rule it is a proposal. `docs/design/languages.md` promises certain fixes in three places, which should be asked the same question
- The certain fixes in `src/comps/rules` I only read. All of them pass the test for the programs in `cases`
- Not formatted in the shared branch: `std/core/dates`, `std/core/locale`, `std/ui/dates` and some examples
- Programs in `examples/ports` have errors from newer rules: `service.missing`, `test.with`, and `Date.month_names`, which is gone
