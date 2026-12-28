# The small prelude

Status: working
Updated: 2026-12-28 14:32 UTC
Paths: crates/mosaic_check, crates/mosaic_ir, crates/mosaic_tools/src/{diff,docs,fix,stage}, crates/mosaic_lsp/src, crates/mosaic_fuzz/src, places that read themes and services by name in mosaic_js, mosaic_c, mosaic_interp and mosaic_prove, docs/work/small-prelude.md

By the ninth machine, for [small-prelude.md](../small-prelude.md). `origin/prelude-base` is merged on top of `local/both-next`. **No Rust of this state was compiled, and no test was run.**

## Done

- **Step 0b:** the checker writes `Program.usual` and `Service.is_library`. The backends, the interpreter, the prover and the stage read these and no names. So an own `theme Base` or `service router` isn't taken for that of the library.
- **Step 0c:** `mosaic diff` shows up to three errors of the older version, and says "nothing was compared" in place of "nothing behaves differently".
- **Step 1:** one table for all modules, `crates/mosaic_check/src/library.rs`, with 26 public modules and `std.prelude`. The modules that needed an import since the plan are in it: `cli`, `compression`, `csv`, `hash`, `paths`, `tasks` and `binary`. Tests list the 58 and the 14 names, and check that each export has one home.
- **Step 2, only with `MOSAIC_PRELUDE=small`:**
  - A template is found beside its component. For `a.b`, the nearest `a` with a member `b` counts, and own names come before groups of tokens.
  - `style.literal` doesn't name tokens of `Base` in a package with a look of its own.
  - Fixes for names of other languages write their import too.
  - Editor: modules after `import std.`, names of the library with their import, "Add all missing imports", and in hover the module of a name.
  - `mosaic docs` says how a name is reached, and random programs get their imports.
- New cases: `own_names.txt`, `template_home.txt`, `bare.txt`.

## Missing

- The expected messages of `cases/std_modules.txt` and `cases/offered_names.txt`. They were never written, so `golden` has to fail there. By reading, that is the test that failed on the branch.
- Step 2: `theme.contrast_used`; a token of one's own with the name and another type than one of `Base`; the completion behind `use`, which offers `Outline` without its import; fixes in other places than `names.rs`; `mosaic docs std`; the template `bare` and imports in the other templates of `mosaic new`; `import std.binary.{Bytes}` in what `mosaic bind` writes.
- Moving examples, site, texts and the specification: `tools/imports.py` needs a command that was built from this state.

## Other than in the plan

- 26 modules in place of 20, and 27 with `std.prelude`, for the names that came later.
- Without the variable, four things aren't as before: `import std.ui.{…}` works; `import std.ui.Button` gets another message; `Plain` is a theme more, so numbers of themes behind it can move; and in a file with a plain comment at its top, the editor can put an import at another line.
- Without the variable the usual dark theme stays `BaseDark`. With it, it is the dark form of `Plain`.
- `Base` still has all its tokens and doesn't extend `Plain`. `File` in `markdown.mos` keeps its name, and `std.markdown` calls it `Document`. Both change with step 3.
- `theme.contrast_used` waits for step 3: its example in `codes` and its random mistake are checked without the variable, where it can't come up.

## What steps 3 and 4 need

1. Everything green without the variable, then with it.
2. The moves with `tools/imports.py`, then `mosaic fmt`.
3. In `std`: `struct Document`, `theme Base: Plain` without the 8 tokens, a private plan in `regex.mos` and no `Codable` for `Regex` (also in the list in `mosaic_bind/src/names.rs`).
4. An error for a dependency called `std`. The code is in `origin/prelude-base`, `mosaic_package`.
5. Out go `FORMER`, `RENAMED`, `INSIDE`, `reach`, `names/former.rs`, each `is_strict()` and `has_small_prelude()`, the variable and `tools/imports.py`. Then `UPDATE=1`, and every message read.
6. Step 4 compares with a binary from before the switch, so one has to be kept.

## How it was tested

`rustfmt` reads all changed files, and no type got two methods with one name. A script over the tables found one home for each export. The new cases went through a finished command of before, without their imports from `std.ui`: what it said is explained by today's rules, or was corrected. It doesn't know the new rules.

**Where the Rust may not compile:** `body/names.rs` (`has_member`), `body/members.rs` (`module_or_group`), `templates.rs`, `names.rs` (`imports_of`), `imports.rs` and `imports/public.rs` in `mosaic_check`; `completion/{imports,values,mod}.rs` and `actions.rs` in `mosaic_lsp`; `fix.rs` and `docs/show.rs` in `mosaic_tools`; every `Service { … }` made by hand, which has a new field.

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
