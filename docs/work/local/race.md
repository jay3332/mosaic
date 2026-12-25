# Against Slint, number by number
Status: working
Updated: 2026-12-25 11:59 UTC
Paths: `bench/large` (new), `bench/native`

## Done
**Large projects**, `bench/large`. [Its README](../../../bench/large/README.md) says what is measured and how, and what differs between both versions.

- `generate.mjs` writes one interface in both languages, with as many components as asked for, each in a file of its own and each used by others. `mosaic check` and Slint's compiler have no remark, and both look the same.
- `measure.mjs` measures the preview, the language servers, the compilers alone, and builds for development and for release, with the same steps for both. `--add` puts more rounds to those that are there.
- It needs a `mosaic` with `mosaic run` in windows, which is on `local/seeing`, and with `mosaic build`, which is on the shared branch. `local/seeing` has both since `dcdfbd0b`. This branch has neither yet.

**Small programs**, `bench/native`:

- The counter, the to-do list and the 10,000 rows are written in Mosaic, in `apps/mosaic`. `run.mjs` makes native programs of them with the `mosaic build` of this repository, and measures them like every other toolkit, at the levels `balanced`, `speed` and `size`.
- Slint 1.19.1, the newest version, in the ways that its documentation offers: its default, each renderer alone, X11 alone, and the two levels for size. One more way leaves out support for screen readers, only to see how small it gets. `build.mjs` can make the styles too, but only `material` was tried, with the counter, where size, start and memory are the same as with the default one.
- `node compare.mjs <results.json>` writes a table of Mosaic against Slint, number by number. Mosaic is always made as people get it, and for each number the way of Slint counts that is best at it. Where the rounds of both overlap, it says so.
- While a list scrolls, nobody can see from outside which turn of the wheel a picture belongs to. The number for it only said at which moment between two refreshes the wheel happened to turn: five runs of the same program gave from 2 to 16 ms. Now the wheel and the keys come at some moment of each refresh, the same ones for every toolkit, and the time to a picture is taken from single notches while nothing else moves.
- `run.mjs` takes single parts (`--only start,idle`) and adds rounds to those that are there (`--add`), so that a computer that others use is only kept quiet for a few minutes at a time. The report names the command.
- Programs on a virtual display can't reach the desktop of the computer any more: no Wayland, no message bus with services, Mesa instead of the driver of the card.

There are numbers, but they aren't here: first somebody checks whether the comparison is fair.

## How it was tested
Large projects: `node bench/large/generate.mjs <number> <folder>` with 100, 1,000 and 5,000 components. `mosaic check` finds no problem, and `slint-viewer --check` says nothing with 100 and 1,000. With 5,000 it needs more than the 4 GB that one program may have on this computer. With 100 components, all seven pages of both previews were looked at beside each other, also after the same clicks and keys: choosing, filtering, searching, adding, editing, saving and removing. Both show the same at every step, apart from what the README names. Mosaic's built program is the same as its preview, pixel by pixel. `node bench/large/measure.mjs <folder>` was tried with all three numbers.

Small programs: `node run.mjs --virtual --only check --toolkits …` uses each program like a person and reads its window. Right are the three of Mosaic at `balanced`, `speed` and `size`, and those of Slint with its default, with each renderer alone, with the software renderer at every level, also with X11 alone and without support for screen readers, and in the style `material`. Of the 40 examples of this repository, 33 became native programs before there was `mosaic build`, through the example `build` of `mosaic_c`. `compass`, `drawing_board` and `jetsnack` need `canvas.clip_rect`, which `docs/work/local/build-2.md` on the shared branch knows, `sqlime` needs the headers of SQLite, and `checkout`, `invite_row` and `kernels` show nothing alone.

## For whoever checks the comparison
Small programs. What could be unfair, and what is known about it:

