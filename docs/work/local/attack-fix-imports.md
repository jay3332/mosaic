# A missing import that nobody reported
Status: joined
Updated: 2026-12-25 12:20 UTC
Paths: `crates/mosaic_check` (`names.rs`, `checker.rs`, `body/attempt.rs`, `body/better.rs`, `body/view/render.rs`) with its cases, and this report

On `6cefacd06`, which was the newest commit of the shared branch at 12:15 UTC.

## Done
**The mistake.** `mosaic check` had no problem with `func first(xs: List<int>) -> int = xs.first ?? limit`, where `limit` is a constant of another module and isn't imported. The program stopped when it ran.

**The cause.** `body/attempt.rs` checks some code several times, for example the sides of `??`, and takes back what a failed try has reported. One missing import is one error, so the checker remembers each name that it has reported. That wasn't taken back, and the next try said nothing.

**The correction.** The checker now remembers where the error stands, too. An earlier error counts only while it is there (`is_place_for` in `names.rs`). So this also holds for every other place that drops messages, without a list that somebody has to keep complete.

**What else a try changed:**

| What | What came of it | Now |
| --- | --- | --- |
| Names that need an import (`reported`) | No error for constants, functions, structs, enums and modules: right and left of `??`, left of `in [ … ]`, and in the type of an event's parameter. The last one was wrong before today's change, too | The error, with the import as its fix |
| Type parameters that nothing declares (`undeclared`) | No error for `T` in code on the right of `??` | The error |
| Variables that a lambda takes from outside (`captures`) | A variable that was first read in a failed try kept its place in the lambda, with the type `void`. The interpreter and the web ran it all the same | Taken back with the rest of the lambda |
| `render Missing().text` in a test | "`render` shows a component", because the name was looked up, reported and dropped before | "there is no name `Missing` here" |

I went through the other fields of `Checker` and `Body` that code in an expression changes: uses and mentions of variables, themes, assets, notes, constants, signatures, effects, obligations and what is known of views. I found nothing more that a try leaves behind and somebody reads.

**Cases:** `names.txt` (4), `optional.txt` (2), `tests.txt` (1). They have each kind of name on both sides of `??` and on the left of `in [ … ]`.

**Speed.** The messages are searched only when a name is met again that was already reported. Right programs do nothing more than before. This wasn't measured.

## How it was tested
On this machine, at `b0d58a2f4`:

- The package of the finding: 1 error, `name.unknown`, and `mosaic fix` repairs it. Before: "no problems".
- `mosaic check` for each of the 331 programs and packages in the repository, with the command before and after: the same messages.
- `cargo fmt -p mosaic_check --check` and `cargo clippy -p mosaic_check --all-targets --no-deps -- -D warnings`: nothing to say.
- `CASES=names,optional,tests cargo test -p mosaic_check --test golden`: passes.
- `cargo test -p mosaic_check --no-fail-fast`: all pass except the three below, among them those with `std`, the examples, the guide, the skills and the specification.

On GitHub, [`Try`](https://github.com/jay3332/mosaic/actions/runs/51781566184) with `mosaic_check mosaic_lsp mosaic_tools mosaic_interp`: seven tests and one lint fail. The [`Whole`](https://github.com/jay3332/mosaic/actions/runs/51777532051) of `6cefacd06` has the same seven, and `golden` and `certain` say the same there, line by line:

| Test | Message |
| --- | --- |
| `mosaic_check`, `suggest::tests::every_name_is_there_once` | `values: Platform is there twice` |
| `mosaic_check`, `golden` | `generics, arguments of different types for one parameter`: the fix `write it as a text` leads to `type.mismatch`, `type.mismatch`, `name.unknown` |
| `mosaic_check`, `certain_fixes_are_what_was_meant` | `certain.txt` lacks five kinds and has one that is gone |
| `mosaic_lsp`, `navigation::a_refused_name_says_where_it_is_taken` | `` `b` already means something else in `src/deep/other.mos`, line 1 `` |
| `mosaic_tools`, `docs::tests::an_example_is_of_the_thing_itself` | `Font.size: let base = top(key) + high / 2 + ink.font.size * 0.36` |
| `mosaic_tools`, `stage::tests::one_check_is_enough_for_many`, `what_nobody_gives_is_made_up` | `export.private_type` for `Person` |
| Lint in `crates/mosaic_tools/src/bind.rs:121` | `redundant closure`. The file isn't changed here |

With the limits for memory on this machine, `cargo test -p mosaic_check` can't run as a whole: `golden` panics in some cases when all run at once, and `--lib` ends with "memory allocation of 1856 bytes failed". On GitHub, neither happens.

**Not tried:** native code. Whether the new case for variables of a lambda fails without its correction: the first one that I wrote for it passed without it, so I wrote another one, and that wasn't run without it.

## Questions
None.

## For others
The seven tests and the lint above are for whoever changed these files last. None of them is about this change.
