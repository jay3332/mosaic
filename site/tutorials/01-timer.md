# A timer for concentration

Twenty-five minutes of work, five minutes of rest, and again: many people work well in such rounds. At the end of this tutorial you have a timer for them. It counts down, shows each minute as a mark, can be paused, sends a message when the time is over, and knows how many rounds you did today.

Plan about an hour. It helps if you have read the first part of the guide, above all [State](../../docs/guide/03-state.md), [Values](../../docs/guide/04-values.md) and [Components](../../docs/guide/05-components.md). Everything else is explained here, with a link to the chapter that says more.

## Put the time on the screen

Make a program and start it:

```sh
mosaic new rounds
cd rounds
mosaic run
```

Replace what is in `src/main.mos` with this, and save:

```mosaic
import std.ui.{Base}

const length = 25min

export component App {
  Box(width: .fill, height: .fill, align: .center) { Text(length.clock_text(), font: font.display.numeric) }
}
```

You see `25:00`, large and in the middle of the window.

`25min` is a `Duration`, a length of time, and `clock_text()` writes it the way a clock does. `font.display` is the largest font of the theme. With `.numeric`, all digits are equally wide, so nothing jumps when the time begins to run.

Leave the window open, because it follows each time you save. For other commands, open a second terminal.

## Count the seconds

Now the time should run, and stop when you want it to. For that, the program has to remember two things: how much time is left, and whether the clock is running.

```mosaic
import std.ui.{Button}

const length = 25min

export component App {
  consume clock
  state left = length
  state is_running = false
  computed is_fresh = left == length
  computed next_step = if is_running { "Pause" } else if is_fresh { "Start" } else { "Continue" }

  func start_again() {
    is_running = false
    left = length
  }

  Scroll(width: .fill, height: .fill) {
    Box(fill: true, pad: space.xl, align: .center) {
      Column(width: .fill, max_width: 320px, gap: space.xl, text_align: .center) {
        Text(left.clock_text(), font: font.display.numeric)
        Column(gap: space.sm) {
          Button(
            use Primary,
            use Large,
            icon: if is_running { .pause } else { .play },
            disabled: left == 0s,
            autofocus: true,
            on click => is_running = !is_running,
          ) { next_step }
          Button(use Quiet, use Large, on click => start_again()) { "Start again" }
        }
      }
    }
  }

  watch is_running {
    while is_running && left > 0s {
      await clock.sleep(1s)
      left -= 1s
    }
    is_running = false
  }
}
```

Press "Start", and the seconds go by. Press "Pause", and they stop. "Start again" brings back the 25 minutes.

- `left` and `is_running` are state. Two more things follow from them and are `computed`: whether nothing has run yet, `is_fresh`, and which word stands on the button, `next_step`.
- `consume clock` says that this component uses the clock. Time comes from outside of the program, as files and the network do, and what comes from outside is a [service](../../docs/guide/10-shared-state.md).
- `watch is_running { … }` runs its block each time `is_running` has changed. `while` repeats what is in it as long as the clock is running and (`&&`) time is left.
- `await clock.sleep(1s)` waits for a second. Only this block waits. The rest of the program goes on, so you can press "Pause" in the meantime. [Time and network](../../docs/guide/11-async.md) has more about waiting.
- `autofocus: true` gives the keyboard to this button. Then the space bar starts and pauses, and nobody has to look for the mouse. At `0:00` nothing is left to continue, so `disabled` turns the button off.

`fill: true` makes the `Box` as high as the window, and it keeps the column in its middle. `width: .fill` together with `max_width: 320px` means: as wide as there is room, but never wider than that. So it fits on a phone too. If a window is too low for everything, as on a phone held sideways, the `Scroll` lets you reach the rest.

You don't want to wait for 25 minutes while you try things. Write `const length = 2min` for a while.

## Go by the clock

The timer runs, but it isn't exact. `sleep(1s)` never takes less than a second, but it can take a little more, and this happens 1,500 times. A browser lets a page wait even longer while you look at another one. And if you close your laptop for ten minutes, the program sleeps too, and the timer is ten minutes late.

So don't count seconds. Find out at which moment the time will be over, and then ask the clock how far away that is. Replace the `watch`:

