# The switch to the small prelude

Status: working
Updated: 2026-12-28 00:00 UTC
Paths: `crates/mosaic_check/src/{names,imports,private,tokens,candidates}.rs`, `crates/mosaic_check/src/{library,themes,codes}`, `crates/mosaic_package`, `crates/mosaic_bind/src/write.rs`, `std`, `spec/src/chapters/{07,08,10,20}-*.typ`, `docs/guide`, `docs/design`, `site`, `skills`, `editors/agents`, and the programs of all tests

By the ninth machine. Step 3 of `docs/work/small-prelude.md`: a file without imports knows the 58 names of the prelude and nothing else, for everybody and without a variable.

## Done

- **The table of former names is gone**, with `names/former.rs`, `reach`, `is_strict()`, `has_small_prelude()`, the variable and `tools/imports.py`.
- **Messages for a missing import** say the name, the module and the certain fix, as before. New: a function of the library that is used as a value (`let y = clamp`) gets the module too, with a fix that is only likely, since it can also be a variable that is missing. A name that was known in another block isn't offered as an import.
- **`std`**: `struct Document`, `theme Base: Plain` without the eight tokens, a private `plan` in `regex.mos`, no `Codable` for `Regex`.
- **`theme.contrast_used`** warns about colors of the library that are hard to read on the ground of a theme (`themes/asked.rs`).
- **A dependency called `std`** is refused in the manifest and by `mosaic add`.
- **`import.unused`** leaves files alone that can't be read, so that `mosaic fix` takes no import away that the mistake hides. A token that doesn't exist counts as a use of an import from `std.ui`.
- **Messages about private members** name the module or "the standard library", and no file of it.
- **`mosaic bind`** writes `import std.binary.{Bytes}` where it makes the declarations. Before, only the command did, so what `mosaic_bind` gives by itself wasn't a whole program.
- **The first page of the site** shows its program with the import, and finds `theme Orchard: Base` again.
- **Texts**: chapter 7 of the specification has the tables of the prelude and the modules, the order in which names are looked up and what an import does; then the guide, tutorials, skills, design documents and `mosaic docs language`.
- **Programs** in tests, examples, documents, templates and golden files import what they use.

## Expected texts that change

To write anew with `UPDATE=1`:

