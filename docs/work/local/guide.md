# The guide

Status: ready
Updated: 2026-12-24 21:12 UTC
Paths: the new folder `docs/guide/`

On [the third machine](machine-3.md).

## Done

[`docs/guide/`](../../guide/README.md): 20 chapters, a page for people from React, one for people from SwiftUI, and the contents. About 21,000 words and 69 programs, 2 of them with several files. The order is that in which one needs things: a first program, views, state, values, components and lists; then layout, look, input, shared state, waiting, screens and motion; then tests and promises; then drawing, packages, other languages, shipping, and a reading list as a finished app.

- Each program is complete, so it can be copied and run. Most are about books, so that a reader learns one new thing at a time and not a new subject with each program.
- "If you know React", "… SwiftUI" and "… CSS" stand in boxes. Whoever doesn't know them can skip these.
- The contents say in a box which commands work today and which are being written. Please change that box when a command is there.
- 63 lines such as `![A row with a title, a gray note and a button](spec-row.png)` wait for `mosaic render`. The names are different within each chapter, and each picture belongs to the program above it.

`python3 docs/guide/check.py` builds `mosaic` and checks everything: `mosaic check` finds nothing in any program, not even a warning, `mosaic fmt` changes nothing, every link leads to a file and a heading that exist, and every picture has a program. `--format` formats the programs in the chapters, `--write FOLDER` leaves them somewhere as files, which `mosaic render` can use later.

## How it was tested

- On this branch with the shared branch at its newest: 68 of 69 programs are right. The last one, in chapter 20, uses `overflow` of `Link`, which comes with `local/first-steps`. With the `mosaic` of that branch, there are no problems. **So please take in `first-steps` first.**
- The checker doesn't look into `test`, `app`, `theme` and `spec` yet. So:
  - **Tests**: I checked the bodies of the six programs with tests as functions. All names and types are right, except that `clock.advance` isn't known there, see below. No test has run.
  - **Specs**: both of chapter 15 and the one of chapter 20 were proved with `mosaic_prove`, by its small compiler for tests. For that the `Result` in the second was written as an enum, and `Link`, `Badge` and `Progress` in the third as the views that they are made of. The message in chapter 15 is what `mosaic_prove` says when `overflow: .ellipsis` is missing. "Try again" was taken away too, and the way into the dead end is as the chapter tells it.
  - **`app` and `theme`**: compared with `language.md` by hand.
- No program was seen on a screen. What the lines for pictures say is what I expect.

## Questions

1. Is it right that React and SwiftUI each have a page, and that Vue, Svelte, Flutter and Jetpack Compose have none? I would add one for Flutter and Compose together, if you want more.
2. Should CI run `check.py`? It takes a second when `mosaic` is built. I haven't touched `.github`.

## For others

- **Checker**: in `let clock = TestClock()`, `clock` has the type `TestClock as clock`, and `clock.advance(1ms)` is an error (`type.unknown_member`), although `advance` is a function of `TestClock`. This will hit every test with a clock as soon as tests are checked. The example is the third program of chapter 14.
- **Prover**: `examples/chat.mos` makes it stop with an index out of bounds, in `mosaic_solver/src/model.rs:43` (`the len is 298 but the index is 298`), called from `Machine::fixed_to` and `Walk::cells_in`. The program was compiled by the checker with `MonoOptions::default()`, and asked with `Checker::new(&prover, sources, Options::default()).program()`. So a variable was made after the model that is asked for its value.
- **`mosaic docs`** knows most names that people bring with them: `VStack`, `ForEach`, `useEffect`, `useContext`, `@Binding`. These lead nowhere good yet: `useState` (gives `EmptyState`, should give `state`), `GeometryReader` (`files.read`, should be `self.width`), `className` (`struct`, should be `template`), and `Suspense` (nothing, should be `async computed`).
