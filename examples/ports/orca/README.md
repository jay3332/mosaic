# Orca

A grid of letters that makes music. Every letter is an operator: `A` adds the letters beside it, `D` bangs in a rhythm, `:` plays a note. Capital letters work in every frame, small ones only beside a bang (`*`), and the order in which they work decides what comes out. You write while it plays.

## Where it comes from

[hundredrabbits/Orca](https://github.com/hundredrabbits/Orca), commit `223e45c` of 16 November 2025, written in JavaScript for browsers and Electron. Copyright (c) 2017 Hundredrabbits, under the MIT license, which is in [LICENSE](LICENSE).

## Lines

| | Files | Lines | Without blank lines and comments |
| --- | --- | --- | --- |
| Original | 18 `.js` files in `desktop/sources/scripts/` | 3,216 | 2,573 |
| Mosaic, app | 16 files in `src/`, without the `test` blocks | 2,373 | 1,807 |
| Mosaic, tests | the `test` blocks in the same files | 882 | 858 |

The original has no tests. `main.js` for Electron, the page and the style sheet aren't counted.

## What became what

| Original | Mosaic | Why |
| --- | --- | --- |
| `library.js`, 35 functions that make operators, and a loop for the digits | `work` and `send` in `library.mos`, one `match` | A function value can't change the grid that it is given. It would have to give back a new grid, and a call next to it. So the code is in one place, and the table `library` keeps names and texts |
| `ports` as an object, filled in the constructor and again while it runs | `port()`, `input()` and `output()` in `library.mos` | One call claims the cell, notes the port for the screen and gives the letter. In the original these are three steps, and `run` does the second and third later |
| `client.io.midi.push(…)` and `client.commander.trigger(…)` inside operators | `enum Call`, which an operator gives back | The grid knows nothing about devices, so a frame is a pure function and can be tested. The caller answers each call before the next operator works, so `$bpm:90` still counts for the operators after it |
| `glyphAt`, which gives `''` outside of the grid and `.` for a free cell | `char?`, with `none` for outside | The rules differ between both (`F` compares them, `V` uses them as names). An optional says it, `''` hides it |
| A string for the grid, cut and joined for each letter | `cells: List<char>` | Changing one item of a list says what is meant |
| `Math.random()` | `seed` in `Orca` | The same seed gives the same patch in a test. The window takes the seed from the `random` service |
| `core/transpose.js`, a table of 52 letters | `pitch()` in `io.mos` | The table follows a rule: seven letters are an octave, and a small letter is half a tone higher. A test compares the function with the whole table |
| `Midi`, `Mono`, `MidiCC`, `Udp`, `Osc` with a stack each | `struct Io`, with one queue `out` of `Message`s | The five do nearly the same. What is to be sent is data, and one place sends it |
| Sockets and `outputDevice()` | `service output` and `service input` in `output.mos` | See below |
| `new Worker` with `setInterval` | A loop in `watch (paused, follows, value)` in `main.mos` | It starts anew when the speed changes and ends when it is paused, without a timer to clear. It counts from when a frame was due, so it doesn't drift |
| `sendClock` with six timers in an array | `watch beats` with a loop of six | The next frame cancels what is left of the last one, as `clearTimeout` does there |
| `tap`, `untap` and a timer that looks every two seconds | `watch client.clock.heard { await clock.sleep(2s) … }` | Each pulse cancels the last wait. If none comes, the wait ends |
| `actives` with 23 commands, their short names, and `passives` | `enum Command` with `read` in `commander.mos` | A command is read once, with its numbers checked, and then a `match` does it. `Param` and its `NaN`s are gone |
| `Cursor` with `minX`, `maxX`, `calculateBounds` | `struct Cursor` with computed values | Nothing can be forgotten after a change |
| `acels.set('Edit', 'Undo', 'CmdOrCtrl+Z', …)` | `press` in `keys.mos` | Keys are a pure function too, so a test types `⌘x ⌘z` |
| `drawSprite` on a canvas, for the grid and for the texts | `tile()` in `screen.mos`, `draw Program`, and `Text` for the rest | What stands where is a pure function. Painting it is one loop |
| `History` with a snapshot after each change | `History` of the library, and `record()` in `cursor.mos` | The same, without its empty state. It goes back 200 changes and not 28 |
| `resize` and `crop`, called after everything that changes a size | `room` and `fit()` in `client.mos` | Opening a patch and beginning a new one fit the grid by themselves, and the window only says how much room there is |
| `Theme` with `localStorage` and a style sheet | `struct Palette` | The nine colors change while it runs, with `color:` and theme files, so they are data and not tokens |

**Why one `draw`.** The grid has about 1,800 cells in a small window, and up to twenty times in a second many of them change. As views each would be a node with its own style, and nobody needs to focus or name one: the cursor is one place, and it is told in words. So the grid is one `draw`, and what people read one by one, the lines below and the guide, are `Text`s. In a terminal a cell is 8 by 16 px, which is one character, and `canvas.text` and `fill_rect` are what a terminal can show.

## Sound

Mosaic has no MIDI, OSC, UDP or audio yet. The default of `output` sends nothing. It keeps the last messages without the pulses of the clock, and the lower line shows them: `> 90 3C 77` for the bytes of a note. The line above counts what sounds, with one bar for each. The default of `input` hears nothing.

To hear something, write a service and give it to the app. This one is for MIDI in a browser. `mosaic check` finds no problem in it, and the JavaScript was tried in Node with devices that only pretend. No real device has heard it. It keeps no messages, so the lower line shows the name of the device, as in the original.

```mosaic
import client.{Heard}
import io.{Message}
import output.{input, output}

extern js "./midi.js" {
  func open(ready: (string) -> void)
  func send_bytes(bytes: List<int>) = "send"
  func choose_output(number: int) -> string = "choose"
  func next_output() -> string = "next"
  func listen(ready: (string) -> void, heard: (int) -> void)
}

export service WebOutput for output {
  mount { open(name => device = name) }

  func send(message: Message) {
    if let .midi(bytes) = message { send_bytes(bytes) }
  }

  func choose(number: int) { device = choose_output(number) }

  func choose_next() { device = next_output() }
}

export service WebInput for input {
  mount { listen(name => device = name, byte => hear(byte)) }

  func hear(byte: int) {
    match byte {
      case 0xf8 => add(.pulse)
      case 0xfa => add(.start)
      case 0xfb => add(.resume)
      case 0xfc => add(.stop)
      case _ {}
    }
  }
}
```

```js
let outputs = [], chosen = 0
const access = () => navigator.requestMIDIAccess()
const name = () => outputs[chosen]?.name ?? 'No Output Device'
export async function open (ready) {
  outputs = [...(await access()).outputs.values()]
  ready(name())
}
export const send = (bytes) => outputs[chosen]?.send(bytes)
export const choose = (number) => {
  if (number === -1 || outputs[number]) chosen = number
  return name()
}
export const next = () => {
  chosen = chosen < outputs.length ? chosen + 1 : 0
  return name()
}
export async function listen (ready, heard) {
  const first = [...(await access()).inputs.values()][0]
  if (!first) return
  first.onmidimessage = (message) => heard(message.data[0])
  ready(first.name)
}
```

In `app`, add `provide output = WebOutput()` and `provide input = WebInput()`. A program for the desktop can send UDP and MIDI in the same way with `extern c` or `extern rust`.

## What was left out, and what is different

Left out:

- **Real devices and sockets**, as said above. With them go the choice of an input (`midi:0;1`, Command and `,`), the port for incoming UDP (`udp:1;2`) and looking for devices again. `midi:1` and Command and `.` are passed on to `output`.
- The switch for sharp screens (Tab). Mosaic draws sharp on every screen, and Tab moves on to other controls.
- The menus, full screen and hiding of the desktop window, the link to the project's page, and the web page with its service worker.
- The font Input Mono and the icons. The license doesn't speak of the font. The grid uses the monospaced font of the system.
- A middle click, which cuts. A right click does. The dialog that opens a theme is gone too, because a theme can be dropped on the window.
- Code that nothing uses: `Midi.convert`, `Client.docs`, the list of old commands, and three styles.
- Example patches. They are in another repository. The tests use the four patches of the tutorial and the examples of the manual.

Different, because the original looks wrong there:

- Escape leaves the clock alone. In the original it marks a paused clock as playing, without starting it.
- Changing the speed of a paused clock doesn't start it.
- The first change after opening a patch can be undone. So can changes to upper and lower case, and what the prompt writes. A drag is undone in one step.
- `write:a;0;0` writes at the corner. The original takes 0 for "nothing given" and writes at the cursor.
- An empty `find:` finds nothing, pasting nothing changes nothing, and numbers that can't be read leave everything as it is. `frame:x` sets the frame to nothing in the original.
- `bpm:0` and `apm:0` go to 60, like every other speed that is too low. The original does nothing for 0 alone.
- A file with lines of different lengths is filled up with `.`. In the original all rows after a short one are shifted.
- Alt with O and U opens the prompt for the ports, arrows with Command and Alt drag by a whole block, and Command with `>` and `<` changes the speed by ten also where these signs need Shift. The menus of the original say so, but the code for its keys doesn't.
- A trigger sends its message once. In the original it also sends what was triggered before it in the same frame, and `$pg:` sends twice.
- Stopping ends all notes at once and forgets them. In the original they stay in the list, so their ends are sent again, or for `%` only then, when it plays on.
- `$run` adds one frame after this one. In the original a frame runs inside of the frame, and as long as the bang is there, another one inside of that, without an end.
- Enter works for a letter that was typed after the last frame, and not for one that isn't there any more.
- The preview of `inject:` selects just the cells that it writes. The original selects one more to the right and below.
- Only the person at the keyboard closes the prompt. In the original a command from another program closes it too, and an unknown one in the grid.
- After pasting, the selection covers what was pasted. In the original it begins at the cursor, which can be at the other end of what was selected before.
- Undo compares a change with the grid that is shown. The original can keep the same grid twice after an undo. Zooming forgets what can be undone only if the grid gets another size, and not each time.
- What goes to a device for notes stays between 0 and 127: a knob above 127, and the banks of `pg:`. The original gives such a number to the device, which refuses it.

Different for other reasons:

- The prompt is a text field. So it can be selected, corrected and read aloud, Space and brackets can be typed, and arrows move in the text and not in the grid. Letters without a meaning in the grid can be typed there too. While it is open, select all, copy, cut, paste and undo are for its text. The other shortcuts go on working on the grid, as in the original.
- The grid has whole cells only, and zoom stays between a half and four. A patch that is larger than the window moves with the cursor. The original cuts it off.
- The numbers of `!` and `?` follow the code (`!008` sends 30), and not the manual, which says 28.
- The guide goes away when a patch is opened. The original leaves it there until the first move, on top of the patch.
- Zooming gives cells of whole pixels, so that there is no thin line between two of them.
- A theme can also be a JSON file with the nine colors, dropped on the window. In a drawing the `#` of a color may be missing.
- The texts below the grid and in the guide have the letter spacing of the font. In the original each letter has a cell of its own. They are cut one letter earlier, so that two never touch.
- What was sent last is shown. The original shows only the name of the device, and only in the first 250 frames.
- `$copy` and `$paste` in the grid reach the clipboard when the frame is over, because only the window knows the clipboard.
- When the computer sleeps or is very busy, frames that are more than a second late are left out.
- Another device that gives the beat is gone two seconds after its last pulse. The original looks every two seconds, so it takes two to four.
- Enter, Backspace and Escape do the same with Shift. On a Mac, Control isn't a second Command key.
- The window fades in as fast as everything in Mosaic, and not in a second. Another background is there at once.
- One dark look for everybody, as in the original. Another one is a theme file away: drop an `.svg` or `.json` on the window.
- Letters whose contrast is below 4.5:1 have the nearest color of the same hue that has enough. With the colors of the original these are the letters that no operator uses, and the values below the grid that aren't in use. The points of the grid are as faint as they were. This is so for the colors of a theme file, too.
- While the keyboard is used, a thin ring inside its edge shows that the grid has the focus.
- The grid needs a keyboard, as the original does. On a phone it can only be watched and selected. In a narrow window the ends of the guide are cut off, as in the original, and the values below the grid go on in a next line.

Kept, though it looks odd: a place outside of the grid isn't a free cell. `:03C` at the right edge plays with velocity 0 and length 0, `V` in the first column keeps what it reads under no name and gives nothing back, and `F` finds an edge and a free cell different. While inserting, typing the letter that is already there doesn't move the cursor. Commenting a single cell writes two marks. A note of `%` with length 0 is only ended and never begun, and a trigger takes one frame from all notes that sound.

## How it was tested

- `mosaic check` finds no problems, and `mosaic fmt` has nothing to change.
- 101 tests ran and passed. They cover every operator with its edges, notes and their ends, the clock, all commands, the cursor, the keys, the colors of the cells, and files. 7 of them render the window: a patch that plays and sends its notes, the space bar, another device that gives the beat, the prompt, a lower window, and the guide.
- The rules were compared with a second version of them, a model in Python that was written from the original's code in a second reading. 5,000 random patches of up to 40 by 14 cells ran for up to 40 frames, many of them with notes and commands. The letters, claimed cells, ports, speed, cursor and all 36,460 messages were the same. So were the grid, the cursor and the marks after 3,000 random rows of up to 40 keys. Of seven wrong rules that were put in on purpose, these comparisons found five, and the tests of the port the other two. The model isn't in this folder, and it has two differences on purpose, which are in the list above: `write:a;0;0`, and knobs above 127. The original itself wasn't run.
- The window was painted and used with a small program around Mosaic's own engine, until `mosaic run` and `mosaic render` are there, at 390, 780 and 1,280 px and in a low window: the guide, a patch that is opened and plays, a selection, the prompt, and zoom. It looks like the picture in the original's repository, apart from the letter spacing. Nobody has heard it.

## Worth reading

- `library.mos`: 35 operators in 290 lines. `port()` and `output()` carry the rules that all of them share.
- `run_once()` in `client.mos`: how a pure core asks for effects, one call at a time, and gets the answers in time.
- The first three watches with a clock in `main.mos`: a beat that doesn't drift, pulses that stay with it, and a wait that each pulse starts anew.
