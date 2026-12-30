# `drawing_board` in the web build and in the prover
Status: ready
Updated: 2026-12-30 01:40 UTC
Paths: `crates/mosaic_js/src/css/when.rs`, `crates/mosaic_solver/src/near.rs`, `crates/mosaic_solver/src/formula.rs`, `crates/mosaic_solver/src/engine/{encode,integer,mod}.rs`, `crates/mosaic_prove/src/{prove,replay,states}`

By the eighth machine. **The solver is changed, for `solver-review`:** `near.rs`, `formula.rs`, `engine/encode.rs`, `engine/integer.rs` and `engine/mod.rs`. They do the same steps in the same order and give the same answers.

## In short

| | before | now |
| --- | --- | --- |
| `mosaic build --target web --develop` of `ports/drawing_board` | 115 s | 1.5 s |
| the same as a release | 2.2 to 2.4 s | 1.5 to 2.4 s |
| the prover on `PointerMenu`, instructions of the whole test program | 108.0 billion | 33.7 billion |
| the prover on `PointerMenu`, time that the test prints | 8.9 s | 3.7 s |
| the prover on `Panel` of `commander`, instructions | 16.2 billion | 5.7 billion |
| the prover on `Panel`, time that the test prints | 2.3 s | 0.46 s |

*Before* is `local/joined` at ba6d53fa5. Intel Xeon w5-2465X, Linux, processor time of one thread; for the web of a release build of the command, for the prover of the test program as `cargo test` builds it. The clock varies by up to a factor of two between runs, so instructions, counted with callgrind, are the better measure. The times of the prover are from three pairs with nothing else of ours running, which differed by less than 3 %, but for one of `Panel` with 0.54 s. The release for the web didn't change: it is the clock.

In time, `PointerMenu` is 2.4 times as fast, not 3.2. On GitHub it took 22.7 s; that wasn't measured again. The same ratio would give between 9 and 10 s there, under the limit of 20.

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
- `mosaic_prove`: runs of examples (`Replay`) share what the tokens of each theme are. Before, every run worked out all tokens of a theme and looked through the whole program for themes again. This was the cause for `Panel` in `commander`, which has nothing to do with loops: 2.3 to 0.46 s.

**Why it is as sound as before**

- The solver takes the same facts in the same order, writes the same clauses in the same order, and counts the same steps, so it stops at the same places with the same answers.
- What is kept can't become old. Variables are only added, and a definition never changes. The lists for facts are cut together with the facts in `pop`. The form of a comparison belongs to the comparison, which doesn't change, and isn't part of its `==` or its hash.
- Each proof is still checked by `verify` in the same cases as before, on the facts themselves and not on what is kept. That code is unchanged.
- What tokens are in a theme depends only on the program, and `Prover` kept it for its own machines already.

**The smaller example of the ninth machine** (`Commands`, nested filtered lists with `longest_word` in each row) takes half the time, with the same messages: 1.25 to 0.62 s with 9 parts, 2.66 to 1.28 s with 12, 5.98 to 2.92 s with 18, one run each. So the general cause costs less, but it grows as before.

**Not faster.** Components whose time goes elsewhere stay as they are: `SwipeRow` 4.1 and 3.9 s, `Table<Bill>` 3.9 and 3.8 s, means of three pairs.

**Not done.** The candidates themselves: leaving out the second round with 5,000 facts would save the most, but it did prove four of them, so messages could change.

## How it was tested

- **Web, bytes:** all of `examples/`, with `ports` and `apps`, all programs in `crates/mosaic_js/tests`, and the project with 100 components, `--develop` and release: 164 builds with the same bytes, words and exit codes as with the command of 30edb22fd. 120 of them write something.
- **Web, random programs:** 770 comparisons with that command: 749 the same, 19 refused by both in the same way, none different. The other two, `w5101` and `w5141` as a release, take more than 50 s with both.
- **Prover, messages:** all messages for all 1,214 components of `examples/` and the library, before and now: no difference. The comparison finds one changed letter.
- **Tests:** `mosaic_solver` and `mosaic_prove` (with `--features check`, and with the test of the library and that of the examples, on one thread) and `mosaic_js`, with golden, `growth.rs` and those in Chromium: all green. Those that are marked as ignored didn't run. The tests of `mosaic_js` and `mosaic_solver` ran before the last change, which is only in `mosaic_prove`; those of `mosaic_prove` ran after it.
- `cargo check --workspace --tests`: no error. `cargo clippy --no-deps --all-targets -- -D warnings` for the three crates: no remark about the code. `cargo fmt` for them: see *For others*.

Not run: the tests of other crates, macOS, Windows, and the Whole run on GitHub.

## What is left

- **77 % of the work for `PointerMenu` is still writing the same facts down for a new engine for each question.** An engine that stays between the questions of a loop would save most of it. It would count other steps, so some answers at the limits could change: a task for `solver-review`, not for this branch.
- `w5101` and `w5141` have another cause than the one repaired here. It wasn't looked for.
- There is a test that counts steps for the web, but none for the prover. The limit of 20 s in `tests/library.rs` is the only guard there.

## For others

- `crates/mosaic_js/tests/library.rs` isn't formatted in `local/joined` (since 2a36546fe), so `cargo fmt --all --check` fails there. It wasn't touched here.
- `cargo clippy -- -D warnings` stops at `ItemKind` in `crates/mosaic_syntax/src/ast.rs` ("large size difference between variants") in `local/joined`. The ninth machine has allowed it in its branch.
- Cargo says that `mosaic_prove` doesn't use its dependency `mosaic_check` (`Cargo.toml`, line 17).
