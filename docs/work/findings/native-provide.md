# Native programs: a context after its `provide` was removed

Found on 27 December 2026 beside the work on [functions that cells keep](../kept-functions.md), and not caused by it: `58e5eddc` does the same. Nobody has begun with it.

**What is wrong.** A function outlives its component, and the `provide` around that component was removed with it. In a native program the function still follows the expression of that `provide`. The program also leaks memory at its end.

```mosaic
context level: int = 1
component Reader {
  property keep: (() -> int) -> void
  consume level
  Button("keep", on click => keep(() => level))
}
component App {
  state kept: () -> int = () => 0
  state high = 1
  state is_there = true
  Column {
    Button("level", on click => high += 1)
    Button("close", on click => is_there = false)
    Button("ask", on click => print("${kept()}"))
    if is_there { provide level = high { Reader(keep: f => kept = f) } }
  }
}
test "a provide that is gone" {
  let view = render App()
  for name in ["keep", "close", "level", "ask"] { view.find(.button, name).click() }
}
```

| | Prints |
| --- | --- |
| Interpreter | `1` |
| JavaScript | `1` |
| Native | `2`, and LeakSanitizer reports three indirect leaks: the frame of `App` (176 bytes), the frame of `Reader` (136) and the function (48) |

**What is right.** `1`, without a leak. Chapter 14 of the specification, "What is left": "A context isn't among these cells: such code gets what its `provide` gave last, also if this was after the instance was removed." The `provide` gave 1 last, because it was gone when `high` changed.

If the `provide` stands outside of the `if` and stays, all three give 2, and that is right. `crates/mosaic_interp/tests/library/kept_around.mos` tests it.

**Where to look.** Read from the code, not tried:

- `crates/mosaic_c/src/views/loads.rs`, `given_functions`: the value of a context that an instance provides is computed when somebody asks and its bit in `stale` is set, also when the branch with the `provide` is gone.
- `crates/mosaic_c/src/views/inst.rs` (`spread`, `conditions`) and `crates/mosaic_c/src/views/choice.rs` (`stales_of`): what sets that bit, and what happens when a branch goes. The value has to be computed one last time if it is out of date when the branch goes, and never after that.
- The leak: `crates/mosaic_c/src/circles.rs`, and `mos_circle_maybe` in `crates/mosaic_c/runtime/src/inst.c`. The circle goes from the state `kept` of `App` to the function, to `Reader`, and through the context back to `App`, which provides it.

**How to run it.** Save the program as a file. This compares the native program with the interpreter, with the sanitizers for addresses and leaks. They need clang's runtime (on Ubuntu the package `libclang-rt-18-dev`).

```bash
FILE=/path/of/program.mos cargo test -p mosaic_c --test programs blocks_of_a_file -- --ignored --nocapture
```

**Done means:**

- The program prints 1 as a native program and leaks nothing.
- It is a test, with `expect` in place of `print`. Files in `crates/mosaic_interp/tests/library` run in the interpreter (add it to `library.rs`), in JavaScript (add it to `TESTED` in `crates/mosaic_js/tests/views.rs`) and as native programs.
- All tests of `mosaic_c` pass, except `no_compiler_warns` in `--test compilers`, which fails without this too.
