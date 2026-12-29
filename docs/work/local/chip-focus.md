# A ChipField in native programs

Status: working
Updated: 2026-12-29 23:41 UTC
Paths: `std/ui/pickers.mos`, `crates/mosaic_interp/tests/library/shortcuts.mos`

`ChipField` asked `self.focused`, which native programs refuse, so none with a `ChipField` could be built.

## Done

Before a command runs, the field hears `blur` and right after it `focus`. `ChipField` opens its list on `focus`, but not then. Now `blur` sets `stays`, waits with `clock.sleep(0s)`, and takes it back. The specification says that such a wait always ends in a later turn, and that the two events follow each other.

`Combobox` and the other fields have no such question: they open nothing on `focus`.

**One difference:** in a test, time stands still. If the focus leaves the field for good and comes back without `clock.advance`, the list doesn't open by itself. A press, a letter and Down still open it. In a program that runs, time passes.

## How it was tested

The tests of the interpreter for this field and for commands pass with an older command and a copy of the module. No native program was built: `blocks_of_the_library` has to say that.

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
