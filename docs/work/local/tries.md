# Branches of the ninth machine, tried

Status: done
Updated: 2026-12-30 17:39 UTC
Paths: docs/work/local/tries.md

What was written without a compiler, compiled and tested on the computer of the tenth machine: Linux, x86-64, 16 threads, Chromium. Several other builds ran at the same time. Baseline: `local/six-together` fa5c6beb5, which `local/gate` tests as a whole. Repairs for the joint state are on `local/tries-repairs`.

## A `Table` with 300 rows, where `home` after `end` loses the focus

**Pages are right. The stand-in for a browser in Node isn't**, in which `corpus --parts page` and `page-dev` run a program. The same built page, without a change, prints all that is expected in Chromium, alone and in a frame. So nobody who uses a table has the fault.

A long list makes only the rows near the visible part, and leaves the room of those above as a margin of the first row that it makes. `runtime/dom/boxes.js` took no notice of margins, so in the stand-in the rows were in the wrong places after the list had scrolled. After `end` and `home` the focus never came to the first row. With the margin counted it does, and that is the whole repair.

- It isn't from the two repairs of the focus and of test windows on `local/for-main-web`: without either of them the page prints the same.
- `main` (97dc7c126) has the same gap in the stand-in, but its `Table` makes all rows and has no such program. By the history, the fault can show since long tables make only near rows (620356b89, 7d114972d) and the program asks for one (a4cba32c4). I haven't run those states.

Repaired on `local/for-main-table`: the repair was already on `local/random-1` (1c61cad90), and is taken over from there as it is. The program itself is the test: it fails without the repair. What it expects is unchanged.

| Check of 08ebb9a7d | Result |
| --- | --- |
| The program, `--parts page` and `page-dev` | Right |
| The whole corpus, `page` and `page-dev` | 141 programs right with each, none wrong |
| `mosaic_js`: `views`, `runtime`, `places` | 16 passed and 3 ignored, 2, and 10 |
| `node crates/mosaic_js/runtime/tests/run.mjs` | Passes |
| `cargo fmt --check`, Clippy for `mosaic_js` and `mosaic_fuzz` | Pass |

## `an_installed_page_opens_addresses_and_files`

**Not the service, and not the test: the generator of pages.** The address does arrive after the reload: `history.state` is `["/", "/lists/7", "/lists/8"]`, and the page still shows "list 7". The test never went from `/lists/…` to `/lists/…` before the reload, so that isn't what differs.

`Facts::of` (`mosaic_js/src/code/view/facts.rs`) works out which properties can change. It added those of routes only after it had followed what is made of them. In `route "/lists/:id" => One(id: route.id)` the `id` of `One` counted as fixed, and the page had no code that updates it. So every program whose route hands its parameter on to a component kept showing the first one, when somebody went to another place of the same route. It has nothing to do with `arrivals`.

Repaired on `local/arrivals-again`. `links_find_a_router_that_nothing_else_uses` goes from one book to another now, and fails without the repair.

## `local/six-together` 10e8bfedb: `table-pages`, `phone-habits`, `newcomer-5`, `small-hits`

| What | Result |
| --- | --- |
| `mosaic_js` | Didn't compile (`is_control` in `element.rs`). You have repaired it in 1de1593b1, and mine is dropped |
| `mosaic_check` | 313 passed. **`golden` fails**, in `style.txt`, *values of css in quotes*. It comes from `newcomer-5` (bc819a079), and is yours to repair, since the messages are yours |

**`golden`** (repaired by you in 561ed213c)**:** `Text(…, align: "center")` gives the new fix `use text_align` now. The expected text still has the note, which is easy. But the fix also fails the rule that a fix may bring no new error: with `text_align: "center"` there is one `type.mismatch` more. Either the fix changes the value as well (`text_align: .center`), or it is only offered when the value isn't a text in quotes.

## `local/six-together` bf28dc966

| What | Result |
| --- | --- |
| `mosaic_rt` with `test-host` | 105 passed |
| `mosaic_shell` | 230 passed |
| `mosaic_rt` for `aarch64-linux-android` and `aarch64-apple-ios`, `mosaic_shell` for `aarch64-apple-darwin` and `aarch64-apple-ios` | `cargo check` passes |
| `cargo fmt --all --check` | Passes |
| Clippy | Fails, see below |
| `mosaic_c` | Up to `lent`, all pass but `golden`. Stopped there by me, because two such runs at once need more memory than there is. It goes on with 2c3cf397e |

