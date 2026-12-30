# Corrections for chapters 7 and 8, second part: names, needs and bounds of implementations, and the smallest app
Status: ready
Updated: 2026-12-25 16:07 UTC
Paths: `crates/mosaic_check/src/{names,types,finish,declarations,primitives,checker,used}.rs`, `src/body`, `src/apps/app.rs`, `src/language`, `src/comps/services.rs`, `tests`, `crates/mosaic_interp/tests/library.rs`, chapters 4, 7, 10 and 15 of the specification, `docs/design/language.md`, and this report

It stands on `local/attack-7-8-fixes`, and `local/attack-7-8-fixes-3` and `-4` stand on it.

## Done

| Finding | What was wrong | Now |
| --- | --- | --- |
| 5-6.1 | A fix wrote `$self.half` into a text, which is `self` and then the letters `.half`. The next check found nothing | Every fix that puts something in front of or behind a name knows whether the name stands directly behind a `$`, and writes `${self.half}` there. This is done at one place, after all fixes are made |
| 2-3.1 | A file that ends after `layout 名` ended the compiler, and so did some other ends of a file | The end of a block is asked for with one function, which knows that the `}` can be missing. A test ends five programs after each of their letters |
| 7-8.2 | A translation whose form depends on a `float` stopped the program, because the functions of the library that the rules call were left out as unused | They count as used if the program has a file for a language |
| 7-8.11 | An app with a route and no window passed the check and didn't start | The window that is added for it says that it uses the router |
| 7-8.5 | In the code of a service, a name found what an implementation had besides. Another type there, and the program stopped | Code that an implementation takes over sees the members of the service, and then its module |
| 7-8.15 | `dark`, `direction`, `window` and the like hid constants and imports of the module in a component, but not in a function | They come after the names of the module and before the prelude. The names of the library that a module of the program declares too are its own |
| 7-8.33 | A group of tokens such as `space` hid a constant of the module in a service, which has no tokens | Only code that can have tokens looks among their groups |
| 7-8.7, 7-8.35 (traits) | An implementation of a trait could ask for a service or a bound that the trait doesn't name. The program passed the check and stopped, or ran a function with a type that lacks what it needs | `trait.missing_function`, with what is missing or too much |
| 11.18 | `arrange` and `draw` with other parameters or another result were accepted as members like any other, and the program stopped | `layout.function` and `draw.function` hold them against what they have to be |
| 5-6.37 | The note for a trait without functions was "it has ; other members …" | "it has no functions; other members …" |

Sentences without a change in the code: 9-10.34 (which names win over groups of tokens), 7-8.40 (who can read `dark` and the like) and 7-8.45 (which holes have a number). `docs/design/language.md` has the order of names for functions and services too.

Cases, each failed before: ten in `names.txt`, `strings.txt`, `services.txt`, `traits.txt`, `drawing.txt` and `files.txt`, "a_file_can_end_after_any_letter" in `random.rs`, and "an_app_with_routes_and_no_window" and "forms_that_depend_on_a_real_number" in `mosaic_interp/tests/library.rs`.

`body/stmt.rs` belongs to `attack`. One expression there is replaced by a call, because it was one of those that ended the compiler.

## How it was tested

**On GitHub**, `Try` for `mosaic_check`, `mosaic_interp`, `mosaic_lsp` and `mosaic_tools` at `72713da79` (run 51809678428). `cargo fmt --check` and clippy with `-D warnings` have nothing to say. The same tests fail as for the first branch, and for the reasons given in its report: three cases of `golden`, `certain` with "name.not_a_value: write `…`", `large` with `components_with_two_ways_to_the_next`, and two tests of `mosaic_tools`. All others pass, `random` too.

**The programs of the findings**, with the `mosaic` of `local/attack-7-8-fixes-3` (`bcff2d7c2`), which has these corrections, beside that of `dd9724077`. The fix writes `${self.half}`, and the next message says that a function has no text, which is the mistake there. The app with a route shows its page, the German text shows "1 Stern", the service shows "module", and `5 5` stands where `false 5` stood. The others give the messages of the table.

**Speed** of `mosaic check` with the same two commands, least and middle of 7 rounds in milliseconds of processor time. Measured under limits, times vary. Nothing got slower beyond the noise.

| Program | Before | After |
| --- | --- | --- |
| `sqlime` | 146.7, 148.1 | 143.1, 147.2 |
| `orca` | 127.4, 130.7 | 123.8, 128.0 |
| `mail` | 84.9, 93.2 | 89.4, 92.3 |
| `hello.mos` | 51.5, 53.5 | 52.4, 53.4 |

Not tried: this branch with the shared branch `f71a7a58f`, which came after its last run. The third branch takes it in.

## Questions
None.

## For others
- **Report of the first branch**: it says that this branch corrects `random`, round 88 (`language/reached.rs`). It doesn't. The correction and its case stand on `local/pages-2` (`5ecdbca86`), so I left it there.
