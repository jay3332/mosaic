# Piano Roll

An editor for music. Notes are drawn on a grid, with the keys of a piano at the side and the time from left to right. It opens and saves MIDI files, and it has lanes for how hard notes are played, for the pedal, the volume and the tempo.

## Where it comes from

[ryohey/signal](https://github.com/ryohey/signal), commit `1fb86f9` of 25 December 2026, written in TypeScript with React and WebGL for browsers. Copyright (c) 2016 ryohey, under the MIT license, which is in [LICENSE](LICENSE).

Its reader and writer for MIDI files are a package of their own by the same author: [ryohey/midifile-ts](https://github.com/ryohey/midifile-ts), commit `527d0b9`. Copyright (c) 2019 ryohey, also under the MIT license, which is in [LICENSE-midifile-ts](LICENSE-midifile-ts).

## Lines

Without blank lines, comments and tests, counted the same way on both sides:

| | Files | Lines |
| --- | --- | --- |
| `midifile-ts/src` | 15 | 1,233 |
| `packages/` `core`, `player`, `geometry`, and the five `…-editor` packages for the roll, the ruler, velocities, controllers and the tempo | 156 | 6,074 |
| `app/src/features/` `piano-roll`, `control-pane`, `tempo-editor`, `ruler`, `instrument-browser`, `track-list`, `transport-panel` | 199 | 11,964 |
| `app/src/` `actions`, `components`, `entities`, `gesture`, `gl`, `helpers`, `hooks`, `midi`, `player`, `services`, `trackMute` | 137 | 7,126 |
| **Original, together** | 507 | 26,397 |
| **Mosaic** | 83 | 7,537 |

The tests of these parts are 6,507 lines in the original and 2,212 lines here. The numbers compare with care: the last two rows of the original also have parts that are left out here, such as signing in and recording. All of the original has about 46,000 lines.

## What became what

| Original | Mosaic | Why |
| --- | --- | --- |
| `stream.ts`, `deserialize.ts` with `throw` | `Reader` in `bytes.mos`, `midi_read.mos` with `Result` and `?` | A file that is cut off or isn't MIDI is something that happens. The window says what is wrong with it |
| 45 types for messages in `event.ts`, and 24 functions like `isNoteEvent` | Four enums in `midi.mos`, and `match` | What an event is and what it holds are one thing, so nothing has to be asked first |
| `Track` with a list of events, in which a note is an event | `Track` with `notes` and `events` in `track.mos` | Most code wants only one of the two. The order that a file needs is made where a file is written (`output_order.mos`) |
| `OrderedArray`, a list with a map and messages about changes | A list in order, and `merged`, which puts the notes back that have moved | A track is a value. Who shows it is told by the state it is in |
| `Emitter`, `ObservableValue`, `combineSubscription`, atoms and their scopes, `useSongSelector`, `useTrackSelector` | `state` and `computed` in the services `editor`, `desk` and `playback` | The runtime knows what a view has read |
| `useHistory`: the song as plain data for each step, and atoms that register themselves | `struct History` with values of `Work` | A copy costs nothing until something in it changes, so a step is just the value before |
| `TrackControlEditor` and `TrackTempoEditor`, two packages with the same functions, and a canvas for each | `enum Lane` in `lanes.mos`, `LaneGraph` in `lane_graph.mos` | The tempo is a lane with other numbers. Its page is the same view, only higher |
| `useMoveDraggableGesture`: each movement changes the notes that the last one has made | `NoteDrag` in `note_drag.mos`, worked out from where the drag began | Limits and rounding can't add up on the way, and a fast pointer ends where a slow one does |
| 22 files with gestures as hooks, and `observeDrag` | `Held` in `stage.mos`, one enum for what the pointer holds | One place says what a press means, and `match` asks for each case |
| `Player` and `EventScheduler` with `setInterval`, `performance.now()` and an output | `struct Player` with `step(score, time)`, and a loop in `playback.mos` | Time is an argument, so the tests need no false clocks |
| `GroupOutput` with `TrackMute` | `struct Routing` and `struct Mute` | The same rules, and a test can look at what comes out |
| `TimeSignature`, `Beat`, `Measure` in three places, and `useBeats` | `measures.mos` with `beats_in` for a range of ticks | The ruler, the grid and the metronome ask the same function |
| Shaders for notes, lines and velocities, matrices, `HitArea` | `draw` blocks in `roll_paint.mos` and `lane_paint.mos` | A rectangle with round corners is one call. What is under the pointer is a function in `roll_space.mos` |
| `ScaleScrollBar`, `ScrollBar` | `scroll_bars.mos`, with `thumb.mos` for the numbers | One bar for both directions |
| `useKeyboardShortcut` with a list in each of seven places, such as `usePianoNotesKeyboardShortcut` | `action_for(key, place)` in `shortcuts.mos` | One pure function. A test takes each line of the help and asks whether it does something |
| Radix dialogs and menus, sliders, `styled-components` | `Dialog`, `MenuItem`, `Slider`, `Button`, `Toasts` of the library | The look is the library's. Only the colors of keys, lanes and grid are in `theme.mos` |

**What is made again when one note moves.** The roll is several `draw`s on top of each other: the lanes of the keys, the grid, one for each other track, the notes, the playhead. Each gets only the part of its list that is seen (`notes_between` in `track.mos`, found by halving), and is painted again only when that part has changed. So a move paints the notes, and nothing for the other tracks. The song is a value with shared parts: a new list of notes for one track, and all other tracks stay the same. And the notes that moved are put back into their places instead of sorting all of them.

Measured from outside with the interpreter, one movement out of 200 to 400, 1280 by 800, on a computer that others used as well. "At first" is the port before the notes were put back into their places and the `draw`s were split:

| Song | At first | Now |
| --- | --- | --- |
| One note among 5,000 in one track | 36 ms | 1 to 2 ms |
| One note among 10,000 in one track | 77 ms | 1 to 3 ms |
| One note, 4 tracks with 5,000 notes each | 50 ms | 2 to 3 ms |
| All 5,000 notes at once | 59 ms | 13 to 24 ms |

Scrolling takes 1 to 3 ms for each step, and drawing into a lane below 5,000 notes about 2 ms.

## Sound

The app has sounds of its own. There is no recording in it: `src/tones.mos` computes a tone from sine waves and noise when it is needed for the first time, in the background, and keeps it. The 128 instruments of General MIDI share eleven timbres, such as a piano, strings and a flute, and the drums have eight. Each tone is computed once for an octave and played faster or slower for the keys around it. `src/synthesizer.mos` gets the messages of the player and lets them be heard with `sounds` of the library: volume, expression, pan, the pedal, and the end of each note.

What it can't do: a note that has begun keeps its pitch and its loudness, so pitch bends and swells are only heard at the next note. No tone is longer than nine seconds, and at most 32 sound at once.

For something else, write another service and give it to the app. This one is for a MIDI device in a browser. `mosaic check` finds no problem in it, and the JavaScript was tried in Node with a device that only pretends. No real device has heard it.

```mosaic
import midi_write.{message_bytes}
import output.{output}
import player.{Sent}

extern js "./midi.js" {
  func open(ready: (string) -> void)
  func send_bytes(bytes: List<int>, delay: float) = "send"
}

export service WebOutput for output {
  mount { open(ready: device => name = device) }

  func send(messages: List<Sent>) {
    for sent in messages {
      send_bytes(message_bytes(sent.message).map(b => int.from(b)), sent.delay)
    }
  }
}
```

```js
let device
export async function open(ready) {
  const access = await navigator.requestMIDIAccess({ sysex: true })
  device = [...access.outputs.values()][0]
  ready(device?.name ?? 'No MIDI Device')
}
export const send = (bytes, delay) =>
  device?.send(bytes, performance.now() + delay)
```

In `app`, write `provide output = WebOutput()`.

## What was left out, and what is different

Left out:

- **SoundFont files**, and with them the real sounds of instruments, the settings of the synthesizer, and saving as WAV or MP3.
- **MIDI devices**: choosing them, recording (the button and the key R), hearing what one plays on a keyboard, and the light in the track list that shows it.
- Accounts, files in the cloud, publishing, the community pages, and the version for Electron with its menus.
- **The arrangement view**, which shows all tracks one below the other (Ctrl+2 there), and the list of events.
- The settings: other languages, themes to choose from, and the switch that hides the names of the notes. The window follows the light or dark look of the system, and is in English.
- "Save As". Mosaic asks for a place each time a file is saved, so "Save" does this too.
- Two fingers on a touch screen, which scroll and zoom the roll there. A pinch can't be tried with the tools that there are now. One finger draws, moves and chooses, a long press opens menus, and the scroll bars have buttons to zoom.
- The question of the browser when a window with unsaved edits is closed. Mosaic can't ask then. The copy that is kept every ten seconds is offered at the next start.
- The number of the build, and the pictures of the pencil at the pointer.

Different, because the original looks wrong there:

- Texts with more than 127 letters, and other data of this length, are written with a length that other programs understand. In the original the file is broken. A sequence number gets its length too.
- Messages of the system and messages that the program doesn't know are written again as they were read. In the original, saving loses them or writes half of them.
- A file that is dropped on the window and can't be read gives a message, as one from the menu does. In the original nothing happens then.
- In a file with all channels in one track (format 0), each channel gets a track with its own number. In the original the tracks for channels that aren't used get the number of the next one that is. There is always a track that conducts.
- A copied track never gets a channel above 16.
- The tempo is at least 1 and always fits into a file.
- Numbers in a file that make no sense: a quarter note of 0 ticks, a measure of 0 beats and a tempo of 0 count as 1, bytes above 127 where seven bits belong are cut, and nothing lies after tick 268,435,455, the largest number that a file has room for. A length with more than four bytes, and a first message without its kind, are refused with a message. The original takes all of this as it is.
- What is pasted is looked at first. Notes that no song can have, with a key of 200 or a tick below 0, are left out.
- A selection without notes in it can be moved to the left. In the original it stops at once.
- Playing from the middle begins with the tempo of this place. In the original the first notes have the tempo from before.
- A drag of notes or values that ends where it began leaves nothing to undo.
- A color is also kept for the track that conducts.
- Choosing the next or the previous note plays it as long as it lasts. The original takes its ticks for milliseconds.

Different for other reasons:

- It starts with a song: the first prelude of The Well-Tempered Clavier by Johann Sebastian Bach, with strings, a cello and drums that aren't his. "New" gives the empty song of the original.
- Ticks are whole numbers. The original has parts of ticks while something is dragged, and rounds in the file.
- The editor for the tempo and the one for controllers are one. So a tempo is a whole number when it is drawn, and the numbers at the side can be pressed for the tempo too.
- The shapes of a line for controllers are three words and two buttons. In the original they are three pictures, and a wheel over the last one changes the curve.
- Names of drums on the keys come from the standard (General MIDI). The original takes them from the SoundFont file that is loaded, and so it does with the banks. Here a bank is typed as two numbers.
- The groups of instruments have icons, not emojis.
- The menu "Edit" is two, "Edit" and "Notes", because a menu of the library gets no higher than 420 px. Undo and Redo have buttons, and the name of the file is in the middle of the bar.
- The tabs of the lanes are put into order with buttons and not by dragging. The dialog also has a field to find a controller.
- A double click on the slider for the volume sets it to 100, as one for the pan sets that to the middle. The original has only the second.
- A file that is dropped is known by what is in it, and not by the type that the browser gives it.
- A track is chosen when it is clicked or begins to move, not when it is pressed.
- Below 760 px the list of tracks is in front of the roll and is opened with a button, and sliders and tools take three lines.
- The lanes below the roll have a share of the height, from 10% to 80%, and keep it when the window changes. The line between them can be moved with the arrow keys too.
- A wheel is always taken as pixels. The original finds out whether it is a touchpad and has other steps for a mouse. Here it also scrolls the time over the lanes.
- The keys can be reached with Tab, and so can the ruler, the roll and each lane but the one for velocities, which has its dialog. The menu key opens their menus, and the menu of the ruler is then for the place of the player. In the original, menus and ruler are only for the mouse.
- What is copied is JSON of its own, and can't be pasted into the original.
- After "Not now", the copy from last time stays until another one is kept. The dialog says how long ago it was made, and not the date.
- While one draws a line, it can be undone from the moment the pointer is released, not from its first point. Drawing a note and dragging it on is one step.
- The page for the tempo has the same tool, zoom and place in time as the roll. In the original each has its own. What is chosen on one page isn't chosen any more after a look at the other.
- The keys of the chosen track go down while the song plays.

## How it was tested

- `mosaic check` finds no problems, and `mosaic fmt` has nothing to change.
- **All 302 tests pass.** 133 of them have the names of tests of the original, where the same can be asked. The others are for edges: files of a few bytes that were worked out by hand from the standard, for reading and for writing, files with numbers that make no sense, each controller with its name, limits of drags, scales, snapping, shortcuts, and scroll bars.
- 8 of them render the window and use it with clicks, keys and typing. One found that Enter and Space did nothing on a button, because the window took them for itself.
- Reading and writing were compared with a second version of the rules, a model in Python that was written from the original's code in a second reading, with the differences from above. For 2,960 random files, with up to five tracks, all kinds of messages, long texts, and ends of notes that never began, the bytes that the port wrote after reading were the same. So they were for the six MIDI files in the repository of the original. Three wrong rules that were put in on purpose were found. The model isn't in this folder, and the original itself wasn't run.
- 1,500 files with bytes that were changed, taken out or put in by chance were read, and written again if they could be read. None stopped the program, and each that was written could be read. In 3 of 100 the second copy isn't the same as the first, because notes of one key that lie on each other are taken apart in another way. The rules of the original do this too.
- With the tool that paints a window, each page, menu and dialog was looked at, most of them in light and in dark, and at 1280 by 800 and at 390 by 800. With mouse and keys were tried: drawing, moving, resizing, erasing, choosing with a rectangle, copying, pasting, transposing, undo after each kind of dialog, playing with a loop, muting, new instruments with the arrow keys, the order of tracks, tempo, time signatures, going through the window with Tab, saving into a service that only says yes, and bringing back a kept copy. The six files of the original were opened, and 17 more that are broken, empty, or have the largest numbers that fit.
- The song was played in Chromium for 14 seconds, and what went to the speakers was recorded: 90 notes, none late, nothing too loud, and silence after "Stop". Nobody has judged by ear yet how it sounds.
- Not tried: a real window, fingers, a screen reader, and dropping a file from the system.

## Worth reading

- `src/tones.mos`: a small synthesizer. One sine for each wave of a tone, and not one for each sample.
- `src/output_order.mos` and `src/midi_read.mos`: from notes to messages and back. Which end belongs to which start, and why a bank has to come before its program.
- `src/schedule.mos` and `src/player_tests.mos`: how a player that wakes up 20 times in a second keeps the beat, loops without a gap, and is tested without waiting.
- `general_midi.json` and `src/instruments.mos`: 175 names stand in a file with data, and `asset.value` reads them while the program is compiled.
- `src/note_drag.mos` and `src/stage.mos`: a drag as a value, from where it began to where it is.
