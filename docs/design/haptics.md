# A tap that is felt

A phone can give the finger a short tap: when a value snaps into place, or when something has worked. A program says what has happened, and the system knows how that feels on this device.

```mosaic
import std.haptics.{haptics}
import std.ui.{Button}

component Rating {
  consume haptics
  state stars = 3
  func choose(n: int) {
    stars = n
    haptics.tap(.selection)
  }
  Row {
    for n in 1..5 key n { Button("$n", on click => choose(n)) }
  }
}
```

```mosaic
/// What a tap says.
export enum Tap {
  case selection  // another value is chosen, once for each step
  case impact     // something has met something: it has snapped into place, or is at its end
  case success
  case warning
  case error
}

export service haptics {
  func tap(tap: Tap)
}
```

- **By meaning, and never by milliseconds or strength.** Each system has its own words for these five, people know them from other programs, and the motor of one phone isn't that of another. A game that wants its own patterns takes `extern`.
- **`tap` gives nothing back, and says nothing where there is nothing to feel.** A program can't ask whether there is a motor either. Browsers on computers have the function and no motor, Android doesn't say whether the person has switched it off, and a Mac only does it while a finger is on the trackpad. An answer would be wrong too often, and a program loses nothing: what a tap says has to be on the screen as well. The documentation says that.
- **Nobody is asked, and nothing is declared.** All five go through functions that need no permission.

| | `.selection` | `.impact` | `.success` | `.warning` | `.error` |
| --- | --- | --- | --- | --- | --- |
| iOS | `UISelectionFeedbackGenerator` | `UIImpactFeedbackGenerator`, medium | `UINotificationFeedbackGenerator` | the same | the same |
| Android, `performHapticFeedback` | `CLOCK_TICK` | `CONTEXT_CLICK` | `CONFIRM`, before Android 11 `CONTEXT_CLICK` | `LONG_PRESS` | `REJECT`, before Android 11 `LONG_PRESS` |
| macOS, `NSHapticFeedbackManager` | `alignment` | `generic` | `generic` | `generic` | `generic` |
| Pages, `navigator.vibrate`, in ms | 10 | 20 | 15, 60, 25 | 30, 60, 30 | 30, 50, 30, 50, 30 |
| Windows, Linux, terminals | nothing | nothing | nothing | nothing | nothing |

- **Android** gets `HapticFeedbackConstants` and not `VibrationEffect`: that one needs the permission `VIBRATE`, and doesn't follow what the person has set for touches.
- **Pages** only do it after the person has touched the page once, and not at all in Safari and Firefox. Before that, the program doesn't ask the browser, which would complain in the console.
- **Several taps in one turn** are given to the system in their order. It makes one of them, or of the last, as it likes.
- **Inside of another program** (`mosaic build` as a library), `mosaic_on_ask` hears `"tap"` with the name of the case. The views for iOS and Android do it by themselves unless `onAsk` says that it is done.
- **In a test** nothing happens, and `TestHaptics` writes down what was wanted:

```mosaic
import std.haptics.{haptics}
import std.test.{TestHaptics}
import std.ui.{Rating}

test "each star is felt" {
  let haptics = TestHaptics()
  let view = render Rating() with { haptics }
  view.find(.button, "4").click()
  expect haptics.taps == [.selection]
}
```

## Controls that tap by themselves

A finger covers what it does, and people know from the phones' own controls that they answer it. So four of ours do it as well:

| | when | which |
| --- | --- | --- |
| `Switch` | a finger turns it | `.selection` |
| `Slider` | a finger has brought it to one of its ends, once until it leaves it | `.impact` |
| `PullToRefresh` | the content is so far down that letting go refreshes, again if the finger goes back and returns | `.impact` |
| `SwipeRow` | the row is so far aside that letting go does the last action, likewise | `.impact` |

**What the systems do.** Apple's guidelines say that switches, sliders and pickers do it by themselves. A [list of what taps on an iPhone](https://www.macstories.net/stories/system-haptics-on-the-iphone-7/) has the ends of a slider, a switch that is turned, each entry of a wheel, pulling down far enough to refresh, a row that is swiped, and each place in a list that something is carried past. Flutter's copies of the iPhone's controls, which were tuned beside a real one, do the same for the switch, the ends of the slider, the wheel and pulling down. Android names the same moments in `HapticFeedbackConstants` (`TOGGLE_ON`, `SEGMENT_TICK`, `GESTURE_THRESHOLD_ACTIVATE`, which is explained with pull-to-refresh, `DRAG_START`), but its own controls do less. In the sources of the switch, the slider, the wheel and pulling to refresh, for views as well as for Compose, there is nothing. The clock for choosing a time does it (`CLOCK_TICK`), and a list whose rows are carried (`LONG_PRESS`). Both guidelines warn of too much.

**What doesn't tap.**

- **The steps of a `Slider`.** An iPhone does it only at the ends, and with 100 steps it would be a buzz.
- **`Carousel`.** Nothing snaps in ours, and scrolling is felt nowhere.
- **`Calendar`, `DateField`, `TimeField`.** The systems do it for wheels and clocks, which one turns without seeing each step. Ours have days, hours and minutes to press, like buttons.
- **`Button`, `Checkbox`, `RadioGroup`, `Segments`, `Tabs`, `Rating`.** Apple names none of them.
- **A finger that rests until `on long_press` or `on context_menu` runs.** What it does is different in each program, which can call `haptics.tap(.impact)` in that handler.

**Carrying things.** Both systems tap when something comes loose, and there it helps most: the finger covers it, and nothing else says that it has rested long enough. `carry` belongs to every view and no control hears when it begins, so here the scene does it, with `.impact`, in iOS and Android programs. A grip, a mouse and keys pick a thing up at once and don't tap.

`control_taps` doesn't reach this one: carrying taps as the system does, and people can switch that off in the settings of the phone. The scene knows no contexts. A hidden property on each view with `carry`, with the value that the context has there, would need a pass over the program, both generators and the scene, and care for a `provide` in the same component. That is much for one tap.

**Only a finger.** The kind of the pointer decides: a mouse, a pen, keys, a screen reader and code never do it.

**Not on pages.** Browsers only have `navigator.vibrate`, a motor that runs for some milliseconds. Google advises against that for touches: ["Given the choice of buzzy haptics or no haptics for touch feedback, choose no haptics"](https://developer.android.com/develop/ui/views/haptics/haptics-principles). `haptics.tap` of a program still does, because there somebody has decided it. As `system.platform()` is known when a page is built, nothing of it is left there: with copies of the controls, a page with a `Switch` or a `PullToRefresh` has not one byte more, one with a `Slider` 10 bytes, and one with a `SwipeRow` 9 (8 and 1 packed). With taps on pages too, a page with a `Switch` would have 612 packed bytes more.

**One switch for all of them** is the context `control_taps` in `std.ui`: `provide control_taps = false` in the `app`, or around some views. A context, because it can hold for a part, needs nothing at the controls themselves, and a test gives it like any other. People have a setting of their own in the phone. `UIFeedbackGenerator` and `performHapticFeedback` follow it, so the program doesn't ask.

In a test a program runs like a page, so `system` has to say something else for the controls to tap: `render Settings() with { haptics, system: Phone() }`, with a `service Phone for system`.

**What it costs.** A page without it doesn't have the function. A native program without it doesn't have it either: only the C function `mos_haptics_tap` leads to the code of the shell, and the linker leaves both out.

**Left out.** Patterns and strengths, as above. A continuous rumble, which belongs to `gamepad`.
