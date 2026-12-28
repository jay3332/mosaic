# mosaic_tui

Programs in a terminal, from the same scene as everywhere else. A host (the interpreter, or a compiled program) makes a `mosaic_scene::Scene`
with the fonts of this crate; the crate turns what the scene shows into cells, sends the terminal only what is different, and turns what the terminal
sends into input. It writes and reads all escape sequences itself, and depends on `libc` or `windows-sys` and nothing else outside of this workspace.

```sh
cargo run -p mosaic_tui --example tasks    # a whole program: list, field, buttons, dialog, scrolling text, progress
cargo run -p mosaic_tui --example ask      # a question below the prompt, whose answer goes to the next command
cargo run -p mosaic_tui --example speed --release
```

## The interface

The same as that of `mosaic_shell`, with the terminal as the only window. The documentation of the crate has a complete example.

```rust
impl App for Program {
    fn start(&mut self, cx: &mut Shell);                       // make the scene, with cx.fonts()
    fn event(&mut self, cx: &mut Shell, event: Event) -> bool; // Input for Scene::input, or CloseRequested; whether it was used
    fn frame(&mut self, cx: &mut Shell, target: Target<'_>);   // scene.frame(target.time, …), then target.show(&scene, &frame)
    // Optional: wake (timers and other threads), notice (clipboard, colors, suspended and resumed, fonts)
}
mosaic_tui::run(Options { title, full_screen, least, mouse }, program)
```

What is different from `mosaic_shell`, and why:

- `event` returns whether the program made use of the event, as `Scene::input` does. A key that types and wasn't used comes again as `Input::Text`,
  and Ctrl+C, Ctrl+Z and Ctrl+L have their usual meaning only if the program has no other for them. Ctrl+C twice in a second always asks to close. `Waker::is_interrupted` tells
  another thread that Ctrl+C is waiting, so that work without an end can be stopped.
- `Target::show` takes the scene and its `Frame` in place of pixels.
- `Shell::answer` does what `Scene::take_asks` returns, and `Shell::follow` what `Frame::next` asks for.
- `Notice::Fonts`: the terminal said how it measures letters after the first frame. Give the scene `cx.fonts()` and call `fonts_changed()`.
- `utc_offset(ms)` says how far the clocks here are from UTC at some time, for a host without `mosaic_shell`.

A host for Mosaic programs also has to do two things with their themes:

- Use `terminal_theme` of the `app`, or `terminal_dark_theme` if `cx.appearance().dark`, which is also what `look.dark` is. Look again after `Notice::Appearance`.
- Call `target.screen().set_surface(Some(…))` with the value of `color.surface`. The terminal keeps its own background if that is as dark or as light;
  otherwise, as for a theme that is only light in a dark terminal, everything is filled with that color.

`Options::full_screen` takes the whole terminal. Without it the program gets as many lines as its content needs below the prompt, and leaves them there
when it ends. If the output isn't a terminal, the first frame is written as plain text, in `COLUMNS` × `LINES` or 80 × 24 cells, and the program ends.

`Screen` (a scene in, bytes out) and `Parser` (bytes in, input out) work without a terminal, for one at the other end of a connection.

## How views look

One cell is 8 × 16 px. The scene lays out in whole cells; what would be in the middle of two is in the first. This crate decides which characters show what the scene says.

