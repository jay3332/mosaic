# Gamepads

Status: working
Updated: 2026-12-30 03:30 UTC
Paths: `docs/design/gamepad.md`, `std/core/gamepad.mos`, `crates/mosaic_gamepad`, and the places of a service in `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_js`, `mosaic_c`, `mosaic_rt`, `mosaic_shell` and `mosaic_tools`

The plan is [the design](../../design/gamepad.md). `MOS_INTERFACE` is 53 here.

## Done

- The design. No code yet.

## How it was tested

- The two programs in the design pass `mosaic check` with a stand-in for the service. The test in it hasn't been checked.
- What the design says about Windows is from Microsoft's documentation and the code of SDL and `gilrs`. Nobody has tried it yet.

## Questions

None.

## For others

- **Scene (input):** an arrow key scrolls before anything else gets it. For a gamepad and for a remote control, an arrow that no handler, group or slider uses should go to the nearest view in that direction, and scroll only if there is none. On a keyboard it should go on scrolling, so the scene has to know where the key comes from, such as with a field of `Key` or an `Input` of its own. Everything else that is needed is public: `tab_stops`, `rect`, `focused`, `focus`. This test shows what happens now: the page scrolls by 40, and *Bread* keeps the focus. `press` stands for the key of a gamepad here:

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