1. **There is no graphics card on the private display.** OpenGL is Mesa's there, on the processor, and most of the time that Slint needs with femtovg and skia is that of Mesa's threads. Its software renderers paint in the same way as Mosaic's programs, so only these can be compared there. Nobody may say that Mosaic is faster than Slint with a card before both ran on a display with one.
2. **What is in the file.** Mosaic's programs have X11, Wayland and accessibility, and can't be made without them. In Slint this is `slint-<renderer>` without `-x11` and `-least`. Slint's programs for desktops can always read PNG, JPEG and SVG (`i-slint-backend-winit` asks for it), and Mosaic's only have what they use.
3. **Levels.** `mosaic-size` builds the standard library of Rust again, without messages for panics. `mosaic` doesn't, and nothing like it was done for Slint, whose documentation doesn't name it.
4. **Fonts.** Each takes the one that it finds for the system. On this computer Mosaic takes Ubuntu, and Slint DejaVu Sans. The rows have letters of 16 points in Mosaic and of 12 in Slint. At its start Slint asks fontconfig about all fonts, so it takes longer where there are more of them. Here there are 453.
5. **The wheel.** `winit` 0.30.13 counts a notch that comes through XTEST twice, when the button goes down and when it comes up. So it is 120 points here, and would be 60 with a real wheel. The probe measures it and sends as many as it takes for the same way in the same time. Slint's list begins to move one refresh later, because its first picture is the beginning of the movement.
6. **How many pictures, and how even.** Under X11 Slint paints by a timer that only knows whole milliseconds, 16 for a display with 60 Hz, which gives 62 pictures in a second. Mosaic follows the 60 of the X server. So more pictures in a second aren't better here. Without a real refresh, the server makes one up: it waits for whole milliseconds, counted from when it is asked. A script without any toolkit gets very even refreshes if it always asks at the same moment after the last one, and ones that are several milliseconds off if it asks at any moment. Mosaic asks when it has drawn, which doesn't always take the same time, so its pictures are less even here than Slint's. Only a display can say how it is with one.
7. **The slowest percent** of the processor time says as much about the processor as about a program. A script that does the same small piece of work once per refresh, without any toolkit, finds its slowest percent three times as slow as the one in the middle, because the clock of a processor that is mostly idle goes up and down.
8. **When nothing happens**, a thread of Slint wakes up twice a second. It belongs to the crate `blocking` 1.7.0, through which `zbus` 5.19.0 opens every connection to D-Bus, and it never ends. Without accessibility it is there too, because Slint asks the desktop for its colors. So it isn't a matter of the message bus without services that the private display has.
9. **Memory.** Both share one picture of the window with the X server, and half of it is counted in each program. Files that are mapped, such as libraries and the program itself, are divided among all programs that have them, so this part depends on what else runs. When the same program ran twice at the same time, up to a third was missing. The part without mapped files is the same in each round, so it is the better one to compare.
10. **The X server's work** isn't in the numbers. It was looked at by hand while the list scrolls, and neither of them leaves work to it that the other one does itself.
11. The rows for all toolkits in Rust are made as `String` first and then copied into what the toolkit wants, once, at the start.

## Questions
None yet.

## To go on
Large projects:

