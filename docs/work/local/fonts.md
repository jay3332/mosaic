# `fonts`: a package brings its own fonts

Status: working
Updated: 2026-12-25 16:23 UTC
Paths: `crates/mosaic_font` (new), `mosaic_tools/src/fonts*`, what shows fonts in the interpreter and `mosaic run` (`mosaic_preview`), on pages (`mosaic_js`) and in native programs (`mosaic_c`, `mosaic_rt`), the rule `asset.font` in `mosaic_check`, and this

The families in the folder `fonts` beside `mosaic.toml` are there in the interpreter, in `mosaic run`, on pages and in native programs.

## The interface

**What carries fonts.** `mosaic_font` is a new crate for tools; no program that Mosaic makes has anything of it.

| | |
| --- | --- |
| `files(package)`, `is_font(path)` | The files in `fonts`, up to four folders deep, sorted. Nothing is read |
| `families(file)` | The names in one file, for the checker |
| `read(package, known) -> (Vec<FontFile>, Vec<Problem>)` | All of them. `Known` remembers what is the same as before, by size and time |
| `FontFile` | `place`, `name` (the path below `fonts`), `data` (plain, WOFF2 is unpacked already), `faces`, `rights` (what `OS/2` says about embedding and leaving out letters), `license` |
| `FaceInfo` (of `mosaic_text`, which has read it before too) | `families`, `weight` from and to, `italic`, `can_slant`, `width`, `optical`, `index` in a collection |
| `smaller(font, Keep { letters, hints }) -> Option<Vec<u8>>` | A font with fewer letters. `None`: take the whole one |
| `to_woff2(font)` | For pages |
| `Letters` | A set of characters: `add`, `add_all`, `extend`, `add_set`, `keep_only`, `ranges` for `unicode-range`, and `Letters::of_font` |
| `Problem` | `message` with the name of the file, and a `hint` that says what to do |

`mosaic_tools::fonts::Fonts::of(&workspace)` gives the fonts of a *program*: a list of `Font { package, file, face }`, the program's own first, then those of its dependencies in their order. If two packages have a family with the same name, only that of the first is there, all of it. `register(&mut FontDb)` adds them to a scene, `family(name)` finds them as `FontDb` does, `licenses()` gives each text once with its families, and `problems` is what can't be used. It can be called again and again: files that are the same aren't read twice in a process. A single file without `mosaic.toml` has no fonts.

**Who reads the folder, and when.** `Fonts::of`, when a program is shown or built, and nobody else. Loading and checking a package don't read fonts.

**How a change is seen.** `Workspace::watched` has the folder, and `Watcher::for_sources` counts files with fonts. `workspace.refresh()` says `false` then, as for a picture: `mosaic_preview::source` starts the program again already, and `run/page` has to do so when one of the files that changed `is_font`.

**A problem with a file** is a warning in `mosaic run`, `test` and `render`, which go on without this font, and ends `mosaic build` (`Failure::tool(problem.message).hint(problem.hint)`), because nobody would see it later. If a font says that it must not be given away (`rights.embed`), `mosaic build` says so in a note.

**How fonts get there:**

| Where | Today | With fonts |
| --- | --- | --- |
| Interpreter: `test`, `render`, `tree`, `try` | `Options::fonts` of the runtime, which is `FontDb::bundled` | `Fonts::bundled`, in which the program's own come before those of Mosaic |
| `mosaic run`, window | `Around::fonts` in `mosaic_preview/src/window.rs`, `FontDb::system` for each window | `Loaded` brings `Fonts` through the channel (it is `Send`), the window makes its `FontDb` with them, and `Preview::set_fonts` changes them |
| `mosaic run`, terminal; terminal programs | `FontDb::cells` | Nothing: a terminal has one font |
| `mosaic run --target web`, `mosaic build` for pages | `build::page` gives files; pictures are in `assets/` under their names | `Fonts` goes into `mosaic_js::Options` as plain descriptions (family, weight, italic, address, ranges), and files come beside, named by content |
| Native programs, phones | `new_scene` in `mosaic_rt/src/front/mod.rs` makes the `FontDb`; pictures are files beside the program | The data is a part of the program (see c) |
| Library for C | `mosaic_rt/src/embed.rs`, the same `new_scene` | The same as native |
| Playground, preview of the editor | `mosaic_play/src/show.rs`: Inter and JetBrains Mono, sources are texts | The host gives font data beside the sources: a function of the module with bytes, which calls `mosaic_font::read_data`. WOFF2 adds the decoder of Brotli (its dictionary alone has 120 kB) to a module that everybody loads, so the page unpacks: VS Code can read the folder in Node and hand over plain data |