| | |
| --- | --- |
| Text | One look per cell: 600 and more is bold. Sizes, fonts and letter spacing are ignored. Wide and combining characters and emoji take the cells that the terminal gives them; a terminal that doesn't join emoji gets the first of each sequence, and letters for flags. Characters that would do something to the terminal are `�`, and those that mean nothing where they are, are left out. |
| Right to left | Put in order and joined here, since most terminals do neither. |
| Links | OSC 8, and only for addresses of the web, mail and phones. The same are opened when a program asks for it. |
| Borders | `─` for 1 px, `━` for 2, `═` for 3, halves of cells from 4 px on, dashes and dots, round corners. Lines of one layer that meet are joined: `├ ┼ ╆`. What fills a box also fills the cells of its border, so the line is half a cell inside of its edge. A frame around something in nearly the color of what is behind it, as a card, has no color of its own, because a band of it would be seen outside of the line; in a layer it has the color of the page. Nothing that is behind a frame is seen inside of it. Where a hairline is at some sides only, as between the days of a calendar, the color of the box ends before the line. |
| One line high with a border | Filled with some of the color of the border if it would hardly differ from what is behind it: nearly all of a hairline, as for a button, and a little of a stronger one, as for a text field. `▏ ▕` at the sides where that says more: with the focus, with something wrong, and with 16 colors or fewer. One of 2 px over something, as around the chosen cell of a table, gives that a tint and hides no letter; so does one around two lines, which have no cell between the lines of a frame. |
| Small boxes | Two or three cells with a border are `[ ]`, and `▐✓▌` when they are filled with its color, unless that would be the same one of 16 as around it. Round and one cell wide: `●`, two cells wide: `▐▌` in the middle of them, as the part of a slider or switch that moves; with a border, `○` and `◉`. |
| Thin boxes, dividers | Lines, or eighths of a cell: `▁ ▏`. Parts of cells for boxes without content, such as bars of a chart. |
| Gradients | A color per cell. |
| Shadows, blurs | Not shown. What is behind a blurred box shows its colors, without letters. |
| `blend` | Combined cell by cell, letters with what lies over them: a title with a gradient in front of it that only shows where it is darker has letters of its colors. |
| Opacity, tints, disabled | Mixed with the colors below. Of 16 colors the nearest would often be the same as without it, so what is mostly transparent is gray, and a line that is chosen or under the pointer the gray next to that of the page. |
| Chosen text | A tint. Where the few colors of a terminal make that the same as what is around it, as in a blue field, black on white or the other way round, and without colors the opposite of an inverse field. |
| Focus | No ring, which would need cells of others. A frame changes its color; other boxes get `▌ ▐` inside, only the first if they are wide; if there is no room, a tint. |
| Icons | A table of over 350 names and characters that fonts for terminals have (`src/draw/icons.rs`), one or two cells, turned arrows, moving spinners. `file-heart`, which isn't in it, is a `file`. Without a good character it is `▪`, never a wrong one. |
| Pictures | With Kitty's protocol (also Ghostty), iTerm2's (also WezTerm) or sixel in their own pixels; otherwise two colors per cell with `▀`; two of the same of 16 are no line. |
| Canvas | Lines as braille, eight dots per cell, areas and thick lines as parts of cells, letters as letters. The edges of rectangles, and of paths that are one apart from their corners, are moved to where a part of a cell ends, so that bars are clean. With 16 colors a dot is in or out, as the soft edge of something would be another one of the 16, and what can be seen through is `░` or `▒`. |
| Scroll bars | Over the last column while something scrolls or the mouse is there, as in windows. They end at half cells. |
| Caret | The cursor of the terminal, so that input methods and screen readers find it. |

Keys that arrive together, because somebody types ahead or a program sends them, go to what the one before has opened: if a key asks for a frame, the program
gets one before the next key.

Colors are mixed in 24 bits and then reduced to what there is: 24 bits, 256, 16, or none, where bold, faint, underlined and inverse have to do. That comes from
`NO_COLOR`, `COLORTERM`, `TERM`, `TERM_PROGRAM`, and from asking the terminal. Its own background (OSC 11) decides between dark and light, also when it
changes (mode 2031).

People choose the 16 colors, so nobody knows how they look. The hue of a color decides which one it becomes, and letters get another one if they couldn't
be read in front of what is behind them in one of nine common sets (`tests/terminal/contrast.rs`). What is filled with a color that has a hue which
`color.surface` hasn't, such as a line that is chosen, stays different from the rest: light gray in front of white, inverse without colors. What
is pale in a picture or a drawing becomes gray, as the only numbers with its hue are for what is stronger there.

`TerminalTheme` in `std/ui/theme.mos` has the sizes that go with this: controls one line high, no shadows, light or dark as the terminal is.

`crates/mosaic_cli/tests/terminal` runs all of `std/ui` and every example with `mosaic run` and shows them in the emulator of the tests here. `gallery.mos` there is a
program with every component, for looking at them.

## How it works

