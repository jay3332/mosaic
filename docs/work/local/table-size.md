# What a table costs a page

Status: ready
Updated: 2026-12-30 06:51 UTC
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

**No script for a constant table.** A `Scroll` that only goes sideways no longer asks for a script. Chrome and Firefox let the keyboard get to such a view, but Safari doesn't, which would fail 2.1.1 of WCAG. So the HTML of a page without a script makes it a stop (`crates/mosaic_js/src/first/stops.rs`):

- It has `tabindex="0"`, `role="group"` and a name: its own `label`, or that of the only thing in it, such as a `Table`. It isn't a `region`, because that is a landmark, and a page with ten tables would have ten more. Its ring is inside, since lists cut off what is outside.
- *Without any name* it is a stop without a role, as Chrome and Firefox make one by themselves. A made-up name such as "Scrolls sideways" would be in the wrong language or say nothing. The guide says to give it a `label`. Nothing in `mosaic check` or `mosaic audit` asks for one yet.
- Where a list, a table or a row is the nearest role around it, it gets no role either, because only their entries may stand in these.
- It is left out only where there is nothing in the `Scroll`, or where it is `hidden` or `inert`. Whether the contents fit depends on the window and the fonts, and the generator has no layout. So a table that fits is a stop, too.
- *With a script* nothing has changed, but there is no stop, also none that comes and goes. `onScrollKey` scrolls what is around the focus or in it. Only if nothing has the focus, it takes the first view of the page that can still move. So in Safari, once a button beside a wide table has the focus, the arrow keys don't get to the table. Chrome and Firefox have their own stop there. See the first question.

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
- the stops for the keyboard, with tests in `first/stops.rs` and `mosaic_js/tests/pages.rs` (HTML without a script, and with one), and in `layer.page.js` for the keys with a script;
- the real sizes. `left_out.rs` only holds that `lazy: false` saves more than 3,000 bytes before compression;
- a table in Safari and Firefox, and what screen readers say about the stops.

## Questions

1. Should the runtime give such a view a stop in Safari, too, as long as it can be scrolled? Then `mosaic audit` could promise 2.1.1 for pages with a script. It needs a look at sizes, so it costs something in every page with a `Scroll`.
2. Should `mosaic check` ask for a `label` at a `Scroll` that only goes sideways and has none? Without that, `mosaic audit` can promise that the keyboard gets to it, but not that it has a name (4.1.2).

## For others

- `List.any` is a loop now. `crates/mosaic_c/tests/golden/values.c` and `crates/mosaic_check/tests/cases/optional.txt` may have to be written again.
- This branch has `local/six-together` in it, up to eee136c86.
- Still possible: `uncover` needs only the vertical half of `offsetFor`, and `ManyRows` costs about 3.4 kB compressed where rows can have the keyboard.
