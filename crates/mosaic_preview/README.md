# mosaic_preview

`mosaic run`: a program in a window or in a terminal, run by the interpreter, while somebody writes it. Each change that is saved shows at once,
and state stays where the changed program still has a place for it. What is wrong lies over the program until it is corrected.

```sh
mosaic run                                      # the package around the current folder
mosaic run examples/todo.mos                    # a file
mosaic run examples/apps/board --target terminal
mosaic run examples/chat.mos:Bubble --dark      # one component
```

The command with its options is in `mosaic_cli`, and calls `run` here. Values for properties that need one are made up.

| File | Does |
|---|---|
| `src/lib.rs` | Decides where a program runs |
| `src/source.rs` | Makes programs from files on a thread of its own, now and after each change, and corrects mistakes when somebody asks for it |
| `src/preview.rs` | Runs one: what a person does goes in, and what to paint, to ask the system and to wait for comes out |
| `src/shown.rs`, `src/problems.mos`, `src/trouble.rs` | What is wrong, over the program. It is shown by a program too |
| `src/window.rs`, `src/terminal.rs` | Connect that to `mosaic_shell` and `mosaic_tui` |
| `src/world.rs` | This computer, as programs see it. Most of it is `mosaic_tools::run::system` |
| `src/interrupt.rs` | Ctrl+C in the terminal ends what is in a window |
| `src/tell.rs` | What the command says while a program runs |

It shows only the first window of an app. Foreign functions can't be called, and pictures aren't painted on the graphics card.

## Tests

```sh
cargo test -p mosaic_preview                    # a person who uses a window, without one
cargo test -p mosaic_cli --test terminal        # the command in a terminal
```

The first compare what is painted after each frame with a picture of everything.
