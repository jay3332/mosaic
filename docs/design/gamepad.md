# Gamepads

The report says what is built: [`gamepad`](../work/local/gamepad.md). It follows the rules for services in [`asks-the-system.md`](asks-the-system.md): a program asks by using it, and one that doesn't use it has no code of it.

## What a program writes

A game reads once per frame, as it does with keys:

```mosaic
import std.gamepad.{gamepad}

component Ship {
  consume gamepad, clock
  state at = float2(100, 100)
  mount {
    while true {
      let time = await clock.frame()
      let pad = gamepad.read()
      at += pad.left * (300 * (time / 1s))
      if pad.holds(.south) { fire() }
    }
  }
  …
}
```

An ordinary program hears presses, shows who is there, and lets the gamepad do what keys do:

```mosaic
import std.gamepad.{gamepad}

component Shop {
  consume gamepad
  mount { await gamepad.as_keys() }
  mount { await gamepad.listen(press => { if press.button == .north { search() } }) }
  Column {
    for pad in gamepad.pads { Text("${pad.number}: ${pad.name}, search with ${pad.sign(.north)}") }
  }
}
```

| | |
| --- | --- |
| `gamepad.pads: List<Pad>` | A state, so views follow it. A `Pad` has `number`, `name`, `kind` (`xbox`, `playstation`, `nintendo`, `other`) and `can_rumble`. The number is the lowest free one from 1 on, and stays while the gamepad is connected |
| `pad.sign(button)` | What is printed on it: `.south` is `A`, `✕` or `B`. A gamepad of kind `other` gets the signs of an Xbox one, which most of them copy |
| `gamepad.read(pad: int? = none)` | A `PadReading` of this moment: `left` and `right` are `float2`, `left_trigger` and `right_trigger` go from 0 to 1, and `holds(button)`. Without a number, all gamepads together, so a game for one person needs none. Without a gamepad, everything is 0 |
| `gamepad.listen(press => …)` | Every press while this waits, with `button` and `pad`. It ends with its component. `listen` is for events, and `follow`, as in [`location`](asks-the-system.md), for a value that changes |
| `gamepad.as_keys()` | See below |
| `gamepad.rumble(pad, strong, weak, time)` | Does nothing where it can't |
| `gamepad.problem: PadProblem?` | `unsupported` where there are none, `refused` if one is connected and the system doesn't let the program read it |

- **Buttons by place**: `south`, `east`, `west`, `north`, `left_shoulder`, `right_shoulder`, `left_trigger`, `right_trigger`, `view`, `menu`, `left_stick`, `right_stick`, `up`, `down`, `left`, `right`, `home`. The type is `PadButton`, because `Button` is a view. A trigger is held from the half on.
- **Sticks** point as the screen does: `y` is positive downwards.
- **The dead zone** is round, and nobody has to think of it: up to 0.15 a stick is at 0, and from there to 0.95 it goes evenly to 1. So slow movements stay possible, and the length is never more than 1.
- **`read` is a function and no state.** A stick moves hundreds of times in a second, and a state would start a turn each time. Only a press, a release, and a gamepad that comes or goes start one.
- **`listen` takes a function** and doesn't give one press after the other: between two calls of `await`, a press could be lost, and two components may listen.
- **Only a program that has the keyboard hears a gamepad.** When `window.active` becomes false, all buttons are let go and the sticks are at 0. Some systems would go on, and a game in the background would play along.

## Moving through an ordinary program

`gamepad.as_keys()` waits forever, and meanwhile:

| | |
| --- | --- |
| Cross, left stick | The arrow keys. Held, they repeat after 400 ms and then every 100 ms |
| `south` | Enter |
| `east` | Escape, and if nobody uses that, `router.back()` |
| `right_shoulder`, `left_shoulder` | Tab and Shift+Tab, because the arrows don't lead past a slider, which uses all four |

They come as keys, to what has the focus. So lists, menus, sliders, dialogs and every `on key` work with a gamepad without knowing it. An arrow that nobody uses goes to the nearest view in that direction that Tab can go to, and if nothing has the focus, to the first. It leaves a text field too, and it scrolls only if no view is there.

**A program asks for it, it doesn't come with `gamepad`.** Those who use `gamepad` are mostly games, and there it would do harm: `south` jumps, and would also press the button *Pause* that has the focus. It is **a function and no setting of the `app`**, because a game wants it in its menu and not while it is played. So the menu calls it, and it ends with the menu. An ordinary program calls it in the component that its window shows. If several components call it, a press is still only one key.

## A test

```mosaic
import std.gamepad.{gamepad}
import std.test.{TestGamepad}

test "the gamepad opens the search" {
  let pad = TestGamepad()
  let view = render Shop() with { gamepad: pad }
  pad.press(.north)
  expect view.find(.search_field).focused
  pad.disconnect(1)
  expect !view.text.contains("1:")
}
```