| Module | |
| --- | --- |
| `app.rs`, `run.rs` | The interface; the loop: read, call the program, paint, write once |
| `caps.rs`, `modes.rs` | What the terminal can do, from the environment and its answers; what is turned on and off |
| `draw/` | `CellPainter` of the scene: boxes, lines, letters, icons, pictures, canvas, opacity |
| `grid.rs`, `screen/` | Cells as they should be and as they are, and the bytes for the difference |
| `input/` | The parser: keys, mouse, pasted text, answers |
| `sys/` | The terminal, signals, clipboard programs. The only place with `unsafe` |

- **An update** is one write. Only cells that differ are sent, with the shortest way to move the cursor and to change the look, erasing and repeating
  (`ESC[K`, `ESC[X`, `ESC[b`) where that is shorter. When something scrolls, the terminal moves the lines itself if that leaves less to send, with margins at
  the sides where it has them. Updates of more than 256 bytes are shown at once (mode 2026).
- **A slow terminal** isn't sent more than it can take: writing never waits, and while something is left, or a connection hasn't answered (`ESC[5n`) after
  1,500 bytes, frames are skipped. What is shown next is what is current then, and keys work meanwhile.
- **Input** is Kitty's protocol for keys if the terminal has it, else `modifyOtherKeys`, else the old sequences. Only the first one tells when a key is
  let go, and not for Enter, Tab and Backspace. For all others, a key that was used is let go right after it. Where Escape may be a key or a start, it is
  the key after 25 ms (60 ms through SSH). What can't be a key is waited for longer, so that the rest of a sequence isn't typed when a connection pauses.
  Sequences may come in any pieces, and what isn't understood is dropped. Alt with Left, Right, Backspace and Delete, or `ESC b`, `ESC f` and
  `ESC d`, count as the same keys with Control if the program has no use for them: so Option moves by words on a Mac.
- **The clipboard** is written with OSC 52 and with `wl-copy`, `xclip`, `xsel`, `pbcopy`, the buffer of tmux, or the system on Windows. It is read with these, or with OSC 52; if nobody
  answers, the program gets what it copied itself.
- **The end** is always clean: after `quit`, a panic in any thread, a signal, a crash, and while stopped with Ctrl+Z or by another program. Answers and moves
  of the mouse that are still on their way are taken in before that, so they aren't typed into the shell. A program that survives a panic gets the
  terminal back. Handlers for signals only write bytes that were made before, and signals that were ignored at the start, as with `nohup`, stay so.
- **Waiting costs nothing.** No timer runs unless something moves.

## Speed and size

`examples/speed.rs` in the release profile. The machine had 4 cores and 60 others who wanted them, so this is the time that a core has worked for it: the
median, and the best where it differs much.

| 200 × 60 cells | Scene | Screen | Bytes |
| --- | --- | --- | --- |
| Everything painted and sent again | 1 µs | 0.5 ms | 15,808 |
| A changed line | 4 µs | 20 µs | 38 |
| Scrolled by three lines | 6 µs | 0.4 ms | 1,075 |
| Nothing changed | 0.3 µs | 0.2 µs | 0 |
| The first frame of a program | 2.1 ms, best 1.6 ms | 0.7 ms, best 0.6 ms | 15,808 |

When something scrolls, its area is compared with the screen twice, as it is and moved, to choose what leaves less to send. Most of the time goes into
painting the area again: the scroll bar over it moves too, and damage is made of few rectangles.

**The first frame** of that program has 2,400 views and 1,500 texts. Of what the scene does for it, 46 % is layout, 38 % looking up styles and 12 % getting memory. On a
clock on the wall it was 8 to 38 ms on that machine, and nearly all of that was waiting for a core.

From the start of `tasks` to its first screen it takes 11 ms (best 3) in a terminal that answers questions, and 165 ms in one that never does, since that
is how long the program waits for it. A program where nothing moves isn't woken and sends nothing.

**`tasks`** is 851 kB, 726 kB of it code, when it is built like the library for compiled programs with `--optimize size`:

```sh
RUSTC_BOOTSTRAP=1 RUSTFLAGS="-Cforce-unwind-tables=no -Zunstable-options -Cpanic=immediate-abort" \
  cargo build -p mosaic_tui --example tasks --release --target x86_64-unknown-linux-gnu -Zbuild-std=std,panic_abort \
  --config 'profile.release.lto="fat"' --config profile.release.codegen-units=1 --config 'profile.release.panic="abort"' --config 'profile.release.opt-level="z"'
```

