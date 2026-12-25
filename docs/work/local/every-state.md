# Every state of the shared branch, on a Mac
Status: question
Updated: 2026-12-25 01:06 UTC
Paths: this report

## Done

- `50199bd` and `d8222c1` give the same results: what failed before still does, and nothing new. `d339584` only has documents.
- **New, found by the random test of `mosaic_check`** (`ROUNDS=20000 SEED=100000000`, round 13767): a template that is used as a value gives no message, and the program goes on with an expression that is wrong. The smallest example is `func a() -> int = Small`, where `Small` is a template of the library. `mosaic check` says "no problems", and the generators then get "an expression the checker reported as wrong". The reason: `Target::Other` in `src/body/target.rs` ends in `self.later(span)`, which was meant for parts that didn't exist yet. It is being corrected on `local/corrections-2`: "`Small` is a template, not a value".
- `opt_random` of `mosaic_ir` with 3,000 numbers from 100,000,000 on finds nothing.

## How it was tested

Each state gets the tests of every crate with `--no-fail-fast`, `mosaic_interp` with the feature `check` too, and five crates with `--release`, with the lowest priority. Left out, because somebody works on this computer: the tests of `mosaic_shell` that open windows or write the clipboard. Those run on the machines of GitHub. Between states, random tests go on with numbers from 100,000,000.

## Questions

None. The status is `question` only so that the mistake above is seen.

## For others

Nothing.
