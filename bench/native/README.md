# Native toolkits compared

The same three programs made with several toolkits, in the way people who know each of them would write them, and a script that builds all for release, checks that they do the same, and measures them: size, start, memory, processor time when idle, typing into a filter, and scrolling. It exists to hold what `mosaic build` makes against the best there is.

```sh
node run.mjs
```

This builds everything into `dist/`, which takes a while the first time, and then measures for one to two hours. It writes `results/<system>.json` for programs and `results/<system>.md` for people. It needs Node 22 and nothing from npm. On Linux it needs X11 (or Xwayland), or Xvfb when there is no display; on macOS it needs version 14, and for SwiftUI and AppKit a Mac with Apple's processor and version 15. Toolkits that a machine doesn't have are skipped, and it says what to install.

```sh
node run.mjs --list                                  # what can be built here, and what is missing for the rest
node run.mjs --only size,check                       # no timing
node run.mjs --toolkits qt,slint --programs rows
node run.mjs --samples 10                            # more certainty
node run.mjs --only start,scroll --samples 1 --add   # one more round of these two, for a computer that can only be quiet for minutes
node run.mjs --jobs 2                                # leaves cores for others while it builds
node compare.mjs results/linux-x64.json large.json > RESULTS.md   # Mosaic against Slint, also with what bench/large has measured
node run.mjs --help
```

**[RESULTS.md](RESULTS.md) has Mosaic against Slint**, on a computer without a graphics card for these programs. For the other toolkits there are no numbers here yet. They count once they were taken three times on a computer that nobody uses, with a graphics card and a display.

**`run.mjs` hasn't run on macOS yet.** The programs with SwiftUI and AppKit were built, checked and tried on a Mac with [their own scripts](apps/appkit/README.md), but before they were moved to this folder. `probe/mac.swift`, which is for the other toolkits, was never compiled. A parser found no wrong syntax in it, and that is all.

## The programs

Every window has a content of 800 × 600 points. All else looks as the toolkit makes it when nobody asks for more, so buttons and fields differ. Browsers make hardly anything, so the web pages have the style sheets of `bench/web`. All programs have the same behaviour, which `check.mjs` tests with real clicks and keys, reading what the window shows. (SwiftUI and AppKit have [a check of their own](apps/appkit/README.md) with the same steps as `bench/web`.)