```mos
  watch is_running {
    if !is_running { return }
    let end = clock.now() + left
    while left > 0s {
      await clock.sleep(200ms)
      let remaining = end - clock.now()
      left = max(1s * (remaining / 1s).ceil(), 0s)
    }
    is_running = false
  }
```

- `clock.now()` is a moment. With `+` and a time you get a later one, and `-` says how much time is between two of them.
- We look at the clock five times a second, so that the screen doesn't leave out a second. `remaining / 1s` is a number, and `ceil()` rounds it up. So `left` has a new value only once a second, and only then something is drawn again.
- After a long sleep, `end` can be long ago. `max(…, 0s)` makes 0 of anything below.
- The loop doesn't ask any more whether the clock is running. When `is_running` changes, `watch` stops its last run before it begins a new one. After "Pause", the new run goes back right away. After "Continue", it calculates a new `end` from what is left.

`end` isn't state. Only this one run needs it, and nothing on the screen shows it. One thing isn't exact: `left` has whole seconds, so after a pause the second that had begun starts again.

## Let a test do the waiting

Does it work after a pause? To find out by hand, you would have to sit in front of it with a second clock. A test can do that for you. It counts on 25 minutes, so set `length` to `25min` again, and write this at the end of the file:

```mos
test "stands still while it is paused" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "Start").click()
  clock.advance(10min)
  expect view.text.contains("15:00")
  view.find(.button, "Pause").click()
  clock.advance(1h)
  expect view.text.contains("15:00")
  view.find(.button, "Continue").click()
  clock.advance(1min)
  expect view.text.contains("14:00")
}
```

```sh
mosaic test
```

- `render App()` shows the component on a screen that nobody sees. `find` looks for a button by its name, and `expect` says what must be true.
- `TestClock` is a clock that stands still until you move it. `with { clock }` gives it to the component in place of the real one. It needs an `import`: write the name, and the editor or `mosaic fix` puts `import std.test.{TestClock}` at the top. It is the same for every new name of the library in the next steps.
- `clock.advance(10min)` lets ten minutes pass with everything that happens in them, but you don't wait for them.

This works because the program can get the time only from the service `clock`. There is more in [Tests](../../docs/guide/14-tests.md).

## Give each minute a mark

A number has to be read. A picture is understood from the corner of the eye, while you go on working. So we make a mark for each minute. While a minute runs, its mark sinks, and afterwards it stays low.

This is a component of its own. Write it between `App` and the test:

```mos
/// A mark for each minute. The one that is running sinks slowly, and those that are over stay low.
component Minutes {
  property left: Duration
  property total: Duration

  // Hidden from screen readers, because the time says the same.
  Row(height: 32px, gap: space.xs, align: .end, hidden: true) {
    for minute in 0..<(total / 1min).round() {
      let part = (left / 1min - float(minute)).clamp(0.0, 1.0)
      Box(
        fill: true,
        height: 8px + 24px * part,
        radius: radius.xs,
        background: if part > 0.0 { color.accent } else { color.line },
        animate: motion.settle,
      )
    }
  }
}
```

`App` shows it between the time and the buttons:

```mos
        Text(left.clock_text(), font: font.display.numeric)
        Minutes(left: left, total: length)
        Column(gap: space.sm) {
```

You see 25 blue marks that are together as wide as the buttons. The last one sinks first.

- The marks have the numbers 0 to 24. `part` says how much of each minute is left, from 0 to 1. At 24:30, for example, `left / 1min` is 24.5. For mark 24 that leaves 0.5, so it has sunk halfway. For mark 3 it leaves 21.5, and `clamp` makes 1 of it: this minute is still whole.
- `fill: true` on every mark shares out the width equally, and `align: .end` puts them on the same ground. The height of the row is fixed, so what is below stays where it is.

`animate: motion.settle` makes the changes soft. When you press "Start again", the marks don't jump up, they rise. For people who have turned off motion on their device, they are up at once. [Motion](../../docs/guide/13-motion.md) has more.

