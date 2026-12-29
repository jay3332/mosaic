# Saying something without showing it, full screen, and messages at a time

Status: working
Updated: 2026-12-29 07:00 UTC
Paths: `std/core/services.mos` (`window`, `notifications`), `std/core/test.mos`, `crates/mosaic_shell`, `crates/mosaic_rt`, `crates/mosaic_c`, `crates/mosaic_interp`, `crates/mosaic_preview`, `crates/mosaic_js`, `crates/mosaic_scene/src/access`, `crates/mosaic_bundle` (Android), chapters 15, 19 and 20

Numbers 16, 17 and 5 of [*What is still missing*](../../design/additions.md#what-is-still-missing). `MOS_INTERFACE` is 37 here. **Nothing is built yet: this is the plan.**

## What a program writes

```mosaic
export service window {
  /// Has a screen reader say something that isn't on the screen. `false` where no screen reader can be told.
  intrinsic func announce(text: Words, urgent: bool = false) -> bool
  /// Fills the screen with the window, or gives it its place back. Says whether the window is as asked now.
  async intrinsic func set_full_screen(on: bool) -> bool
  /// Keeps the screen on as long as this waits. It only ends when the system refuses.
  async intrinsic func keep_awake()
}

/// Who shows a message at its time.
export enum Planned {
  /// The system, also if the program has ended by then.
  case by_system
  /// The program, so only if it still runs.
  case while_running
  /// Nobody: without permission, or where there are no messages.
  case refused
}

export service notifications {
  async intrinsic func plan(title: Words, text: Words = "", at: Instant, id: string) -> Planned
  intrinsic func withdraw(id: string)
}
```

`window.full_screen` is a cell beside `window.visible` and `window.active`.

**`announce`**

- Polite by default: it is said when the screen reader has finished. Urgent interrupts.
- The scene has a queue already, which carrying with keys uses (`Scene::say`). It gets a second kind. Several polite texts of one turn are all said, of urgent ones only the last.
- The same text twice is said twice. Live regions only notice changes, so the runtimes have to see to that. It has to be tried with AccessKit.
- Pages have `announce` in `env.js` for `live` views, with an element for each kind. It says nothing while a page opens, and that has to be different for this function.
- It isn't known whether somebody listens: pages must not know it. So `true` means that the text was handed on.
- A terminal has no way to tell a screen reader anything, so it is `false` there, and the program can show the text.
- In tests, `view.announced` has these texts too, polite and urgent, in order.

**`set_full_screen` and `window.full_screen`**

- The shell has `set_fullscreen` and says in `WindowState` what holds. The answer waits for that state for at most 3 seconds, because a window manager may ignore the wish without a word, and macOS takes its time to get there.
- The user can leave full screen without the program, so what a view shows must come from the cell and not from the answer.
- Pages: `requestFullscreen` of the document, only right after a press; `false` otherwise, with a line for developers as for `notifications.ask`. iPhones have it for videos only, so `false`.
- A terminal, and a library in another program: `false`.

**`keep_awake`**

- A call that waits, as `window.closing()` is one, and for the same reason: it belongs to its instance, ends with it, and as many can wait as there are. The screen may sleep again when the last one is gone.
- It never gives a value. That it ends at all says that the system can't do it or doesn't any more: `mount { await window.keep_awake(); warns = true }`. While a video plays: `if is_playing { Awake() }`.
- It only counts while the window can be seen. Browsers let go when a page is hidden, and the runtime asks again when it is back.

| | How |
| --- | --- |
| Windows | `SetThreadExecutionState` |
| macOS, iOS | `beginActivityWithOptions`, `idleTimerDisabled` |
| Android | `FLAG_KEEP_SCREEN_ON` |
| Linux | the portal's `Inhibit`, else `org.freedesktop.ScreenSaver` |
| Pages | `navigator.wakeLock`; without it the call ends |
| Terminal | the call ends |

**`plan` and `withdraw`**

- A function of its own and not `show(at: …)`: the answer has three cases, and `show` has a `bool`. The program has to know whether a timer still rings after it has ended.
- The answer comes at once, and doesn't wait for the time. The same `id` takes the place of what was planned with it. A time that has passed shows it now.
- `withdraw(id)` takes back what is planned, and what is on the screen already. An `id` that nobody knows does nothing. It also works after a new start of the program, where the system has the message.
- `show` stays as it is. `ask` with buttons and answers is step 3 of [the design](../../design/asks-the-system.md#messages-with-an-answer), and not in this task. Its name is taken by the question for permission, so it needs another one.

| | Who shows it |
| --- | --- |
| iOS, macOS in a bundle | the system: `UNTimeIntervalNotificationTrigger` |
| Windows | the system: `ScheduledToastNotification` |
| Android | the system: `AlarmManager`, with a receiver in the manifest that `mosaic_bundle` writes. A few minutes late when the phone sleeps, since exact alarms need a permission of their own. A phone that starts again forgets them |
| Linux, macOS outside of a bundle, a terminal | the program, while it runs |
| Pages | the page, while it is open |

`TestNotifications` gets `planned` and shows a message when `TestClock` has come to its time.

## Steps

Each is complete before the next: library, checker, interpreter, pages, C, `mosaic_rt`, shell, tests, specification, guide and skill.

1. `announce`. No new code in the shell.
2. `set_full_screen` and `window.full_screen`. A new cell, so it goes the way of `window.active`, also in the prover.
3. `keep_awake`. New in the shell on all systems.
4. `plan` and `withdraw`. New in the shell on Windows, Apple systems and Android.

A program that uses none of this must not get larger. `hello` has the same operations as before.

## Questions

1. Is `plan` with three answers right, in place of `at:` on `show`?
2. `announce` is in `window` because native systems tell a screen reader about a window. A service gets the first window, as for `close`. Is that right, or should it be a service of its own?

## For others

Nothing yet.
