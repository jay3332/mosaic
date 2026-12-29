# The switch to the small prelude

Status: repaired after the first run of tests; the second one waits in the queue
Updated: 2026-12-29 16:49 UTC
Paths: `crates/mosaic_check/src/{names,imports,private,tokens,candidates}.rs`, `crates/mosaic_check/src/{library,themes,codes}`, `crates/mosaic_package`, `crates/mosaic_bind/src/write.rs`, `std`, `spec/src/chapters/{07,08,10,20}-*.typ`, `docs/guide`, `docs/design`, `site`, `skills`, `editors/agents`, and the programs of all tests

By the ninth machine. Step 3 of `docs/work/small-prelude.md`: a file without imports knows the 59 names of the prelude (58 of the plan and `TextPart`) and nothing else, for everybody and without a variable.

## Done

- **The table of former names is gone**, with `names/former.rs`, `reach`, `is_strict()`, `has_small_prelude()`, the variable and `tools/imports.py`.
- **Messages for a missing import** say the name, the module and the certain fix, as before. New: a function of the library that is used as a value (`let y = clamp`) gets the module too, with a fix that is only likely, since it can also be a variable that is missing. A name that was known in another block isn't offered as an import.
- **`std`**: `struct Document`, `theme Base: Plain` without the eight tokens, a private `plan` in `regex.mos`, no `Codable` for `Regex`.
- **`theme.contrast_used`** warns about colors of the library that are hard to read on the ground of a theme (`themes/asked.rs`).
- **A dependency called `std`** is refused in the manifest and by `mosaic add`.
- **`import.unused`** leaves files alone that can't be read, so that `mosaic fix` takes no import away that the mistake hides. It says nothing about `Base` in a file with an error or with a value that is written out: `accent` alone or `13px` is mended by a token, and the fix needs the import.
- **Messages about private members** name the module or "the standard library", and no file of it.
- **`mosaic bind`** writes `import std.binary.{Bytes}` where it makes the declarations. Before, only the command did, so what `mosaic_bind` gives by itself wasn't a whole program.
- **The first page of the site** shows its program with the import, and finds `theme Orchard: Base` again.
- **Texts**: chapter 7 of the specification has the tables of the prelude and the modules, the order in which names are looked up and what an import does; then the guide, tutorials, skills, design documents and `mosaic docs language`.
- **Programs** in tests, examples, documents, templates and golden files import what they use.

## Expected texts that change

`UPDATE=1` has to write them anew. For `tests/cases/*.txt` of `mosaic_check` each difference was read, by running the programs with the command:

| Files | What is different |
|---|---|
| `names`, `library`, `operators`, `trait_types`, `waiting`, `std_modules` | Modules are called `std.…` in messages. A missing import is a certain fix where it was a likely one. A wrong path below `std` is answered with where the name is, or with the list of modules. Groups of tokens hide no name of the program any more, `image` can name a function, and a module can't be called `std` |
| `vectors` | `float2` to `float4` come from `std.num`, so a program can have these names itself. The expected text is empty now |
| `files`, `themes` | An app without a theme has `Plain`, and not `Base`. New imports go below the ones that are there |
| `habits`, `style` | `motion.quick` stands behind the tokens of `Plain`. Of two tokens that are equally near to a value, that of `Plain` is offered. Fixes bring their import |
| `gestures_more`, `kernels`, `keys`, `languages`, `members`, `state`, `templates`, `tests` | Fixes bring their import, and only templates that are imported are listed |
| `state`, `services` | `needs.unused` keeps quiet about a component with a mistake |
| `bare` | New: `theme.contrast_used` |
| `apps`, `calls`, `components`, `consts`, `texts`, `private` | Places that moved, `Document` for `File`, `the module `a`` |

`certain.txt` and the 25 files of cases that the first run wrote were read before they were taken. `calls` has one warning less: a lambda in code with an error isn't warned about.

Only tests can make the rest: `lowered.txt`, whose programs have their imports now, and generated C and JavaScript (`Plain` instead of `Base` where an app names no theme).

## New names since then

| Name | Module |
|---|---|
| `Leaving` | `std.app` |
| `DateRange` | `std.time` |
| `Pull` | `std.input` |
| `UnsavedChanges` | `std.ui` |

## How it was tested

**With the command of Tool 52440789466** (`059fb58ab`), which is older than the repairs below and the last two merges of `both-next`:

- `mosaic check` and `mosaic test` pass for all packages and single examples of that state. `drawing_board` lacked an import, which it has now.
- `mosaic test` passes for the files in `crates/mosaic_interp/tests/library` but `private_user.mos`, which needs its second file.
- The programs that came with the last merges were checked with it as well. It doesn't know `UnsavedChanges`, so the programs with that (chapter 12 of the guide, the preview, the gallery) wait for a newer command.

**Try 52463478368** (`5d907f4b5`): everything compiles, `clippy` and the format are fine, and all tests of `mosaic_bind` and `mosaic_package` pass. In `mosaic_check` and `mosaic_lsp` 33 tests failed. Repaired since, and not run yet:

- `Color.rgb(…)` becomes `rgb(…)` together with its import, and so does a color that stood in quotes.
- An editor shows the colors of tokens again, offers `Button` and `TextField` among the usual views and `TestClock` in tests, lists an imported name once, and puts the word that is typed first.
- The language server takes `Base` for a project without an app, and `Plain` for an app without a theme.
- Tests that expected `Base` around an app without a theme, or whose programs lacked an import.

**Not run:** the tests of all other crates.

**To run:**

1. `mosaic_check`, `mosaic_lsp`, `mosaic_bind`, `mosaic_interp` with `update=true`: waits in the queue
2. `mosaic_js`, `mosaic_c` with `update=true`: generated code
3. `mosaic_tools`, `mosaic_cli` with `update=true`: `docs`, `new`, `why`, `diff`
4. `mosaic_prove`, `mosaic_play`, `mosaic_fuzz` with the rules about mistakes, `mosaic_syntax`, `mosaic_ir`
5. The model in `spec/model`, the playground, the editors, `mosaic_mcp`, and the site with its pictures

## Questions

None that stops the work.

## For others

- A test that makes a program from pieces can ask `mosaic_check::imports_for(code)` for the imports.
- In a package with a token of its own beside one of `Base`, code of a theme that extends `Base` gets the own one too.
- `docs/work/local/seeing-2/{samples,two}` fail `check` now. They are notes about the past.
- The texts in `editors/*/test/fixtures` are for highlighting and aren't whole programs.
- Step 4 can use the command of Tool 52361448073 (`both-next`) as the one from before.
