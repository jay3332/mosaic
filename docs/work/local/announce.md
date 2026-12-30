# Saying something without showing it, full screen, and messages at a time

Status: ready
Updated: 2026-12-29 22:05 UTC
Paths: `std/core/services.mos` (`window`, `notifications`), `std/core/test.mos`, `crates/mosaic_shell`, `crates/mosaic_rt`, `crates/mosaic_c`, `crates/mosaic_interp`, `crates/mosaic_preview`, `crates/mosaic_js`, `crates/mosaic_scene/src/access`, `crates/mosaic_bundle` (Android), chapters 15, 19 and 20

Numbers 16, 17 and 5 of [*What is still missing*](../../design/additions.md#what-is-still-missing). `MOS_INTERFACE` is 37 here. This is the plan, and *Done* says what is built.

## What a program writes

```mosaic
export service window {
  /// Has a screen reader say something that isn't on the screen. `false` where no screen reader can be told.
  intrinsic func announce(text: Words, urgent: bool = false) -> bool
  /// Fills the screen with the window, or gives it its place back. Says whether the window is as asked now.
  async intrinsic func set_full_screen(on: bool) -> bool
  /// Keeps the screen on as long as this waits. It only ends when that doesn't work, and says why.
  async intrinsic func keep_awake() -> NotAwake
}

/// Why the screen can't be kept on.
export enum NotAwake {
  /// This system has nothing for it, such as a terminal.
  case unsupported
  /// The system has said no, or does so from now on, such as when the battery is low.
  case refused
}

/// Who shows a message at its time.
export enum Scheduled {
  /// The system, also if the program has ended by then.
  case by_system
  /// The program, so only if it still runs.
  case while_running
  /// Nobody: without permission, or where there are no messages.
  case refused
}

export service notifications {
  async intrinsic func schedule(title: Words, text: Words = "", at: Instant, id: string) -> Scheduled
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
- That it ends at all says that the screen may go dark, and its result says why: `mount { note = match await window.keep_awake() { case unsupported => …; case refused => … } }`. Its documentation has an example that shows a message. While a video plays: `if is_playing { Awake() }`.
- It only counts while the window can be seen. Browsers let go when a page is hidden, and the runtime asks again when it is back.

| | How |
| --- | --- |
| Windows | `SetThreadExecutionState` |
| macOS, iOS | `beginActivityWithOptions`, `idleTimerDisabled` |
| Android | `FLAG_KEEP_SCREEN_ON` |
| Linux | `org.freedesktop.ScreenSaver`, else the portal's `Inhibit`, and only that in a sandbox |
| Pages | `navigator.wakeLock`; without it the call ends |
| Terminal | the call ends |

**`schedule` and `withdraw`**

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

`TestNotifications` gets `scheduled`. A stand-in that a test makes doesn't see the `TestClock` of the same test, and a service can't be given as a value, so it takes the function that waits: `TestNotifications(until: clock.until)`.

## Steps

Each is complete before the next: library, checker, interpreter, pages, C, `mosaic_rt`, shell, tests, specification, guide and skill.

1. `announce`. No new code in the shell.
2. `set_full_screen` and `window.full_screen`. A new cell, so it goes the way of `window.active`, also in the prover.
3. `keep_awake`. New in the shell on all systems.
4. `schedule` and `withdraw`. `mosaic docs` finds it under *plan*, *later*, *reminder* and *alarm* too. New in the shell on Windows, Apple systems and Android.

A program that uses none of this must not get larger. `hello` has the same operations as before.

## Done

All four are written in all layers. *How it was tested* says what of it has run.

**`window.announce`**

- `Scene::say(words, urgent)` is public now. What carrying says goes the same way, and is urgent. `AccessUpdate` has `aside` beside `said`, and `mosaic_tree` in `mosaic/view.h` too.
- For AccessKit there are two elements, one for each kind. The same text again ends with a no-break space every second time, because systems only notice a change. What waits isn't lost when the whole tree is given again, as with another title of the window.
- On pages `sayText` in `env.js` makes an element for each text, so the same text is a new one. Where it stands is chosen when the round is over: in the modal view that has the focus, or else in the page. If that place goes away before the text is in it, it is said again elsewhere.
- `false` in a terminal, in a program for the command line, and in a native program that runs in a page (`mosaic_rt/web`), which has no tree for assistive technology at all.
- `stack` uses it in place of its line of 0px.

**`window.set_full_screen` and `window.full_screen`**

- The cell goes the way of `window.active` through all layers. It changes in a turn of its own before the call gives `true`.
- A window that is asked twice answers both calls. After 3 seconds without the wished state the answer is `false`.
- The prover treats it as unknown, and doesn't replay a state that needs a window which fills the screen.

**`window.keep_awake`**

- `Shell::keep_awake(on)` and `Notice::NotAwake`. The runtime asks for it while a call waits in a window that is visible, and lets go when none does.
- A program that doesn't use it has nothing of its code: the front gets the function only from `mos_window_keep_awake`.
- The runner of native tests counted `window.closing()` as something that ends, so a test with one that waits could have waited for ever. Now neither it nor `keep_awake` counts. Found by reading, not seen.

**`notifications.schedule` and `withdraw`**

- `Shell::plan_notification(name, at, …)` answers `Planned`, `Unplanned` or `Refused`, and `withdraw_planned(name)` works for earlier runs, too.
- After `Unplanned` the program shows it itself: `services/later.rs` in `mosaic_rt`, with a thread in a terminal. It looks at the clock at least once a minute, because a computer sleeps and gets another time.
- On Android the package has a receiver if the app has the permission for notifications. Without it the answer is `while_running`.
- Chrome on Android shows only messages of a service worker, and says so when it is too late. So there it is `refused`, by the name of the browser.

## How it was tested

At 3381e01c3:

- The command is built for Linux with all four. The tests `said.mos`, `full.mos`, `awake.mos` and `later.mos` in `crates/mosaic_interp/tests/library` pass in the interpreter, and so do those of `examples/apps/stack`.
- *Try* 52612496423 (`mosaic_js`, `mosaic_tools`, `mosaic_cli`, `mosaic_mcp`, `mosaic_check`, `mosaic_bind`, `mosaic_lsp`, `mosaic_play`, `mosaic_preview`): everything passed but two tests about the words of `mosaic docs`. Clippy found nothing.
- *Try* 52608143496 (`mosaic_c`, `mosaic_interp`, `mosaic_ir`, `mosaic_bundle`, `mosaic_fuzz`, `mosaic_prove` and more) was cancelled after 60 minutes. `mosaic_interp`, `mosaic_ir` and `mosaic_bundle` passed. In `mosaic_c`, `full.mos` failed with two windows. The test of the examples in `mosaic_prove` didn't end, because of `stack`. `mosaic_rt`, `mosaic_scene` and `mosaic_shell` were compiled, and their tests didn't run.
- The programs in chapters 9, 10 and 14 of the guide pass `docs/guide/check.py`, and the examples for agents pass `skills/check.py`.


Repaired in 81e04cdb9, which no run has compiled yet:

- In C, a function of `window` was about the first window when a service stood between it and its caller: where the program has another `window`, or where nobody waits for the call. `full_each.mos` tests the second; it passes in the interpreter.
- `stack` watches three values and no text any more. With the command from before, `mosaic prove` needs 27 to 29 s for it on a slow machine, 11 s without the announcement, and more than 14 minutes with the first version.
- *Whole* 52671217431 on `local/both-next` (83ba66f4a) passed in all 15 parts, with the page tests of the runtime.

## Not confirmed

The code for Windows, macOS, iOS and Android, with its Java, has never been compiled. `try.yml` can do that for Windows and macOS. Only `shell.yml` does it for phones.

Nobody has tried these on a real system:

- What NVDA, Narrator, VoiceOver, TalkBack and Orca really say, also of two equal texts and beside a modal view.
- Full screen on macOS and Windows, and how long it takes there.
- That the screen really stays on, on any system. On Linux the tests ask services that they play themselves.
- Messages at a time on Windows, macOS, iOS and Android: whether they come when the program has ended, how late, and that `withdraw` takes them back after a new start.

## What it doesn't do

- Sway and other desktops that have only Wayland's own protocol for it give `unsupported` for `keep_awake`.
- In a terminal, `withdraw` takes a message from the screen only on Linux, and with `mosaic run` and `mosaic dev` nowhere. There, on Windows, `schedule` is `refused`, as `show` gives `false`.
- If a message of the program's own can't be shown when its time has come, nobody tells the program.
- `schedule` in a view of another program (`mosaic_rt` as a library) is `refused`.

## Questions

None. Answered: `schedule` is a function of its own beside `show`, and `announce` is in `window`.

## For others

- In a test with several windows on a page, an announcement belongs to the window that was used last. The other runtimes take that of the component that calls.
- `surroundings` in `mosaic_rt/web/mosaic.js` wrote 6 values into an array of 5, which always throws. That came with `can_hover`, so since then no native program can have started in a page. It has 6 now. Found by reading, and not tried in a browser.
