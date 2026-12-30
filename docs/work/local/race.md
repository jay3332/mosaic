# Against Slint, number by number
Status: working
Updated: 2026-12-25 15:50 UTC
Paths: `bench/large` (new), `bench/native`

## What the tables show
[The tables](../../../bench/native/RESULTS.md) have three rounds, and one with 1,000 components, taken before the branches below are joined. Ten rounds follow when they are.

1. A small program made with Mosaic has 3 MB, and the smallest one made with Slint 9 to 10; its first picture is there after 17 ms instead of 43 to 48, and it needs half the memory and less than half the processor time for a key and for each refresh while a list scrolls.
2. The preview of Mosaic shows a project of 100 components after 113 ms instead of 296 and a saved change after 116 to 122 instead of 284 to 294, and with 1,000 components it is 8 to 11 times as fast as Slint's.
3. **Slint's server for editors is better in nearly everything**: with 100 components it says what is wrong 2 to 10 ms after a key and Mosaic's after about 90, it completes in 3 ms instead of 10, renames in 3 instead of 27, and has 35 MB instead of 87.
4. Slint's pictures also follow each other more evenly while a list scrolls, on a display that has no real refresh.
5. Builds aren't in the tables yet, nor what programs do when nothing happens, because they wait for programs of Slint without a mistake of one of its crates; and nothing here says how both do with a graphics card or under Wayland.

## Causes
What Slint does better, and what takes Mosaic longer than it has to. Whoever has a branch has the numbers.

