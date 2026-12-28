# The small prelude

Status: working
Updated: 2026-12-28 14:32 UTC
Paths: crates/mosaic_check, crates/mosaic_ir, crates/mosaic_tools/src/{diff,docs,fix,stage}, crates/mosaic_lsp/src, crates/mosaic_fuzz/src, places that read themes and services by name in mosaic_js, mosaic_c, mosaic_interp and mosaic_prove, docs/work/small-prelude.md

By the ninth machine, for [small-prelude.md](../small-prelude.md). `origin/prelude-base` is merged on top of `local/both-next`. The state `c65b4bfdb` compiled on GitHub at the first attempt and is in `local/both-next`. **What came after it isn't compiled yet**: `mosaic docs std`, the import in `mosaic bind`, `Plain` hidden without the variable, `style.literal` and `needs_base`.

## Done

- **Step 0b:** the checker writes `Program.usual` and `Service.is_library`. The backends, the interpreter, the prover and the stage read these and no names. So an own `theme Base` or `service router` isn't taken for that of the library.
- **Step 0c:** `mosaic diff` shows up to three errors of the older version, and says "nothing was compared" in place of "nothing behaves differently".
- **Step 1:** one table for all modules, `crates/mosaic_check/src/library.rs`, with 26 public modules and `std.prelude`. The modules that needed an import since the plan are in it: `cli`, `compression`, `csv`, `hash`, `paths`, `tasks` and `binary`. Tests list the 58 and the 14 names, and check that each export has one home.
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

- The expected messages of `cases/std_modules.txt` and `cases/offered_names.txt`, which need `UPDATE=1`.
- Step 2: `theme.contrast_used`, which waits for step 3. In a package that has a token of its own beside one of `Base`, code of a theme that does extend `Base` gets the own one too.
- The template `bare`, and the one for a library without a design. As long as every file knows `Base`, `style.literal` warns of their `pad: 24px`, so they come with step 3. Their texts are in 9.4 of the plan; the other templates have their imports in `local/prelude-moved`.
- The editor has no tests with the variable, since its sessions have no way to set it.

## Other than in the plan

- 26 modules in place of 20, and 27 with `std.prelude`, for the names that came later.
- Without the variable, four things aren't as before: `import std.ui.{…}` works; `import std.ui.Button` gets another message; the program has the theme `Plain` more, which nothing names; and in a file with a plain comment at its top, the editor can put an import at another line.
- Without the variable the usual dark theme stays `BaseDark`. With it, it is the dark form of `Plain`.
- `Base` still has all its tokens and doesn't extend `Plain`. `File` in `markdown.mos` keeps its name, and `std.markdown` calls it `Document`. Both change with step 3.
- `theme.contrast_used` waits for step 3: its example in `codes` and its random mistake are checked without the variable, where it can't come up.

## The moved programs, `local/prelude-moved`

They were moved with `tools/imports.py` and the command of `c65b4bfdb`, and are right with and without the variable. An import of a name that is known anyway gives no warning without the variable, so nothing had to be decided there.

| Moved | Checked |
|---|---|
| Examples, ports, site, playground, screens of the skills: MOVED1 | Each says the same as before, in both modes |
| Programs in the guide, the skills, the tutorials and the design documents | `docs/guide/check.py` and `skills/check.py` in both modes. Pieces in the design documents that name things which don't exist keep these mistakes |
| `.mos` files, templates and golden cases under `crates` | MOVED2 |

What the moves showed, and what was corrected in the checker:

- `style.literal` warned in a file that imports nothing.
- Only the first theme of a package was told to extend `Base`. Four themes were silent beside one that does, and would have lost their hue.
- `import std.ui.{Base}` counted as unused without the variable where a theme extends `Base` without saying so (`ports/orca`).
- A file `markdown.mos` that imports `markdown` meant the library. It gets the fix now.

Not moved:

- Programs in strings of Rust. `tools/imports.py` can do it, but only a run of all tests shows which of them name positions.
- Sentences that say "the library needs no import", in `skills/mosaic/references/language.md`, `crates/mosaic_tools/src/docs/language.md` and the guide. They are true until step 3, and 9.3 and 12 of the plan have the new ones.
- The specification.

## What steps 3 and 4 need

1. Everything green without the variable, then with it.
2. The moves with `tools/imports.py`, then `mosaic fmt`.
3. In `std`: `struct Document`, `theme Base: Plain` without the 8 tokens, a private plan in `regex.mos` and no `Codable` for `Regex` (also in the list in `mosaic_bind/src/names.rs`).
4. An error for a dependency called `std`. The code is in `origin/prelude-base`, `mosaic_package`.
5. Out go `FORMER`, `RENAMED`, `INSIDE`, `reach`, `names/former.rs`, each `is_strict()` and `has_small_prelude()`, the variable and `tools/imports.py`. Then `UPDATE=1`, and every message read.
6. Step 4 compares with a binary from before the switch, so one has to be kept.

## How it was tested

**Without the variable** (`mosaic check --json` and `mosaic test --json` of every package and single file in the repository, and `mosaic docs` with 49 questions):

| Compared | Result |
|---|---|
| `17a9a3c14` with `both-next` before it | 444 of 444 the same in both; the web builds of 5 examples too |
| `c65b4bfdb` with `beff86c41` | 444 of 451 the same in both. The other 7 use what came in between, `Ratio.of`, `Key.types`, `key e { … }` and an event that `on open` passes on, so the older command refuses them |
| `mosaic docs` | The same but for `Plain`, which was in the list of tokens. It is hidden now |

**With the variable:** see `local/prelude-moved`.

**To run:**

1. `cargo check --workspace --all-targets`
2. `cargo test -p mosaic_check --lib library`, `--test stacks`, `--test themes`, `--test certain`
3. `UPDATE=1 cargo test -p mosaic_check --test golden`. Only the two files named above may change.
4. `cargo test -p mosaic_ir -p mosaic_js -p mosaic_c -p mosaic_interp -p mosaic_prove -p mosaic_tools -p mosaic_lsp -p mosaic_fuzz`. Generated code must be the same as before.
5. The same with `MOSAIC_PRELUDE=small`, to see what is left. Many tests will fail there, since their programs have no imports yet.

## Questions

- None that stops the work.

## For others

- Whoever makes a `Service` or a program with themes by hand sets `is_library` and `usual`.
- New names of the library need a home: `every_export_has_one_home` says which one lacks it.