**`mosaic_c --test golden`, `small_programs`:** two expected files are other than what is made. I look at them on 2c3cf397e, and nobody has repaired them there by their history.
- `values.c:47`: `List_any_string` where `List_find_index_string` was expected.
- `views.c:509`: one more font, `c_4`, before the list `constants`.

**Clippy** (Rust 1.101, `-D warnings`) stopped at `mosaic_package`, `mosaic_shell` and `mosaic_rt`, so what depends on them isn't looked at yet. Those in `mosaic_shell` and `mosaic_rt` are repaired in 1170893c1 on `local/for-main`. **In `package-files`, repaired by you since:** in `mosaic_package`, `src/archive.rs:213` (brackets around `value >> 1` and the product), and types that are too long at `src/archive.rs:145` and `src/tests/served.rs:118` and `:145`.

## Two faults that only pages have

Repaired on `local/for-main-web`, which is in 2c3cf397e. The browser tests of `local/for-main` found them:

- **Enter at a cell of a `Table` without controls didn't press its row.** Chromium takes the focus from an element in the moment in which its `tabindex` goes, and since 1fb79aa1c it goes. So the cell heard `blur` and `focus` again, although the focus only went on to something in it, and `Table` forgot what the key had asked for.
- **A test window of 41.5px was 42px wide on a page**, because what is in a frame has whole pixels. That failed in `measure.mos`.

## `local/web-parts-1` 97a4229e7, with `local/six-together` 2c3cf397e

The two merge with one conflict, the list of parts in `mosaic_js/src/runtime.rs`. The run was stopped for the table above, before `mosaic_check`, Clippy and `cargo fmt` were through. The newer state 986b2b2e7 isn't tested yet.

| Test | Result | In a newer state |
| --- | --- | --- |
| `mosaic_js --test parts` | 2 passed, 3 failed | |
| `what_is_in_the_package` | `books.js` and `books.d.ts` weren't there | Both are there since aec67dbe7 |
| `what_parts_cant_have_yet` | `gamepad.as_keys` was refused at line 0, because of `router` | Changed in aec67dbe7 |
| `works_in_a_page_of_somebody_else` | Waits for `[role=button]`, but a `Button` is a `<button>` and has no such attribute | The test takes both now |
| `mosaic_js --test left_out` | 13 passed. `fields_of_events_that_nobody_reads` fails, since its program has two root views | In a `Column` on `local/six-together` f6997b941, but not on `local/web-parts-1` |
| `mosaic_tools --lib` | 438 passed. `a_test_that_only_fits_a_wide_window` fails: nothing is told of the test that stops | The test expects something else since f6997b941: that it passes in a narrow window |

## `local/six-together` 2c3cf397e

| What | Result |
| --- | --- |
| `mosaic_c --test golden` | 2 passed, `small_programs` fails with the two files below |
| `mosaic_js`, all tests, in Chromium | 240 passed, 1 failed: `fields_of_events_that_nobody_reads`, repaired in e0fb65cd9 |
| `mosaic_c`, up to `locale` | 80 passed, and only `small_programs` failed |
| `mosaic_c --test programs` | **No result.** With 6 threads it needed more than the 12 GB that a run may have here, and was killed. It goes on with 3 threads |
| `mosaic_scene`, `mosaic_check`, `mosaic_cli` | Not begun on this state. They run on f6997b941 |

- `values.c` is written anew in cb8e39e54, which `local/six-together` and `local/for-main` have.
- `views.c` **is still the old one.** The program has 24 themes now and not 4, one set for each of 6 sizes of text. It comes from 282881d71, since which every program follows the size of text without a line in its `app`. `local/for-main` doesn't have that commit, and passes there. That it isn't left out of a small program is meant so: `asks-the-system.md` calls it the one exception, and `text_scale = 1` turns it off. So the file is to be written anew, on `local/tries-repairs`. The one on `local/video` (79de8dfb9) has the films of that branch in it.
- **What it costs**, for this program with 7 tokens, by the sizes of the structs: 20 more tables of 56 bytes, 20 more entries of 24 bytes and 5 more fonts, so a bit less than 2 KB. The colors in the tables are the same for each size. With only the tokens that differ, a program with many tokens would be smaller. That is a question for you and no fault.

