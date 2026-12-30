# What a table costs a page

Status: ready
Updated: 2026-12-30 06:46 UTC
Paths: `std/ui/lists.mos`, `std/core/collections.mos`, `crates/mosaic_ir/src/opt*`, `crates/mosaic_js/src/code/in_step.rs`, `crates/mosaic_js/src/first/`, `crates/mosaic_js/runtime/src/scroll.js`, `crates/mosaic_tools/src/build/spare.rs`, `crates/mosaic_interp/src/runtime.rs`, `docs/design/cores.md` (section 12)

A page pays only for what its tables use. **Nothing here was compiled.** The sizes marked "by hand" come from an older command with this `lists.mos`, in which the constants that the compiler should find were written by hand. They show what is possible, not what was built.

## Done

**Sizes** of `app.js`, compressed with `gzip -9`. "Before" is the command and library without the keys in tables, "with keys" has them.

| Page | Before | With keys | Now, by hand |
| --- | --- | --- | --- |
| constant table of texts | 9.2 kB | 13.0 kB | no script (5.0 kB if the sideways `Scroll` still asked for one) |
| rows from a `state` | 15.2 kB | 18.3 kB | 8.2 kB, and 5.5 kB if the list is known to be short or with `lazy: false` |
| a column that sorts | 15.4 kB | 18.4 kB | 11.6 kB, and 9.1 kB in the same cases |
| 10,000 rows | 15.2 kB | 18.3 kB | 8.2 kB |
| rows that can be pressed | 15.5 kB | 18.2 kB | 14.6 kB, without the saving for `position` below |

For comparison: a page with a list, a button and no `Table` has 4.8 kB. In the second to fourth row, 0.8 kB of the saving is an estimate: the code of the new runtime function was put into the finished script in place of the old one.

**Where the bytes were**

- *Keys and focus* (`is_one_stop`), *sorting*, *controls in cells* and *choosing* are each behind a value that is constant for a table without them. `ManyRows` is only made for tables that are one stop for the keyboard; others use a lazy `Column`.
- *Titles and rows that scroll sideways together* had a `ScrollPosition` between them, with all that leads to an end or to a view. If a state does nothing else, `inStep` moves one with the other: 2 kB less, 0.8 kB compressed, for every table that can be long.
- What is left for rows in sight is about 2.6 kB compressed. It was 3.4 kB.

**The compiler** knows more, for all programs:

- how long a list can get (`opt/counts.rs`): constants, states that only get such lists, properties over all uses, `take`, `slice`, `filter` and others. `rows.count > 200` is `false` if that can't be;
- constant fields of structs with functions in them, such as `TableColumn.order`, and `List.any` over them;
- cells that are always the same, watches and mounts that do nothing, and events that nobody hears.

**No script for a constant table.** A `Scroll` that only goes sideways no longer asks for a script. Chrome and Firefox let the keyboard get to such a view. Safari doesn't, so there it needs a finger, a wheel or a trackpad if nothing else on the page has a script.

**The rule for long tables**

- Without a word, a table makes only the rows in sight as soon as there are more than 200, as before. A false guess the other way would freeze the page.
- The part is left out if the compiler knows that there are never more, or with `lazy: false`.
- With `lazy: false` and more than 200 rows, `mosaic run` and tests say so, once for each table. A finished program has nothing of this.
- `mosaic build --explain-size` has a part "What could be left out": the tables, what `lazy: false` would save, and when to write it. The number is measured by building the script a second time.

**React**, from the published packages as `jsdelivr` and `esm.sh` serve them, minified, `gzip -9`. Nothing was installed.

| Package | Compressed |
| --- | --- |
| `react` 19.3.1, `react-dom` 19.3.1 with its client, `scheduler` 0.28.0 | 71.6 kB |
| `@tanstack/react-table` 9.3.8, plain | 11.2 kB |
| the same with sorting | 13.3 kB |
| the same with sorting and choosing rows | 16.0 kB |
| `@tanstack/react-virtual` 3.15.5 | 13.7 kB |

So a table that sorts and shows 10,000 rows starts at about 98.6 kB there, before the program itself, its styles, and keys in the table. Ours is the whole script of the page.

## How it was tested

- `lists.mos` and the tests of the keys in tables, as modules of a package, in the interpreter of an older command: 68 tests passed. Three of them are new: a table without anything to do, a long one of that kind, and one with `lazy: false`. In that copy, `advise` was an ordinary function.
- `mosaic fmt` on `lists.mos`, `rustfmt`, and the checks for names and interface numbers.

Untested, because it needs a run:

- all of the Rust and JavaScript, with new tests in `mosaic_ir/tests/opt.rs`, `mosaic_js/tests/left_out.rs`, `mosaic_js/runtime/tests/layer.page.js`, `mosaic_interp/tests/sessions.rs` and `mosaic_cli/tests/program/build.rs`;
- the real sizes. `left_out.rs` only holds that `lazy: false` saves more than 3,000 bytes before compression;
- a table in Safari and Firefox.

## Questions

None. Two choices can be taken back: the sideways `Scroll` without a script in Safari, and the 200 rows.

## For others

- `List.any` is a loop now. `crates/mosaic_c/tests/golden/values.c` and `crates/mosaic_check/tests/cases/optional.txt` may have to be written again.
- This branch has `local/services` and `local/keys-in-tables` in it.
- Still possible: `uncover` needs only the vertical half of `offsetFor`, and `ManyRows` costs about 3.4 kB compressed where rows can have the keyboard.