1. Somebody checks the comparison. What differs between both programs is in [the README](../../../bench/large/README.md#the-program), and also how each time is taken.
2. Then ten rounds, all of them anew, with one `mosaic` that has windows and `mosaic build`. `--add` puts rounds together that were taken in pieces. A round of `preview editor check` with 100 components takes 2 minutes, and `build` 3. `release` and `libraries` take 5 each, nearly all of it for Slint, so one or three rounds have to do.
3. With 1,000 components, everything but `release` and `libraries`. rustc needs 1.7 GB for Slint's program for development with 100 components, so that with 1,000 needs a computer on which one program may have much more than 4 GB.
4. The causes below, a branch for each.

Small programs:

1. Somebody checks the comparison, with the list above, and what is unfair is corrected.
2. Then ten rounds, with the newest version of the shared branch. Enough for this are `mosaic`, `mosaic-speed`, `mosaic-size`, and of Slint its default, `slint-software`, `slint-skia-software`, `slint-software-z` and `slint-software-least-z`: in the rounds with all ways, each number was best with one of these, or the same with all. For them `--only start,scroll,type` takes 6 minutes a round and wants a quiet computer. `--only idle` takes 11 minutes a round, and other work beside it doesn't matter, because it only counts memory, wake-ups and processor time. `--add` puts all of it together.
3. `node compare.mjs` writes the table for `RESULTS.md`. It names what is better in Slint too.
4. The same on a display with a graphics card, for femtovg and skia. Until then no table says anything about programs that use one.

## For others
1. **Fonts**, `crates/mosaic_text/src/font/system.rs`: each start of a program asked the system about every part of the path of each folder with fonts, and made two strings for each file and each family that it looked for. Corrected on the branch `local/race-fonts`, with its own report.
2. `crates/mosaic_tools/src/watch.rs`, line 127: the pause between two looks at the files is 50 times as long as a look. That is meant to save processor time, but with 1,000 files `mosaic run` begins up to half a second after a file was saved, and with 5,000 files 2 to 6 seconds after it. The new picture itself takes 0.3 and 1.7 seconds. `inotify` tells it at once on Linux, and other systems have something like it; looking again and again is still right for network disks. To see it: `node bench/large/measure.mjs <folder> preview --only mosaic --rounds 1` with 5,000 components.
3. `crates/mosaic_lsp`: the problems of a document come with those of the whole package, which is checked from the beginning 25 ms after the last key. The larger the project, the longer it takes: about 0.1 s after a key with 100 components, 0.2 s with 1,000 and 1 s with 5,000. A check of the document alone, which answers requests (`Package::near` in `packages.rs`, line 144), takes 12 to 19 ms with 100 and with 1,000. If its problems were published first, those that somebody is typing at would be there after that time, whatever the size of the project.
4. The memory of the same server: 44 MB with a project of 44 components, of which 33 are its own and not files. Nearly all of that must be the library, because 1,000 components take only 60 MB more. After a few changes it has 62 MB with 44 components, and 167 instead of 105 with 1,000: what the last check of the whole package has found stays until the next one is done, so there are two at a time.
5. `crates/mosaic_lsp/src/rename.rs`, line 159: renaming checks all files that have the name twice, as they are and as they will be. What they are is known already when the whole package was checked, and both checks can run at the same time. It takes 0.2 s when 375 files change and 1.2 s when 1,861 do.
6. `crates/mosaic_c/src/parallel.rs`: each thread reserves 512 MB for its stack. With 1,000 components the generator starts eight of them, and where a program may have 4 GB at most (`ulimit -d 4000000`), it stops with `a thread: Os { code: 11, kind: WouldBlock }`. With six threads it works, and uses 0.17 GB. If a thread can't be started, the others could do its work. To see it: `cargo run --release -p mosaic_c --example build -- <folder>/mosaic --optimize develop` with that limit and at least eight processors.
7. `crates/mosaic_shell/src/unix/x11/vsync.rs`: without the Present extension, Mosaic painted 57 pictures in a second instead of 60, and fewer the longer it took to draw one. Corrected on the branch `local/race-frames`, with its own report.
8. `crates/mosaic_js/src/css/web.rs`, `asks_height` (on the shared branch): for each scroll it goes through everything below it, and what components share is gone through again for each. So the time for a page grows with the square of the project: `mosaic build --target web` takes 0.2 s with 100 components and 17 s with 1,000. All 14 looks into the running program, one every 0.7 s, were in this function, called by `find_forms`. If it kept its answer for each view, the time would grow with the number of views. To see it: `mosaic build <folder>/mosaic --target web --develop --out <new folder>` with 1,000 components.
9. `crates/mosaic_c/src/views/mod.rs`, `is_whole` (on the shared branch): with `--develop` the generator writes a file for each one of the source, so that clang only compiles what changed, but not when the program has views. Then all of it is one file, which clang compiles from the beginning after every change, on one processor. With 1,000 components a build after one changed line takes 8.4 s, as long as the first one, and 1.3 s if nothing changed. For release it takes 36 s. To see it: `node bench/large/measure.mjs <folder> build --only mosaic --rounds 1`.
