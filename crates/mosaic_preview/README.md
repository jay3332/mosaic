# mosaic_preview

`mosaic run`: a program in a window or in a terminal, run by the interpreter, while somebody writes it. Each change that is saved shows at once,
and state stays where the changed program still has a place for it. What is wrong lies over the program until it is corrected.

```sh
mosaic run                                      # the package around the current folder
mosaic run examples/todo.mos                    # a file
mosaic run examples/apps/board --target terminal
mosaic run examples/chat.mos:Bubble --dark      # one component
mosaic run --hidden                             # only for tools, without a display
```

While it runs, tools can look at it and use it: `mosaic apps`, `mosaic tree 1`, `mosaic try 1 'click button "Save"'`, `mosaic state 1`,
`mosaic log 1`. The title of the window says so then, and Shift+Escape ends it until the program is started again. Whoever comes hears of the files as they
are then: `src/source.rs` looks once more before the first answer. How they find it, and who may, is in [`mosaic_live`](../mosaic_live).

The command with its options is in `mosaic_cli`, and calls `run` here. Values for properties that need one are made up.

| File | Does |
|---|---|
| `src/lib.rs` | Decides where a program runs |
| `src/source.rs` | Makes programs from files on a thread of its own, now and after each change, and corrects mistakes when somebody asks for it |
| `src/preview.rs` | Runs one: what a person does goes in, and what to paint, to ask the system and to wait for comes out |
| `src/shown.rs`, `src/problems.mos`, `src/trouble.rs` | What is wrong, over the program. It is shown by a program too |
| `src/window.rs`, `src/terminal.rs` | Connect that to `mosaic_shell` and `mosaic_tui` |
| `src/live.rs` | Lets tools in: does what they want between two things that happen anyway, and answers them |
| `src/hidden.rs` | Runs a program that only tools see, with a real clock, network and files |
| `src/world.rs` | This computer, as programs see it. Most of it is `mosaic_tools::run::system` |
| `src/interrupt.rs` | Ctrl+C in the terminal ends what is in a window |
| `src/tell.rs` | What the command says while a program runs |

Foreign functions can't be called, and pictures aren't painted on the graphics card.

## Several windows

An app has the windows that it would have when it is built: all of them on a desktop, where closing the first one ends the program, and only the
first in a terminal. What is in another one shows there as a component, `mosaic run notes.mos:Palette --target terminal`.

- A changed program keeps its windows, by their names: their places, sizes, state and focus. A new one opens, and one that isn't there any more
  closes. The first stays open under another name, but what is in it begins anew then.
- What somebody has closed stays closed until the program begins anew, with *Start again* or a new `mosaic run`.
- What is wrong lies over all windows, and goes away in all when somebody puts it away in one. `src/shown.rs` says why.
- Tools see and use all of them, and `--hidden` has them too.

## Tests

```sh
cargo test -p mosaic_preview                    # a person who uses a window, without one
cargo test -p mosaic_cli --test terminal        # the command in a terminal
cargo test -p mosaic_cli --test program live    # tools and `mosaic run --hidden`
```

The first compare what is painted after each frame with a picture of everything, also while a tool uses the same window.
