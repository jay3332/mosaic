# Zooming with two fingers

Two fingers that move apart make a picture larger. `Scene3D` and `PhotoViewer` could do that, each with a gesture of its own, and a program could not. Now there is one gesture for all, `Pinch`, and a control for the usual case, `Zoomable`. Both are in `std.ui`.

## The usual case

```mosaic
Zoomable(label: "Plan of the station", height: 400px) {
  Image(asset("plan.png"), label: "Plan of the station", size: 100%, fit: .contain)
}
```

What is in it is as large as its place at first, and can be up to 8 times as large (`most:`). It never leaves an empty edge.

| What people do | What happens |
|---|---|
| Two fingers, on a screen or a trackpad | Larger or smaller, and moved. What is between the fingers stays there |
| The wheel with Control or Command | The same around the pointer. The wheel alone scrolls the page |
| A double click, or two taps | 2.5 times as large there, or back |
| One finger or the mouse, once it is enlarged | Moves it. Before that, a finger scrolls the page |
| The buttons "Zoom in" and "Zoom out" in a corner | Half as large again, or back |
| `+`, `-`, `0` and the arrow keys, while it or something in it has the focus | The same, back to the beginning, and moving |

The buttons are the way without two fingers that WCAG 2.5.1 asks for. The picture is a stop for Tab itself, so the keys work right after a press on it.

## Your own canvas or map

```mosaic
state zoom = Zoom()

Box(clip: true, use Pinch(pulls: .both, on change(p) => zoom = zoom.after(p))) {
  Map(zoom: zoom)
}
```

`p` is a `Pinched`: `times` as large as at the last report, `at` the place between the fingers, `by` how far that has moved, and how many `fingers` there are (0 for a wheel). `Zoom` keeps `times` and the `offset` of the top start corner. `zoom.after(p, least: 0.5, most: 20)` does the arithmetic, `zoom.inside(size)` leaves no empty edge, and `zoom.place(at)` says what is seen at a point.

- `pulls` says along which axis one finger or the mouse moves it too. Without it, one finger is for whatever is around, such as the page.
- `wheel_zooms: true` also takes the wheel without a key.
- `yields: true` lets something inside with `on drag` have one finger first. `Scene3D` needs that for its things.
- `on twice(at)` is a double click or two taps.
- `on let_go(velocity)` comes once after the last movement. Only a program that listens to it contains what works out the speed.

A canvas of one's own needs its own buttons or keys: `zoom.by(1.5, at: middle)`.

## A wheel that isn't used goes on

A gesture that listened to the wheel took all of it, so the page didn't scroll over a picture. A handler for `wheel` can have a condition now, as one for `key`: `on wheel(w) if w.modifiers.control => …`. If it is false, the next handler is asked, then the views around, and then the page scrolls. A `Wheel` also has a `position`.

The wheel enlarges by `(2 + x) / (2 - x)`, which is nearly the exponential function for its small steps, and as exact on the way back. The function itself would be 664 bytes of script on each such page.

## Trackpads

Browsers and Windows tell of two fingers on a trackpad as of a wheel with Control and small steps. macOS has an event of its own (`magnifyWithEvent:`), which the shell turns into the same wheel, and Safari has one (`gesturechange`), which the page does. So nothing else has to know trackpads. `delta.y` is -100px times the logarithm of the factor, as in Chrome. With Control nothing scrolls, so a list doesn't jump when two fingers move apart over it.

X11, Wayland and an iPad with a trackpad tell of this in ways of their own, which the shells don't ask for yet.

## The page stays zoomable

`Pinch` takes two fingers only if both are on its view, and only the keys without Control or Command. Everywhere else, and with these keys, the browser enlarges the page as ever (WCAG 1.4.4).

## In tests

`found.pinch(2)` puts two fingers on a view, moves them until they are twice as far apart, and lifts them. `found.scroll(by, modifiers: Modifiers(control: true))` is a trackpad. `mosaic try` has `pinch "Plan" 2`.

## Decided against

- **An event `on pinch` for every view.** It would have to be written for the scene and for pages, and each view would have it. The gesture is written once, in Mosaic, and only programs that use it contain it.
- **Two gestures, one for each number of fingers.** The one for a single finger claims the press, and the second finger then comes too late.
- **Going on after the fingers let go**, as a scroll does. `on let_go(velocity)` is there for a program that wants it.
