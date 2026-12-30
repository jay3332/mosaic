# What a program asks the system for

**This is designed, and not built**, except for [what comes before a window closes](#before-a-window-closes) and the setting [`text_scale`](#the-color-and-the-text-size-of-the-user). What the shells can do for it is there on all systems: [`desktops-2`](../work/local/desktops-2.md).

**One rule.** A program asks by using something: a name, a handler or a setting. The compiler sees that, and only then is anything listened to, connected or asked. There is no permission to declare, and a program that uses none of this pays nothing.

## A program

```mosaic
service timer {
  consume notifications
  async func over(name: string) {
    match await notifications.ask("$name is over", id: name, buttons: ["Again"], to: "/timers") {
      case button(_) => start(name)
      case opened, closed, refused => {}
    }
  }
  …
}

app Timers {
  theme = Base
  accent = system.accent ?? #3a6ff7
  text_scale = system.text_scale
  window Main { Router() }
  on sleep { storage.set("at", "${clock.now().ms}") }
  on wake { timer.catch_up() }
  on leave { files.write("timers.json", json.encode(timer.all)) }
}
```

## The color and the text size of the user

| | |
| --- | --- |
| `system.accent: Color?` | The color that the user has chosen for the system. `none` where there is none, such as on pages, and until it is known |
| `system.text_scale: float` | How much larger the user wants text: 1 is the usual size |

Both are cells like `dark`, so all code may read them, and what depends on them follows when the user changes them.

**Two new settings of an `app`** use them: `accent` and `text_scale`. Unlike the others they may read `system`, and nothing else that isn't constant.

- `accent` takes the place of `color.accent` in all themes of the program, and `color.on_accent`, `accent_soft` and what else is made from it follow. A color that can't be read on the background of the theme is made lighter or darker until it can.
- `text_scale` multiplies `font.*` and the sizes of controls. It is kept between 1 and 2: a proof about texts that fit takes any value in this range, so what is proved holds for everybody.

**Not by itself.** [`additions.md`](additions.md#what-is-still-missing) had `font.*` follow the text size in every program. Now a program says so in one line, and `mosaic new` writes that line. In a page nothing changes: there the text size of the browser counts already.

**`text_scale` is built, in a smaller form:**

- It takes exactly `system.text_scale`. A program can't read `system.text_scale` anywhere else yet, and can't calculate with it here, since nobody has asked for more.
- There are six steps, 1, 1.15, 1.3, 1.5, 1.75 and 2, and a program takes the nearest one. A native program has the values of its themes worked out once for each, so that nothing is calculated while it runs and other tokens that are made from fonts follow. `mosaic prove` tries each step, which is all that there is.
- iPhones and iPads, Android and the desktops give their size. macOS has none for all programs, terminals and chips neither.

## Sleep, and the end

| In an `app` | Runs |
| --- | --- |
| `on sleep { … }` | Before the computer sleeps. On phones, when the program goes to the background |
| `on wake { … }` | After it. Timers have not run meanwhile, `clock.now()` tells how long it was |
| `on leave { … }` | Before the program ends because the user logs out, switches off, closes the last window or quits it |

They follow the rules of [`on stop`](../../spec/src/chapters/14-execution.typ), with one difference: the program is well, so states that they change are shown, and `watch` follows.

- They aren't `async`, because a system waits only 2 to 30 seconds. What they start with `files` is finished before the system goes on. Anything else they start goes on after waking, or not at all.
- `on leave` may not run: a phone ends programs in the background without a word, and a browser does so with pages. So whoever wants to lose nothing saves in `on sleep`, too. The warning `app.leave_alone` says that if the targets have phones or pages and only `on leave` is there.
- Nothing can keep the system awake or stop a logout. `UnsavedChanges` asks before a window closes.

## Before a window closes

**This is built.** Two functions that wait. While something waits in one of them, the window or the page stays, and what waits hears that somebody wanted to leave:

| | |
| --- | --- |
| `await window.closing()` | Ends when somebody wants to close the window of the component that calls |
| `await router.leaving() -> Leaving` | Ends when somebody wants to go to another page, with the `path` |
| `window.close()` | Closes. What waits in this window isn't asked |
| `router.leave(way)` | Goes there. Nobody is asked |

```mosaic
component Holder {
  consume router, window
  state asks = false
  state way: Leaving? = none
  mount { while true { await window.closing(); way = none; asks = true } }
  mount { while true { way = await router.leaving(); asks = true } }
  if asks {
    Dialog(title: "Discard the changes?", on close => asks = false) {
      Button(on click => if let to = way { router.leave(to) } else { window.close() }) { "Discard" }
    }
  }
}
```

A form writes `if changed { Holder() }`, and that is all: nothing has to be switched off again.

The library has this with its question: `UnsavedChanges(when: changed, on save => save())`.

**Why no `window.holds(true)`.** A switch is one for the whole program, so two forms switch it off for each other, and a component that is removed leaves it on. A call that waits belongs to its instance: it ends with it, and as many can wait as there are. The question also has an owner, the code behind the `await`. And a program that never waits pays nothing in the shell or on a page, where a listener for `beforeunload` alone makes going back slower.

**On each platform**

| | What happens while something waits |
| --- | --- |
| Windows of a desktop, and the window of the interpreter | The button of the window, its key and "Close" of the system are told to the program, and the window stays |
| Terminal | The same for Ctrl+C |
| Pages | The browser asks in its own words, since it allows nothing else. The program hears nothing, and the call goes on waiting. When the program calls `window.close()`, the browser doesn't ask |
| Phones | Nobody can stop a closing, so the call waits forever. Only the back key of Android is asked for. Keep a draft in `storage` |
| A library in another program | The other program owns the window, so it decides |
| Log out, switch off, a failure of the program | Isn't held |

**Several windows.** A window asks only what waits in it. If the program ends with it, because it is the first one or the last one, what waits in the others is asked, too. Then `window.close()` also asks these: it answers only for its own window. A question may appear in a window behind others, which isn't brought to the front yet.

**The router** is the same everywhere, since it is written in Mosaic. What a browser has done already when the user presses "back" is taken back with `history.go`, and carried out again by `leave`. A change behind the `?` or the `#` isn't another page. Whether something holds is looked at when the turn of the wish is over. So a handler may save, set `changed = false` and call `push`, in this order or another.

**In tests**, `view.close()` is somebody who closes the window: `false` if something wanted to ask. The view stays, so that the test can look at the question.

## Messages with an answer

```mosaic
export enum Answer { case opened, case button(int), case closed, case refused }

service notifications {
  async func show(title: Words, text: Words = "") -> bool
  async func ask(title: Words, text: Words = "", id: string = "", buttons: List<Words> = [], to: string = "") -> Answer
  func withdraw(id: string)
}
```

- `show` stays as it is. `ask` waits for what becomes of the message: somebody has opened it, has pressed a button (counted from 0), or it is gone. `refused` comes without permission, or where there are no messages.
- A second `ask` with the same `id` takes the place of the first one, which is answered with `closed`. If the task that waits is cancelled, the message is withdrawn.
- `to` is a route. If the program has ended when somebody opens the message, it starts there. A task can't wait that long, so `to` is all that is left of it.
- At most three buttons: more are never shown anywhere. With a list of known length that is an error, `notification.buttons`.
- Where a system has no buttons (a program in a terminal, macOS outside of a bundle), the message is shown without them.

## Several forms on the clipboard

```mosaic
export enum Clip { case text(string), case html(string), case picture(Bytes), case files(List<string>), case other(type: string, data: Bytes) }

service clipboard {
  async func read_text() -> string?
  func write_text(text: string)
  func write(forms: List<Clip>)
  async func forms() -> Set<ClipKind>
  async func read(kind: ClipKind) -> Clip?
}
```

- `write` offers the same thing in several forms, the best one first: a table as `.html` and as `.text`. If two have the same form, the first one counts.
- `forms` asks nobody and shows nothing. `read` may make the system ask the user, so it belongs into a handler, not into `mount`.
- `.html` that was read is a text of somebody else. Nothing in the library shows it as HTML.
- **Left out:** forms that are made only when somebody pastes them. The shells can do it, but code would run at a time that no turn has, and on iOS they are made at once anyway. It can come when a program needs it.

## What is selected, and the middle button

Linux only. The setting `middle_button = true` of an `app` lets its texts and fields take part: what is selected can be pasted with the middle button, here and in other programs. Without the setting nothing is offered and nothing is read, so a password that was selected stays where it is. A field that hides what is typed never takes part.

## What it costs

| | If it isn't used | If it is |
| --- | --- | --- |
| Accent, text size | nothing: the shells know both already | one cell each |
| Sleep, the end | no connection, no wait | a connection to the system's bus on Linux |
| Messages | the code isn't linked | one thread on Windows, from the first message on |
| Clipboard | text alone goes through the same code | nothing until it is used |
| Middle button | the protocol isn't bound | a request for each selection |

A test keeps this so: `hello` has the same operations and calls none of these functions of the shell (`nothing_happens_when_nobody_asks` is there for the shell already).

## Messages of the compiler

| Code | When |
| --- | --- |
| `app.setting` | `accent` or `text_scale` reads something else than `system`. There already, for other settings |
| `event.unknown` | An `on` in an `app` for something else. The list has the three new ones now |
| `app.leave_alone` | A warning: `on leave` without `on sleep`, for phones or pages. The fix writes `on sleep` with the same block |
| `notification.buttons` | More than three buttons |

## Who builds what

1. **`system.accent`, `system.text_scale` and the two settings** (medium): `mosaic_check`, the themes in `mosaic_ir`, the interpreter; then pages, where `accent` is `none` and `text_scale` is 1; then native programs. First, because every program of the library gains from it.
2. **`on sleep`, `on wake`, `on leave`** (small): beside `on stop` everywhere. Pages have `visibilitychange` and `pagehide`.
3. **`notifications.ask` and `withdraw`** (medium): pages can do it only with a service worker, so there it is `refused` until one is there.
4. **`clipboard.write`, `forms`, `read`** (small): pages have `ClipboardItem`.
5. **`middle_button`** (small): the shell and the fields.

Each step needs a number of `MOS_INTERFACE` for native programs, except for the last one.

## Questions

1. Is it right that `text_scale` is a line in each program, which `mosaic new` writes, and not what every program does by itself? I propose it because of the rule that nothing happens without being asked for. It means that older programs stay small for people who need large text, until somebody adds the line.
