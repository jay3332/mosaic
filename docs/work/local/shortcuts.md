# Commands that hear their keys

Status: ready
Updated: 2026-12-29 20:29 UTC
Paths: `docs/design/typing.md` (section 6), `std/core/commands.mos`, `std/ui/{views,buttons,overlays}.mos`, `crates/mosaic_abi`, `crates/mosaic_check`, `crates/mosaic_ir`, `crates/mosaic_scene` (`input`, `access`, `dump`), `crates/mosaic_interp`, `crates/mosaic_rt`, `crates/mosaic_c`, `crates/mosaic_js`, `crates/mosaic_prove`, `crates/mosaic_fuzz`, and the specification

Step 2b of `typing.md`: `command: c` and `commands: list` as arguments of every view. It stands on `local/both-next`. `MOS_INTERFACE` is 36.

## How it is made

The checker (`body/view/command.rs`) makes these out of the two arguments, so that no runtime knows what a `Command` is:

- two handlers. One is for the new event `Shortcut`, a function `(k: Key) -> bool` as `key` has it. It runs the first command that has the key, and says whether there was one. The runtimes ask the views in the order of rule 8 until one says `true`. The other, for `HasShortcut`, only says whether there is one,
- for `command`, a click that runs it before `on click`, `disabled`, `CommandOff`, which says that the command is the reason, and `CommandKeys`, a text such as `Mod+Alt+S` for assistive technology.

A constant `none` leaves nothing of this behind. Without such a handler, the scene looks whether its list is empty, and a page has no line of it.

| Where | What |
| --- | --- |
| `std/core/commands.mos` | `hears`, `has`, `clicked`, `is_off`, `spoken`, which the checker calls |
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
- *Letters with Option or AltGr* are typed. Alt on other systems types nothing, so Alt+S is heard in a field on every keyboard, also on one without Latin letters. Pages take Control and Alt with another sign than the key's own for AltGr.
- *What was typed is stored before a command runs.* If a `TextInput` has the focus, and it or something around it has a handler for `blur`, those hear `blur` and then `focus`, and the focus stays. At a key only if a command has it, for which there is a second event, `HasShortcut`; at a press on the view at once, because that can make the command possible. Views strictly around the view with the command hear nothing, as at a press on a button in the same form. Then the commands are asked again. If none has the key any more, nobody else gets it.
- *A `disabled:` of its own keeps a key from storing*: such a view isn't asked, so nothing says that a command has the key.
- *`ChipField`* opens its list on `focus`, and would have opened one again that was closed with Escape. Its `blur` notes that for as long as no time passes, and `focus` comes before that only when the focus stays. `self.focused` would say it, but native programs don't have it ([report](chip-focus.md)).
- *`Button(command: c)` with `none`* is `disabled` if nothing else is given for `click`: the checker says it in the call, for every component with a property `command` whose `click` has to be handled.
- *The label on pages* asks the browser for its system (`page_is_on_apple`, a function that only `std/core/commands.mos` has).
- *Keys that a field in a browser uses itself* (arrows, Backspace, what copies, cuts, pastes and takes back) never come to commands. Ctrl+C does if nothing is chosen.
- *The press that leaves the focus* does so on a `disabled` view too. What is being composed is written first.
- *A component with a property `command`* gets the argument there. If the default of another property reads it, as the text of a `Button` does, that one has to be given only where there is no `command`.
- *`MenuItem`* runs the command before the menu closes, in the same turn.
- *`shortcut.browser`* knows what Chromium (`kReservedCommandIds`) and Firefox (`reserved` in `browser-sets.inc.xhtml`) keep: the shortcut key with N, T, W, Tab, Page Up, Page Down and F4, with Shift also N, T, W, Tab, P (Firefox) and Q (Firefox), and Alt+F4. It looks at `keys`, not at `more_keys`, so that its advice silences it. It is only said if the app names `web` (or `macos`) in `targets`. Without `targets` it would be said in every program.
- *Letters that a `Select`, a `Menu` or the years of a calendar search with* are only typed ones now. They took Ctrl+S for an S before, and no command would have heard it.
- *An `IconButton` whose command has no icon* shows an empty one of the usual size. An `if` around the icon would cost every page with an icon button about 150 bytes.
- *The fixes of `command.run` and `command.unheard`* are only proposed. A certain one must leave the program as it is (`tests/certain.rs`), and these give it keys.
- *What was set since the last frame* counts for `disabled` and `inert`, also through a `when` of a style (`value_now` in `restyle.rs`), for clicks as well as keys. Before, such a rule only counted after the next frame.
- *The number of the C interface* is 36 in `mosaic.h` and in `mosaic_rt/src/abi.rs`. Both have to say the same, or no native program starts.
- *A button without words and without a command* is as before: nothing stands in it, and `label` can name it. Only `icon` and `label` of an `IconButton` and `text` of a `MenuItem` have to be there without a command.
- *Trees* say `shortcut` for a view with `commands`, or with a `command` that isn't `none`.
- *New messages*: `command.run`, `command.unheard`, `shortcut.twice`, `shortcut.browser`, and the problem `Shortcut` of the scene for two views with the same keys of which only the place in the tree says which one counts. That one compares the commands, which the interpreter tells the scene, and not their labels.

