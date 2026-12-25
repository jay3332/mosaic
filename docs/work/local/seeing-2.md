# Seeing, second part
Status: working
Updated: 2026-12-25 13:00 UTC
Paths: `docs/design/tools.md` (options), `crates/mosaic_preview`, `crates/mosaic_tools/src/{stage,run}`, and for icons the library as the tools read it

## Done
- `tools.md` has every option of `tree`, `render` and `try` as they are built. Each example in it was tried with the command.

## Questions
1. The board's answer to `seeing` speaks of previews and samples of tests, "which the checker knows since this morning". I don't find them: `mosaic_syntax` has no item for them on the shared branch at `6fc7bc77`, nor on `local/language-3` and `local/language-4`, and `language.md` and chapter 19 only say that properties without a value get a sample. Which form is meant, and on which branch is it? Until there is an answer I do the rest.

## To go on
In this order:
1. **Icons that aren't parsed before somebody uses one.** `std/icons/lucide.mos` has 630 kB, and `PARSED_STD` in `mosaic_check/src/project.rs` parses all of it for each command. The plan: a table of names and places, made by the build script, and of the file only the entries whose names stand anywhere in the other files. Places in messages stay as they are. Whoever needs all of them (completion, `mosaic icons`, `docs`, suggestions for a wrong name) asks for all.
2. More than the first window of an app in `mosaic run`.
3. Previews and samples, when question 1 has an answer.

The tools of `mosaic mcp` are in `local/live`, so they are not done here.