With one codegen unit, fat LTO and `opt-level = "s"`, but the usual `std`, it is 1.37 MB: over 150 kB of that is what prints where a panic happened, 100 kB are
tables for unwinding, 40 kB more relocations. Without them, a panic is a crash like any other, after which the terminal is as it was. In the plain release
profile it is 1.98 MB.

**Compiled programs** for terminals (`mosaic_c` with `--front terminal --optimize size`, the library of `mosaic_rt` with only the feature `terminal`): `hello` is
865 kB, `todo` 975 kB, a gallery of all of `std/ui` 1.26 MB, and the largest of the ported programs, `conduit`, 1.42 MB.

## What was tried

| | |
| --- | --- |
| The emulator in `tests/terminal/emulator.rs` | Understands exactly what is sent, and panics at anything else. After each of many random changes to random scenes, it has to show the same as if everything was sent afresh. Seeds 0 to 6,000 and 10,000 to 18,000 were run during the work on it. |
| Keys and answers | The examples of Kitty's document and of xterm's `ctlseqs`, cut at every byte, with garbage between, late, and never (`protocols.rs`, `input.rs`, `rough.rs`). |
| Hostile text | Control characters, sequences, marks without letters, links that aren't: nothing of it reaches the terminal (`attacks.rs`). |
| Sizes | 1 × 1 to 1,000 × 300 cells, and things cut by edges, by others in front, and by scrolling (`extremes.rs`). |
| Programs in Mosaic | Every example, port and component of `std/ui`, with keys and the mouse, run by the interpreter and compiled, in four looks: true color and 16 colors, dark and light. Of 250 pictures all are the same both ways, except where a program rolls dice, shows the time or moves. `crates/mosaic_cli/tests/terminal` keeps a part of it. |
| tmux 3.4 | 600 random programs show the same cells as in our emulator (`MOSAIC_REAL=tmux`); `tasks` and `ask` by hand. |
| tmux 3.7c on macOS 26.3 | 600 random programs. `tasks` and `ask` with keys, the mouse, new sizes, Ctrl+Z, `SIGSTOP`, signals and crashes, from zsh, bash and fish. |
| xterm 390 | 200 random programs (`MOSAIC_REAL=xterm`). `tasks` and programs in Mosaic with most of `std/ui` by hand, dark and light, with pictures. |
| Real pseudo-terminals, `script` | Start, end, panic, crash, signals, Ctrl+Z, resizing, output into files (`tests/terminal/ends.rs`). |

Not tried, only written by what they document: Kitty, Ghostty, WezTerm, iTerm2, foot, Alacritty, the terminal of VS Code, Windows Terminal and the console of
Windows, the terminals of macOS, GNOME and KDE. What Ghostty 1.4 and the terminal of macOS 26 send for Option and Command comes from their own tables of keys.
The code for Windows is compiled, but has never run.

```sh
cargo test -p mosaic_tui
MOSAIC_PICTURES=/tmp/pictures cargo test -p mosaic_tui --features pictures looks     # each screen as a PNG, to look at
MOSAIC_SEEDS=0..40000 cargo test --release -p mosaic_tui fuzz             # more random programs
MOSAIC_REAL=tmux cargo test -p mosaic_tui others_show_the_same            # against a real one; xterm needs an X server
```

## Limits

- A terminal that doesn't say how it measures letters can get a wide emoji wrong. The rest of a line stays in its place, because the cursor is set again
  after each character on which terminals disagree.
- Inline programs have no mouse, since that would take the selection from the terminal, and no sixel or iTerm2 pictures, since those can't move with lines.
- Windows below the main one, file dialogs and notifications of the system don't exist in a terminal.
- In a terminal smaller than `Options::least` a message asks for more room.
- Ctrl+Z in a text field undoes, as everywhere; it stops the program where nothing else uses it, if there is a shell that can continue it.
- GNU Screen isn't asked for the number of its colors, since it would show the question. `COLORTERM` tells it.
- Nothing is read out: screen readers get the text of the terminal and the place of the cursor, not the accessibility tree.
