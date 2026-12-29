# More ways to look for holes in what the checker knows

Status: ready
Updated: 2026-12-29 03:22 UTC
Paths: crates/mosaic_fuzz (`src/facts`, `tests/facts`), crates/mosaic_interp/src/runtime/remove.rs

By the ninth machine, on `local/more-facts`, on top of the two repairs of 2026-12-28 (`800b9876f` and `665403e73`).

## Done

The programs of `mosaic-fuzz run facts` try these now. None of the six was there before, except function values that are called by their own name, and single lists with a count.

1. **Function values that read or change a state**: called by their name, given to a function, in a struct whose own function calls them, by a trait, by a generic function, and by `map` of the library.
2. **Functions that give views**: of the module, of the component, and lambdas for a property. `if`, `else` and `match` stand around whole views or in a `Column`. The handlers in them run at once, after `await`, on `disappear` and in `exit`, while the state changes.
3. **Properties and `bind`**: all states can be in the owner of the component, whose events change them, and a component can get a value that changes while its `mount` or a handler waits. States can also be in a service.
4. **Functions under another name**: `let act = zap; act()`, in the component and with `needs`.
5. **Lists of structs with functions**, and generic functions over `List<T>` that look at `count`, also with a call in between.
6. **`px`, `Duration`, `float32`, `uint8`, `int64`, and the length of a text**, also with values that are no numbers.

**How a finding is judged** had a hole of its own: when the code of `exit` stopped because a value broke its type, the interpreter went on with the value from before, so nobody heard of it. Now it stops there (`layer_exits` in `remove.rs`). Tried by hand: without that, programs whose `exit` gets a wrong value pass.

**Before the repairs** (`cc1f7fbd8`), 10,000 programs find these holes. The number is that of the first program:

| Hole | First | How often |
|---|---|---|
| A view from a function, whose `on disappear` or `exit` gets a value that no longer fits | 53 | 111 |
| The same with a handler that has waited | 78 | 73 |
| A function value that somebody else calls: a function of a struct (170), a function (1025), a generic one (1563), `map` (3133) | 170 | 21 |
| `let act = zap; act()` in a function of the component, where `zap` changes a service | 2732 | 4 |

**After them**, 10,500 programs find only `view_names`, which was known (first 355).

A thousand programs take 19.2 seconds here, and took 17.6 before this work. With 5000 it is 98 instead of 88, so a tenth more.

## Still open

- The two programs that were refused since the repairs are settled on `local/handler-facts`: a lambda that gives views knows its own parameters again, and a handler has to ask once more on purpose, as in a component. Chapter 4 says so, and the message explains it.
- Three that are right and refused, before the repairs too, in `tests/facts/refused.txt`: a fact about a state ends at the call of a function that reads a state with functions in it, in a loop or quantifier that mentions such a value, and, for the state of a service, at an assignment to a state of the component.
- `view_names` is still found here. Its repair is on `local/view-names`.
- Foreign functions (`extern js`) can't run in the interpreter, so this generator doesn't write any. The holes with them need tests of their own.
- When a computed value is only worked out to see whether it has changed, the interpreter still drops what stops it (`cells.rs`). The value isn't used then, so I left it.
- Three of the 10,500 programs claim that something must be accepted, though the checker can't know it: two go through a list of a service in a loop that assigns a state of the component (2320, 7799), and one changes a value between the arguments of a call (9418), as some did before this work. None is among the 1024 of the test.
- Shrinking takes more than 110 seconds for one program on this machine, before this work too. `shrink` only knows wrong values: for something that is refused, it says that nothing is wrong.

## How it was tested

- Try 52425457435: all tests of `mosaic_fuzz` pass. In `mosaic_interp`, only `library` fails, with the same lines about `std/ui/lists.mos` as in run 52402864427, before this work. `clippy` stops at three places in `make/belong.rs`, `make/ui.rs` and `print/items.rs`, which this work doesn't touch, so it has said nothing about the new code.
- Try 52437081680 on `local/handler-facts`, where all of this is in: all tests of `mosaic_check` and `mosaic_fuzz`, format and `clippy`.
- The state after the repairs with the command of Tool 52426504601, the one before them with that of Tool 52427652985. That was the branch `local/more-facts-before`, which is deleted.
- `tests/facts/handed.mos` has right programs with all of this, which must stay accepted.

## Questions

None.

## For others

Nothing.
