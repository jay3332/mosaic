# What was decided on 30 December

Status: working
Updated: 2026-12-30 06:26 UTC
Paths: crates/mosaic_package/src/manifest.rs, crates/mosaic_tools/src/new.rs, std/ui/{dates,fields,lists}.mos, docs/design/tools.md

From `local/services`. Answers to questions 2, 5, 10, 11 and 12 in [for-jay-9.md](for-jay-9.md).

## Done

- **`edition = "2027"` in `mosaic.toml`.** It is read and checked, and `mosaic new` writes it. A package without it has the newest edition. Another one is an error that names those that exist: "there is no edition `2028`". `language = "2027"` says that `language` is for the texts, and offers `edition`. Nothing depends on the value, because there is only one set of rules.
- **`DateRangeField(allowed: …)`**: which days can be the first and the last. A range may go over the others. With `unbroken: true` it can't, as for a room that is booked: after the first press, only days that can be reached can be chosen, by the keyboard too, at most 366. Presets follow the same rules.
- **`SwipeRow(closes_others: true)`**: when a swipe opens it, all other rows that are open close, in the whole program. Without it, several can be open, as before.
- **`TimeField`**: Up opens the hours and minutes, as Down does.
- **Labels beside a long text.** `Button`, `Badge` and `Switch` break in the same way, down to their longest word, and so do `Checkbox`, `RadioGroup`, `MenuButton`, `Link`, `Disclosure` and `CardButton`. `Select`, `DateField` and `NavItem` have one line and end in "…", and `Segments` and `Tabs` scroll. One was wrong: a `Checkbox` got narrower than its words, which then lay over the text beside it (9px in a row of 320px). The same rule stood in a line of a `RadioGroup`. Both are repaired. The guide says how `min_width: .hug` keeps a label in one line ([When space is short](../../guide/07-layout.md#when-space-is-short)).
- **Packages by name for 1.0**: a [design](../../design/tools.md#for-10-a-list-and-packages-from-a-domain-of-mosaic) for a list and packages from a domain of Mosaic, with what the command can do already. The list itself is online, and empty.

## What programs have to change

Nothing. A `Checkbox` or a `RadioGroup` in a very narrow place can be some px wider than before.

## How it was tested

With the command of an earlier build (4fd7c9654): 26 tests in `std/ui/dates`, 50 in `std/ui/lists` and 21 in `std/ui/fields` passed, the new ones among them. `fields` ran as a copy in which the trait `Steppable` has another name, because the library of the command has the same one. The new test for the `Checkbox` fails without the repair. Chapter 7 of the guide passed its check.

**Not run:** nothing in Rust was compiled, so neither the reading of `edition` nor its tests. The three files of the library didn't run in C or as a page. The other chapters and the tutorials weren't checked: the older command doesn't know `edition`, which they have now.

To run: `mosaic_package`, `mosaic_check`, `mosaic_tools`, `mosaic_cli`, `mosaic_mcp`, `mosaic_interp`, `mosaic_js`, `mosaic_c`, `mosaic_rt`, `mosaic_prove` (it proves parts of the library), and the checks of the guide and the tutorials.

## Questions

None. The design names what is open: the name of the domain, who has the keys, and who decides about a name that two people want.