| What | Why | Branch |
| --- | --- | --- |
| Editor: a mistake is there about 90 ms after a key, and that of Slint after 2 to 10 | The server checks the whole package 25 ms after the last key, with the names and types of the library, and says nothing before | `race-editor` |
| Editor: completion and renaming, and all mistakes after opening | The same names and types are made again for each look, and renaming checks all files with the name twice | `race-editor`, `race-editor-2` |
| Editor: memory | The library of Mosaic, with everything that a check knows about it, and two checks at a time | `race-editor` |
| Preview: from saving to the picture, the more files the longer | `mosaic run` looks at all files again and again, with a pause that is 50 times as long as a look | `race-watch` |
| A page for the web takes 0.2 s with 100 components and 5 with 1,000 | `asks_height` and others go through everything below a view again for each view, so the time grows with the square of the project | `race-web` |
| Preview, editor and check: a quarter more processor time than this morning | The library has 20,200 lines instead of 17,200 since `dcc1c2a2`, and each program checks all of it: `mosaic check` takes 104 ms of processor time with 100 components, and 82 before | `race-editor` makes it once for a whole server. A single check takes longer there, 117 ms |
| `mosaic build` stops with 1,000 components where a program may have 4 GB | Each thread reserves 512 MB for its stack | `race-threads` |
| A build after one changed line takes as long as the first one | With views, all of a program is one file of C ([below](#for-others), 1) | none yet |
| How uneven pictures are while a list scrolls | A real refresh is missing. Without the extension Present, there were too few pictures too | `race-frames`, joined |
| The start of a program | Each part of the path of each folder with fonts was asked for. What is left is mostly the time for a window: a program in C that does nothing else needs 15 of the 17 ms | `race-fonts`, joined |

## Done
**Large projects**, `bench/large`. [Its README](../../../bench/large/README.md) says what is measured and how, and what differs between both versions.

- `generate.mjs` writes one interface in both languages, with as many components as asked for, each in a file of its own and each used by others. `mosaic check` and Slint's compiler have no remark, and both look the same.
- `measure.mjs` measures the preview, the language servers, the compilers alone, and builds for development and for release, with the same steps for both. `--add` puts more rounds to those that are there.

**Small programs**, `bench/native`:

- The counter, the to-do list and the 10,000 rows are written in Mosaic, in `apps/mosaic`. `run.mjs` makes native programs of them with the `mosaic build` of this repository, and measures them like every other toolkit.
- Slint 1.19.1, the newest version, in the ways that its documentation offers. For each number the best one counts.
- While a list scrolls, nobody can see from outside which turn of the wheel a picture belongs to. The number for it only said at which moment between two refreshes the wheel happened to turn: five runs of the same program gave from 2 to 16 ms. Now the wheel and the keys come at some moment of each refresh, the same ones for every toolkit, and the time to a picture is taken from single notches while nothing else moves.
- `run.mjs` takes single parts (`--only start,idle`) and adds rounds to those that are there (`--add`), so that a computer that others use is only kept quiet for a few minutes at a time. The report names the command.
- Programs on a virtual display can't reach the desktop of the computer any more: no Wayland, no message bus with services, Mesa instead of the driver of the card.

`node bench/native/compare.mjs <small programs>.json <a large project>.json …` writes all tables, with what Slint does better at the top.

**Somebody else has checked the comparison**, and found ten things that were unfair. All are corrected:

- To Slint: its crate `blocking` 1.7.0 has a mistake that wakes up a thread twice a second, so 1.6.2 is taken until the next one. The table counted some things twice. A large project was never built as small as it gets, nor with the profile of Slint's template. The tables for unwinding, which Mosaic's library doesn't have, were in Slint's smallest program. Nothing said that Slint follows the fonts that somebody has set, that one refresh between a notch and the list is meant to be there, or that its editors have a preview which follows each key.
- To Mosaic: for size and memory the best Slint has no Wayland and no support for screen readers. Beside it stands the one with the same in it.

## How it was tested
Large projects: `node bench/large/generate.mjs <number> <folder>` with 100, 1,000 and 5,000 components. `mosaic check` finds no problem, and `slint-viewer --check` says nothing with 100 and 1,000. With 5,000 it needs more than the 4 GB that one program may have on this computer. With 100 components, all seven pages of both previews were looked at beside each other, also after the same clicks and keys: choosing, filtering, searching, adding, editing, saving and removing. Both show the same at every step, apart from what the README names. Mosaic's built program is the same as its preview, pixel by pixel.

Small programs: `node run.mjs --virtual --only check --toolkits …` uses each program like a person and reads its window. Right are the three of Mosaic at `balanced`, `speed` and `size`, and those of Slint with its default, with each renderer alone, with the software renderer at every level, also with X11 alone and without support for screen readers, and in the style `material`.

## What is known about the numbers
1. **There is no graphics card on the private display.** OpenGL is Mesa's there, on the processor. Nobody may say that Mosaic is faster than Slint with a card before both ran on a display with one.
2. **The wheel.** `winit` 0.30.13 counts a notch that comes through XTEST twice, when the button goes down and when it comes up. So it is 120 points for Slint here, and would be 60 with a real wheel. The probe measures it and sends as many as it takes for the same way in the same time.
3. **How many pictures.** Under X11 Slint paints by a timer that only knows whole milliseconds, 16 for a display with 60 Hz, which gives 62 pictures in a second. Mosaic follows the 60 of the X server. So more pictures in a second aren't better here. Without a real refresh, the server makes one up: it waits for whole milliseconds, counted from when it is asked. A script without any toolkit gets very even refreshes if it always asks at the same moment after the last one, and ones that are several milliseconds off if it asks at any moment.
4. **The slowest percent** of the processor time says as much about the processor as about a program. A script that does the same small piece of work once per refresh, without any toolkit, finds its slowest percent three times as slow as the one in the middle, because the clock of a processor that is mostly idle goes up and down.
5. **Memory.** Both share one picture of the window with the X server, and half of it is counted in each program. Files that are mapped, such as libraries and the program itself, are divided among all programs that have them, so this part depends on what else runs. The part without mapped files is the same in each round.
6. **The X server's work** isn't in the numbers. It was looked at by hand while the list scrolls, and neither of them leaves work to it that the other one does itself.
7. **Times of builds** only count if no compiler was paused meanwhile. Whether this happened is looked up for each round.
8. **A save with 1,000 components takes Slint's viewer twice as long as its start**, 5.6 against 2.7 s, and with 100 it takes the same. This isn't made by the way in which the benchmark saves. The viewer hears about each file that is opened in its folders, also by its own compiler, and then asks for the state of all files (`internal/live-preview/file_watcher.rs`, `reconcile`). After a save the thread for this needs 0.04 s of processor time with 100 components, 0.7 to 1.2 s with 400 and 5.4 to 6.4 s with 1,000, where compiling needs 3.6. If a finished file takes the place of the old one, it compiled twice with 1,000 components. So the way of the benchmark, which writes into the file, is the better one for Slint.

## Questions
None.

## To go on
1. Ten rounds with a `mosaic` that has all branches above in it, with 100, 1,000 and 5,000 components.
2. The same on a display with a graphics card, for Slint's femtovg and Skia. Until then no table says anything about programs that use one.

## For others
1. **A build after one changed line takes as long as the first one.** `crates/mosaic_c/src/views/mod.rs`, `is_whole`: programs without views get a C file for each one of the source while somebody works on them (`assemble_parts` in `file.rs`), but with views all of it is one, `program.c`, because what belongs to components is `static`. So clang compiles everything again, on one processor.
   - With 1,000 components `program.c` has 11 MB. A build after one changed line takes 8.4 s: 1.3 until clang begins, about 7 in clang and 0.3 for the link. With 100 components it is 1.0 s, and 0.7 of it clang.
   - A trial with a script that cuts `program.c` up, so that each file has only the declarations that it needs: clang takes 0.06 s for that of a screen, and 0.2 for one with a 64th of all components. 0.04 of both are for `mosaic/program.h`, so a file for each component would be too many. With 64 files a build after a change would take about 2 s instead of 8.4, and one from nothing about 4 on 6 threads.
   - If each component had a file, these would change, of 1,006: one after another text, color or word in a `match`, two after one more view, state or property, three after one more component. But three changes reach many, because names and numbers follow the order in the program. 364 after a new source file, because `MOS_AT` has its number. 371 after another gap in the first component that has a certain style, because equal styles are written once and have its name (`ContractScreen_column_76`). 760 after a new derived token, because all are numbered in one `enum`. Styles could have names that come from what is in them, as texts have. Two copies in two files do no harm, because the library gives each its own number.
   - For release clang needs 36 s, on one processor too. Whether parts and link-time optimization would be faster and as good wasn't tried.
   To see it: `node bench/large/measure.mjs <folder> build --only mosaic --rounds 1`.
2. **Mosaic never asks fontconfig**, although [the design](../../design/native.md) says so. `crates/mosaic_text/src/font/system.rs` has a list of families and looks for them in the usual folders. So a program on Linux ignores the font and the folders that somebody has set: with a `fonts.conf` that puts Liberation Serif in the place of `sans-serif`, Slint's text is in it, and that of `mosaic run` still in Ubuntu.
   What it would cost at each start, with 453 fonts, each step in a new process, the middle of 20:

   | Step | Time | Memory |
   | --- | ---: | ---: |
   | Load the library | 0.7 ms | 0.1 MB |
   | Read the settings | 6.7 ms | 0.5 MB |
   | Hear which families they want for `sans-serif` | 0.5 ms | |
   | Read its list of all fonts, and find the file | 3.0 ms | |

   That is more than all the processor time that a counter needs until its first picture (5.7 ms). For the family alone the first three are enough, and the file can be found as now. Not tried: doing it in a thread while the window opens, which takes 15 ms anyway, or keeping the answer until one of the files changes.
