# `drawing_board` in the web build and in the prover
Status: working
Updated: 2026-12-30 01:03 UTC
Paths: `crates/mosaic_js/src/css/when.rs`, `crates/mosaic_solver/src/near.rs`, `crates/mosaic_solver/src/formula.rs`, `crates/mosaic_solver/src/engine/{encode,integer,mod}.rs`, `crates/mosaic_prove/src/{prove,replay,states}`

By the eighth machine. **The solver is changed, for `solver-review`:** `near.rs`, `formula.rs`, `engine/encode.rs`, `engine/integer.rs` and `engine/mod.rs`. They do the same steps in the same order and give the same answers.

## In short

| | before | now |
| --- | --- | --- |
| `mosaic build --target web --develop` of `ports/drawing_board` | 115 s | 1.5 to 2.2 s |
| the same as a release | 2.2 to 2.4 s | 2.3 to 2.4 s |
| the prover on `PointerMenu`, instructions of the whole test program | 108.0 billion | 33.7 billion |
| the prover on `PointerMenu`, time that the test prints | 9.0 s | 3.7 s |
@PANEL@

*Before* is `local/joined` at ba6d53fa5. Intel Xeon w5-2465X, Linux, processor time of one thread; for the web of a release build of the command, for the prover of the test program as `cargo test` builds it. The clock varies by up to a factor of two between runs, so instructions, counted with callgrind, are the better measure. The 22.7 s on GitHub weren't measured again: with 3.2 times fewer instructions, about 7 s are to be expected there, but that is computed.

## The web build

**Cause.** `css/when.rs` asks whether conditions can hold together by trying ways through their alternatives. It didn't run out of steps in any of 2.16 million searches. But the longest one took 15.5 s: 150 conditions about one view with one alternative each, and after each new term all the others were compared again from the start. The table of 20,000 answers was too small for this program, and nine of ten questions were repeats.

**Now**

- Each condition knows what it is about (window, parent, a container, a switch, …), as a set of bits. After a new term only alternatives that share a subject with it are looked at again. Terms about different things can't contradict each other.
- When a condition is added to a list that has a known way, it is tried on that way first. If it fits, the answer is yes. If not, the full search runs as before. Only ways that were found without giving up are used.

So a short cut only says yes where the full search does too. The order of the search and its limits are the same.

**Test.** `the_work_grows_with_the_alternatives` in `css/when/tests.rs` counts comparisons: with 28 alternatives 2,200, with 120 37,022. With the old search it fails, with 9,074 and 605,602.

## The prover

**Cause.** 209 questions to the solver took 7.0 of 8.4 s. A loop that carries a value asks for each candidate of what stays true in it (`any_round`, `keep_preserved`), for each row. 72 of the candidates have no proof, and for each of them the solver took 5,000 facts. Solving them was 0.2 % of all instructions. Nearly everything else was finding those facts and writing them down for the engine: 43 % alone was collecting the variables of the same facts again for each question.

**Now**

- `near.rs` keeps the variables of each fact and of each definition. 108.0 to 53.5 billion instructions.
- `formula.rs` and `engine/encode.rs`: a comparison keeps its form with whole numbers, and clauses are written into lists that are used again. 53.5 to 33.7 billion.
- `mosaic_prove`: runs of examples (`Replay`) share what the tokens of each theme are. Before, every run worked out all tokens of a theme and looked through the whole program for themes again. This was the cause for `Panel` in `commander`, which has nothing to do with loops: @PANELTEXT@

**Why it is as sound as before**

- The solver takes the same facts in the same order, writes the same clauses in the same order, and counts the same steps, so it stops at the same places with the same answers.
- What is kept can't become old. Variables are only added, and a definition never changes. The lists for facts are cut together with the facts in `pop`. The form of a comparison belongs to the comparison, which doesn't change, and isn't part of its `==` or its hash.
- Each proof is still checked by `verify` in the same cases as before, on the facts themselves and not on what is kept. That code is unchanged.
- What tokens are in a theme depends only on the program, and `Prover` kept it for its own machines already.

**Not done.** The candidates themselves: leaving out the second round with 5,000 facts would save the most, but it did prove four of them, so messages could change.

## How it was tested

- **Web, bytes:** @BYTES@
- **Web, random programs:** @RANDOM@
- **Prover, messages:** all messages for all 1,214 components of `examples/` and the library, before and now: @MESSAGES@ The comparison finds one changed letter.
- **Tests:** @TESTS@

Not run: the tests of other crates, macOS, Windows, and the Whole run on GitHub.

## What is left

@LEFT@

## For others

- `crates/mosaic_js/tests/library.rs` isn't formatted in `local/joined` (since 2a36546fe), so `cargo fmt --all --check` fails there. It wasn't touched here.
