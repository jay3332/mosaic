# The small prelude

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: crates/mosaic_check, crates/mosaic_ir, crates/mosaic_tools/src/{diff,docs,fix,stage}, crates/mosaic_lsp/src, crates/mosaic_fuzz/src, places that read themes and services by name in mosaic_js, mosaic_c, mosaic_interp and mosaic_prove, docs/work/small-prelude.md

By the ninth machine, for [small-prelude.md](../small-prelude.md). `origin/prelude-base` is merged on top of `local/both-next`. The state `c65b4bfdb` compiled on GitHub at the first attempt, and `ac98714b2` ran through the tests of `mosaic_check` (Try 52325964366). What they showed is corrected. **Not compiled yet**: that `Plain` is left out of programs.

## Done

- **Step 0b:** the checker writes `Program.usual` and `Service.is_library`. The backends, the interpreter, the prover and the stage read these and no names. So an own `theme Base` or `service router` isn't taken for that of the library.
- **Step 0c:** `mosaic diff` shows up to three errors of the older version, and says "nothing was compared" in place of "nothing behaves differently".
- **Step 1:** one table for all modules, `crates/mosaic_check/src/library.rs`, with 28 public modules and `std.prelude`. The modules that needed an import since the plan are in it: `cli`, `compression`, `csv`, `hash`, `paths`, `tasks`, `binary`, `feed` and `facts`. Tests list the 58 and the 14 names, and check that each export has one home.
- **Step 2, only with `MOSAIC_PRELUDE=small`:**
  - A template is found beside its component. For `a.b`, the nearest `a` with a member `b` counts, and own names come before groups of tokens.
  - `style.literal` doesn't name tokens of `Base` in a package with a look of its own.
  - A theme without `Base` can have a token with the name and another type than one of `Base`. The program has both, as `space.md` and `kit/space.md`.
  - Every fix gets the imports for what it writes, in one place: `fix_imports.rs`.
  - Editor: modules after `import std.`, names of the library with their import, templates after `use` too, "Add all missing imports", and in hover the module of a name.
  - `mosaic docs` says how a name is reached. `mosaic docs std` lists the modules, and `mosaic docs std.ui` what is in one.
  - `mosaic bind` writes `import std.binary.{Bytes}` if it writes `Bytes`. Random programs get their imports.
- New cases: `own_names.txt`, `template_home.txt`, `bare.txt`.

## Missing

- Step 2: `theme.contrast_used`, which waits for step 3. In a package that has a token of its own beside one of `Base`, code of a theme that does extend `Base` gets the own one too.
- The template `bare`, and the one for a library without a design. As long as every file knows `Base`, `style.literal` warns of their `pad: 24px`, so they come with step 3. Their texts are in 9.4 of the plan; the other templates have their imports in `local/prelude-moved`.
- The editor has no tests with the variable, since its sessions have no way to set it.

## Other than in the plan

- 28 modules in place of 20, and 29 with `std.prelude`, for the names that came later.
- Without the variable, three things aren't as before: `import std.ui.{…}` works; `import std.ui.Button` gets another message; and in a file with a plain comment at its top, the editor can put an import at another line.
- `Plain` is in no program without the variable. With it, `mono` takes it out of an app that doesn't name it, unless the program has tests.
- Without the variable the usual dark theme stays `BaseDark`. With it, it is the dark form of `Plain`.
- `Base` still has all its tokens and doesn't extend `Plain`. `File` in `markdown.mos` keeps its name, and `std.markdown` calls it `Document`. Both change with step 3.
- `theme.contrast_used` waits for step 3: its example in `codes` and its random mistake are checked without the variable, where it can't come up.

## The moved programs, `local/prelude-moved`

Moved with `tools/imports.py`, 942 files at `1a19fcba9`, on top of `4d88b6f02`. What came into `local/both-next` later has to be moved too. They are meant to be right with and without the variable. An import of a name that is known anyway gives no warning without it, so nothing had to be decided there.

| Moved | Files | Checked |
|---|---|---|
| Examples, ports, site, playground | 460 | 42 packages and single files of `examples` and `site` say the same as before, in both modes. The rest was compared the same way with an older command |
| Programs in the guide, the skills, the tutorials, the design documents and the READMEs | 78 | `docs/guide/check.py` and `skills/check.py` in both modes: every name is known. Three chapters aren't formatted, and weren't before |
| Specification with its model, and examples in the comments of `std` | 56 | `spec/check_grammar.py`. The scenarios of the model haven't been run |
| `.mos` files, templates and golden cases under `crates` | 244 | 497 golden cases against before. Without the variable, all the same. With it, three differ on purpose: no `style.literal` without tokens of `Base`, no `needs.unused` in a component with an error, and another module in a message |
| Programs in strings of Rust | 101 | 479 programs: the same as before without the variable. With it, 14 say something else, 7 of them because `style.literal` is silent without tokens of `Base` |

