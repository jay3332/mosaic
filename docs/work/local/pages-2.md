# Contents out of files, computed paths, and titles of pages

Status: handed over
Updated: 2026-12-25 20:39 UTC
Paths: `crates/mosaic_check` for `asset` and for what is computed while a program is built, `mosaic_data`, `mosaic_tools`, `mosaic_lsp`, `std/core/{assets,test}.mos`, `std/markdown`, and `page` in `mosaic_js`, `mosaic_c`, `mosaic_interp`

On [the sixth machine](machine-6.md). This is what was left of steps 1, 3 and 7 of [the design](../../design/websites.md#21-in-which-order). It stands on `local/library-4-joined`, which is [`library-4`](library-4.md) with the shared branch of 20:20 (`004da028f`), and has `local/pages-contents`, `local/pages-paths` and `local/pages-files` in it with all that they have: nobody needs those any more, this one is the one to join. The sixth machine is switched off, and the seventh goes on here. Its `local/pages-2-join` has this branch as it was at 20:13 (`a8c0a69ea`). What came after that are the corrections of tests that [`library-4`](library-4.md#with-the-shared-branch-of-2020) lists, and reports.

**Where it stands:** everything under *Done* is finished, compiles, and can be joined. Not finished are the four steps under [*To go on*](#to-go-on). The next thing to do is to read the last run on GitHub, [51844074794](https://github.com/jay3332/mosaic/actions/runs/51844074794), which nobody waited for, and then to join the branch after `local/library-4-joined`.

## Done

**Step 1, contents.**

- `asset.value<T>("menu.toml")` makes a value of a type out of a JSON or TOML file while the program is built. A mistake is shown at its place in the data file, with the call that reads it. A field of type `image` names a picture, which comes with the program.
- `asset.bytes(path)` has the bytes of a file in the program: static data in C, base64 in JavaScript that is read when it is first needed.
- `[assets]` in `mosaic.toml` names folders outside of the package.
- `mosaic dev`, the language server, stages and previews follow all these files. A mistake in a data file belongs to the module that reads it, so the rest of a program still runs.

**Step 1, computed paths.**

- A path may be anything that the checker can work out: `asset("birds/${name}.jpg")` in a `for` over a constant list, in a function that is called with constants, or in a constant. All files that it can be come with the program, and a missing one is shown with the value that leads to it.
- Constants are worked out with up to 2 million steps. One with more than 50,000 parts stays code that runs when it is first needed, unless its code is as long as the value.

**Step 7, texts.** `markdown.files<T>("posts")` gives one entry for each text in a folder, with its name, its address, its title, its head as a `T` and what follows. Heads are checked by the rules of `asset.value`. Links from one text to another become addresses, pictures come with the program, and a link that leads nowhere is the warning `asset.missing`.

**Step 3, titles of pages.**

- `page(title: …)` works in browsers and in native programs, by the rule of the interpreter: of several components that say a title, the last in the order of the tree counts, and it follows the state.
- The title is in the HTML before the script runs. Each place with a first screen of its own has its own title there.
- `window.set_title` is gone from the library, the generators, the runtimes, the documentation and all examples. Whoever still writes it gets a note that says what to write instead. There is no automatic fix, because the title moves from a handler into the description of the component.
- `view.title` says in a test which title the window has now.

**What a second look changed**, at the values and at the texts, by somebody who hadn't built them:

- Values: moments, days, times, `Json` and `null` for a `Json?` are read in a constant as in a running program, and the parts of a case have their defaults. Half of a character is a mistake everywhere in a JSON file. A type with a condition reports at most 20 values of a file.
- Of a file with mistakes, only the first module that reads it told them, and the others ran with nothing. All of them are left out now.
- A picture of a package no longer takes the place of one in a folder of `[assets]` with the same name.
- Texts: a head may have a picture and a `+0`. A link to a file that ends with `.MD` works. An address with a name, `[guide]: start.md`, is no longer taken for a missing picture. Texts in most languages are data now, because the case of letters is computed ahead wherever each Unicode since 2017 says the same.

**From the answers of the board:** `mosaic run` gives the same program in two folders two places for what it stores. Before, two checkouts of one app shared them.

## To go on

The next steps, the first ones first:

1. **10 million steps** (answer 2) is not done, because it meets an older decision: [`constants-2`](constants-2.md) lowered it from 10 to 2 million on the same day, since a call of a `const func` that never ends costs 1 to 5 s at each check, and 0.2 to 0.9 s now. Both are right, for different things. What I would do: 10 million for what is a constant, 2 million for a call of a `const func`. `MOST_WORK` in `crates/mosaic_ir/src/opt/evaluate.rs` is for both, and so is `STEPS` in `crates/mosaic_check/src/consts.rs`. Calls are looked at in `ahead.rs`, constants in `consts.rs:413` and, for a build, in `opt/constants.rs:126`. The number stands in chapter 5 (a rule and the box with the limit), in `codes/expressions.rs`, in `docs/design/websites.md` and in `tests/cases/const_funcs.txt`. It matters for a folder with about a thousand links between its texts, which is right today, too, but computed when it is first needed.
2. **`asset.value` in a function makes its value once** (answer 7) if nothing in it depends on a parameter. `body/content.rs` in `mosaic_check` puts the value where the call stands. It could be a constant without a name there, as `consts.rs` makes for others.
3. **An address of a picture in a text** (answer 10) needs nothing: `asset` has no hash in its name, so these have none either. If it gets one, that is in `asset_address` in `crates/mosaic_js/src/output.rs`, and both have it.
4. `feed` and `facts` wait for steps 2 and 8 of the design. The other facts of a page belong to step 8. Step 6, the library without `layout`, waits for `min_width: .hug` and for `pad` below 0.

## How it was tested

**On GitHub, all jobs of `Whole`, twice.** First on the shared branch of 18:49 ([51838497710](https://github.com/jay3332/mosaic/actions/runs/51838497710) at `0c117cc22`, compared with [51832010467](https://github.com/jay3332/mosaic/actions/runs/51832010467)). `Native`, `Tools`, `Terminal`, `Editor server` and `Programs, guide and skills` pass whole. Three causes of failures were ours, and are corrected:

- `placeOf` was twice in the runtime for browsers: 61 tests of `Web`, 10 of `Command`, and `Previews`.
- `storage_clipboard_and_window` still looked for the title that `window.set_title` gave.
- The random programs had no program for the message `asset.constant`.

Then with the shared branch of 20:00 ([51841864941](https://github.com/jay3332/mosaic/actions/runs/51841864941) at `a8c0a69ea`, compared with [51840200222](https://github.com/jay3332/mosaic/actions/runs/51840200222)). Four tests fail there and not on the shared branch. `icons` (two) and `files_that_a_program_reads_are_watched` are corrected since, and `states_look_as_if_written_down` is a rule of the shared branch. [The report of `library-4`](library-4.md#with-the-shared-branch-of-2020) says what each was, and why nothing in `Native` ran: with a saved cache, no program in C finds its header.

A last run looks at `25119d24b`, with the shared branch of 20:20 and all corrections: `Native`, `Web`, `Checker` and `Editor server` ([51844074794](https://github.com/jay3332/mosaic/actions/runs/51844074794)). `Editor server` and `Programs, guide and skills` pass. The other three were still going when all work on Mosaic was stopped, so **nobody has seen `Native` pass with the shared branch of 20:00 or newer**. Expect `states_look_as_if_written_down` in `Web`, and look at anything else.

**On this machine**: `mosaic_tools --lib` (232), `mosaic_preview --lib`, `certain`, `random_packages`, `random` and `paths` on the shared branch of 18:49, the 102 tests of `mosaic_lsp --test session` on that of 20:00, and with `debug_assert` the random programs and `css`, `foreign`, `fuzz` and `golden` of `mosaic_js`.


| What | Time and memory |
| --- | --- |
| 1,000 articles as JSON, 990 KB, checked | 0.4 to 0.6 s |
| The same as a program for the web, and in C with `gcc -O2` | 839 KB, 0.5 s |
| 4,100 articles, 983 KB, checked, and in C | 0.5 to 0.7 s, 3.2 s |
| `asset.bytes` of 1 MB | 1.33 MB of JavaScript, 2 s in C |
| One text of 1 MB, read with `markdown.parse` while building | 4.0 s to check, then 0.6 s, 123 MB |
| A folder of 235 texts, 3.0 MB, with `markdown.files` | 0.5 s and 82 MB. With 1,092 links between them 3.7 s and 84 MB |

## Questions

All ten are answered on the board. What is left of them stands in *To go on*.

## For others

- `Diagnostic::place_in_code()` is the place in a module, also for a mistake that is shown in a data file. Whoever sorts or filters by module asks for that one.
- `Watcher::follow(&workspace)` takes the place of `set_places`: it knows the files that `asset` reads, folders that are listed, and data outside of the package.
- A stage leaves out a module whose data file has a mistake, and says which.

## Findings

- `zone_offset` in C and in the interpreter differ for a fraction of a millisecond.
- A message of `panic` with a line break in it is cut there in C.
- `pixels::glass_looks_the_same` can hang in a browser, and then the whole job ends without a result.
- The language server offers no paths inside of the text of an `asset`.
- `state_stays_where_it_has_a_place` in `mosaic_js/tests/again.rs` fails by chance on a busy computer: 3 of 10 times here, and as often in `library-4` without any of this. `again.js` asks for the focus while the page loads for the second time.
- A name that is twice in the runtime for browsers ends the build of a page only with `debug_assert`. A finished `mosaic` writes the page without a word, and the second function wins. `Whole` finds it, a test with `--release` doesn't: `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true` does.
- What `mosaic build` keeps in its cache has names that come from the content, so two programs with one name don't meet there. An earlier version of this report said so by mistake: it was the folder for what a program stores.
