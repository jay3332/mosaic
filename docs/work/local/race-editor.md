# The server for editors, faster and smaller than Slint's
Status: working
Updated: 2026-12-25 15:55 UTC
Paths: this report; `crates/mosaic_check`, `crates/mosaic_lsp`, `Look` and the index; small places in `mosaic_base`, `mosaic_syntax`, `mosaic_ir`, `mosaic_preview`

Branch: `local/race-editor`. The section `race` of [`graphics-card.md`](../graphics-card.md), for editors: problems after a key, completion, renaming and memory with 100 and 1,000 components. This is the first of two parts, and right by itself: the steps that every check gains from. The second one, `local/race-editor-2`, shows what is wrong in the changed file before everything else is checked.

## What I chose

Nothing about the program is kept from one check to the next. The names and types of `std/` are the same for every program, so they are made once for the process, and each check begins with a copy of them. Then a look at one file takes about as long as the file is large, not as the library is. The server shows what is wrong in the file that somebody changes from such a look, and everything else from a check of the whole package behind it. That last sentence is the second part.

Why not results by file or by component, kept until something changes: the numbers of functions, types and definitions in them change with almost every key (one more lambda moves those of 847 of 1,194 components), and everybody who writes a rule would have to say what it depends on. Whoever forgets it gets old messages, and no compiler says so. The other way has nothing that can be old.

## For whoever works in the checker

1. The library is declared first and by itself, then the files of the program: `Checker::declare` runs twice. So a loop in it over names or types goes over what is new, with `added!(self.table)`. One that goes over everything says things about the library twice, and `tests/kept.rs` finds it.
2. A new table in `Checker` has to be `Clone`. The compiler says so.
3. Nothing about the library may depend on the program, and nothing is kept outside of `Checker`: no `static` with ids of types, functions or definitions.
4. `tests/kept.rs` changes packages at random and compares every check with one that takes nothing from what is kept (`Look::is_anew`): messages, fixes, their order, the index and the whole program, field by field and without `..`, so that a new field has to be added there too. When it fails, it says how to repeat the run: `RUN=12 cargo test -p mosaic_check --test kept`.

## Done

| | |
| --- | --- |
| `Rc` is `Arc` in the checker | Handed in alone as `local/race-editor-arc`, joined |
| The server checks at once | It waited 25 ms after each change. Of the library it checks only the code that the program uses, as `mosaic run` does |
| Less time in three passes | Endless views, rows and pictures, and the order of the index |
| The names and types of the library are made once | `shared.rs`. Every check begins with a copy: also those of `mosaic run`, `mosaic check` and the playground, which only gain with their second check |
| Less memory in the server | It keeps no code of finished checks, no tokens of the library and nothing old beside a new check, and gives memory back when nothing has happened for 300 ms |
| A mistake of the shared branch | A drawing without `paint` in an app that is only for some targets ended the checker ("index out of bounds" in `apps/reach.rs`). The test with random changes found it. There is a case for it in `platform.txt` |

Middle values of three rounds, in ms and MB, on 6 threads of a Xeon w5-2465X, with `node measure.mjs <folder> editor --rounds 3` of `race/bench/large` on `local/race`. "Before" is the shared branch of 11:25 UTC, "now" is `f9805975a`: what came later in this branch is tests, the mistake above and the shared branch. Slint 1.19.1 was measured together with "now", "before" two hours earlier in the same way. Measured under limits, times vary.

| 100 components | Before | Now | Slint |
| --- | --- | --- | --- |
| Opened to the first definition | 43.5 | 40.8 | 73.6 |
| Opened to all mistakes of the project | 123 | 86.6 | 68.4 |
| To a definition | 0.48 | 0.41 | 0.40 |
| A key to its problem, in a component at the end | 99.4 | 34.8 | 1.75 |
| A key until the problem is gone, there | 97.6 | 34.5 | 2.33 |
| A key to its problem, in the one that others use | 101 | 38 | 9.38 |
| A key until the problem is gone, there | 91.6 | 51.6 | 9.96 |
| A key to its problem, in a file that uses the changed one | 98.1 | 41.9 | 8.29 |
| A key until the problem is gone, there | 94.9 | 34.2 | 10.3 |
| Completion after a dot | 8.05 | 4.28 | 2.89 |
| Renaming a property (28 files) | 27.5 | 17.6 | 2.13 |
| Memory | 86.6 | 45.2 | 34.1 |

| 1,000 components | Before | Now | Slint |
| --- | --- | --- | --- |
| Opened to the first definition | 67.5 | 60.1 | 302 |
| Opened to all mistakes of the project | 313 | 219 | 285 |
| To a definition | 0.65 | 0.58 | 0.47 |
| A key to its problem, in a component at the end | 241 | 152 | 2.69 |
| A key until the problem is gone, there | 261 | 162 | 2.57 |
| A key to its problem, in the one that others use | 233 | 147 | 83.5 |
| A key until the problem is gone, there | 253 | 142 | 139 |
| A key to its problem, in a file that uses the changed one | 252 | 172 | 106 |
| A key until the problem is gone, there | 258 | 152 | 127 |
| Completion after a dot | 9.48 | 5.67 | 13.5 |
| Renaming a property (375 files) | 195 | 185 | 21.3 |
| Memory | 234 | 108 | 130 |

## How it was tested

- `tests/kept.rs`: packages of this repository (`std/` by itself, examples, apps and small ones), changed at random: letters, lines, items, renamed, moved, taken back, files added and removed. `ROUNDS=200` in each run of the tests, more by hand. A run of 6,000 changes at GitHub (`Try` 51803994050) found the mistake of the shared branch above and nothing else.
- The same test with a mistake made on purpose, one at a time, each in a run of its own: a changed library isn't noticed (found in run 1, change 1), a place in the library isn't noticed (run 8, change 3), the notes for languages are forgotten (run 1, before the first change), texts are kept for the process by the ids of types (run 1, before the first change).

## Questions

None.

## For others

- `workflow` files can't be pushed with every login: "refusing to allow an OAuth App to create or update workflow `.github/workflows/tool.yml` without `workflow` scope". This branch changes none.
- The span of `access.no_label` ends at the first `_` of a name (`comps/rules/labels.rs`).
