# Gamepads

Status: working
Updated: 2026-12-30 04:07 UTC
Paths: `docs/design/gamepad.md`, `std/core/gamepad.mos`, `crates/mosaic_gamepad`, and the places of a service in `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_js`, `mosaic_c`, `mosaic_rt`, `mosaic_shell` and `mosaic_tools`

The plan is [the design](../../design/gamepad.md). `MOS_INTERFACE` is 53 here.

## Done

- **The library**: `std.gamepad` with the service `gamepad` (`pads`, `problem`, `read`, `listen`, `as_keys`, `rumble`), and `TestGamepad` in `std.test`. All rules are written in Mosaic there: the dead zone, the repeating, the signs on the buttons. A small service `pad_port` below it is what each platform does.
- **Moving through an ordinary program** doesn't come by itself: a component asks with `await gamepad.as_keys()`. Those who use the service are mostly games, where `south` jumps and would press the button *Pause* that has the focus. It is no setting of the `app`, because a game wants it in its menu and not while it is played.
- **Interpreter**, `mosaic test`, `mosaic try` and `mosaic run`.
- **Pages**: `gamepad.js`, which looks once per frame while a gamepad is connected and the page has the keyboard.
- **Native programs**: the crate `mosaic_gamepad` with Windows (`Windows.Gaming.Input`), Linux (evdev), macOS and iOS (GameController) and Android (the class `Gamepads`). On Windows and Linux one thread, which begins with the first question and ends half a second after the last.
- **In the package `game`**: `held` of a `Game`, and `held_on` in `game.pads`.
- Guide (*Input*), skill, specification.

## How it was tested

- `crates/mosaic_interp/tests/library/gamepad.mos` has ten tests with `TestGamepad`, which run in the interpreter, in pages and in native programs.
- `gamepad.page.js` plays `navigator.getGamepads` in a browser. `crates/mosaic_gamepad/src/tests.rs` plays the events of Linux and Android, the tables for Windows, and who gets which news.
- The tests of the package `game` pass with a stand-in for the service.

**Not confirmed: nobody has tried this with a real gamepad, on any system.** Above all:
- Windows: gamepads of Sony and Nintendo, which come through a table with SDL's numbers, and a Switch Pro over a cable.
- macOS and iOS: that the handlers come while a window of ours is in front. Rumble isn't built there.
- Android: that a window's events reach the class before the views, and on a television. A library for other programs has no gamepads.
- Linux: the layouts of others than Xbox, Sony and Nintendo. A gamepad without a driver of the kernel isn't found.
- Terminals, pages that are painted as one picture, and BSD say `unsupported`.

## Questions

None.

## For others

- **Scene (input):** an arrow key scrolls before anything else gets it. For a gamepad and for a remote control, an arrow that no handler, group or slider uses should go to the nearest view in that direction, and scroll only if there is none. On a keyboard it should go on scrolling, so the scene has to know where the key comes from. `Scene::press_for_pad` in `mosaic_scene/src/input/by_place.rs` is what a gamepad calls, and has the rule for the nearest view, but the key has scrolled before it gets there. Pages have the right order already. This test shows what happens now: the page scrolls by 40, and *Bread* keeps the focus. `press` stands for the key of a gamepad here:

```mosaic
component Page {
  state chosen = ""
  Scroll(height: 200px) {
    Column {
      Text("Chosen: $chosen")
      for name in ["Bread", "Rice", "Beans"] {
        Column(height: 150px) { Button(name, on click => chosen = name) }
      }
    }
  }
}

test "an arrow goes to the next view before it scrolls" {
  let view = render Page()
  view.find(.button, "Bread").focus()
  view.press(.down)
  expect view.find(.button, "Rice").focused
}
```
