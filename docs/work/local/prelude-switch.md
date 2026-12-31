# The switch to the small prelude

Status: ready for `local/all-next`, with `all-next` at `8f481b16b`. Before `main`, `mosaic_gpu` with Mesa, all of `mosaic_cranelift` and `mosaic_check` once more
Updated: 2026-12-30 21:57 UTC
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

They are written anew. For `tests/cases/*.txt` of `mosaic_check` each difference was read, by running the programs with the command:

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
| `UnsavedChanges`, `AmountField`, `CodeField`, `PullToRefresh`, `control_taps`, `FocusInside`, `Pinch`, `Pinched`, `Zoom`, `Zoomable` | `std.ui` |
| `arrivals`, `FileType`, `NotAwake`, `Scheduled` | `std.app` |
| `Pixels`, `ImageError` | `std.style` |
| `File` | `std.files`; that of `std.markdown` is called `Document` |
| `Body`, `ServerEvent`, `Transfer` | `std.http` |
| `Rest` | `std.json` |
| `Socket`, `SocketError`, `socket` | `std.sockets` |
| `TestSocket`, `TestHttp`, `TestFiles`, `PlannedMessage` | `std.test` |
| `TextRange` | `std.input` |
| `Model`, `ModelPart`, `ModelData`, `ModelError` | `std.scene3d` |
| `MenuBar`, `BarMenu` | `std.ui` |
| `gamepad`, `Pad`, `PadButton`, `PadKind`, `PadPress`, `PadProblem`, `PadReading` | `std.gamepad` |
| `haptics`, `Tap` | `std.haptics` |
| `location`, `Place`, `Precision`, `LocationError` | `std.location` |
| `secrets`, `SecretError` | `std.secrets` |
| `speech`, `SpeechError` | `std.speech` |
| `MessageAnswer` | `std.app` |
| `TextChange` | `std.input` |
| `TestGamepad`, `Rumble`, `TestHaptics`, `TestLocation`, `TestSecrets`, `TestSpeech`, `OpenMessage` | `std.test` |
| `Media`, `Video`, `PlayerBar`, `CameraView`, `Snapshot`, `Cue`, `Playing`, `Replay`, the services `sounds`, `player`, `microphone`, `camera` and `cues`, and their errors | `std.media` |
| `TestSounds`, `TestPlayer`, `TestMicrophone`, `TestCamera` | `std.test` |
| `AppWindow` | `std.app` |
| `CardPad` | `std.ui` |
| `Line` | `std.scene3d` |
| `Scene3D`, `Camera`, `Mesh`, `Group`, `Light`, `Pin`, `Material`, `Shape` and the seven others of `scene3d` | `std.scene3d` |

None of them joins the prelude or the services behind words. `subscribe` and `upload` belong to the service `http` and need no import. `arrivals` is a service that comes after that list was closed, so `consume arrivals` needs its import, as `toasts` does. The same goes for `gamepad`, `haptics`, `location`, `secrets` and `speech`. `imports_for` knows a service by its place behind `consume` or in `needs { … }`, because `location` is often a variable.

`CoveringWindow`, `WindowCover`, `window_covers` and `still_picture` are only for the library, and stand in files that have things for programs as well. So the table `INSIDE` in `library.rs` names them.

`tap_for` gives the tap of a control and is only for the library. It stands in `core/haptics_controls.mos`, a part of `std.haptics` that no program can import, as `core/cli_options.mos` is one of `std.cli`.

No names, although they came with `six-together`: `text_scale` is a setting of an app, `edition` one of the manifest, `closes_others` a property, and the menus and the keys of tables belong to views that are there already.

## How it was tested

**With the command of Tool 52597385857** (`fb5534d37`, before the switch, with `MOSAIC_PRELUDE=small`), after taking in `both-next` at `a76601bd2`:

- `mosaic check` and `mosaic test` pass for all 34 packages and 18 single examples, for the files in `crates/mosaic_interp/tests/library` but `private_user.mos`, which needs its second file, and for the programs of the guide (105), the tutorials (17) and the skills (38). `mosaic fmt --check` and `spec/check_grammar.py` find nothing.
- No program in a file lacks an import, but four texts for highlighting in `editors`. No import is unused in the packages, examples and library tests.
- Of the 1,750 cases of `mosaic_check`, 1,726 give what is expected. None of the 24 others lacks an import.
- This command has the library and the messages from before the switch. What the switch changes in them needs a build of this branch.

