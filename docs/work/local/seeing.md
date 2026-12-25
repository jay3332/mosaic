# Seeing: `render`, `tree`, `try`, `run`
Status: working
Updated: 2026-12-25 01:36 UTC
Paths: as on the board: new folder `crates/mosaic_tools/src/stage/`, new commands in `crates/mosaic_cli/src/commands/`, and small commits where they are registered

## Done
- **The stage** (`mosaic_tools::stage`): a component or an app that runs without a window. `open` finds what is meant by `file.mos`, `file.mos:Component`, `Component`, an address or nothing. `Surroundings` are what is around it, and define the options for all commands at once. `Stage` runs it, and goes on after an edit with its state. Its module documentation has an example that is compiled.
- It is the same every time, nothing reaches the network or files, code without an end is stopped with its place, and values that nobody gave are made up. The answer says each of these.
- A program with errors isn't run and shows what `check` shows. Errors in files that aren't needed don't prevent it: they are left out, and named.
- **`mosaic tree`**, with `--source`, `--json`, several sizes, `--dark both` and the other options of tools.md, help and completion.
- Of what the library makes, a tree has only what people can read or use. Lists of more than 30 rows from one place in the source have 20 and a line that says how many more there are; `--json` has all.
- **Only as much of the library is checked as the program uses.** This was taken over from `local/playground` (`77b1fea` to `8146680`, only `mosaic_check` and `mosaic_tools`), and extended by functions that a tool names and by what services do by themselves.
- `for_now.rs` writes themes, windows and `Router` in a form that the checker knows, because it doesn't compile them yet. It goes when the checker does. A test fails on that day.

Not begun by this half: `render`, `try`, `run`.

### What it costs
Release build with symbols, 25 Dec, 01:30. Others compiled at the same time (load about 30 on 4 cores), so the time of the processor and the instructions (`valgrind --tool=callgrind`) say more than the clock. Best of 60 runs, from the start of the process:

| Command | Clock | Processor | Instructions |
|---|---|---|---|
| `tree examples/counter.mos` | 48.6 ms | 25.0 ms | 109 million |
| `tree examples/mail:LetterRow` | 72.1 ms | 28.0 ms | |
| `tree examples/mail` | 90.5 ms | 35.8 ms | 152 million |
| `tree examples/apps/sheet` | 159.0 ms | 62.6 ms | |
| `check examples/mail`, to compare | 60.6 ms | 24.0 ms | |
| `--version` | 1.3 ms | 1.2 ms | |

Where the instructions go, in percent:

| Part | `counter.mos` | `mail` |
|---|---|---|
| Parsing the library | 50 | 36 |
| Checking | 29 | 27 |
| `mono`, `opt` and the rest of preparing | 9 | 10 |
| Starting, first turn, layout | 6 | 14 |
| Looking for problems, with a picture for contrast | 3 | 10 |
| The tree itself | 0.1 | 0.4 |

- The goal of 50 ms is reached for small components without a cache between runs, so there is none: nothing can be out of date, and several at once can't disturb each other. Checking the whole library took 166 million instructions in place of 86, measured before the rest was there.
- Parsing the library on two threads was considered and left. It would save at most 6 ms, and names would get other numbers in each run, although `Symbol` is ordered by number.
- The next step would be not to parse the drawings of all icons: `std/icons/lucide.mos` is 630 of the 821 kB.

## How it was tested
- `mosaic_tools`: 21 tests of the stage and 5 examples in its documentation. Each exported component of `std` without type parameters is shown without a stop.
- `mosaic_cli`: 7 tests run the real program in temporary folders, one of them `tree` on all 27 examples.
- By hand: every example, 21 components of `std/ui`, loops without an end, a list of 20,000 rows, a view that is a million px high.
- `cargo test` of `mosaic_check`, `mosaic_interp`, `mosaic_scene`, `mosaic_tools` and `mosaic_cli`, and clippy for them. These fail, on the shared branch too: `one_file_is_like_all_files` in `mosaic_check` (run there at the same commit), `new_packages_have_no_problems` and `every_template_is_right` (the template `site` uses `Router`, which the checker doesn't know; not run there).
- `cargo check -p mosaic_tools --target wasm32-unknown-unknown` passes. Nothing was run in WebAssembly.

Not tested: macOS and Windows; values from a test's `sample`, because the checker doesn't compile tests.

## Questions
1. **Should `--touch`, `--reduced-motion`, `--time` and `--source` be in tools.md?** They are there meanwhile, and named in the help.
2. **Is a stop of the program a problem of the program (1)?** It is meanwhile. What the scene finds, such as poor contrast, doesn't change the number that `tree` ends with.

## For others
- **`mosaic_check`**: themes, `app`, `Router` and tests aren't compiled. A theme as a value is accepted without a message and then can't run, which stops `examples/ports/sonner`:
  ```
  theme Mine { color { text = #112233 } }
  component Inner { property look: Theme
    Column(theme: self.look) { Text("a") }
  }
  component Outer { Inner(look: Mine) }
  ```
- **`mosaic_check`**: the test `one_file_is_like_all_files` fails on the shared branch.
- **Lazy columns** (`mosaic_scene` or the interpreter): with something before the `for`, everything is made and the count is 0. With only the `for`, 8 of 500 are made. `examples/apps/sheet` and `seven_guis` have this, and pay for all their cells:
  ```
  export component A {
    Scroll(height: 100px) {
      Column(lazy: true) {
        Text("head")
        for i in 0..<500 key i { Text("$i", height: 20px) }
      }
    }
  }
  ```
- **`mosaic_ir`**: `split_dark` in `opt` needs an `app`. Without one, values of the light theme are written into the program, and `dark` changes no colors. The stage gives each program an app for this.
- **tools.md**, to propose: `--touch`, `--reduced-motion`, `--time`, `--source`; `--size 390` without a height; whole px in trees; the lines "made up", "waits for" and "left out"; long lists shortened as text.
