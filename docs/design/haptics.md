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

**What it costs.** A page without it doesn't have the function. A native program without it doesn't have it either: only the C function `mos_haptics_tap` leads to the code of the shell, and the linker leaves both out.

**Left out.** Patterns and strengths, as above. A continuous rumble, which belongs to `gamepad`.
