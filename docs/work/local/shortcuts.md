# Commands that hear their keys

Status: working
Updated: 2026-12-29 05:14 UTC
Paths: `docs/design/typing.md` (section 6), `std/core/commands.mos`, `std/ui/{views,buttons,overlays}.mos`, `crates/mosaic_abi`, `crates/mosaic_check`, `crates/mosaic_ir`, `crates/mosaic_scene` (`input`, `access`), `crates/mosaic_interp`, `crates/mosaic_rt`, `crates/mosaic_c`, `crates/mosaic_js`, `crates/mosaic_prove`, `crates/mosaic_fuzz`, and the specification

Step 2b of `typing.md`: `command: c` and `commands: list` as arguments of every view. It stands on `local/carry-next`. `MOS_INTERFACE` is 36.

## The plan

One form for all runtimes: a handler for the new event `Shortcut`, with the function `(k: Key, asks: bool) -> bool`. With `asks` it only says whether a command fits, and without it runs the first that does. It is the form that handlers for `drop` with a condition have.

| Where | What |
| --- | --- |
| `std/core/commands.mos` | what the checker calls for the two arguments: which command fits, running it, its keys for assistive technology |
| `std/ui/views.mos` | the arguments with their descriptions |
| `mosaic_abi` | `EventId::Shortcut`, `PropId::CommandKeys`, both at the end. Then `abi.py`, `abi.py --names`, `spec/properties.py` |
| `mosaic_check/src/body/view/command.rs` (new) | makes the handler, the click, `disabled` and `CommandKeys` out of the arguments |
| `mosaic_check/src/problems/commands.rs` (new), `codes`, `suggest` | the messages |
| `mosaic_ir` | `validate/views.rs`: the form of the handler. `opt/views.rs`: a command that is always `none` leaves nothing behind |
| `mosaic_scene` | `input/command.rs` (new): who hears a key. `keys.rs`, `click.rs`: the order of keys, and the focus that stays. `access`: the keys that are said |
| `mosaic_interp`, `mosaic_rt`, `mosaic_c` | `EventData::Shortcut`, `mos_shortcut` |
| `mosaic_js` | `runtime/src/command.js` (new), three lines in `focus.js`, `aria-keyshortcuts` |
| `mosaic_prove` | a command that isn't `disabled` can run whenever its view is there |
| `std/ui/buttons.mos`, `std/ui/overlays.mos` | `command` for `Button`, `IconButton`, `MenuItem` |

## What of section 16 is there

- Conditions of `on key`, `Shortcut`, `Command`, `Keys`: there.
- Own keys and edges (`KeyEdge`): not there. Commands come after all handlers and after typing, so they don't need them.
- `self.focused`: there.
- Keys without a focus begin where it was last: not there, they go to the layer in front or to the outermost view. So a command inside of a row isn't heard any more once the focus has gone away with something in that row. The program says with `focus.to` where it goes on, as in the example of the design.

## Decided, where the design leaves it open

- *One function that answers and runs*, not two and no number of the command. Nothing happens between the two calls, so the same one fits again.
- *The runtimes don't get the title.* The report `Shortcut` of the scene needs it, see *Missing*.

## Done

## How it was tested

## Missing

## Questions

## For others