**Which letters can be shown** (`mosaic_tools/src/fonts/letters.rs`, engineer b builds it, c uses it; until it is there, `None`):
`fn letters(program: &Program, translations: …) -> Option<Letters>` over the IR after `mono` and `opt`, for the whole program and not for each font. `None` is "not known", and the whole font goes along. It goes through everything that is a `string` or a `char` and takes the union:

- A constant, also one in a template, a translation, a token, the title of a window: its characters.
- What the library makes: `mosaic_locale` has a closed set for each language of the program (digits, signs, names of months and days, units). `upper` and `lower` add both forms of everything. Signs that the runtime adds: the ellipsis, the hyphen, the dot of `.password`. `smaller` itself adds what shaping needs: spaces, accents, parts of letters.
- Everything else is not known: a field for text, `http`, files, the clipboard, arguments, addresses, `extern`, `from_code`, a `string` from a service. **The list names what is known, and an intrinsic or a node that nobody has put into it counts as not known.** So something new in the library makes a font larger and never wrong. A test goes through all names in `mosaic_ir::intrinsics` and says which is in which list.

The same walk answers which *families* are used: those whose name is in a constant of the program, or all if a family is computed. The others stay out of a build, with a note.

**Rule `asset.font`** (a). `mosaic_check::package::Loader` gets a field `families: Option<fn(&Path) -> Option<Vec<String>>>`, which `mosaic_tools` sets (`mosaic_font::families`), and the loader puts the *paths* of the fonts of each package into the `Project` (`mosaic_font::files`, or the same few lines, since `mosaic_check` doesn't depend on `mosaic_font`). The rule looks at constants in `Font(family: …)` of themes. Only when one is neither of the four names, it asks for the names in the files, once for each file. Without files, the answer is there without reading. A file that can't be read makes the rule silent, because the family could be in it.

**Who has which files:**

| | Files |
| --- | --- |
| **a** interpreter | `mosaic_check` (rule, loader, project), `mosaic_tools/src/{stage,test,run/system}`, `mosaic_preview`, `mosaic_play`, `editors/vscode`, `mosaic_cli/src/commands/{run,render,test}.rs` |
| **b** pages | `mosaic_tools/src/build/web.rs`, `mosaic_tools/src/run/page`, `mosaic_tools/src/fonts/letters.rs`, `mosaic_js`, `site/` |
| **c** native | `mosaic_tools/src/build/{native,library,parts,about,mod}.rs`, `mosaic_c`, `mosaic_rt`, `mosaic_bundle` |
| all | `mosaic_font` and `mosaic_tools/src/fonts.rs` only get additions, in commits of their own, pushed at once |

**For b.** `hints: false` is right for all but Windows, where browsers follow the instructions of a font; measure what they cost in Inter and decide. Take the file of the package as it is if it is WOFF2 already and nothing is left out. If the letters aren't known, cut the font into ranges (Latin with signs, more Latin, Greek, Cyrillic, the rest) only if a file of more than about 40 kB gets smaller for a text in Latin; each range is one call of `smaller`. `assets/fonts/<name>-<hash>.woff2` is what `docs/design/web.md` says. The licenses go into `licenses.txt` beside the page, which native programs have too.

**For c.** Proposal: `void mos_add_font(const uint8_t *data, size_t size)` in `mosaic_rt`, which keeps the pointer (`FontData::from_static`); `new_scene` registers what is there. Only a program with fonts calls it, before anything else in `main`, so the linker leaves it out of all others and `mos_app` stays as it is. The data is a C file or an object with `.incbin` that `Whole::extra` takes. It adds a name to the header, so `MOS_INTERFACE` goes up by one. `mosaic_abi` and `mosaic_ir` stay as they are.