## Done

- `command` and `commands` on every view, with the 12 rules of section 6, in the interpreter, in native programs and on pages. The prover knows the events.
- `command` of `Button`, `IconButton` (its tooltip shows the keys) and `MenuItem`.
- The label of a shortcut on a page follows the system of the visitor.
- The messages, the problem for two commands with the same keys, and the question of `mosaic audit` about keys of one letter (2.1.4), which looks for `command` and `commands` too.
- Chapters 12 and 13, `language.md`, `typing.md`, the guide, the skill, `mosaic explain`.

## How it was tested

- `crates/mosaic_interp/tests/library/shortcuts.mos`: 24 tests that every runtime runs. The scene has its own in `tests/input/command.rs`, pages in `runtime/tests/event.page.js`, the checker in `tests/cases/commands.txt`.
- With the command of run 52580476890 (ad7269e74): these 24, and all 32 examples and ports have no problems. With that of run 52577191679 (f63b6b8aa): `commands.mos` of the corpus, the tests of `buttons`, `dates`, `overlays` and `pickers`, and the 106 programs of the guide.
- Sizes, `app.js` and `index.html` in bytes, against `local/both-next` at 100e5ebfe: a page with a `Button` 3436 and 2189 (before 3492 and 2189), with an `IconButton` 14098 and 3853 (the same), with both 14428 and 4664 (before 14485 and 4664). So a page without commands pays nothing. One with a `Button(command:)` has 9769 and 2391.
- *Whole* 52671217431 on `local/both-next` (83ba66f4a) passed in all 15 parts, with the page tests of the runtime.

## Missing

- A command in a row isn't heard any more once the thing with the focus in that row is gone, because keys without a focus don't begin where it was last. That is in `additions.md`, *What is still missing*.
- `commands` that a use gives a component whose outermost view has a `command` of its own, which it doesn't take as a property: they are heard while that command is `disabled`, too.
- The popover behind "Actions" of a table with chosen rows closes on `blur`. So a command outside of it closes it when somebody writes in a field in there, by key too.
- The prover knows that a command may run while its view is there, but doesn't replay it: it says "it needs the event `shortcut`".
- `mosaic try` with everything (`explore.rs`) presses the buttons of commands, but not the keys of `commands` that have no button.
- The runtime of pages looks at the whole document everywhere: `focus.to`, Tab, canvases, and commands too. So those of a program in a shadow root aren't found, and two programs on one page hear each other's. That isn't special to commands, and isn't small.
- Interfaces that are drawn by a C program (`embed/access.rs`) don't get the keys for assistive technology.

## Not confirmed

- Whether a browser moves the focus when a `disabled` `<button>` is pressed: some send no `mousedown` there.
- Input methods and phones: only as tests send them.
- AltGr as Control and Alt in browsers on Windows: from what the browsers document, not from a keyboard.

## Questions

None.

## For others

None.