If you like a ring better, the chapter about [drawing](../../docs/guide/16-drawing.md#paint-something) has one. It takes a part, here `1x * (left / length)`, and two colors.

## Let a rest follow

After the work comes a rest. It has another name and another length, and everything else is the same. Work or rest is a choice between two cases, so it is an `enum`. `App` remembers in which phase it is, and the constant `length` goes away. This is the whole program now:

```mosaic
import std.test.{TestClock}
import std.ui.{Button, Heading}

/// What the time is for.
enum Phase {
  case work
  case rest

  computed title: string = match self {
    case work => "Work"
    case rest => "Rest"
  }
  computed length: Duration = match self {
    case work => 25min
    case rest => 5min
  }
}

/// The timer.
export component App {
  consume clock
  state phase: Phase = .work
  state left = phase.length
  state is_running = false
  computed is_fresh = left == phase.length
  computed next_step = if is_running { "Pause" } else if is_fresh { "Start" } else { "Continue" }

  /// Puts the time of a phase on the clock, which then stands still.
  func begin(next: Phase) {
    phase = next
    left = next.length
    is_running = false
  }

  /// What happens when the time is over.
  func finish() {
    match phase {
      case work => begin(.rest)
      case rest => begin(.work)
    }
  }

  Scroll(width: .fill, height: .fill) {
    Box(fill: true, pad: space.xl, align: .center) {
      Column(width: .fill, max_width: 320px, gap: space.xl, text_align: .center) {
        Column {
          Heading(phase.title, level: 1, live: .polite)
          Text(left.clock_text(), font: font.display.numeric)
        }
        Minutes(left: left, total: phase.length)
        Column(gap: space.sm) {
          Button(
            use Primary,
            use Large,
            icon: if is_running { .pause } else { .play },
            autofocus: true,
            on click => is_running = !is_running,
          ) { next_step }
          Button(use Quiet, use Large, on click => begin(.work)) {
            if phase is .work { "Start again" } else { "Skip the rest" }
          }
        }
      }
    }
  }

  watch is_running {
    if !is_running { return }
    let end = clock.now() + left
    while left > 0s {
      await clock.sleep(200ms)
      let remaining = end - clock.now()
      left = max(1s * (remaining / 1s).ceil(), 0s)
    }
    finish()
  }
}

/// A mark for each minute. The one that is running sinks slowly, and those that are over stay low.
component Minutes {
  property left: Duration
  property total: Duration

  // Hidden from screen readers, because the time says the same.
  Row(height: 32px, gap: space.xs, align: .end, hidden: true) {
    for minute in 0..<(total / 1min).round() {
      let part = (left / 1min - float(minute)).clamp(0.0, 1.0)
      Box(
        fill: true,
        height: 8px + 24px * part,
        radius: radius.xs,
        background: if part > 0.0 { color.accent } else { color.line },
        animate: motion.settle,
      )
    }
  }
}

test "stands still while it is paused" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "Start").click()
  clock.advance(10min)
  expect view.text.contains("15:00")
  view.find(.button, "Pause").click()
  clock.advance(1h)
  expect view.text.contains("15:00")
  view.find(.button, "Continue").click()
  clock.advance(1min)
  expect view.text.contains("14:00")
}

test "work and rest take turns" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "Start").click()
  clock.advance(25min)
  expect view.has(.heading, "Rest")
  view.find(.button, "Start").click()
  clock.advance(5min)
  expect view.has(.heading, "Work")
}
```

You see "Work" above the time. When the time is over, there is "Rest", with `5:00` and five wide marks.

- Two functions change the phase. `begin` takes the place of `start_again`, and the `watch` calls `finish` when its loop is over.
- The next phase doesn't start by itself. Maybe you want to finish a sentence first, and a rest that runs while you still write isn't one.
- `phase is .work` asks which case it is. The second button has two names, but in both phases it puts work on the clock.
- The first button is never turned off any more, because after one phase comes another. That helps people without a mouse: a button that is turned off loses the keyboard.
- `live: .polite` has the title read aloud when it changes. The time doesn't have it, because nobody wants to hear a number every second.
- If you add a phase one day, `mosaic check` shows you each `match` that has no answer for it.

To see the change without waiting, write `1min` for the work. Then the tests fail, until `25min` is there again.

Look at the second test. It asks for the heading "Rest", and not for the text `5:00`. That would be a bad question, because `25:00` contains it too.

## Say when it is over

While you work, you look at another window. So the timer has to call you. For that there is the service `notifications`, which shows a message of the system. Change the first line of `App`, and give it one more state and one more function:

```mos
  consume clock, notifications
```

```mos
  state can_notify = true
```

```mos
  /// Shows a message of the system, and notes whether that was possible.
  async func tell(title: string, text: string) { can_notify = await notifications.show(title, text) }
```

`finish` calls it:

```mos
    match phase {
      case work {
        tell("Time for a rest", "Stand up, and look at something far away.")
        begin(.rest)
      }
      case rest {
        tell("The rest is over", "The next round starts when you are ready.")
        begin(.work)
      }
    }
```

`tell` is `async`, because the answer can take a while: the system may first ask you whether this program is allowed to send messages. `finish` isn't `async`, so it starts `tell` and goes on with `begin` at once. If it waited, the timer would stand at `0:00` until you have answered.

The answer is `false` if no message could be shown. Then the program has to say so, or you wait for a call that never comes. Put this below the `Column` with the buttons:

```mos
        if !can_notify {
          Callout(
            title: "No message could be shown",
            text: "Allow notifications for this program, or keep its window in sight.",
            tone: .warning,
            text_align: .start,
            enter: .expand,
          )
        }
```

With `enter: .expand`, the others make room for the note bit by bit.

In a test, `notifications` shows nothing and answers `false`. To try both answers, and to see what would have been shown, put a service of your own in its place, at the end of the file. `for notifications` says what it stands in for, and `show` has the same parameters as the real one:

```mos
/// Remembers the titles of messages instead of showing them.
service FakeNotifications for notifications {
  property allowed: bool = true
  state titles: List<string> = []

  async func show(title: string, text: string = "", to: string = "") -> bool {
    titles.push(title)
    return allowed
  }
}

test "tells when the time is over" {
  let clock = TestClock()
  let notifications = FakeNotifications()
  let view = render App() with { clock, notifications }
  view.find(.button, "Start").click()
  clock.advance(25min)
  expect notifications.titles == ["Time for a rest"]
  expect !view.text.contains("No message could be shown")
}

test "says when it can't tell" {
  let clock = TestClock()
  let view = render App() with { clock, notifications: FakeNotifications(allowed: false) }
  view.find(.button, "Start").click()
  clock.advance(25min)
  expect view.text.contains("No message could be shown")
}
```

The second test tries what you rarely see yourself.

Two limits remain. A phone stops programs that aren't on the screen, and a browser lets pages in the background wait. When you come back to the timer, its time is right, but the message can come late. And some browsers ask for permission only right after a press. There the first message gets lost, and you see the note.

## Count the rounds of today

How many rounds did you do today? This number has to live longer than the window, because you may close the program in between. So it doesn't belong to `App`, but to a [service](../../docs/guide/10-shared-state.md) of its own. Put this above `App`:

```mos
/// The rounds of work on one day.
struct Day {
  date: Date
  rounds: int = 0
}

/// The date at this moment, in local time.
func today() -> Date needs { clock } {
  let now = clock.now()
  return Date.at(now, offset: clock.utc_offset(now))
}

/// What was done today, kept on this device until tomorrow.
service diary {
  consume clock, storage
  state day = json.decode<Day>(storage.get("day") ?? "").or(Day(date: today()))

  func add_round() {
    turn_page()
    day.rounds += 1
  }

  /// Begins a new day if the old one is over.
  func turn_page() {
    if day.date != today() { day = Day(date: today()) }
  }

  watch day { storage.set("day", json.encode(day)) }

  mount {
    while true {
      turn_page()
      await clock.sleep(1min)
    }
  }
}
```

- `storage` keeps texts on this device, also when the program has ended. `json.encode` makes a text of the day, and `json.decode` a day of the text. If there is none yet, `.or(…)` begins a new one.
- `watch day` keeps every change, no matter where it comes from.
- `mount` runs once, when the service is needed for the first time. Its loop looks at the calendar every minute. Without it, a timer that stays open overnight would still show the rounds of yesterday.
- `today` is a function outside of a component. `needs { clock }` says that it asks the clock.

Add `diary` to the `consume` of `App`. In `finish`, write `diary.add_round()` before the first `tell`. Between the buttons and the note comes one more text:

```mos
        Text(
          match diary.day.rounds {
            case 0 => "No rounds yet today"
            case 1 => "1 round today"
            case n => "$n rounds today"
          },
          color: color.text_muted,
        )
```

`case n` takes every other number and calls it `n`.

Who stays up until midnight to see whether the counting begins again? One more test does:

```mos
test "the next day begins without rounds" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "Start").click()
  clock.advance(25min)
  expect view.text.contains("1 round today")
  clock.advance(24h)
  expect view.text.contains("No rounds yet today")
}
```

## Give it colors and a window

The timer is blue, because nobody has said anything else. It should be warm while you work and green while you rest, so that you see at once which it is. This is the finished program. New are the themes and the `app` at the top, the theme and the background of the `Scroll`, and `font.time`.

```toml mosaic.toml
name = "rounds"
version = "0.1.0"
edition = "2027"
```

```mosaic src/main.mos
//! A timer for concentration: 25 minutes of work, then 5 minutes of rest.

import std.json
import std.test.{TestClock}
import std.time.{Date}
import std.ui.{Base, Button, Callout, Heading}

/// Warm colors, for work.
theme Ember: Base {
  look {
    hue = 50.0
    accent_hue = 35.0
    tint = 1.6
    roundness = 1.4
    title_font = "system_rounded"
  }
  font { time: Font = Font(look.title_font, size: 80px, line: 88px, weight: 600, tabular: true) }
}

/// The same in green, for the rest.
theme Meadow: Ember {
  look {
    hue = 150.0
    accent_hue = 155.0
  }
}

/// `Meadow` for people who like it dark.
theme MeadowDark: Meadow {
  look { dark = true }
}

app Rounds {
  id = "com.example.rounds"
  title = "Rounds"
  theme = Ember
  window Main(title: "Rounds", width: 420px, height: 560px, min_width: 320px) { App() }
}

/// What the time is for.
enum Phase {
  case work
  case rest

  computed title: string = match self {
    case work => "Work"
    case rest => "Rest"
  }
  computed length: Duration = match self {
    case work => 25min
    case rest => 5min
  }
}

/// The rounds of work on one day.
struct Day {
  date: Date
  rounds: int = 0
}

/// The date at this moment, in local time.
func today() -> Date needs { clock } {
  let now = clock.now()
  return Date.at(now, offset: clock.utc_offset(now))
}

/// What was done today, kept on this device until tomorrow.
service diary {
  consume clock, storage
  state day = json.decode<Day>(storage.get("day") ?? "").or(Day(date: today()))

  func add_round() {
    turn_page()
    day.rounds += 1
  }

  /// Begins a new day if the old one is over.
  func turn_page() {
    if day.date != today() { day = Day(date: today()) }
  }

  watch day { storage.set("day", json.encode(day)) }

  mount {
    while true {
      turn_page()
      await clock.sleep(1min)
    }
  }
}

/// The timer.
export component App {
  consume clock, diary, notifications
  state phase: Phase = .work
  state left = phase.length
  state is_running = false
  state can_notify = true
  computed is_fresh = left == phase.length
  computed next_step = if is_running { "Pause" } else if is_fresh { "Start" } else { "Continue" }

  /// Puts the time of a phase on the clock, which then stands still.
  func begin(next: Phase) {
    phase = next
    left = next.length
    is_running = false
  }

  /// What happens when the time is over.
  func finish() {
    match phase {
      case work {
        diary.add_round()
        tell("Time for a rest", "Stand up, and look at something far away.")
        begin(.rest)
      }
      case rest {
        tell("The rest is over", "The next round starts when you are ready.")
        begin(.work)
      }
    }
  }

  /// Shows a message of the system, and notes whether that was possible.
  async func tell(title: string, text: string) { can_notify = await notifications.show(title, text) }

  Scroll(
    theme: if phase is .work { none } else if dark { MeadowDark } else { Meadow },
    width: .fill,
    height: .fill,
    background: color.surface,
  ) {
    Box(fill: true, pad: space.xl, align: .center) {
      Column(width: .fill, max_width: 320px, gap: space.xl, text_align: .center) {
        Column {
          Heading(phase.title, level: 1, live: .polite)
          Text(left.clock_text(), font: font.time)
        }
        Minutes(left: left, total: phase.length)
        Column(gap: space.sm) {
          Button(
            use Primary,
            use Large,
            icon: if is_running { .pause } else { .play },
            autofocus: true,
            on click => is_running = !is_running,
          ) { next_step }
          Button(use Quiet, use Large, on click => begin(.work)) {
            if phase is .work { "Start again" } else { "Skip the rest" }
          }
        }
        Text(
          match diary.day.rounds {
            case 0 => "No rounds yet today"
            case 1 => "1 round today"
            case n => "$n rounds today"
          },
          color: color.text_muted,
        )
        if !can_notify {
          Callout(
            title: "No message could be shown",
            text: "Allow notifications for this program, or keep its window in sight.",
            tone: .warning,
            text_align: .start,
            enter: .expand,
          )
        }
      }
    }
  }

  watch is_running {
    if !is_running { return }
    let end = clock.now() + left
    while left > 0s {
      await clock.sleep(200ms)
      let remaining = end - clock.now()
      left = max(1s * (remaining / 1s).ceil(), 0s)
    }
    finish()
  }
}

/// A mark for each minute. The one that is running sinks slowly, and those that are over stay low.
component Minutes {
  property left: Duration
  property total: Duration

  // Hidden from screen readers, because the time says the same.
  Row(height: 32px, gap: space.xs, align: .end, hidden: true) {
    for minute in 0..<(total / 1min).round() {
      let part = (left / 1min - float(minute)).clamp(0.0, 1.0)
      Box(
        fill: true,
        height: 8px + 24px * part,
        radius: radius.xs,
        background: if part > 0.0 { color.accent } else { color.line },
        animate: motion.settle,
      )
    }
  }
}

test "stands still while it is paused" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "Start").click()
  clock.advance(10min)
  expect view.text.contains("15:00")
  view.find(.button, "Pause").click()
  clock.advance(1h)
  expect view.text.contains("15:00")
  view.find(.button, "Continue").click()
  clock.advance(1min)
  expect view.text.contains("14:00")
}

test "work and rest take turns" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "Start").click()
  clock.advance(25min)
  expect view.has(.heading, "Rest")
  view.find(.button, "Start").click()
  clock.advance(5min)
  expect view.has(.heading, "Work")
}

/// Remembers the titles of messages instead of showing them.
service FakeNotifications for notifications {
  property allowed: bool = true
  state titles: List<string> = []

  async func show(title: string, text: string = "", to: string = "") -> bool {
    titles.push(title)
    return allowed
  }
}

test "tells when the time is over" {
  let clock = TestClock()
  let notifications = FakeNotifications()
  let view = render App() with { clock, notifications }
  view.find(.button, "Start").click()
  clock.advance(25min)
  expect notifications.titles == ["Time for a rest"]
  expect !view.text.contains("No message could be shown")
}

test "says when it can't tell" {
  let clock = TestClock()
  let view = render App() with { clock, notifications: FakeNotifications(allowed: false) }
  view.find(.button, "Start").click()
  clock.advance(25min)
  expect view.text.contains("No message could be shown")
}

test "the next day begins without rounds" {
  let clock = TestClock()
  let view = render App() with { clock }
  view.find(.button, "Start").click()
  clock.advance(25min)
  expect view.text.contains("1 round today")
  clock.advance(24h)
  expect view.text.contains("No rounds yet today")
}
```

- A [theme](../../docs/guide/08-look.md) needs a few settings. `Ember` has the hues of a fire, and `font.time` is a font that we have added for the large digits. `Meadow: Ember` takes all of that and changes only the hues.
- `theme:` on a view holds for the view and everything inside of it, and `none` leaves the theme as it is. In the rest, the button and the marks turn green together, because they ask for `color.accent` and never for a certain color. `theme:` alone doesn't paint a ground, so the `Scroll` asks for `color.surface`.
- Mosaic makes the dark form of the app's own theme by itself. `Meadow` is one that we choose, so we choose its dark form too. `dark` is true for people who have set their device to dark.
- `app` gives the program its name, its theme and its window. `mosaic.toml` stays as `mosaic new` has made it.

Run `mosaic test` once more. More than a day goes by in it, and you wait for none of it.

## Go on

- **The time in the title of the window.** Then you see it in the tab of your browser while you read another page. A component says it with `page(title: …)`, and it follows the state like everything else. See [Screens](../../docs/guide/12-screens.md).
- **A long rest.** After every fourth round, the rest should take 15 minutes. `diary.day.rounds % 4` says when that is. Add a third case to `Phase`, and let `mosaic check` lead you to the places that have to know it. See [Values](../../docs/guide/04-values.md#things-of-your-own).
- **What the rounds were for.** Add a `TextField` for what you want to do next. In `Day`, keep a list with this text and the time instead of a number. Below the timer you then read your day. See [Lists](../../docs/guide/06-lists.md) and [Input](../../docs/guide/09-input.md).
