# Mistakes in what is new since Christmas

Status: working
Updated: 2026-12-28 13:12 UTC
Paths: crates/mosaic_syntax/src/parser, crates/mosaic_check/src (body, refine/look, case_numbers, types), crates/mosaic_fuzz/tests/facts/open.txt, crates/mosaic_fuzz/src/mistake, spec chapter 4

On top of `local/both` (afc97644d). Found with programs that were checked, run and corrected by the command of nearly the same state, and with about 1000 changed copies of them. No crash, and no text that `fmt` changes when run twice.

## Done

Written, not compiled yet, except for `mosaic_syntax`:

1. Wrong values in refinement types, which are the findings 4.1, 4.2, 4.6 and 4.7 of chapter 4. A condition, a guard, the right side of `&&` or `||`, an end of a `for`, or `t[t[0]] = 1` could change what a fact is about, and the fact stayed. `if n > 0 && take(&n) > 1 { let p: Pos = n }` was accepted. The new file is `body/changes.rs`. A function of a component that assigns and calls nothing ends no facts. The specification says in chapter 4 what counts. The 13 programs are taken out of `open.txt`.
2. Certain fixes that broke programs: `func f(mutating self, by: int)` became `mutating by: int`, `(mutating x: int) => …` became `(mutating, x: int)`, and `ys += [3]` for an `int[3]` became `ys.push(3)`, which is refused.
3. Messages that named something nobody wrote or that led to another error: `lend.needless` for a parameter without a name, `lend.twice` for `self`, `.one + .one`, `func +` in a component, `assign.refined` for `int[3]`, `@allow` in odd places or without a comma, `paths.basename`, `extern "C" {`, and `case b` after 255 in a `uint8`.
4. Two mistakes of the random programs weren't mistakes any more (`enum Alpha { case a = 1 }` and `out a: string`). They are written as on `local/joined`.

## How it was tested

- `cargo check -p mosaic_syntax --tests` passes. Its golden tests didn't run.
- The command from before accepts the wrong programs of 1 and shows the mistakes of 2 and 3.
- **Not confirmed yet:** everything else. To run: `mosaic_syntax` (`golden`), `mosaic_check` (`golden`), `mosaic_fuzz` (`facts` and the mistakes), `mosaic_interp` (`library`).
- Two sections of `golden/mistakes.txt` have no expected lines yet, so `golden` fails until a run writes them: "an annotation that has no comma, or something else" and "annotations in front of what they can't be about". The other new expected lines are written by hand.

## Questions

- `ys[0..<2] = [1, 2]` for an `int[3]` keeps the count and is refused. Is that meant?
- Warnings whose code is also that of an error, such as `naming.case`, can't be allowed with `@allow`. Is that meant?
- `forall x in xs { bump(&n) > 0 }` changes a local of the code around it and is accepted. Should it be?

## For others

Found and not corrected:

- 4.3, 4.4, 4.5, 4.8, 4.9, 4.10 and 4.11 of chapter 4 stay in `open.txt`: wrong programs still pass.
- `forall (k, v) in m { v > 0 }`: the message says that only names in UpperCamelCase take children, and the likely fix writes `M`.
- `held...=count` needs two rounds of `mosaic fix`.
- `int[-1]`, `int[2, 3]`, `[int; 3]` and `Array<int, 3>` have only general messages of the syntax, and `enum Level = uint8 {` says only that `{` is expected.
- `hash.sha256("abc")` doesn't mention `.to_bytes()`, and `hash.md5(b)` has no hint.
- `expect exists x in xs where x > 1 { x > 9 }` counts the items that `where` leaves out: "none of the 3 items fits".

With 1, the random programs of `facts` also use the ways `same_expression`, `conditions`, `ends_of_loops` and `own_index`. If one of them still finds a wrong value, its program belongs back into `open.txt`.