**With a command of `three-together`** (`a0a02e020`, before the switch, with `MOSAIC_PRELUDE=small`), after taking in `three-together` at `5958b8571`: the 34 packages, the 18 examples, the tutorials and the skills pass. So do the tests of the library but `private_user.mos` and `opened.mos`, and the guide but two programs in chapter 12. `opened.mos` and those two import `arrivals` and `FileType` from `std.app`, which only a build of this branch knows. The Rust code that changed with it hasn't been compiled. The comparison of the cases of `mosaic_check` with this command isn't finished. So far most differences come from the age of the command, and seven notes with the settings of an app were old in `three-together`, where they are repaired since. One text has to change with the switch: `Shape` in `names.txt` is in `std.scene3d` too, so its import from `limits` is only a likely fix. The joined tests of sockets (`tests/library/sockets/rules.mos`) pass when they are put together as `joined.rs` does it.

**Try 52463478368** (`5d907f4b5`): everything compiles, `clippy` and the format are fine, and all tests of `mosaic_bind` and `mosaic_package` pass. In `mosaic_check` and `mosaic_lsp` 33 tests failed. In the next run 31 of them pass, and `themes_extend_each_other` and `views_get_containers_and_lose_them` fail again.

**Try 52597257806** (`bff8cc875`, with `update=true`): `clippy` and the format are fine, and all tests of `mosaic_check` and `mosaic_bind` pass. In `mosaic_interp` five failed, in `mosaic_lsp` two. Repaired since, and not run yet:

- The editor knew no color that is made with `rgb(…)` in a theme: `Plain` stands in the file with the declaration of `rgb`, which hid the one that the editor works out itself.
- The six others are the tests' own: one expected `Base` around a program without an app, one looked for a word that is in an import now, one had an import of its own file, and three make their program by hand, where `Base` isn't there.

The run wrote four expected texts, which were read: five fixes bring the import of `rgb` or `oklch`, and `lowered.txt` loses three lines with imports that stood among the expected ones.

**With the command of this branch** (Tool 52709794125, `390982413`, without any variable):

- `mosaic check` and `mosaic test` pass for the 34 packages, the 19 examples and the files in `crates/mosaic_interp/tests/library`, but `private_user.mos`, which needs its second file. Some of them have warnings.
- The programs of the guide (128), the tutorials (17) and the skills (38) have no problems. `mosaic fmt --check` and `spec/check_grammar.py` find nothing. A second run of the script finds no import that is missing.
- All 1,811 cases of `mosaic_check` were compared. Two files have to change with the switch: `names` (`Shape` is in `std.scene3d` too, so its import from `limits` is only likely, and the lists of modules have the five new ones) and `std_modules` (`File` is in `std.files` now, so `import std.markdown.{File}` is sent there). Two more cases in `files` differ only because the comparison names its files in another way.

**With the command of Tool 52783182077** (`56e351962`, with `all-next` at `cc402cfa2`): `check` and `test` pass for the same packages, examples and files, with `private_user.mos` as the only exception, and so do the programs of the guide (132), the tutorials (17) and the skills (38) and `spec/check_grammar.py`. `fmt --check` found `std/ui/overlays.mos`, which is formatted since. Then `six-together` came in at `48714cafe`, which needed no import and has no new name.

**With the command of Tool 52808666891** (`377a3a3a1`, with `all-next` at `9bc950ce7`): the packages, examples and library tests pass but `private_user.mos`, and so do the programs of the guide (136), the tutorials (17) and the skills (38).

**The groups of tests**, with `update=true`:

| Crates | Run | State | Result |
|---|---|---|---|
| `mosaic_tools`, `mosaic_cli` | 52829157853 | `629e0c3e7` | Passes, no expected text changes |
| `mosaic_prove`, `mosaic_check`, `mosaic_interp`, `mosaic_lsp` | 52834615917 | `74c0a418a` | Passes, no expected text changes |
| `mosaic_js`, `mosaic_fuzz` with `js` and `c` | 52836417998 | `f11b1ebd9` | Passes, no expected text changes; the page tests of `run.mjs` too |
| `mosaic_c` | 52839719812 | `fa451f20c` | Passes, no expected text changes |
| `mosaic_mcp` | 52840695995 | `fa451f20c` | Passes |
| `mosaic_bind`, `mosaic_package`, `mosaic_play`, `mosaic_preview`, `mosaic_shader`, `mosaic_spirv` | 52832653999 | `0ec77d054` | Pass |
| `mosaic_gpu` | 52832653999 | `0ec77d054` | Eight tests are red with SwiftShader, which Try has without Mesa's driver. `docs/work/stopped.md` names two of them. For the six others the cause isn't shown |
| `mosaic_cranelift`, `mosaic_low`, without `functions_of`, `tests_of` and `programs_of` | 52845053734 | `fa451f20c` | One failure, `small::stops`, which `all-next` has too and has repaired since |