No test in Rust has run on that branch, since nothing can be compiled here. Expect failures where a test names a place in the library or in an example, or the last lines of a program, and generated files that need `UPDATE=1`.

What the moves showed, and what was corrected in the checker:

- `style.literal` warned in a file that imports nothing.
- Only the first theme of a package was told to extend `Base`. Four themes were silent beside one that does, and would have lost their hue.
- `import std.ui.{Base}` counted as unused without the variable where a theme extends `Base` without saying so (`ports/orca`).
- A file `markdown.mos` that imports `markdown` meant the library. It gets the fix now.
- `import std.num.{float2}` was refused, although the built-in vectors have their home there.
- A theme that extends `Base` and is meant for the dark was taken for one that says itself that it is dark, because `Base` extended nothing there. So it got no dark form and no `theme.not_dark`.
- Tokens in `explore … across` and in themes didn't count as uses of an import, so `import std.ui.{Base}` counted as unused.
- A name that is visible anyway got an import in the fixes.

### Left to move

- 233 strings of Rust with `{{`, which `format!` still changes. `tools/imports.py` leaves them alone, and how many of them need an import hasn't been counted. Most are in `mosaic_check` (83), `mosaic_fuzz` (34), `mosaic_c` (24), `mosaic_js` (16) and `mosaic_interp` (15).
- `crates/mosaic_check/src/library` and `crates/mosaic_fuzz/src`, which are about the names themselves, and `cases/names.txt`, which tests the old paths.
- The template `bare`, and the one for a library without a design. They wait for step 3.
- Sentences that say "the library needs no import", in `skills/mosaic/references/language.md`, `crates/mosaic_tools/src/docs/language.md` and the guide. They are true until step 3, and 9.3 and 12 of the plan have the new ones. The same goes for the sentences about the prelude in the specification.
- Pieces in design documents and in the grammar chapters that name things which don't exist. They keep these mistakes.

## What steps 3 and 4 need

1. Everything green without the variable, then with it.
2. The moves with `tools/imports.py`, then `mosaic fmt`.
3. In `std`: `struct Document`, `theme Base: Plain` without the 8 tokens, a private plan in `regex.mos` and no `Codable` for `Regex` (also in the list in `mosaic_bind/src/names.rs`).
4. An error for a dependency called `std`. The code is in `origin/prelude-base`, `mosaic_package`.
5. Out go `FORMER`, `RENAMED`, `INSIDE`, `reach`, `names/former.rs`, each `is_strict()` and `has_small_prelude()`, the variable and `tools/imports.py`. Then `UPDATE=1`, and every message read.
6. Step 4 compares with a binary from before the switch, so one has to be kept.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

**Without the variable** (`mosaic check --json` and `mosaic test --json` of every package and single file in the repository, and `mosaic docs` with 49 questions):

| Compared | Result |
|---|---|
| `17a9a3c14` with `both-next` before it | 444 of 444 the same in both; the web builds of 5 examples too |
| `c65b4bfdb` with `beff86c41` | 444 of 451 the same in both. The other 7 use what came in between, `Ratio.of`, `Key.types`, `key e { … }` and an event that `on open` passes on, so the older command refuses them |
| `mosaic docs` | The same but for `Plain`, which was in the list of tokens. It is hidden now |

Nothing newer than `c65b4bfdb` has been compared in this way.

**With the variable:** see `local/prelude-moved`.

**To run:**

1. `cargo check --workspace --all-targets`
2. `cargo test -p mosaic_check --lib library`, `--test stacks`, `--test themes`, `--test certain`
3. `cargo test -p mosaic_check --test golden`. No file may change.
4. `cargo test -p mosaic_ir -p mosaic_js -p mosaic_c -p mosaic_interp -p mosaic_prove -p mosaic_tools -p mosaic_lsp -p mosaic_fuzz`. Generated code must be the same as before.
5. The same with `MOSAIC_PRELUDE=small`, to see what is left. Many tests will fail there, since their programs have no imports yet.

## Questions

- None that stops the work.

## For others

- Whoever makes a `Service` or a program with themes by hand sets `is_library` and `usual`.
- New names of the library need a home: `every_export_has_one_home` says which one lacks it.
