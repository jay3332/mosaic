# mosaic_preview

`mosaic-preview` shows a program in a window, run by the interpreter, and loads it again whenever a file is saved. State stays where the
changed program still has a place for it. Mistakes are printed as `mosaic check` does, and the window goes on with the last program that
worked. One that stops is printed with its place, and starts anew with the next save.

```sh
mosaic-preview examples/todo.mos                               # a file
mosaic-preview examples/apps/board                             # a package
mosaic-preview examples/chat.mos --component Bubble            # one component
mosaic-preview examples/todo.mos --picture todo.png --size 800x600   # a picture, without a window
```

Without an `app`, it shows the component `Main` or `App`, or the first one. If a component has properties that need values, these are made up.

| File | Does |
|---|---|
| `src/source.rs` | Makes programs from files on a thread of its own, now and after each change, and chooses the component |
| `src/preview.rs` | Runs one: events of a window go in, and what to paint, to ask the system and to wait for comes out |
| `src/world.rs`, `src/http.rs` | This computer as a `Platform`: files, storage, pictures, and HTTP with `curl` |
| `src/window.rs` | Connects both to `mosaic_shell` |

What programs keep goes into `mosaic-preview` in the folder of the system for such things, apart from what a finished program has there. With
`--picture`, a program can read files and changes none.

A preview has no notifications, no sharing, no foreign functions and no screen readers, and shows only the first window of an app.

## Tests

```sh
cargo test -p mosaic_preview
```

They play a person with the events of a window, without one, and compare what is painted after each frame with a picture of everything.