- **counter** (title "Counter"): a number that starts at 0, in 40 points, a button "Less" that is disabled at 0, and a button "More", in the middle of the window, or of its upper end in the web pages.
- **todo** ("To do"): the same as [in bench/web](../web/apps/mosaic/README.md#what-the-programs-do). A field ("What needs doing?") and "Add", which is disabled without text; spaces around it are dropped, and Enter does the same. The filters "All", "Open" and "Done", and "n left". Every item has a box, its text, "Edit" and "Delete". A click on the text is one on the box. "Edit" shows a field with the keyboard instead of the item: Enter saves, or deletes the item when nothing is left; Escape and leaving the field cancel. "Nothing here" is there when no item is shown, and "Clear done" when an item is done. The column is 520 points wide.
- **rows** ("Rows"): the head is 96 points high and has a field ("Filter") and "n of 10000". Below it is a list of 10,000 rows, each 32 points high: the id 16 points from the left, and the label 80 points from the left. The filter keeps rows whose label contains the text, whatever the case, and when it changes, the list goes back to its start. The labels are the ones [of bench/web](../web/shared/data.js), so every program shows the same text.

## Toolkits

| | | |
|---|---|---|
| `mosaic` | Mosaic | `mosaic build`, with the compiler of this repository. [Its README](apps/mosaic/README.md) says more |
| `swiftui` | SwiftUI | `LazyVStack` in a `ScrollView`. [Its README](apps/swiftui/README.md) says why not a `List`. Only for macOS |
| `appkit` | AppKit | `NSTableView` with views that are used again, no storyboards. Only for macOS |
| `gtk` | GTK 4 | C, with `GtkBuilder` templates and `GtkListView` over a `GtkFilterListModel`. Only for Linux |
| `qt` | Qt Quick | QML compiled ahead of time by `qt_add_qml_module`, models in C++, Qt Quick Controls, `ListView` |
| `flutter` | Flutter | Material, `ListView.builder` with a fixed extent |
| `electron` | Electron | The hand-written pages of `bench/web`, and for the rows a small list that only has elements for what can be seen. Packed by `@electron/packager` into an asar |
| `tauri` | Tauri | The same pages in the web view of the system: WebKitGTK or WKWebView |
| `slint` | Slint | `.slint` compiled into the program, `ListView`, the default style and renderer |
| `egui` | egui | `eframe`, `ScrollArea::show_rows`. Dark unless the system says otherwise, which is its default |
| `iced` | Iced | It has no list that only makes the rows that can be seen, so the program does it with `scrollable` and `on_scroll`, as its users do |

Two of them can be made in other ways too, which are only measured when somebody names them:

- **Mosaic** at the levels `speed` and `size`: `mosaic-speed`, `mosaic-size`. `mosaic` is `balanced`, which people get if they say nothing.
- **Slint** as `slint-<renderer>[-<style>][-x11|-least][-<level>]`. The renderer is `femtovg` (OpenGL), `skia` (OpenGL), `skia-software` or `software`, and is alone in the program, where `slint` has femtovg and software, as its template does. The style is `material`, `cupertino` or `cosmic`, and without one `fluent`, the default. `x11` leaves out Wayland, which its documentation recommends for a smaller program. `least` also leaves out support for screen readers, which a program for people shouldn't, and the tables for unwinding, which [Mosaic's programs](#whats-in-the-file) don't have either. The level is `s` or `z`, as in `opt-level`. So `slint-software-least-z` is the smallest that was tried, and `slint-software` has the same in it as Mosaic's programs. Tried were `slint`, the four renderers alone, and `slint-software` with `-s`, `-z`, `-x11-z`, `-least` and `-least-z`. Of the styles, only `material` with the counter: it has the same size, start and memory as `fluent`. `cupertino` and `cosmic` were never built.

Versions are fixed: in `Cargo.toml`, `package.json` and `pubspec.yaml` and their lock files. GTK, Qt, WebKitGTK, Flutter and Xcode are the ones on the machine, and the report names them. One crate isn't the newest: `blocking`, which Slint, egui and Iced use for messages to the desktop, is 1.6.2 and not 1.7.0. Since 1.7.0 [one of its threads never ends and wakes up twice a second](https://github.com/smol-rs/blocking/issues/83), which has nothing to do with these toolkits. That is corrected there, but not released yet. Then the newest one goes in again: `cargo update -p blocking`.

Everything is a release build as its makers recommend it: link-time optimization, one codegen unit, `panic = "abort"` and no symbols for Rust; `-O3`, LTO and no symbols for C and C++; `flutter build --release`; whole-module `-O` for Swift. One thing isn't the default: Electron's spell checker is off, because Chromium loads a dictionary from the network for it at the first start.

## How numbers are taken

**No program that somebody would get has anything in it for measuring.** Toolkits do have ways to say that a frame is done, but they mean different things: that commands were given to the graphics card, that buffers were swapped, or that the compositor has shown it. Some have none, and code for it would make a program that nobody ships. So another program, the probe, does it. There are two kinds:

- **From outside**, for everything on Linux, and on macOS for all but SwiftUI and AppKit. The probe (`probe/x11.c`, `probe/mac.swift`) starts the program, gives it real input, and watches its window like a compositor does. What it does is the same for every toolkit, also for the ones that come later.
- **From inside**, for SwiftUI and AppKit: `apps/appkit/shared/probe.m` is linked into a second copy of the program, and only that one is measured. It needs no permissions and doesn't take the keyboard and the pointer from anybody. It also knows how long the main thread was busy, which nobody can see from outside, but not when a picture was shown.

Both are told what to do in the same way, give the same input, and answer in the same form (see [below](#the-probe)). Processor time and memory come from the kernel in both cases, so these can be compared across all toolkits. What only one kind knows has columns of its own in the report.

What it uses:

- **Input**, from outside, goes to the display server, not to the program: the XTEST extension on Linux, `CGEvent` on macOS. The program can't tell it from a mouse and a keyboard. From inside, events go to the program's own window.
- **Pictures**: on Linux, the Damage extension tells when something was drawn into the window, which is how a compositor knows that it has something to do. What is drawn within 2 ms belongs to one picture. On macOS, ScreenCaptureKit gives every picture of the display with the time when it was shown. Then the pixels are compared, so a program that draws the same again has not changed anything. While scrolling on Linux, every drawing counts as a picture.
- **Processor time and memory** are those of all processes of the program, so the helpers of Electron and WebKit are in them. `probe/usage.c` asks the kernel. The time is that of all threads, in user mode and in the kernel, and includes threads that have ended. The probe from outside and the display server are not in it. The probe inside does hardly more than write down times. Memory that several programs share, such as the code of a library, is divided among them. So the same program must not run a second time while its memory is measured, not even for another round of the same script.

What is measured:

- **Size**: all files of a program as a person gets it, not compressed, and without a probe. On Linux, the report also names the libraries it loads from the system, apart from those that every program with a window has (the C and C++ libraries, X11 and Wayland, OpenGL and Vulkan, fonts): somebody who doesn't have the toolkit has to install them.
- **Start**: from the start of the process to the first picture that isn't empty, and to the complete one. That is the first picture that differs in fewer than 100 pixels (a caret) from the one that stays for a second. If a toolkit lets something fade in, such as the ring around a field that has the keyboard, it is complete after that. The files are in the caches of the system: each program was started once before. From inside, it is the time when the complete picture was given to the window server, so one or two refreshes of the display are missing.
- **Idle**: memory, processor time, and how often threads woke up, in 5 seconds in which nothing happens, from 12 seconds after the start on. Before that, some still have something to draw: WebKitGTK lets its scroll bar fade away, and GTK gives the keyboard to the first field, whose caret blinks for 10 seconds. In `rows` also right after a letter was typed into the filter and deleted again, with a caret that blinks. This is something to draw twice a second or, where it fades, all the time. GTK stops it after 10 seconds, others never do. On Linux, memory is the proportional set size: memory that processes share is divided among them. So libraries that other programs use at the same time count less, and with few programs open, all of it counts. The report also has it without files that are mapped into memory. On macOS it is the footprint, as in Activity Monitor.
- **Typing**: "red chair" is typed into the filter and deleted again, three times, ten keys a second, however long the program takes. On Linux, each key comes at another moment between two refreshes. From 10,000 rows down to 54 and back, there are easy and hard ones among them. The report has the processor time from one key to the next, and from outside also the time from a key to the last picture in which the list changed. Which keys must change what the window shows is known from the data. If no such picture came before the next key, that is counted.
- **Scrolling**: 600 times, once per refresh of the display (60 a second on Linux), the wheel goes on by 100 points, which brings about three new rows into the window. The report has the processor time from one refresh to the next, which is the work for one picture, pictures per second, how far 99 % of the times between them are at most from the one in the middle, and how many came late: more than one and a half refreshes after the wheel, or, from inside, after the one before. At the end, the rows in the window are read to see that they are right, and how far the list came.
  - Under X11, a wheel only has notches, and how far one goes is up to the toolkit. So the probe first turns it by single ones and looks how far the picture moves. Then it sends as many as it takes for the same 60,000 points in the same 10 seconds. So all have the same rows to show in the same time, and none looks fast because it moves less.
  - The single notches, six of them, also show how long it takes until the picture begins to move when nothing else happens. While the list keeps moving, nobody can see from outside which notch a picture belongs to.
  - Each notch comes at some moment of its share of the time, the same ones for all. At even distances, a wheel with notches of 100 points would turn at the same moment between two refreshes for the whole 10 seconds, and it would be chance which one that is.
  - Lists of Qt Quick have a highest speed, so they don't come as far. The report shows it.
- **Memory after scrolling**: 5 seconds after it.

Each round starts every program three times for its start, and then once for each of the others. The programs take turns, also with their three starts, in another random order every time, so that a machine that gets slower or busier meets all of them. The report has the median of 5 rounds with the lowest and the highest. Between programs, it measures how busy the machine is with other things. If everything stood still in between, because something shares out the computer and stopped this script with all that it has started, it measures again: a program that is stopped looks like one that needs nothing.

### What it takes for numbers that count

Run `node run.mjs` three times, and compare the reports. If they don't agree, something of this is missing:

- A computer with a graphics card and a display. Without a card, the processor paints, which is a comparison of something else: the time then goes to a software renderer, and programs that would leave work to the card pay for it. Xvfb has no refresh rate either, so programs draw as often as they like. The report warns of both.
- Nothing else to do, the power supply connected, and no other window in front. Keep the mouse and keyboard still while it runs.
- On Linux, a compositor that doesn't hold programs back. Variable refresh rates make intervals vary for reasons outside the program.
- On macOS, for all but SwiftUI and AppKit, the program with your command line needs two permissions in System Settings, Privacy & Security: Screen & System Audio Recording, and Accessibility. The probe says so if one is missing.

### What it doesn't measure

- Work and memory of the graphics card, and what the display server does for a program.
- A first start after the computer was turned on.
- Energy.
- The time from a picture until light comes out of the display. It is the same for all.
- Wayland. On Linux, all numbers are from X11. Toolkits have other code for Wayland, also for when they paint: Slint follows a timer under X11, and the compositor there.
- How good something looks, how well it fits the system, and whether a screen reader can use it.

## What each toolkit gets for free

Numbers alone would be unfair in both directions, so keep this in mind.

- **GTK** on Linux, **SwiftUI** and **AppKit** on macOS are part of the system. Their programs are small because the toolkit is there already, and its code may be in memory already for other programs. On another system they would have to bring it along.
- **Qt** is a package on Linux, used by some desktops and not by others, so its programs are small there too. For macOS it is put into the program (`macdeployqt`), as for Windows.
- **Tauri** uses the web view of the system. macOS always has it. On Linux it is a big package that few have without a reason. Its processes are counted as part of the program.
- **Electron** and **Flutter** bring everything along: the engine, a language runtime, and for Electron a whole browser with codecs and translations. Flutter only takes GTK from the system for its window. They look the same everywhere, and don't break when the system changes.
- **Mosaic**, **Slint**, **egui** and **Iced** are inside the executable file, with their renderer, and use nothing but fonts, the display, the graphics card and what the desktop says about colors. Mosaic's programs paint with the processor, as those of Slint do with `software` and `skia-software`. So these can be compared without a card too.
- **Accessibility** is part of every toolkit here but Iced: it has nothing that describes its windows to screen readers. Some only start it once a screen reader is there.
- **Text**: all can show every script that has a font. How well they do it, and how well they work with input methods, isn't compared here.
- **Fonts on Linux**: Slint asks fontconfig, so it takes the font and the folders that somebody has set. Mosaic doesn't yet: it looks for families that desktops usually have, in the usual folders. Asking costs Slint time and memory at each start, and more of both the more fonts there are. With 52 fonts instead of 453, the counter's first picture came after 43 ms instead of 46, with 37 ms of processor time instead of 47 and 0.8 MB less (`slint-software`, the middle of 12 starts each, taken in turns, and of 3 for the memory). Mosaic's was the same with both. What asking costs altogether can't be measured without changing Slint. The report says how many fonts there are.
- **Lists**: GTK, Qt, AppKit, SwiftUI, Flutter, Mosaic, Slint and egui come with lists that only make what can be seen. In a browser and in Iced, the program has to do it.
- **Waiting**: egui paints the whole window whenever something happens, and nothing in between. Others repaint what has changed.

### What's in the file

Programs of Mosaic have support for X11, Wayland and screen readers, and can't be made without. That of Slint with the same is `slint-software`. It can also read pictures in PNG, JPEG and SVG, which Slint's part for windows always asks for. Mosaic's programs only have what they use.

The library of Mosaic's programs has no tables for unwinding, at every level: `mosaic build` leaves them out, and then nobody sees the functions around a crash. That is a stable option of Rust (`-Cforce-unwind-tables=no`), which `slint-…-least` has too. It also has a standard library of its own, built without the part that lists these functions, and at the level `size` without the messages of panics. That needs options of Rust that aren't stable, and no way of Slint here has them.

## Files

```
apps/<toolkit>/     sources of the programs. For SwiftUI and AppKit also how they are built, checked and measured alone
shared/             the rows for Rust, and the page with the rows for Electron and Tauri
build.mjs           makes dist/<toolkit>/<program>/, and knows what each toolkit needs
check.mjs           uses programs and says whether they are right
run.mjs             what you start
report.mjs          writes the tables
compare.mjs         writes one of Mosaic against Slint, where in each line the way counts that is best for Slint
probe.mjs           starts programs, the virtual display and a session bus
probe/x11.c         the probe for Linux
probe/mac.swift     the probe for macOS
probe/usage.c       memory and processor time, for both. It uses probe/processes.h on Linux
screen.mjs          reads text out of pictures of windows, with Tesseract
results/            what was measured, on which machine. It stays there: only RESULTS.md is in the repository
```

After a check, `pictures/` has a picture of every program in use, and one at the end. Look at them: a program can be right and look wrong.

### The probe

`BENCH` in the environment says what it does, and every line that it prints is `bench ` and an object in JSON with an `event`. Times are in milliseconds.

| `BENCH=` | |
|---|---|
| `start` | Prints when the first complete picture was there, and ends |
| `idle` | The same, and stays open |
| `scroll` | Scrolls 600 times by 100 points, prints the times, and stays open |
| `type` | Types into the filter, prints the times per key, and ends |
| `steps` | Does what comes in as JSON, one line each, and answers in the same way |

This makes it easy to try something by hand: `BENCH=type build/probe dist/qt/rows/rows`. The steps are in the header of the function `steps` in `probe/x11.c`. Those of `probe.m` are other ones, because it finds things by what they are called for screen readers.

To add a toolkit, put its programs into `apps/<name>` and say in `build.mjs` how they are built and what they need. Nothing else has to know about it. Then run `--only check` and look at the pictures.