## `local/six-together` f6997b941

| What | Result |
| --- | --- |
| `mosaic_scene` with `accesskit` | 703 passed, 1 failed: `a_radio_button_with_a_drawing_needs_no_outline`. The program of the test shows no focus ring, so one problem more is found than it expects |
| `mosaic_check` | 302 passed |
| `mosaic_cli` | 220 passed, without the tests that are left out by default |
| `mosaic_c --test golden` | Passes with `views.c` written anew |

The rest of `mosaic_c` was stopped, to go on with 73240b9f4.

## `local/six-together` 73240b9f4, with `views.c` written anew

The file is the same to the byte as the one that you have pushed in 79c8dba17, so nothing is left on `local/tries-repairs`.

| What | Result |
| --- | --- |
| `mosaic_scene` with `accesskit` | 703 passed, 1 failed: `a_radio_button_with_a_drawing_needs_no_outline`, repaired by you in 486457eb0 |
| `mosaic_check` | 302 passed |
| `mosaic_cli` | 220 passed |
| `mosaic_cli`, the 5 tests that build whole programs: `build::`, `command_line::builds`, `sockets::builds` | 5 passed |
| `mosaic_c` with 3 threads and 14 GB | 121 passed. The 12 that are left out by default weren't run |

## `local/web-parts-1` c4fb18d2e

| What | Result |
| --- | --- |
| `cargo fmt --check` | Passes |
| `node crates/mosaic_js/runtime/tests/run.mjs` | Passes |
| `mosaic_js`, all tests, in Chromium | 249 passed, 3 failed: the two of `parts` and `what_goes_sideways_is_a_stop_only_without_a_script` |
| `mosaic_tools` | 461 passed |
| `mosaic_js --test parts`, in Chromium | 3 passed, `works_in_a_page_of_somebody_else` among them. 2 failed, see below |

- **`what_is_in_the_package`:** `books.js` differs only in the numbers of its derived tokens (`--derived-122` is `--derived-125` now, and so on), so it is to be written anew. That will happen again with each token that the library gets.
- **`what_parts_cant_have_yet`, for you:** `notifications.ask` is refused, but at no line of the program, and line 4 is expected. `ask` is a function of the library around the intrinsic `question` now. `Places::own` (`mosaic_js/src/code/needs.rs`) goes back only through components, and not through functions, so whoever writes a part is shown a place in `std/`. The test stops at the first case that is wrong. So in the run before it stopped at `gamepad`, and the two cases behind this one, `lazy` and `router`, weren't looked at in either run.
- **`what_goes_sideways_is_a_stop_only_without_a_script`:** since cc3c5fc7b a name isn't repeated inside when the element around says it already, and here that is `<main aria-label=Plan>`. The test expected the old way. You have repaired it in ac61e3024.

All three are answered in 40229b0b7: the place of `notifications.ask` in c2c226d19, and `books.js` in ca89e44d3.

## `local/web-parts-1` 40229b0b7, with `local/six-together` 48714cafe in it

| What | Result |
| --- | --- |
| `cargo fmt --check` for `mosaic_js`, `mosaic_tools`, `mosaic_check`, `mosaic_scene` | Passes |
| `mosaic_js --test parts`, in Chromium | 5 passed |
| `mosaic_js`, all tests, in Chromium | 252 passed |
| `node crates/mosaic_js/runtime/tests/run.mjs` | Passes |
| `mosaic_scene` with `accesskit` | 715 passed |
| `mosaic_tools` | 461 passed |
| `mosaic_check` | 302 passed |
| Clippy, and `cargo check --tests` with Rust 1.100.1, for the same four crates | Pass |

Not run on this state: `mosaic_c`, `mosaic_cli` and `mosaic_rt`. The first two passed on 73240b9f4, and `mosaic_rt` was last run on bf28dc966.
