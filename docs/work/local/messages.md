# Messages of the checker

Status: working
Updated: 2026-12-24 21:25 UTC
Paths: in `crates/mosaic_check`: `src/suggest`, `src/body`, `src/codes`, `src/lost.rs` (new), `tests/cases`; `crates/mosaic_syntax/src/parser`; `crates/mosaic_tools/src/fix.rs`; the lines about patterns in `docs/design/language.md` and chapter 5 of the specification, and the rules of new codes in chapters 4, 6 and 8

## Done

The numbers are those of [`apps`](apps.md). Each has cases in `tests/cases`.

| | What happens now | Codes |
| --- | --- | --- |
| 28 | Without a dot, a word is a case only at the top of an arm and after `is`. A name that is called like a case gets a warning, with the dot as its fix. A word that can only be meant as a case, such as `b(c(x))` in an arm, is an error with a certain fix. `language.md`, chapter 5 with its table, and the grammar say the same | `match.missing_dot`, `match.new_name` (warning) |
| 2 | `done / all * 1x` of two `int` says that this is 0% or 100% and nothing in between, and how a share is made. `done / all` alone where a `Ratio` is expected says the same instead of proposing `* 1%` for the whole | `number.whole_share` (warning) |
| 20 | `http.get(url).map_error(…)` gets `(await http.get(url)).map_error(…)`. `mosaic fix` makes a fix once: if the same problem is there again after it, wherever it stands then, it stops | |
| 29 | A change of the item of a loop says that it is a copy, and proposes `xs[i]`. A change of a variable that nothing reads after that gets a warning, with a hint if the variable was a copy | `statement.lost_change` (warning) |
| 30 | A dropped `Result` gets a warning, also if a task with one is only started where one could wait. `let _ = …` is for those who mean it | `statement.lost_error` (warning) |
| 31 | `TextField(value: name)` proposes `bind name`, if there is something to bind, and else a handler that takes the value | |
| 33 | A `watch` that changes what it watches and has an `await` after that gets a warning at the change, with a label at the `await`. A `while running` that asks for the watched state itself is fine, since it ends then | `watch.stops_itself` (warning) |

None of the programs in `std/`, `examples/`, `skills/` and `spec/` has a new problem because of this, so there was nothing to correct in them. `mosaic_fuzz` knows the new codes.

Not done yet: 9, 32 and 5, then the messages (4, 6, 7, 21 to 24, 27, 34 to 41).
