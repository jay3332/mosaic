# Commands that hear their keys

Status: working
Updated: 2026-12-29 16:51 UTC
Paths: `docs/design/typing.md` (section 6), `std/core/commands.mos`, `std/ui/{views,buttons,overlays}.mos`, `crates/mosaic_abi`, `crates/mosaic_check`, `crates/mosaic_ir`, `crates/mosaic_scene` (`input`, `access`, `dump`), `crates/mosaic_interp`, `crates/mosaic_rt`, `crates/mosaic_c`, `crates/mosaic_js`, `crates/mosaic_prove`, `crates/mosaic_fuzz`, and the specification

Step 2b of `typing.md`: `command: c` and `commands: list` as arguments of every view. It stands on `local/both-next`. `MOS_INTERFACE` is 36.

## How it is made

The checker (`body/view/command.rs`) makes these out of the two arguments, so that no runtime knows what a `Command` is:

- a handler for the new event `Shortcut`, a function `(k: Key) -> bool` as `key` has it. It runs the first command that has the key, and says whether there was one. The runtimes ask the views in the order of rule 8 until one says `true`,
- for `command`, a click that runs it before `on click`, `disabled`, `CommandOff`, which says that the command is the reason, and `CommandKeys`, a text such as `Mod+Alt+S` for assistive technology.

A constant `none` leaves nothing of this behind. Without such a handler, the scene looks whether its list is empty, and a page has no line of it.

| Where | What |
| --- | --- |
| `std/core/commands.mos` | `hears`, `clicked`, `is_off`, `spoken`, which the checker calls |
| `mosaic_check/src/problems/commands.rs` | the four messages |
| `mosaic_scene/src/input/command.rs` | who hears a key, and the focus that stays |
| `mosaic_js/runtime/src/command.js` | the same for pages |

## What of section 16 is there

- Conditions of `on key`, `self.focused`: there.
- Own keys and edges (`KeyEdge`): not there. Commands come after all handlers and after typing, so they don't need them.
- "Keys without a focus begin where it was last": not there. So a command inside of a row isn't heard any more once the focus has gone away with something in that row. The program says with `focus.to` where it goes on.

## Decided, where the design leaves it open

- *A view that is `disabled` for another reason than its command* isn't asked for its keys, whether an argument or a style says so (rule 7). Then the next one counts. Only a command that is `disabled` itself keeps its keys (rule 9). `CommandOff` tells the runtimes which of the two it is, because the value after styles is one for both. A `Button` that is `busy` keeps the keys of its command.
- *`command: none`* on a view without `on click` and without `disabled:` makes it `disabled`, as section 9 says. With one of them it counts alone.
- *Up to where a row reaches*: the content of a layer belongs to the layer, not to the view that has opened it. Otherwise the commands of a menu would need the focus in its button.
- *With `command` and `commands` on one view*, `command` comes first.
- *Letters with Alt or AltGr* are typed if the key gives another character than without. So Alt+S is heard in a field where it writes nothing, and `€` isn't a command.
- *Keys that a field in a browser uses itself* (arrows, Backspace, what copies, cuts, pastes and takes back) never come to commands. Ctrl+C does if nothing is chosen.
- *The press that leaves the focus* does so on a `disabled` view too. What is being composed is written first.
- *A component with a property `command`* gets the argument there. If the default of another property reads it, as the text of a `Button` does, that one has to be given only where there is no `command`.
- *`MenuItem`* runs the command before the menu closes, in the same turn.
- *`shortcut.browser`* is only said if the app names `web` (or `macos`) in `targets`. Without `targets` it would be said in every program.
- *Letters that a `Select`, a `Menu` or the years of a calendar search with* are only typed ones now. They took Ctrl+S for an S before, and no command would have heard it.
- *An `IconButton` whose command has no icon* shows an empty one of the usual size. An `if` around the icon would cost every page with an icon button about 150 bytes.
- *New messages*: `command.run`, `command.unheard`, `shortcut.twice`, `shortcut.browser`, and the problem `Shortcut` of the scene for two views with the same keys of which only the place in the tree says which one counts.

## Done

## How it was tested

## Missing

- A command in a row isn't heard any more once the thing with the focus in that row is gone, because keys without a focus don't begin where it was last. That is in `additions.md`, *What is still missing*.
- `commands` that a use gives a component whose outermost view has a `command` of its own, which it doesn't take as a property: they are heard while that command is `disabled`, too.
- The prover knows that a command may run while its view is there, but doesn't replay it: it says "it needs the event `shortcut`".
- `mosaic try` with everything (`explore.rs`) presses the buttons of commands, but not the keys of `commands` that have no button.
- Interfaces that are drawn by a C program (`embed/access.rs`) don't get the keys for assistive technology.

## Not confirmed

- Whether a browser moves the focus when a `disabled` `<button>` is pressed: some send no `mousedown` there.
- Input methods and phones: only as tests send them.

## Questions

None.

## For others

None.
