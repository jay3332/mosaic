# `File` and `files`

Status: ready

Updated: 2026-12-30 03:10 UTC

Paths: `std/core/{services,input,test}.mos`, `std/ui/panes.mos`, `crates/mosaic_rt/src/services/{disk,files,watch}.rs`, `crates/mosaic_js/runtime/src/files.js`, `crates/mosaic_interp/src/platform`, `crates/mosaic_tools/src/run/system`, and all who use `DropItem.file`

Step 5 of [`cores.md`](../../design/cores.md#9-files). `MOS_INTERFACE` is 34, and 33 is for `local/http-bodies`.

## Done

| | Interpreter, `mosaic run` | Native | Pages | Terminal |
| --- | --- | --- | --- | --- |
| `entry`, `entries`, `read_part`, `append`, `make_folder`, `move`, `copy`, `changed(since:)` | yes | yes | yes, in the private storage, and in what was chosen where the browser allows it | yes |
| `choose` and `on drop` with a `File` | yes | yes | yes | nobody can choose |
| `choose_folder` | yes | yes, but `none` on Android | yes. In Safari and Firefox it is what is in it at that moment | `none` |
| `choose_place` | yes | yes | Chrome and Edge, elsewhere `none` | `none` |

- `crates/mosaic_rt/src/services/disk.rs` does it on a disk, for finished programs and for `mosaic run`, which has the same file as a module.
- Tests have a disk in memory with folders, sizes and times. `TestFiles([path: data], chosen: [path])` in the library can do the same.
- Messages for what is gone: `files.list`, `lines`, `read_lines`, `open` and `stream` (`type.unknown_member`), a pattern `.file(name, data)` (`match.payload`) and the same as a value (`call.arguments`).

**Breaking for programs**

- `files.list(folder)` is gone. `entries` gives a `File` for each name.
- `DropItem.file(name, data)` is `.file(file)`, and `files.choose` gives a `List<File>`. The program reads with `files.read(file.path)` or `read_bytes`.
- On pages, `files.remove` removes only files, as on the other targets. It used to remove folders with all that is in them.
- In tests a folder stays when the last file in it is gone, as on a disk.

**Decided here**

- *`read_part` opens the file each time.* The design keeps it open for some seconds.
- *`from` below zero* is the start of the file.
- *Paths of `entries`* are `folder/name` with the folder as it was given, and the name alone for `"."` and `""`. The folder of the app exists and is empty before the program has written something.
- *`move`* gives a file its second name before the first one goes, so nobody else can be overwritten. Where a disk has no second names, it looks first and then renames. On another disk it copies to a hidden name, gives that its name, and then removes the old one. If that isn't possible, the copy of a file goes again. The copy of a folder stays, and the message says so.
- *`copy`* follows a link that it is given, and keeps links in folders. A copy has the time of now, and what was moved has its old time.
- *Names that aren't UTF-8* have U+FFFD in their path, and the program can still use that path. If two names would be the same, one gets another U+FFFD.
- *Times in tests* are those of the system of the test, not of a `TestClock`, and folders have none. They begin at 0 in `mosaic test` and on pages, and at a moment of 2023 in finished programs. On pages folders never have one.
- *Only files and folders can be used.* Pipes, sockets and devices are `failed` at once, because opening a pipe could stop all work with files for ever. In a program of the command line, `read` and `read_bytes` take them, as in `tool <(sort a.txt)` and `tool /dev/stdin`. That happens on a thread of its own, for which neither other files nor the end of the program wait.
- *Names of devices on Windows*, such as `con` and `nul.txt`, are refused in the same way on every version of it. Some versions open the device, and `con` waits for the keyboard.
- *Unfinished files* have a random name `.mosaic-….new`, and are made only where nothing is, also no link. A copy is made in a folder with such a name that only its owner can look into, and has a random name in there too: where others can write, they could put a folder of their own in the place of the first one, but don't know the second name.
- *A private file is private from the start.* A copy, and a file that is written again, has its permissions before it has its name. A copied folder has its name for a moment with permissions for its owner alone, and gets its own ones then: a program that is stopped there leaves it like this.
- *What a stopped program leaves of a copy* stays, and `entries` doesn't show it. Nobody can surely know that its program is gone, for example on a disk that several computers or containers share. The specification and the documentation of `copy` say so.
- *What files have besides on macOS and Windows*, such as tags of the Finder, comes along with `copy` and with `move` to another disk. That of folders doesn't, because the standard library of Rust can't do it.
- *On pages others see a folder while it is copied.* I know of no way that all browsers have to give a folder another name when it is complete. A file has its content in one step.
- *A long copy* holds up the other files of the program, because they stand in one line.
- *Android*: chosen files are copies in the cache of the app. What is written to `choose_place` is copied to its place.
- *Pages of `mosaic_rt` as WebAssembly* keep chosen files in memory, and have no folders and places.

## How it was tested

- `tool.yml` runs 52452901987 (`6cf2b26cc`) and 52457286150 (`2919775cb`, with the repairs after the review) passed. They only build the command. All that follows was tried on Linux with these commands, so in the interpreter.
- `try.yml` runs 52473170888 and 52474099667 (`8dc5454ed`) failed. In the first, `mosaic_scene` and `mosaic_tools` passed. What failed is repaired: files in tests of pages asked for a clock that the page didn't have, two fixes led to other mistakes, `examples/files.mos` showed an empty text, the small compiler of the interpreter's tests didn't know `0b`, and a test about packages found its word in the library. In the second, `mosaic_rt` didn't compile.
- Run 52581893789 (`f0ca0c8c8`): `mosaic_preview`, `mosaic_play` and `mosaic_mcp` passed. `mosaic_c`, `mosaic_rt`, `mosaic_bind`, `mosaic_cli` and `mosaic_prove` failed, and what failed is repaired: the list of files in C had functions with the names of `mos_files_change` and `mos_files_remove` (it is `mos_file_list` now), the small compiler wrote `0b` as a number with a point, the bindings didn't know `TestFiles`, and `commander` stopped at a file of more than 2 GB, whose size it kept as an `int`.
- Run 52588114334 (`f0ca0c8c8`): `mosaic_check` and `mosaic_js` passed, with their pages in Chromium. `mosaic_interp` failed for `0b` alone. The page tests of the runtime ran for the first time: `event.page.js` and six others passed. `extern.node.mjs` had no `ResizeObserver` in node, which also spoiled what came after it, and `order.json` ended in the middle, so `platform.page.js` wasn't reached. Both are repaired.
- Run 52630139244 (`1a3d3dd79`), macOS: all of `mosaic_rt` passed, 75 tests and with them `services`, the C program that uses the disk. `what_files_have_besides_comes_along`, `a_private_folder_is_private_from_the_start`, `links_and_permissions` and `moving_to_another_disk` were run.
- Run 52631594330 (`1a3d3dd79`), Windows: the 50 tests inside of `mosaic_rt` passed. `what_files_have_besides_comes_along` (streams), `files_that_are_only_for_reading` and `names_of_devices` were run.
- Run 52632455516 (`3c4d62600`, joint, `mosaic_js mosaic_fuzz`) failed, but `platform.page.js` ran for the first time and passed, 47 of 47, with the usual and with the small runtime in Chromium. Of its tests about files these ran: `files`, `parts of files` (new), `folders, moving and copying` (new), `a file that is different` (new), `files and values that other pages change`, `choosing files` and `dropped things that can not be read` (new). I found nothing of this part among the failures: `boxes` in `css`, `json`, `marks`, `test_blocks_in_node` (`getModifierState`), `event.page.js` (3 tests) and `order.page.js`.
- Run 52633287967 (`3c4d62600`, joint, `mosaic_c mosaic_rt`): all of `mosaic_rt` passed, with `disk_tests` and `services`, the C program that uses the disk. In `mosaic_c`, `apps` failed for `commander`: the program found 2134 files in a folder of the machine, and the interpreter in the test 2133. The interpreter of `mosaic run` and native programs both show a link that leads nowhere, but the disk in the test itself (`person.rs`) left it out. That fits the one file, which nobody has seen by name. The test does the same now, and `apps` gives `commander` its own `MemoryDisk` in place of the disk of the machine, on which its keys can also delete. Neither has run yet. `blocks_of_the_library` failed for `self.hovered` in native programs, which isn't of this part.
- `mosaic test`: `crates/mosaic_interp/tests/library/disk.mos` (7 tests, and what they print is what `disk.txt` says, for the world of a test and for `TestFiles`), `carrying.mos` (11), `darkroom` (4), `commander` (8), `drawing_board` (252), `glow` (137), `jless` (114), `orca` (101), `piano_roll` (298), `puzzles` (131), `sqlime` (85).
- `docs/guide/check.py`: nothing in the chapters of this part and in the tutorials, and the tests of chapters 10 and 14 and of the tutorial about logs pass.
- A program with `mosaic run` on a real disk: a part behind 5 GB, a part beyond the end, one of more than 2 GB (refused), a name that isn't UTF-8, links to nothing and to their own folder, a folder into itself (refused), moving a folder with links to another disk, nothing overwritten, and a file that grows while the program waits.
- With the second command, the cases of the review again: `new/../src/copy` is refused, links and folders at names that could be guessed change nothing, a private folder has 700 while it is copied, pipes work for `read` and are refused elsewhere, folders are no files, a stopped copy leaves only what `entries` doesn't show, and permissions stay. While a file of 200 MB with 600 was copied, moved to another disk and on its own, and written again, another program looked all the time and saw only 600.
- Of the programs above, `disk.mos`, `carrying.mos`, `darkroom`, `glow`, `jless` and `sqlime` and the guide were done again with the second command.

**Not confirmed**

- `mosaic_bind`, `mosaic_cli`, `mosaic_prove` and `mosaic_interp` since the repairs, `commander` in C since the last one, other browsers than Chromium, and iOS and Android.
- On Windows, C programs that use files, which can't be linked in the tests yet, and who may read a file (its access list) after it was copied. On macOS, a move to a disk that is really another one: the test does there what such a move does, on one disk.
- Pipes in a finished program of the command line. The test is there: `builds` in `crates/mosaic_cli/tests/program/command_line.rs`. It compiles the library, so it is ignored in runs, and it can't be done on the small server. The test `runs` does the same with `mosaic run`.
- **Together with the other branches** (`local/four-together`, which is in `local/both-next`): *Try* 52651994405 (native programs), 52661025780 (checker, interpreter, scene, prover, tools), 52636806158 (command line), 52665472331 (all Rust tests of pages) and 52663698040 (random programs) passed for this part.

## Questions

## For others

- `examples/darkroom.mos` can show a photo of the person's own once a program gets the pixels of a picture: `local/image-bytes`.
- **For the other machine:** on pages, an empty `Text` is in the accessible tree as a text that is only U+200B, so a screen reader can stop there. The interpreter has none. `Text("")` where a preview would be in `examples/files.mos` showed it, through `shows_the_same` in `mosaic_js/tests/views.rs`. The example no longer has one.
- **For the other machine:** `6190f1404` has brought a folder `size/` at the top of the repository, a page that was built, with a map of 1.2 MB. It looks as if nobody wanted it there. I have left it.
- `local/http-bodies`: the length of `ELSEWHERE` in `mosaic_check/src/library.rs` has to count the names of both branches.
- `docs/guide/check.py` finds something in three places that this part hasn't touched: chapters 8 (line 137) and 16 (line 94) have a program that isn't formatted, and the package in chapter 21 (line 121) has no `mosaic.toml`.