**Not run:** the six long tests of `mosaic_cranelift`. With them GitHub lost the machine (52832742850). Also not run after `f11b1ebd9`: the unit tests of `imports_for` in `mosaic_check`. Another machine runs these and `mosaic_gpu` with Mesa before the switch goes to `main`. A *Whole* wasn't started.

### Suggestions of the language server

`the_next_word_is_offered_after_its_first_letter` leaves out names that somebody invents, and now also those after `service` and those of the cases of an enum. No guess can be right there: the name is new, as in `service HttpAssistant for assistant` and `enum Who { case me }`. Nothing was offered at these places before either: the commands of `17b856c1d` (without the switch) and `377a3a3a1` (with it) both answer `service Clok`, `service clo`, `export service H` and `enum Who { case m }` with an empty list. Where a name that exists is meant, both offer it: `clock` after `service Mine for clo`, and the case after `match e { case a`, which the test still counts. The test only met these places now because the imports of `chat.mos` moved the words that it picks.

After `let clock = T` in a test, `TestClock` may be the fifth suggestion; it had to be one of the first four before.

## Questions

None that stops the work.

## For others

**A branch that was made before the switch** gets its imports from `~/mosaic-work/tmp/sweep/branch.sh`. What changes in a program is on one page in `docs/work/local/small-prelude-page.md`.

1. Commit everything, and start the script in the worktree of the branch. Without an argument it takes in the newest `local/six-together`; another commit can be given.
2. It settles the conflicts that are only about imports, lists of names in `use` and expected texts. If others are left, it names them with their lines and ends with the code 2. Put them right, `git add` them, and start it again. In `crates/mosaic_check/src/library.rs` the side of the switch is right, and new files and names go into its tables `MODULES` and `ELSEWHERE`.
3. It adds what the branch's own programs lack: in packages and files, blocks of documents and comments, strings in Rust, and cases of the checker. It makes two commits and pushes nothing.
4. It ends with a list of what a person has to look at, each kind with a line that says what to do. The list is also in the file that it names. Read the second commit too: a name that two modules have can get the wrong one.
5. Then a Tool, and the tests of the branch with `update=true`.

It asks a command for what is missing, and that is the one that the file `command` beside it names, with its commit. A newer one can be given with `MOSAIC=<command> BUILT_FROM=<commit>`. If the command is older than the library of the branch, the list has "OTHER MISTAKES", which aren't about imports. Tried in a copy, without pushing and without a build, on the state with `all-next`:

| Branch | What was left for a person |
|---|---|
| `site-packages` | Nothing |
| `sign-in` | Nothing; three programs use what only the branch's own command knows |
| `bench-once` | Nothing; 20 files of `bench/large/shared` are checked without the ones beside them, so their own imports are listed |
| `web-parts-1`, `database` (on the state before) | Nothing but places to look at |
| `large-text`, `seven-together` (on the state before) | Conflicts in 2 and 5 files, and then nothing but places to look at |
| `small-tooltips` | Conflicts in 3 files, not settled |

`git merge-tree` also finds conflicts in `first-screen`, `high-contrast`, `forced-colors`, `fast-audit` and `page-scenes`. In `high-contrast` one is a decision: `look.high_contrast` stands in `Base` there, while `look.dark` is in `Plain` now. On another machine the folder `sweep` has to be copied, and it needs `small.sh`, `dup-methods.py` and `dup-known.txt` from `~/mosaic-work/bin`, and `env.sh`.

- A test that makes a program from pieces can ask `mosaic_check::imports_for(code)` for the imports.
- In a package with a token of its own beside one of `Base`, code of a theme that extends `Base` gets the own one too.
- `docs/work/local/seeing-2/{samples,two}` fail `check` now. They are notes about the past.
- The texts in `editors/*/test/fixtures` are for highlighting and aren't whole programs.
- Step 4 can use the command of Tool 52361448073 (`both-next`) as the one from before.
