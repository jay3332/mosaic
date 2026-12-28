# Certain fixes that changed what a right program computes
Status: ready
Updated: 2026-12-25 15:46 UTC
Paths: `crates/mosaic_syntax/src/parser` (`foreign/own.rs` is new), `crates/mosaic_check/src/body` (`mod.rs`, `pattern.rs`, `variables.rs`), `crates/mosaic_check/src/checker.rs`, their tests, one sentence in `spec/src/chapters/06-statements.typ`, and this report

On `ab4539ea9`. These are the findings that the board wants before all others, by themselves. The rest of `mosaic_syntax` comes on `local/attack-fix-syntax`, which contains the first two commits too.

## Done
| Finding | What `mosaic fix` did to a right program | Now | Commit |
| --- | --- | --- | --- |
| 2-3.2 | `if fn(1) { return 1 }`, where `fn` is a parameter, became `if (1) => { return 1 }`. The same for `fun`, `function`, `def` and `lambda`, in every head and guard | It is a call | `1a4213ee5` |
| 2-3.3, 4.20 | `for x in range(3)` became `for x in 0..<3` where `range` is a parameter or a variable, and the program showed 3 in place of 6. `switch * 2` became `match * 2`, `null + 1` became `none + 1`, `foreach(7)` became `for(7)` | Before the parser takes a word for one of another language, it asks whether this file declares or imports it (`foreign/own.rs`). The tokens are read once for that, and only when such a word would get help | `8b9dd224a` |
| 5-6.7 | `case x if b => 1  case none => 0` for an `int?`, where nothing uses `x`, became `case _ if b => 1`, which is for `none` too. The program showed `1 1 2` in place of `0 1 2` | The warning stays, without a fix, and with the note "`_` would match `none`, too, so it can stand here only behind an arm for `none`" | `1113ea339` |
| 5-6.7 | Behind `case none`, `_` means the same. But it stops meaning that when somebody puts the arms in another order, and the program that comes out isn't the same code | A fix worth trying, not a certain one | `0d6a8ad25` |

**Cases:** two groups in `mosaic_syntax/tests/grammar/right.txt` (the programs of 2-3.2, 2-3.3 and 4.20 and their other forms), and "a name that nothing uses says that an optional has a value" in `mosaic_check/tests/cases/control.txt`.

**The specification** was right about `_`. At `name.unused` it says now when no fix is offered.

**Speed.** `own.rs` goes through the tokens of a file at most once, and not at all in a file without one of these words. This wasn't measured.

## How it was tested
On GitHub, two runs of `Try`:

- [51797928868](https://github.com/jay3332/mosaic/actions/runs/51797928868) with `mosaic_syntax mosaic_check` at `1113ea339`: `cargo fmt --check` and clippy with `-D warnings` have nothing to say, and all tests of `mosaic_syntax` pass. `0d6a8ad25` changes nothing in `mosaic_syntax` after that.
- [51798960531](https://github.com/jay3332/mosaic/actions/runs/51798960531) with `mosaic_check` alone at `0d6a8ad25`: `cargo fmt --check` and clippy have nothing to say, and all tests pass except three. The [`Whole`](https://github.com/jay3332/mosaic/actions/runs/51796421911) of `ab4539ea9` is the shared branch without this change.

The first version of this report said that the second run had both crates. That was wrong.

| Test of `mosaic_check` | Message | On the shared branch |
| --- | --- | --- |
| `golden` | "drawing, functions of shaders in other languages", "habits, tokens with other names", "habits, a `let` between the members of a component", "habits, members that are values, called as functions", "languages, missing and unused", "types, a wrong value that nothing else follows from" | The same six, line by line |
| `certain_fixes_are_what_was_meant` | `new: type.unknown_member: use … alone` | The same |
| `random`, `nothing_makes_it_fail` | Round 171: the fix ``call `$number` `$count` `` has a place that doesn't exist | Passes. It is the fix that `golden` complains about in "languages, missing and unused", which changes a file with translations. The program has nothing that is changed here. The test makes its programs from the cases, so with a new case it makes other ones |

The new case in `control.txt` was refused by `certain_fixes_are_what_was_meant` at first ([`Try`](https://github.com/jay3332/mosaic/actions/runs/51797928868) at `1113ea339`): that is why the fix behind `case none` is only a proposal now.

**Not tried:** the other crates, and native code. Nothing here changes what a program becomes that was accepted before. Only what `mosaic fix` writes is another.

## Questions
None.

## For others
The failures above are those of the shared branch.
