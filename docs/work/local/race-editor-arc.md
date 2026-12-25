# The checker shares with `Arc` instead of `Rc`
Status: working
Updated: 2026-12-25 13:25 UTC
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

`Try` on GitHub for `mosaic_check` and `mosaic_lsp`: see below when it is done.

## Questions

None.

## For others

Nothing.
