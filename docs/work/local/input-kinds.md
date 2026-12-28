# More kinds of input

Status: working
Updated: 2026-12-28 22:10 UTC
Paths: std/core/style.mos, crates/mosaic_abi/src/lib.rs, and the tables of each platform

By the ninth machine: entry 13 in [additions.md](../../design/additions.md#what-is-still-missing).

## Done

- `InputKind` has thirteen more cases: `username`, `given_name`, `family_name`, `organization`, `street`, `city`, `region`, `postal_code`, `country`, `card_name`, `card_number`, `card_expiry`, `card_code`. Browsers get `autocomplete`, phones a keyboard, and iOS its content types. The numbers of the ABI go on behind the old ones.
- On canvas pages (`crates/mosaic_rt/web`), kinds that were there before, such as `email` and `name`, get `autocomplete` too. It was `off`.

## How it was tested

- Not yet.

## Questions

- iOS has content types for the parts of a card since iOS 17 only. A program that names them wouldn't start on older ones, so only the number has one.

## For others

- Android gets the kind of keyboard, but no hints for filling in: these need a structure that describes the fields.
