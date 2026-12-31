# How far Mosaic reaches: command line, devices, phones, games

**A direction of December 2026. Nothing is built**, except for what it calls "today" and the first step of the command line. Jay asked for these goals: programs for the command line with parts in the terminal, small devices down to microcontrollers, games in 2D and 3D from an official library, and phones as complete as with Flutter. What follows from that was worked out here in one go, from the code and the other designs, without trials. Numbers called *goals* aren't measurements. The examples pass `mosaic check` with stand-ins for what is new: `std.cli`, `game` and the setting `run`. Whoever builds a part begins with its first step, which finds out whether the rest holds.

- [In short](#in-short)
- [1 What stays as it is](#1-what-stays-as-it-is)
- [2 The command line](#2-the-command-line)
- [3 `forall` says what broke it](#3-forall-says-what-broke-it)
- [4 Small devices](#4-small-devices)
- [5 Games](#5-games)
- [6 Phones](#6-phones)
- [7 What a first release needs](#7-what-a-first-release-needs)
- [8 Order](#8-order)
- [9 Not known, and for Jay](#9-not-known-and-for-jay)

## In short

| Goal | Decision | Language | Size |
| --- | --- | --- | --- |
| Command line | A `main` function with typed arguments, and views below the prompt | `app Names { run = main }`, approved already | small, then medium |
| `forall` | A failed `expect forall` names the item that broke it | none | small |
| Linux without a desktop | A new shell of the same runtime: screen and touch straight from the kernel | none | medium |
| Microcontrollers | A second, small runtime in C that paints line by line. A program is checked against the memory of the board | a target, `device`, and `float32` | large |
| Games | A package, `game`, that nobody pays for who doesn't import it. What others need as well goes into `std` | none | large, 2D first |
| Phones | One official package for each ability, and Swift and Kotlin files in a package | `extern swift`, `extern kotlin` | large, one ability at a time |

A language that promises all of this and does nothing of it well is worth less than one that does a third. So [section 8](#8-order) puts what ordinary programs need first.

## 1 What stays as it is

- **One language.** No dialect for devices or games. A target can lack something, and the compiler says so, as it does today when a program for terminals uses `pixel`.
- **No raw pointers**, as [approved](proposal.md). Registers and drivers are C or Rust behind `extern`, or `Memory` where a system hands it out.
- **Nothing of a game in the prelude.** A program that isn't one sees no world and no steps, and one without arguments no parser for them.
- **The interpreter says what is right.** A game, a tool and a device program run in it, in tests and on the computer of whoever writes them. Each new runtime is compared with it.

## 2 The command line

**Today** `run`, `cli.parse` and the service `cli` work as described here, with `mosaic run` and in built programs: see the [guide](../guide/21-command-line.md). What is missing are the views below the prompt. Terminal programs paint the whole window. The [approved design](low-level.md#5-the-system-and-memory-that-isnt-yours) has `app Lines { run = main }`, where `main` takes the arguments as texts and gives the exit code.

**Typed arguments** come on top, in `std.cli`, because every tool needs help texts, wrong values and spelling mistakes handled, and everyone writes them differently:

```mosaic
import std.cli.{cli}

app Names { run = main }

/// Lists what is in a folder.
struct Options {
  /// The folder to look in
  folder: string
  /// How many names at most
  most: int = 100
  /// Also what begins with a dot
  hidden: bool = false
}

async func main(args: List<string>) -> int needs { cli, files } {
  let options = match cli.parse<Options>(args) {
    case ok(options) => options
    case error(code) => return code
  }
  match await files.entries(options.folder) {
    case ok(all) => {
      let shown = all.map(file => file.name).filter(name => options.hidden || !name.starts_with("."))
      for name in shown.take(options.most) { cli.print(name) }
      return 0
    }
    case error(problem) => {
      cli.complain("${options.folder}: ${problem.message}")
      return 1
    }
  }
}
```

- A field without a value is an argument by position, one with a value an option, `--over 20`. The comments are the help, `--help` shows it, and an enum with values in its cases is a set of subcommands.
- `cli.parse` reads the struct as `json.decode` does, so nothing new is needed in the language. It has written the help or the mistake already when it gives a code to end with: 0 after `--help`, 2 after a mistake, with the nearest name that exists.
- `cli` is a service, so a test puts another one in its place. It also has `print`, `complain` for standard error, `line` and `input` (all of a pipe), `is_terminal`, and colors that go away in a pipe.

**Views below the prompt.** Between two lines of a tool, a component can ask or show something, and then becomes lines of the history:

```mosaic
import std.cli.{cli}
import std.ui.{Button}

component Picker {
  property names: List<string>
  event choose(name: string)
  Column {
    for name in names { Button(name, on click => choose(name)) }
  }
}

/// Takes as many lines as it needs, and not the whole window.
async func pick(names: List<string>) -> string? needs { cli } =
  await cli.show<string>(answer => Picker(names, on choose(name) => answer(name)))
```

*Being built on `local/cli-show`.* `mosaic_tui` could already keep its lines at the cursor, grow, and leave its last picture behind. With the output in a pipe, the view is drawn where complaints go, as `fzf` does, so `cd "$(pick)"` works. If neither is a terminal, or somebody presses Escape, `show` gives `none`, so a tool has to say what happens in a script. The type of the answer has to be `Codable`. A view in this place has tests like any other: `render cli.Shown()`.

**Proof:** a rewrite of three known tools in examples: one that filters lines from a pipe, one with subcommands, one that picks from a list as `fzf` does. Each starts in under 10 ms and is smaller than 1 MB (goals).

## 3 `forall` says what broke it

`expect li.all(x => f(x))` and `expect forall x in li { f(x) }` mean the same, also for an empty list. Today both only say "this isn't true". `forall` is syntax, so the compiler knows the item and can say it:

```
failed: prices
error[test.expect]: this isn't true for every item
 --> prices.mos:3:31
3 |   expect forall x in prices { x > 0 }
  |                               ^^^^^ `x` is -3, which is `prices[1]`
```

- The first item that breaks it, its position, and the values of both sides if the claim compares two. With `forall a, b in …`, both.
- For `exists`, which fails because no item fits: how many were tried, and up to three of them.
- `mosaic test --json` gives the same as fields, for agents.
- `li.all(…)` and `li.any(…)` directly behind `expect` can say it too, because the compiler knows these two functions. With a list that was changed before, only the last list counts.

Built, in `local/expect-items`. The position stands behind the value, `` `x` is -3, at position 1 ``, because a list can also be a call.

## 4 Small devices

Slint runs from desktops to microcontrollers such as STM32, ESP32 and RP2040. Its site says that its runtime fits in less than 300 KiB of memory. Mosaic's advantage is that it writes C, which every chip has a compiler for. What stands against it is size: `examples/counter.mos` for Linux has 2.1 MB with `--optimize size` and uses 10.6 MB of memory with its window open (measured on 27 December 2026), and `mosaic_rt` needs an operating system.

These are two goals, and the first is much nearer.

### Linux without a desktop

Displays in machines, cars and kitchens, on a Raspberry Pi and larger. The same runtime with another shell:

- The picture goes to the screen through the kernel (KMS), with Vulkan or OpenGL if there is a card, and through a plain framebuffer otherwise. Touch, keys and knobs come from `evdev`.
- `mosaic build --target linux --shell kms`, for the processor of the device. A knob or a few buttons must reach everything, which the focus of Mosaic already does.
- No desktop also means no dialogs, no clipboard and no window. Those services give their errors, as on terminals.

### Microcontrollers

A target `device`. A board has 200 to 500 kB of memory, some flash, one or two slow cores and often no unit for `float`, which has 64 bits in Mosaic.

- **A second runtime**, `mosaic_mcu`, in C without a system: a clock, a heap in one block that the program is given, and three functions that the board brings: give me the time, here are finished lines, this was touched. Keys come the same way as touches, for boards that have buttons or a knob: next, back and press reach everything. No threads, no files.
- **Painting line by line.** No whole picture in memory: only lines that changed are painted, a few at a time, in 16 bits per pixel, and sent while the next ones are made. Rounded corners, pictures and text work. `blur`, `pixel` and 3D don't, and the compiler says so.
- **Fonts and pictures at build time.** Letters that a program can show are drawn when it is compiled, in the sizes that it uses. The compiler knows all texts that stand in the code. For what a user or a server writes, `mosaic.toml` names the characters. Shaping (Arabic, Hindi) happens for fixed texts only.
- **`float32`** as a type in `std.num`. Layout on `device` counts in fractions of a pixel, without `float`. A program that computes with `float` gets a warning there, not another result.
- **Memory that is known before.** `max_memory = "128 kB"` in `mosaic.toml` fails a build like `--max-script` does for a page. The compiler counts what the views, states and fonts need, and names lists that can grow without end, with a way out: a length, or the newest 100. Nobody else in this field does that, and it fits a language that proves things.
- **The rest of the firmware** is C or Rust. `mosaic build --target device` gives C files and a header, `board.h`, for the project of the board: ESP-IDF, Zephyr, STM32Cube, Arduino or Embassy. Mosaic doesn't replace those. Whole firmware in Mosaic, with interrupts, isn't a goal.
- **To try without a board:** `mosaic render --target device --size 320x240` makes a picture with the same C, in 16-bit colors. `mosaic run --target device` shows it in a window that somebody can touch, and begins anew with each change. The speed of the display isn't played.

**Steps**

| | What | Works then |
| --- | --- | --- |
| 1 | **Find out.** Write `counter` and `settings` by hand against a small C runtime, in QEMU for a Cortex-M. Measure flash, memory, and time for a frame | Whether the goals hold: a counter in 300 kB of flash and 64 kB of memory beside its lines, a frame in 16 ms at 320 × 240 (goals) |
| 2 | Paint line by line on a computer, compared pixel by pixel with the normal painter. **Built** | `mosaic build --target device`, pictures with `mosaic render --target device`, and a window with `mosaic run --target device` |
| 3 | The runtime, `float32`, fonts at build time | Examples on QEMU, in CI |
| 4 | Three boards: a Pico with a display, an ESP32-S3, an STM32 | Examples in the hand. This needs the boards |
| 5 | The count of the memory, and its warnings. **Begun**: `mosaic build --target device` says how much a program needs at least, about. The lines are known, the heap is measured in the played program until it waits for the first touch, and stack and fixed data are those of a small program on a chip. Nothing is worked out from the source yet, and there is no `max_memory` | A build that fails before the device does |

If step 1 misses its goals by more than twice, stop there and keep Linux without a desktop.

**Measured** on 29 December 2026 in QEMU, with the C that the compiler writes today on a small scene for chips ([report](../work/local/microcontroller.md)). The counter needs 50 kB of flash on a Cortex-M4F and 61 kB on a Cortex-M0+, and 10 kB of memory beside 10 kB of lines. `settings` needs 192 kB of flash and 57 kB of memory on a Cortex-M4F. Instructions are counted, and times are estimated from them: a whole frame of the counter takes 4 to 5 ms at 100 MHz, a scrolled page of `settings` 7 to 12 ms, and the frame that opens a dialog 62 to 79 ms. Sending a whole frame by SPI with 40 MHz takes 31 ms, so 16 ms hold for what changes, and not for a whole picture on such a display. No goal of the counter is missed by more than twice, so the recommendation is to go on. Nothing has run on a real chip yet.

**Step 2 is built** ([report](../work/local/device.md)). The compiler refuses what a device can't do, at the place in the program that asks for it: `blur`, `rotate`, `draw` with `paint` or `pixel`, pictures, text with parts that look different, `http`, `files`, the clipboard, a second window. The letters and icons that a program can show are drawn at build time already, by the same painter as elsewhere. An app can't name `device` among its `targets` yet, so only `--target device` builds it.

**The window of `mosaic run --target device`** ([report](../work/local/device-run.md)) is one of `mosaic_shell`, as for other programs, and has only the display in it. The program is a process of its own, which gets the time, touches and keys through its standard input and gives back the lines that it paints. So it is the program of `mosaic render --target device`, with somebody else as its clock. It can hang or stop without the window, and the rest of the C has no idea of a window. What is wrong is told in the terminal and not over the program, and state doesn't stay when a file changes, because the program is compiled anew. Tools such as `mosaic tree` can't look into it.

## 5 Games

[gpu.md](gpu.md) said that replacing a game engine isn't a goal. **Jay has changed that**: a library that makes Mosaic a good way to write a game, in 2D and 3D. A tool like Unity, with its editor and its market, still isn't one.

### Where it lives

A package, `game`, in this repository and with the version of the compiler, imported like any other. **What programs that aren't games need as well goes into `std`:**

| In `std` | Why others need it |
| --- | --- |
| `Scene3D` | Products, maps, data. [Designed](space.md), its first step lies unfinished in [docs/work](../work/stopped.md) |
| Many pictures at once: [`canvas.sprites(sheet, list)`](#many-pictures-at-once) | Maps, charts, particles |
| Sound on all systems, several at once, soon after the press | Instruments, messages ([additions.md, 16](additions.md#16-later-steps)) |
| `gamepad`, a service, with a fake for tests: [built](gamepad.md), and not tried with a real gamepad | Televisions, exhibitions |
| Threads, lent parts, lists in the fields of a struct at full speed | All that computes. [Approved](proposal.md) |

| In `game` | |
| --- | --- |
| `Game`, the view | Steps, drawing and input of one world |
| 2D | Camera, animated sprites, maps of tiles, particles |
| Bodies | What touches what, and physics |
| Input | Actions with names, on keys, pad and touch at once, which players can change |
| Around it | Scenes and changes between them, saved games, replays |

### How a game runs

The largest danger is what makes Mosaic good for interfaces: each value that changes updates what depends on it. With thousands of things that move, that would be far too much. So **a thing in a game is a value and not a view**:

```mosaic
import game.{Game, Input, Playable, play}
import std.drawing.{Canvas, Point}
import std.ui.{Base}

struct Ship { at: Point, speed: Point, health: int = 3 }

struct World {
  ships: List<Ship> = []
  score: int = 0
}

extend World: Playable {
  /// Always the same 1/60 s.
  mutating func step(input: Input) {
    for i in ships.indices { ships[i].at += ships[i].speed }
    if input.fire { score += 1 }
  }

  /// As often as the screen shows pictures. `part` says how far it is on the way from `before` to this step.
  func draw(canvas: Canvas, before: World, part: float) {
    for ship in ships {
      canvas.fill_circle(ship.at, radius: 6px, paint: color.accent)
    }
  }
}

component Match {
  state world = World()

  Box {
    Game(world: bind world, steps: 60)
    // An ordinary view above it.
    Text("${world.score}")
  }
}

test "a shot counts" {
  let world = play(World(), [Input(fire: true)])
  expect world.score == 1
}
```

- **Steps of the same length**, and pictures as often as the screen shows them, mixed from the last two steps. After a pause, at most five steps are made up for.
- `Game` is **one** view for the compiler. `world` counts as changed once for each picture, and `score` updates its text only if it is another number.
- **Menus, inventory, settings, the level editor** and tools for the developer are ordinary Mosaic, over the game or beside it. That is what other engines are worst at.
- **`Playable` is a trait** with the two functions `step` and `draw`, so the compiler says what a world lacks. A `draw` can't have type parameters today. The package gives its canvas to a function `(Canvas) -> void` instead, which works.

**Entities.** No entity component system at first. A list for each kind of thing is shorter, is checked, and is fast as soon as [lists in a struct are](low-level.md#3-layout). Two things are to be measured in the first step, because the approved design left them out for want of a program that needs them:

- `Columns<T>`, a list with a column for each field, if 20,000 things need it.
- **Numbers that stay with a thing** while others come and go. [guarded-memory.md](guarded-memory.md#2-things-that-point-at-each-other) recommends a `Map`, 7 ns for each access against 0.8. In a game with many things that point at each other this may be the program that was missing.

**Physics.** Two answers. Rectangles, circles and tiles are written in Mosaic in `game`: small, the same on every target, and enough for most 2D games. For the rest, **Rapier** (Rust, Apache 2.0) is to be tried first, because it has 2D and 3D in one interface, can be built for the web, and has a mode that computes the same on every machine. Box2D and Jolt are the way back. It is linked only if a program uses it.

### Many pictures at once

```mosaic
import std.drawing.{Rect}

export struct Sprite {
  rect: Rect
  part: Rect? = none
  mirrored: bool = false
  rotate: deg = 0deg
  opacity: Ratio = 100%
  tint: Color = #ffffff
}

intrinsic func sprites(sheet: image, list: List<Sprite>, smooth: bool = true) // of Canvas
```

```mosaic
canvas.sprites(tiles, shown.map(tile => Sprite(tile.box, part: tile.picture)), smooth: false)
canvas.sprites(spark, sparks.map(s => Sprite(s.box, opacity: s.left, tint: color.warning)))
```

- **It is a function of the canvas**, so its place, size, turn and clip apply, and it covers what was painted before. In the list, later ones cover earlier ones.
- `rect` is where it goes. `part` is a part of the sheet in its own `px`, and without one it is all of the sheet. Unlike with `canvas.image`, the part is stretched to `rect`. It is cut at the edges of the sheet, and its edges are moved to whole pixels.
- `mirrored`, `rotate`, `opacity` and `tint` are named as for views and icons. It is mirrored first, then turned around the middle of `rect`. The colors are multiplied by `tint`, so white changes nothing, and a white sheet takes any color.
- **No lines between tiles.** What isn't turned on the screen covers whole pixels: those whose middle is in `rect`, and at least one in each direction. So two that share an edge share no pixel and leave none out, at every scale. Also after a quarter turn of the sprite. What is turned otherwise has smooth edges like all other shapes, and lines can be seen between tiles then.
- **Nothing of the neighbors in the sheet** is ever mixed into a part, also when it is enlarged or made smaller. So sheets need no gaps.
- **`smooth: false`** leaves the pixels of the sheet hard where it is enlarged, as `image.at` does it. Where it is made smaller they are averaged in any case, or they would flicker. It belongs to the call and not to the entry, because it is a trait of the sheet.
- **One list for each picture.** `map` makes it of the things in the world, which is one block of memory in a compiled program. A trait `Paintable` for the things themselves would save that block, but the scene keeps its own list anyway, because it paints parts of the window again without asking the program.

**Left out:** other ways to mix colors, corners that are moved one by one, and a sheet for each entry. Two sheets are two calls.

**How it is painted.** Each part of a sheet becomes a picture of its own, which stays with the sheet. So the processor paints a sprite exactly as a picture, and a graphics card finds all parts up to 128 pixels in the same texture: one draw call for a list, whatever is in it. Hard pixels need a second texture, so lists with and without them are two calls. In browsers it is the 2D canvas; parts are cut out there where a browser would mix in their neighbors, or where they have a tint.

### What only Mosaic can do here

- **The same game twice.** Chance, time and input come from services, and steps have one length. So the inputs of a session are the whole session: a replay, a report of a bug and a test are the same small file.
- **Tests without a screen**, like the one above: `play` makes one step for each input. `mosaic render` shows the picture at any step.
- **Specs for rules:** nobody falls out of the level, every level can be won, health is never below zero. `mosaic prove` tries many inputs and gives the shortest that breaks it. Where it can't try all, it has to say so.
- Agents can write games that they can check, which they can't in engines with an editor.

### Steps

| | What | Proof |
| --- | --- | --- |
| 1 | `Game` with steps, `canvas.sprites`, input with names. Three small games: a platformer, a shooter, a puzzle | 5,000 sprites at 60 pictures per second with a slow card, and 2,000 on the web (goals). The three games in CI, played by their inputs |
| 2 | Sound, gamepad, tiles, camera, particles | One complete game with menu, settings and saved state, on all systems and in the browser |
| 3 | Bodies in Mosaic, then Rapier | The same replay gives the same end on all systems |
| 4 | 3D, after `Scene3D` works on the card: a camera that follows, animated figures, the same `World` | A small 3D game, 60 pictures per second in 1080p with a slow card (goal) |
| 5 | What games ask for then: levels from Tiled and LDtk, light in 2D, shaders for sprites, two players over a network | |

**Left out:** consoles, whose tools are secret (whoever has a contract can use the C that Mosaic writes), an editor in the first version, and scripts that change while a finished game runs.

## 6 Phones

**Today** `mosaic build --target ios` and `--target android` make projects and packages, and both are being tested. The look and the scrolling of the system are there, as well as services for files, storage, clipboard, sharing and notifications. But on Apple's systems and Android, the code for storage, clipboard and notifications **has only been compiled and never run** ([stopped.md](../work/stopped.md)). `platform MapView { … impl ios "MapKit.MKMapView" }` puts a view of the system into a program.

People choose Flutter for phones because of its packages for what a phone can do, and its tools. Two things are needed for that:

**1. Swift and Kotlin in a package.** A program can use C, Rust and JavaScript, but most of what a phone can do is only offered to Swift and Kotlin. A package may bring files in these languages. They are compiled with the program, and `extern swift "camera.swift" { … }` and `extern kotlin "Camera.kt" { … }` declare what is in them, with the same rules and checks as `extern rust`. Without this, nobody but us can write such packages.

**2. One official package for each ability**, each a service with permissions, a fake for tests, and an error where it doesn't exist. In this order, by how many programs need them:

| | Packages |
| --- | --- |
| First | Opening by a link, safe storage (Keychain, Keystore), Face ID and fingerprint, choosing and taking pictures, camera |
| Then | Location, maps, notifications from a server, signing in with Apple, Google and any OAuth, work in the background |
| Later | Payments in stores, Bluetooth, NFC, sensors, health, widgets, watch |

Permissions stand in `needs` already, so the compiler can write the entries that Apple and Google want, and warn if the text for the user is missing.

**Tools:** `mosaic run --device`, which [tools.md](tools.md) describes and which isn't built: a program on a phone in the hand, with state that stays when a file is saved. `mosaic doctor` says today what is missing on this computer. A new `mosaic ship` signs and uploads.

**Proof:** one real program, in both stores, with a camera, a sign-in, notifications and work without a network. Before that, all that exists today has to run once on a real iPhone and a real Android phone. That needs hands and hardware.

## 7 What a first release needs

A list that Jay found good, with what is there today and what it takes. It is nearly the right order. The largest difference: 5 and 6 are what others don't have, and are further along than 1 and 2.

| | Goal | Today | What is missing |
| --- | --- | --- | --- |
| 1 | Builds on all promised systems | Web, desktop and phones are being tested | The [repairs](../work/next.md), one of them a wrong result in native code. All examples on all systems in CI. Real phones |
| 2 | Text input, screen readers, behavior of the system | Built for all systems | Tests with people who use a screen reader, and with Chinese and Japanese keyboards. Menu bar, caret and selection ([additions.md, 9 and 15](additions.md)) |
| 3 | Rust, C, JavaScript | Works, `mosaic bind` writes declarations | Larger libraries. Swift and Kotlin (6) |
| 4 | Benchmarks that anyone can repeat | [One command](../../bench/README.md) for pages and for programs with a window, with SwiftUI and others. The page takes its date, machine and versions from what the command writes | Numbers: ten rounds on a quiet computer with a card and a display |
| 5 | Proofs with useful examples | Works, but [refutes right claims about maps, and proves something wrong](../work/next.md) | Those two before anything else here. A proof that is wrong once isn't believed again |
| 6 | Tools for agents | MCP, skills, `tree`, `render`, `try`, `fix` | `forall` (3). `mosaic fix` must not hide mistakes |
| 6b | Standards on request: WCAG 2.2 AA, search and answer engines, Lighthouse | 96 to 100 for accessibility in three examples, 99 to 100 for speed, 90 for search | [standards.md](standards.md): ten findings, `page(…)`, and `mosaic audit` |
| 7 | Finding packages | `mosaic search charts` and `mosaic add charts` read a list in a repository, with a small file for each package that somebody proposes by pull request. The site has a page with the same list and the same search | The first packages in [`mosaic-packages`](https://github.com/jay3332/mosaic-packages). For 1.0, the list and the packages [from a domain of Mosaic](tools.md#for-10-a-list-and-packages-from-a-domain-of-mosaic) |
| 8 | Official packages for what programs need | Few. [Signing in](sign-in.md), tried only with a made-up service | Database, camera, payments (6) |
| 9 | Promises about versions | `edition = "2027"` in `mosaic.toml` is written by `mosaic new` and checked. There is only this one edition, and no promise yet | From 1.0 on: what compiles today compiles tomorrow. Rules that change get a new edition, and `mosaic fix` moves a program on |
| 10 | Playground | On the site. *Copy link* and `mosaic share a.mos` make a link with the program in it, which nobody else gets | Programs of several files |
| 11 | Templates | Eight: program, phone with sign-in, dashboard, terminal, command line, game, library, site | |
| 12 | A part of an existing program | `mosaic build --lib` for C on Linux, macOS and Windows. A guide for each, whose programs were built and used on GitHub: [React](../guide/into-react.md), [SwiftUI](../guide/into-swiftui.md) and [Android](../guide/into-android.md) with a page inside, [Qt](../guide/into-qt.md) with the library | Web and React components: nothing makes them yet, and [web-parts.md](web-parts.md) is the plan. A library for iOS and Android. For the library, see the list in [embed.md](../work/local/embed.md) |
| 13 | Profiler | `mosaic profile` counts the steps of each action by line and function, and `mosaic why --updates` says which state caused an update | What layout and painting take, apart from each other. The same for a program that is built |
| 14–19 | 3D, compute, sound, pads, physics, games | Renderer and compute exist | Section 5. Not needed for a first release |

## 8 Order

1. **What [next.md](../work/next.md) says first**: the repairs, `@allow`. With them `forall` (3), which is small.
2. **The approved language work** as far as others need it: operators, lent parts, lists in a struct at full speed. Games and devices both wait for these.
3. **The command line** (2). It is small, needs no new system, and makes Mosaic useful for a second group of people.
4. **Phones** (6): run what exists on real ones, then Swift and Kotlin, then the first packages.
5. **A first release** by the table above, with its rows 1 to 6.
6. **Games in 2D** (5, steps 1 to 3), and **Linux without a desktop** (4). They don't touch the same files, so two agents can work at once.
7. **3D, then microcontrollers.** Step 1 for microcontrollers can be tried at any time: it touches nothing, and its answer changes what we can promise.

## 9 Not known, and for Jay

**Not known:**

- How small the runtime for a microcontroller gets. Everything in section 4 hangs on it.
- Whether a `state` as large as a world costs nothing for each step. A comparison with the value before, or a copy, would be too slow.
- Whether Rapier can be linked on the web beside a program in JavaScript without a large download.
- How much of the look of iOS and Android holds beside programs made with their own tools.

**For Jay**, with what is assumed until there is an answer:

| Question | Assumed |
| --- | --- |
| Do phones come before games? | Yes, because the first release needs them |
| May the package be called `game`? | Yes |
| Which boards, and who has them? | Pico, ESP32-S3 and an STM32 with a display |
| Is a game editor wanted some day? | Not decided. Nothing here stands in its way |