One Xbox gamepad is connected at the beginning. `press`, `hold` and `let_go_of` take a button, `tilt(left:, right:)` moves the sticks, `pull(left:, right:)` the triggers, `connect(name, kind)` and `disconnect(number)` change who is there, `fail(problem)` takes all away, `rumbles` has what the program asked for, and `backs` counts what `router.back()` would have done. An arrow that is held repeats only with a clock: `TestGamepad(sleep: clock.sleep)`. The program goes on with each before the test does. The dead zone, the repeating and all of `as_keys` are the same code as in a real program, because they are in the library.

## On each platform

The library has all rules. Below it is a small private service: *what happens next* (a gamepad came or went, a button went down or up, the left stick points somewhere else), *read now*, *rumble*, and *give this key to the window*.

| | How | Limits |
| --- | --- | --- |
| Pages | `navigator.getGamepads`, read once per frame while one is connected and the page has the keyboard | A browser shows a gamepad only after a button of it was pressed. In a frame of another site it needs `allow="gamepad"`, otherwise `unsupported` |
| macOS, iOS | GameController, loaded when first used, whose handlers call us on the main thread | Rumble needs Core Haptics, so `can_rumble` is false at first. Apple names the buttons of Nintendo's gamepads by their letters, so they are turned around |
| Windows | `Windows.Gaming.Input`, part of Windows 10 and later, loaded when first used. A thread reads every 8 ms while a gamepad is connected and the window has the keyboard, and looks for new ones twice a second | `Gamepad` for those that behave as an Xbox one, and `RawGameController` with a table for the usual ones of Sony and Nintendo. Others are no gamepads for a program |
| Linux | evdev: `/dev/input/event*`, and inotify for those that come. A thread sleeps in `poll` | udev gives the person at the screen the right to read gamepads. Over SSH, in a container or in a sandbox without devices it doesn't: then `problem` is `refused`. Only gamepads that the kernel has a driver for, which are the usual ones |
| Android | `KeyEvent` and `MotionEvent`, which the class `Gamepads` takes from the window before the views get them, once a program asks. `InputDevice` for names | Without `gamepad`, Android itself makes keys of buttons that nobody uses. With it, the program gets them, and no key as well. Android has one number for both motors. A library for other programs doesn't have the class, so there it is `unsupported` |
| Terminals, pages that are painted as one picture, BSD | Nothing | `unsupported` |

**Nothing runs without need.** The service begins when the first component that uses it is shown. The threads of Linux and Windows start then and not before, and rest while the window doesn't have the keyboard. Pages ask for frames only while a gamepad is connected.

**Why not XInput or GameInput on Windows.** XInput needs less code, but knows only four gamepads, all of them as Xbox ones, and no names. GameInput is what Microsoft recommends now, but only its oldest version is part of Windows, and a program has to install a newer one. With `Windows.Gaming.Input` a program hears only what happens while it has the focus, which is our rule anyway. SDL had it and has given it up in favor of GameInput, so three things from there and from `gilrs` are done from the start: only one thread uses it, it asks and doesn't take events, and it holds the runtime of COM (`CoIncrementMTAUsage`), because otherwise the end of a program may crash.

**No crate for it.** `gilrs` (Apache 2.0 or MIT) is the usual one. It has neither iOS nor Android, on Linux it needs `libudev` as a library of the system, and with `gilrs-core` it brings `nix`, `inotify`, `uuid`, `vec_map`, `windows` and `objc2-io-kit` in a newer generation than our `objc2`. What is left for it is evdev, Windows and a table of gamepads without a driver of the kernel. Our own code for the first two is some hundred lines, in a crate `mosaic_gamepad` that is built like `mosaic_socket` and needs only `libc`, `windows-sys` and `objc2`, which are there already. `mosaic_media` and `mosaic_shell` use WinRT in the same way.

## What it costs

| Step | |
| --- | --- |
| 1. Library, checker, interpreter, `TestGamepad` | medium |
| 2. Pages | small |
| 3. `mosaic_gamepad` with Linux, Windows, macOS and iOS, native programs, `mosaic run` | large |
| 4. Android | medium |
| 5. `held` of a `Game` and `held_on` in the package `game`, guide and skill | small |

**In the package `game`**, a `Game` doesn't use the service, because then every game would have its code. It has a property `held`, which it asks for what else is held, and the module `game.pads` has `held_on(gamepad.read(), [.jump: [.south]])` for it. The property is `async`, because reading a gamepad is an effect, as `clock.now()` is, and no other function that gives a value may have one.

`MOS_INTERFACE` becomes 53. There is no new event of a view, no new setting and no new property.

**Missing for televisions, in the scene and not here:** an arrow key scrolls before anything else gets it, so in a native program with a long page, `down` scrolls where it should go to the next view. Pages don't have this, because there the runtime decides the order. A remote control sends the same arrow keys and has the same problem.
