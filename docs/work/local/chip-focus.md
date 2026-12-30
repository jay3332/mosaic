# A ChipField and a menu in native programs

Status: ready
Updated: 2026-12-30 03:10 UTC
Paths: `std/ui/pickers.mos`, `crates/mosaic_interp/tests/library/shortcuts.mos`, `crates/mosaic_c/src/circles.rs`, `crates/mosaic_c/src/views/held.rs`, `crates/mosaic_c/runtime/src/circles.c`

`ChipField` asked `self.focused`, which native programs refuse, so none with a `ChipField` could be built.

## Done

Before a command runs, the field hears `blur` and right after it `focus`. `ChipField` opens its list on `focus`, but not then. Now `blur` sets `stays`, waits with `clock.sleep(0s)`, and takes it back. The specification says that such a wait always ends in a later turn, and that the two events follow each other.

`Combobox` and the other fields have no such question: they open nothing on `focus`.

**One difference:** in a test, time stands still. If the focus leaves the field for good and comes back without `clock.advance`, the list doesn't open by itself. A press, a letter and Down still open it. In a program that runs, time passes.

## The menu that stayed

`blocks_of_the_library` found frames of a menu that nobody freed: `MenuPanel`, `Menu` and what they are in. Neither what hears the keys nor the value of a `command` kept them. A `MenuItem` keeps the frame that provides `menu` to it, its `MenuPanel`, and its `visit` didn't show that. Without a `command` a `MenuItem` has nothing that can be in a circle and goes at once. With one it waits for the search for circles at the end. That freed the entries, but took the `MenuPanel` for something that somebody else still needs, and nothing looked again.

- What consumes a context now counts as leading to every component that provides it, and its `visit` shows that frame. Otherwise a real circle was never found: a provider that keeps functions of what is in it.
- At the end of a program, the search goes on as long as it frees something. One circle can be the last that leads to another through something that can't be in a circle itself and has no `visit`.

**The interpreter** keeps nothing here: its search goes through contexts, and at the end nothing is left. There is a new case for it. **Pages** leave it to the browser. What the runtime itself still refers to doesn't grow: the last 32 elements that had the focus (`focusing._past`), and the layers at the last press until the next one. Commands are looked for in the page, and there is no list of them.

More components than before can have a `visit`: those that consume a context whose provider keeps functions or views. Pages don't change.

## How it was tested

The menu: `crates/mosaic_c/tests/programs/circles.mos` has a provider that forgets its entries, one that doesn't, and one circle that leads to another. `runtime/tests/circles.c` has a line of five circles. The interpreter passes the three tests of the program. Nothing of it was compiled yet: `mosaic_c` and `mosaic_interp` have to say that.

`ChipField`: the tests of the interpreter for this field and for commands pass with an older command and a copy of the module. No native program was built: `blocks_of_the_library` has to say that.

- **Together with the other branches** (`local/four-together`, which is in `local/both-next`): *Try* 52651994405 (native programs), 52661025780 (checker, interpreter, scene, prover, tools), 52636806158 (command line), 52665472331 (all Rust tests of pages) and 52663698040 (random programs) passed for this part.

## What else native programs refuse

Looked for by name in `std/` and `examples/`; the ports weren't translated.

| Refused | In `std/` | In `examples/` |
| --- | --- | --- |
| `self.hovered`, `self.pressed`, `self.focused` | nowhere any more | nowhere |
| `on stop` | nowhere, only in the text about it | nowhere |
| Functions of other languages than C, Rust and JavaScript | none | none; `ports/sqlime` calls C |

The other messages are about single expressions, such as leaving a loop in the arguments of a later call. Only a translation finds those: `blocks_of_the_library`, `blocks_of_the_examples`, and `blocks_of_the_ports`, which has to be asked for.

## Questions

- Should native programs have `self.focused` and the two others? The scene tells it already (`watch_state`, `Host::state_changed`), but `mosaic_rt` and the generated code don't pass it on. Then `ChipField` could ask it again, without the difference above.

## For others

- `docs/guide/08-look.md` and `skills/mosaic/references/input.md` recommend `self.hovered` and `self.focused` and don't say that native programs refuse them.
