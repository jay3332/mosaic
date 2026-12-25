# The checker shares with `Arc` instead of `Rc`
Status: ready
Updated: 2026-12-25 13:45 UTC
Paths: this report; `crates/mosaic_check/src`, one commit made by a script

Branch: `local/race-editor-arc`. A small step for `local/race-editor`, handed in alone because it touches 36 files in which many people work.

## Done

`Rc` is `Arc` everywhere in `crates/mosaic_check/src`, so that what is known about the names and types of `std/` can be made once for a process and shared by its threads. Nothing else changes.

This is the whole change. Whoever has a branch with changes in these files runs it on the own branch before taking in the shared one, and then has no conflicts from it:

```sh
files=$(grep -rlw Rc crates/mosaic_check/src --include='*.rs' | grep -v suggest/types.rs)
sed -i 's/std::rc::Rc\b/std::sync::Arc/g; s/\bRc\b/Arc/g' $files
cargo fmt -p mosaic_check
```

From now on: `Arc` in this crate, also for new things. `Rc` still compiles where something lives only inside of one function; in what `Checker` keeps it won't, once the library is shared.

## How it was tested

With the shared branch of 13:29 UTC (`de9f80a08`) taken in, `Try` on GitHub for `mosaic_check mosaic_lsp` (run 51792488591): all test programs of both pass but one, `cargo fmt --check` and clippy pass. The one that fails is `golden`, with ten cases (`control, alternatives`, `generics, a function with a type that does not exist` and others). The job `Checker` of `Whole` on the shared branch itself (run 51792355986) fails with the same text, word for word, so they don't come from here.

In `crates`, the difference to the shared branch has only lines with `Rc` or `Arc` in them, and `rustfmt` put some `use` lines into a new order.

What it costs in time: not measured alone. It will be part of the numbers in `race-editor.md`.

## Questions

None.

## For others

Nothing.
