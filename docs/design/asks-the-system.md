# What a program asks the system for

**This is designed, and not built**, except for [what comes before a window closes](#before-a-window-closes) and the setting [`text_scale`](#the-color-and-the-text-size-of-the-user). [Addresses and files](#addresses-and-files-that-the-system-opens) and [messages with an answer](#messages-with-an-answer) are being built. What the shells can do for it is there on all systems: [`desktops-2`](../work/local/desktops-2.md).

**One rule.** A program asks by using something: a name, a handler or a setting. The compiler sees that, and only then is anything listened to, connected or asked. There is no permission to declare, and a program that uses none of this pays nothing. The one exception is the [size of text](#the-color-and-the-text-size-of-the-user), which every program follows.

## A program

```mosaic
service timer {
  consume notifications
  async func over(name: string) {
    match await notifications.ask("$name is over", buttons: ["Again"], to: "/timers", id: name) {
      case button(_) => start(name)
      case opened | closed | refused => {}
    }
  }
  …
}

app Timers {
  theme = Base
  accent = system.accent ?? #3a6ff7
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
- `text_scale` multiplies `font.*` and the sizes of controls, [and titles less](#titles-grow-less). It is kept between 1 and 2: a proof about texts that fit takes any value in this range, so what is proved holds for everybody.

**By itself.** Every program follows the size of text, as all programs on a phone are expected to. For a time it was a line in each `app`, `text_scale = system.text_scale`, which `mosaic new` wrote. Then a program without it stayed small for the people who need large text, and its author didn't hear of it.

- **A program that doesn't want that says `text_scale = 1`**, in the same setting. It is for what can't be shown larger, such as a board that fills the window. The line `text_scale = system.text_scale` is still right, and changes nothing.
- **A view of Mosaic in a program of another kind**, such as one in Swift, keeps the usual size for now.
- **In pages nothing changes**: there the text size of the browser counts already. Nor does anything in terminals, on macOS and on chips, which have no size to tell.
- **Pictures and tests keep the usual size.** `mosaic render`, `try`, `test` and `audit` don't ask the system. They have the size 1 unless `--text-scale` says another one, so what they show is the same on every computer.
- **`mosaic prove` tries each step** for an `app` with a target that has sizes. A statement such as `self.height <= 50px` can be refuted now, when it only held for the usual size. A package without an `app` is proved in the usual size.
- **A native program has its themes six times**, once for each step. For `settings` these are 25 kB. With `text_scale = 1`, or for macOS, it has them once.

**`text_scale` is built, in a smaller form:**

- It takes exactly `1` or `system.text_scale`. A program can't read `system.text_scale` anywhere else yet, and can't calculate with it here, since nobody has asked for more.
- There are six steps, 1, 1.15, 1.3, 1.5, 1.75 and 2, and a program takes the nearest one. A native program has the values of its themes worked out once for each, so that nothing is calculated while it runs and other tokens that are made from fonts follow. `mosaic prove` tries each step, which is all that there is.
- iPhones and iPads, Android and the desktops give their size. macOS has none for all programs, terminals and chips neither.

### Titles grow less

Text to read, up to 16px, gets twice as large at the largest step. Of a larger font, what is above 16px counts by half: `max(size, 16px * step + (size - 16px) / 2)`. Its lines grow by the same part. Controls have small text in them, and grow with it.

| `size` | At 1.3 | At 2 | Android at 2 |
| --- | --- | --- | --- |
| 14px, 16px | 18px, 21px | 28px, 32px | 26, 28 |
| 20px, `font.heading` | 23px | 34px | 34 |
| 28px, `font.title` | 28px | 38px | 37 |
| 52px, `font.display` | 52px | 52px | 58 |

- **Why**: when everything was twice as large, a single long word had no room on a phone. In a window of 360px, "Notifications" broke in the middle as the title of a `Page`, "Recommendations" as that of a `Section`, and "€1,234,567" in a `Stat`. They fit now. Words of about 18 letters, such as "Benachrichtigungen", still break. A `Heading` can't choose a smaller font by itself: it can be as wide as its words, so it doesn't know how much room there is.
- **Android does the same** since version 14, with [a table for each size](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/core/java/android/content/res/FontScaleConverterFactory.java). Titles can be read already.
- **What a larger font is stays so.** No font gets smaller than it was, nor smaller than one that was smaller.
- `mosaic render --text-scale` and `mosaic audit` follow the same rule. WCAG 1.4.4 asks for text that can be made twice as large. For titles that isn't so any more, and Android has decided the same.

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

## Going back on a phone

**This is built.** Where a `Router` has a page before, people go back to it as on the phone that they hold, and no program says anything for that:

| | How |
| --- | --- |
| Android | The button or the gesture of the system. First it closes what Escape closes, such as a dialog. Then the router goes back. At the first page the program closes, after `window.closing()` was asked |
| iPhones and iPads | A finger that comes in from the edge where lines begin, which is the right one for Arabic. It does the same, except that nothing happens at the first page |
| Pages | The browser does it |
| Everywhere else | Nothing. There are `router.back()` and the arrow of a `Page` |

- **It asks the router**, with `router.step_back()`, which whoever runs the program calls, as `push` for a link. So `router.leaving()` holds a page here, too.
- **What is at the edge.** The finger has to begin within 24px of the edge, and move sideways by 10px before it moves as far up or down. A press there is still a press, and a `Scroll` still scrolls down. From then on the finger belongs to the way back, and what was under it hears that it is gone: a `SwipeRow`, a `Carousel` and a `Scroll` that goes sideways have the rest of their width, as in other programs of the phone. Where there is no page before, the edge is theirs, too.
- **It goes back** after a third of the width, or when the finger is fast. Whoever moves it back again stays.
- **The runtime does this**, and not a recognizer of UIKit. A recognizer would have to know beforehand whether a page is there, and takes the finger away from the scene in its own way. Here it is some lines that every computer can test.
- **The page doesn't follow the finger yet.** `Router` has one page at a time, and the one before is made anew. For a picture of it under the finger, the scene would have to keep the last frame of each page.
- **A view of Mosaic in another program** has no edge: there the other program goes back.

## Before a window closes

**This is built.** Two functions that wait. While something waits in one of them, the window or the page stays, and what waits hears that somebody wanted to leave:

| | |
| --- | --- |
| `await window.closing()` | Ends when somebody wants to close the window of the component that calls |
| `await router.leaving() -> Leaving` | Ends when somebody wants to go to another page, with the `path` |
| `window.close()` | Closes. What waits in this window isn't asked |
| `router.leave(way)` | Goes there. Nobody is asked |

```mosaic
import std.app.{Leaving}
import std.ui.{Button, Dialog}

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

**Being built** on `local/answers`.

```mosaic
import std.app.{Scheduled}
import std.locale.{Words}
import std.time.{Instant}

/// What became of a message.
export enum MessageAnswer {
  case opened
  case button(at: int)
  case closed
  case refused
}

service notifications {
  async func request() -> bool
  async func show(title: Words, text: Words = "", to: string = "") -> bool
  async func ask(title: Words, text: Words = "", buttons: List<Words> = [], to: string = "", id: string = "") -> MessageAnswer
  async func schedule(title: Words, text: Words = "", at: Instant, id: string, to: string = "") -> Scheduled
  func withdraw(id: string)
}
```

| `ask` gives | When |
| --- | --- |
| `.opened` | Somebody has clicked the message itself |
| `.button(at)` | Somebody has pressed a button. The first one is 0 |
| `.closed` | Nobody will answer any more: it was put away, `withdraw` took it back, or another one with its `id` has taken its place |
| `.refused` | Nobody has seen it: without permission, or where there are no messages |

- **`to` is a route**, and it opens whenever somebody clicks the message, for all three functions. The program doesn't do it itself: `case opened` is for what else there is to do. The window comes to the front, and the place goes the way of [an address from the system](#addresses-and-files-that-the-system-opens), so `router.leaving()` is asked. If the program has ended meanwhile, it starts there, where the system lets it.
- **A button doesn't open `to`**, because the program that waits knows what to do. If it has ended, nobody knows that any more: then a button starts it at `to` as a click does. So `to` should be a page where people find the same choice.
- **Not everybody sees the buttons.** Some desktops have none, and neither do pages and terminals. A click on the message still counts, which is another reason for such a page.
- **`ask` waits as long as the message is there**, also for days. It belongs to whoever calls: if that task is cancelled, the message is withdrawn. A system that doesn't say that a message was put away (a Flatpak, a Mac program outside of a bundle) leaves the call waiting. So nothing important may depend on `.closed`.
- **One `id`, one message**, whether it was planned or asked. `withdraw` takes back both. Without an `id`, each `ask` is a message of its own.
- **At most three buttons.** More are shown hardly anywhere. In a list that is written out, that is the error `notification.buttons`. Of any other list, the first three are shown.
- A `to` that is written out and that no route has is the warning `link.broken`, as for a link. One that isn't a place, such as `https://…`, opens nothing.

**What is different from the first design, and why**

| | |
| --- | --- |
| `ask()` for permission is `request()` now | `ask` was taken by it since `library-2`. The question with buttons is what people will look for under this name, and `request` is what all systems call the other one. An old `notifications.ask()` is the error `notification.request`, which names the new function, and `mosaic fix` writes it |
| `show` and `schedule` have `to`, too | Most messages have no buttons: "Ann has written" should lead to the chat. Nobody should have to wait for an answer for that. For `schedule` it is the only way, since the program has often ended by then |
| `to` opens by itself | Before, it did so only after the program had ended, and the program had to call `router.push` in all other cases. Whoever forgot one of the two had a message that works only sometimes |
| `MessageAnswer` | `Answer` is a name that programs have themselves, for a quiz or a form |
| Pages show `ask` without buttons | Before, it was `refused` until there is a service worker. A question that can be clicked is better than none |

**What each system does**

| | Buttons | A click while the program runs | After it has ended |
| --- | --- | --- | --- |
| iOS, macOS in a bundle | yes, `UNNotificationAction` | `didReceiveNotificationResponse` | The system starts it and says the same. It has to be listened to before the start is over |
| macOS outside of a bundle, as with `mosaic run` | no | isn't told | nothing |
| Windows | yes | `Activated` | Installed programs: the system starts the class that the installer has registered (`INotificationActivationCallback`). Others: nothing |
| Android | yes | a `PendingIntent` for the activity | The same intent starts it, and has the place in it |
| Linux | if the service has `actions` | `ActionInvoked` | Desktops take the messages of a program away when it ends, or forget who sent them |
| Pages | no | `onclick` of the `Notification` | nothing, once the page is closed |
| Chrome on Android | `refused`: it shows only messages of a service worker | | |
| Terminal | no | isn't told | nothing |

**Why no buttons in pages.** Browsers allow buttons only on messages that a service worker shows, and tell only that worker what was pressed. Mosaic writes no worker. A page may have one of its own, but unless that one passes it on, the program would never hear of the press, nor of a click any more. So nothing is given to a worker that Mosaic doesn't know. When Mosaic writes one, buttons and a `to` after the end (`clients.openWindow`) belong there.

**What is written into the registry of Windows.** Only the installer writes the class, and only for a program that uses `to`: `CLSID\{…}\LocalServer32` with the path of the program, and its name under `AppUserModelId\<id>`. These are entries of the package like those for `schemes`, so Windows takes them away when somebody removes the program. The program itself only reads them. One that isn't installed, as with `mosaic run`, writes nothing of this kind.

**Who can send such a place.** On Windows and Android, other programs of the same device can start the program with a place that no message had. It is checked as every address from outside, and is a wish like one: it goes to a page and does nothing else.

**What it costs.** A program without `to` and `ask` has nothing of this. `show("Tea")` is compiled as it was. Programs with one of them listen from their start on: the compiler writes that call into `main`, and only there.

**In tests**, `TestNotifications` answers in one line:

```mosaic
import std.test.{TestNotifications}

test "starts the timer again" {
  let notifications = TestNotifications()
  let view = render Timers() with { notifications }
  view.find(.button, "Start").click()
  notifications.answer(.button(0))
  expect view.text.contains("25:00")
}
```

- `answer(what, id: "")` answers the message that came last, or the one with this `id`. With `.opened`, `to` opens in the view of the test. It also takes messages of `show` and `schedule` with a `to`, for which only `.opened` and `.closed` have a meaning. If there is no such message, or no such button, the test fails and says which ones there are.
- `open` lists the messages that somebody can still answer or click, each with `text`, `buttons`, `to` and `id`. `shown` has all that were shown, as before.
- With `allowed: false`, every `ask` is `.refused`. So it is in a test that says nothing about messages.

**An answer that people type** comes later, and fits in here: `ask(…, reply: "Write to Ann")` shows a field with this hint, and `MessageAnswer` gets `case reply(text)`. Apple has `UNTextInputNotificationAction`, Windows an `<input>` in the toast, Android `RemoteInput`, and some desktops on Linux `inline-reply`. Where there is no field, a click leads to `to` as always. A `match` over `MessageAnswer` then needs the new case. If the program has ended, the text needs a place that waits until somebody asks, as files have one in `arrivals`: that is the part to think about first.

## Addresses and files that the system opens

**Being built** on `local/arriving`.

```mosaic
import std.app.{FileType}

app Todo {
  id = "com.example.todo"
  schemes = ["todo"]
  file_types = [FileType("To-do list", endings: ["todo"], mime: "application/x-todo", is_own: true)]
  route "/" => Lists()
  route "/lists/:id" => OneList(id: route.id)
}
```

| | |
| --- | --- |
| `schemes: List<string>` | Setting of an `app`: how its own addresses begin. Packages register them. `todo:/lists/7` shows `/lists/7`, and no code is needed |
| `file_types: List<FileType>` | Setting: kinds of files that the program opens. Packages register them |
| `once: bool` | Setting: starting the program again shows the one that runs. Without it, `true` if there are `schemes`, and otherwise `false`, also with `file_types` |
| `await arrivals.opened() -> List<File>` | Waits for files, and gives all that were opened together. They wait too, until somebody asks |
| `await arrivals.place("/signed-in") -> string` | Waits for an address of the program with this path and gives the whole place, with what is behind the `?`. The router stays where it is |
| `await arrivals.listen("/signed-in", work) -> string?` | Has an address on this computer while `work` runs, for `mosaic run` and for services that take no scheme: see [`sign-in.md`](sign-in.md). `none` on pages and phones |
| `view.open("todo:/lists/7") -> bool` | In tests: the system opens this address. `false` if it leads nowhere |
| `view.open_files(["/a.todo"])` | In tests: the same for files, by their paths. `files` of the test has them |

**One service for both**, `arrivals`, written in Mosaic with a default implementation like `router`. The first design had `on open(files)` in the `app` and `router.arrival`. But a handler in the `app` has no state to put the files into, native programs have no such handlers yet, and it would have been the only event of the system there: closing and leaving are calls that wait, too. `router` stays as it was, and a program that uses only routes has nothing of all this in it. The runtime calls `arrivals.arrive(path)` or, without the service, `router.push(path)`, and `arrivals.arrive_files(paths)`.

**What an address means.** One of `schemes`, in upper or lower case, then `:`, then slashes, however many: `todo:/lists/7`, `todo:///lists/7` and `todo://lists/7` are all `/lists/7`. The result must be a place as in [the rule for links](additions.md#18-what-eight-more-programs-asked-for): with a control character, or a `\` where a second slash would be, it leads nowhere. Everything else is dropped without a word. An address never becomes a file, and a file never becomes a place.

**Signing in** waits where it began. If the program has ended meanwhile, as phones do, nobody waits, and the route is shown:

```mosaic
window.open_url(server.sign_in_page(state, challenge))
let answer = await arrivals.place("/signed-in")
```

If two wait for the same path, the one that has waited longest gets it, and only that one. The next address goes to the next one, or to its route. It ends with its component. The example in the guide compares `state` and goes on waiting when it is another one, and uses PKCE: `sha256`, `base64` and `random.id` are enough for it. With `once = false`, the answer may start a second program, where nobody waits: the documentation of `place` says so. A scheme like the `id` is best for it: [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252#section-7.1) demands a domain in reverse, and since another program can register the same scheme, also PKCE and a `state` that the program compares. `mosaic` never makes a scheme out of the `id` by itself: what is registered stands in the program.

**Anybody can send an address**, a page in the browser too. So it is a wish like `router.push`: it goes to a place and does nothing else. A page mustn't delete, send or buy something just because it was opened: it asks first. Nothing in the language can check this, so the guide says it.

**Several, and when**

- Addresses are opened in their order, each as a `push`. Files that come together are one group of `opened`.
- What the program is started with comes right after its first turn, before the first frame. The history is then `/` and the place, so there is a way back. A `place` that begins to wait in a `mount` of that turn gets it.
- While `router.leaving()` waits, the address waits with it, as any other wish. `arrivals.place` leaves no page, so nobody is asked.
- The first window comes to the front.

**What each system does**

| | How it comes | Program that runs already |
| --- | --- | --- |
| macOS | [`application(_:open:)`](https://developer.apple.com/documentation/appkit/nsapplicationdelegate/application(_:open:)), for files too, all together | The system gives it to that one |
| iOS | [The scene](https://developer.apple.com/documentation/xcode/defining-a-custom-url-scheme-for-your-app) gets it when it is made, or later. Which program gets a scheme that two have is "undefined" | The same |
| Android | [An intent](https://developer.android.com/training/app-links/deep-linking). If two have the scheme, the user chooses | `singleTask`, so it gets `onNewIntent` |
| Linux | [Arguments, `%U`](https://specifications.freedesktop.org/desktop-entry/latest/exec-variables.html): each address or file is one. Files are paths or `file:` addresses | With `once`: [`org.freedesktop.Application.Open`](https://specifications.freedesktop.org/desktop-entry/latest/dbus.html) on the session bus, with the token that lets a window come to the front. Without a bus, a second program starts |
| Windows | [One argument, `"%1"`](https://learn.microsoft.com/en-us/previous-versions/windows/internet-explorer/ie-developer/platform-apis/aa767914(v=vs.85)). A quotation mark in an address can break it into several, so whatever follows an address is ignored. Each file starts the program once | With `once`: a mutex and `WM_COPYDATA`. The second one [allows the first](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow) to come to the front |
| Terminal | Arguments | A second program starts |
| Pages | The address of the page, and `launchQueue` | With `once`: the browser tells the page that is there. See below |

**Pages** need nothing for places. For schemes and files, a page has to be installed, which needs an `icon`. Then `mosaic build` writes a `manifest.json`, and the same settings of the `app` stand in it:

| Setting | In the manifest | What happens |
| --- | --- | --- |
| `schemes` | [`protocol_handlers`](https://wicg.github.io/manifest-incubations/) | The browser loads `./#opened=<address>`. The script takes that out of the address of the page, begins as always, and shows the place right after its first turn |
| `file_types` | [`file_handlers`](https://wicg.github.io/manifest-incubations/), one for all kinds, so that files that are opened together stay together | `launchQueue` gives the script handles. They get paths as files have that somebody chooses, and wait in `arrivals.opened()` |
| `once`, if there is one of the other two | [`launch_handler`](https://wicg.github.io/web-app-launch/) with `focus-existing`, or else `auto` | The page that is there comes to the front and isn't loaded again. `launchQueue` gives it the address or the files. Without `once`, the browser decides: Chrome opens another window on computers |

- **Names of schemes.** Pages can take only `web+` with letters after it, and [a list of known ones](https://html.spec.whatwg.org/multipage/system-state.html#safelisted-scheme) such as `mailto`. So `todo` is `web+todo` in browsers, and `mailto` stays `mailto`. A scheme with a dot, a digit or a `-`, such as `com.example.todo`, has no name there: leaving signs out could make the same name of two schemes. `mosaic build` says both. Whoever wants an address for pages adds a short scheme to the other one.
- **The same check.** Anybody can have a browser open such an address, or load `#opened=…`. The script asks the rule of `Address::of_program`, with the names that schemes have in pages. What it refuses leads nowhere, and the page begins as always.
- **Why behind the `#`.** An address can have a secret in it, such as the answer after signing in. What is behind the `#` never gets to a server, nor into its log.
- **Nothing twice.** `launchQueue` also says what a page was loaded for, and Chrome says the last thing again when somebody loads the page anew ([`launch_queue.h`](https://github.com/chromium/chromium/blob/main/components/webapps/browser/launch_queue/launch_queue.h)). Files are wanted then, because the page has lost them. An address isn't: the page is at its place already. The script knows it by a number that it keeps in `sessionStorage`, which isn't the address.
- **Links of the site.** With `focus-existing`, a page also hears of links to its own site that somebody follows elsewhere. It shows their places. If it can't, because it has no router or the link leads to a file, it loads them.
- **What it costs.** Nothing for a program without `schemes` and `file_types`, or without an `icon`. A site that needed no script has one with them, on all of its pages, since any of them can be the one that is open.
- **A manifest of its own**, a route `/manifest.json`, stays as the program writes it. The script hears of `./#opened=%s` all the same if the program has an `icon`.
- **Which browsers.** All three are experimental. Chrome and Edge have them on computers. Others pass over these parts of the manifest: there an installed page opens neither addresses nor files.

**From one program to another** (Linux, Windows) only between programs of the same user, at most 1000 addresses and 1 MB together, and the one that gets them checks each as if it came from outside. On Linux both sides ask the bus who the other is. On Windows the second one looks whose window it is, and the mutex is closed to other users, but the first one can't be sure who has sent a message. If there is no answer within two seconds, the second one starts normally.

**Files that nobody asks for** wait in at most 100 groups. When another one comes, the oldest is forgotten. A program that never mentions `arrivals` keeps none.

**If the program that runs is closing.** While it is ending, it takes nothing any more, so the second one starts. While `window.closing()` keeps the window, probably with a question, an address is taken and shown as always, and whoever ends the program after that has seen it. `UnsavedChanges` then asks about leaving the page instead, so "Discard" leads to the address.

**Left out.** `https:` addresses that open a program (universal links, App Links): they need a file on the server and a signature, so they come with `site`. Starting a program that isn't installed, such as with `mosaic run`, registers nothing.

**Messages of the compiler**

| Code | When |
| --- | --- |
| `app.setting` | A scheme with other signs than a-z, 0-9, `+`, `-` and `.`, one that belongs to others (`https`, `file`, `javascript` …), or `todo:` with the colon. A `FileType` without an ending |
| `app.files_unasked` | A warning: `file_types`, and nothing mentions `arrivals.opened` |

## Why the program asks

**Being built** on `local/location`, for `location`, `microphone` and `camera` alike.

Before a program gets one of these, the system asks the person. iOS and macOS show a sentence of the program with the question, and Android wants a permission in the manifest. The compiler sees that `location` is used and writes the entry. But only a person can write why, once, in the `app`:

```mosaic
app Weather {
  id = "com.example.weather"
  location_reason = "To show the weather where you are."
  window Main { Forecast() }
}
```

`location_reason`, `microphone_reason` and `camera_reason` are settings like `title`: constant texts, which translators get with the other texts of the program.

**The ways compared**

| | For | Against |
| --- | --- | --- |
| **A setting of the `app`** | Beside `title` and `icon`, which people read in the same dialog. A fix writes one line. Translated like `title`. Works in a program of a single file | Three more settings |
| An argument, `location.now(reason: …)`, or a context without a default as in [additions 16](additions.md#16-later-steps) | Stands where it is used | It has to be known while building, so it can't depend on anything, though it looks as if it could. Two calls can say two things, and the systems take one sentence. A context would be missing in tests and pages too, where nobody needs it |
| `[publish.permissions]` in `mosaic.toml`, as it is today | There already | Another file, which small programs don't have. Its texts aren't translated. The message would have to explain the file first |

**Without a reason**, a build for iOS, macOS or Android is an error, before anything is compiled:

```
error[app.reason]: `Weather` uses `location`, and doesn't say why
  --> src/main.mos:3:5
 3 | app Weather {
   |     ^^^^^^^
14 |     match await location.now() {
   |                 ------------ used here
note: iOS shows the reason when it asks the person
fix: add `location_reason = ""`, and say in it what the person gets from it, such as "To show the weather where you are."
```

- The fix is never made by `mosaic fix` alone, because the sentence is still missing. An empty reason is the same error at its line, wherever the program is checked. So nothing invented gets into a store.
- `mosaic run`, `check`, tests, pages, Windows, Linux and terminals need none.
- Only what the program reaches on that system counts. Behind `if system.platform() == "web"` it asks for nothing.
- Android shows no sentence of its own. There the program shows it before it asks a second time, as [Google recommends](https://developer.android.com/training/permissions/requesting#explain).
- With `--lib` the other program has the `Info.plist`. The build says which entries it needs, and the manifest of the Android library has the permission.
- A reason counts without the service as well, for a function in Swift or Java that takes pictures. So these three names leave `[publish.permissions]`, whose message then names the setting. What has no service yet, such as `contacts`, stays there.

**One table**, `ASKS` in `mosaic_base`, which the checker, the build and the packages read:

| Service | Setting | `Info.plist` | Entitlement on macOS | `android.permission.` |
| --- | --- | --- | --- | --- |
| `location` | `location_reason` | `NSLocationWhenInUseUsageDescription`, `NSLocationUsageDescription` | `personal-information.location` | `ACCESS_COARSE_LOCATION`, `ACCESS_FINE_LOCATION` |
| `microphone` | `microphone_reason` | `NSMicrophoneUsageDescription` | `device.audio-input` | `RECORD_AUDIO` |
| `camera` | `camera_reason` | `NSCameraUsageDescription` | `device.camera` | `CAMERA` |

Each has the code `app.reason`. A service is used if something reaches an `intrinsic` function whose name begins with `location.`, so whoever builds `microphone` or `camera` calls them `microphone.…` and `camera.…`, and has nothing else to do for this.

## Where the device is

**Being built** on `local/location`, after the reason.

```mosaic
import std.location.{LocationError, Place, location}

component Here {
  consume location
  state place: Place? = none
  state problem: LocationError? = none
  mount { problem = await location.follow(.exact, new => place = new) }
  if let place = place {
    Text("${place.latitude}, ${place.longitude}, within ${place.accuracy.round()} m")
  } else if let problem = problem {
    Text(problem.message)
  }
}
```

| | |
| --- | --- |
| `await location.now(precision = .rough) -> Result<Place, LocationError>` | Once. A place from the last 10 seconds counts. It asks the person if nobody has yet, and gives up 30 seconds after they have said yes |
| `await location.follow(precision = .rough, moved) -> LocationError` | Calls `moved` with the place and with each new one, as long as it waits, so it ends with its component. That it ends by itself means that nothing more comes. `follow` is for a value that changes, and `listen`, as in [`gamepad`](gamepad.md), for events |
| `Place` | `latitude` and `longitude` in degrees (WGS 84), `accuracy` in meters, and `at`, the moment when it was measured |
| `Precision` | `.rough` for the weather or the next shop, about 1 to 5 km, and `.exact` for a map. It says what is enough: the system can give more or less, and the person can have allowed only a rough place |
| `LocationError` | `.refused`: the person or the system has said no. `.unsupported`: there is nothing here that knows. `.unavailable`: nothing was found, such as indoors, or it is switched off. Each has a `message` |
| `TestLocation()` in tests | `move(latitude, longitude, accuracy: 10)`, `fail(.refused)`, and `is_wanted`, whether the program wants to know now |

**Only while somebody looks.** While no window of the program can be seen, nothing is measured, and `follow` goes on waiting. Any window counts, not only the one with the component. Nothing goes on in the background, and there is no way to ask for that. When the last call ends, the device stops measuring.

**The position of a person is private**

- It stands in no line of the log, no message about an error, and no recording. Tools that show the states of a running program write `Place(•••)`. A recording keeps that there was an answer, and gives another place when it is played.
- What the program does with it is up to the program. So the documentation says: ask when somebody presses something that needs it, take `.rough` if that is enough, don't keep a list of places, and send it to a server only if the person expects that.

**On each system**

| | What answers | What to know |
| --- | --- | --- |
| iOS, macOS | Core Location, with "while using the app" and `kCLLocationAccuracyThreeKilometers` for `.rough` | A program on macOS outside of a bundle, as with `mosaic run`, gets `.unsupported` |
| Android | `LocationManager`, without Google's services: the network and the satellites, whichever is there | `.rough` asks only for the approximate place |
| Windows | `Geolocator`, with `PositionAccuracy.High` for `.exact` | The person switches it on in the settings, for all programs of the desktop at once |
| Linux | [GeoClue](https://gitlab.freedesktop.org/geoclue/geoclue) over the bus of the system | `.unsupported` without the service. The portal is only used in a sandbox: outside of one it asks nobody, so a no could be got around. GNOME refuses a program without a desktop file named like its `id`, as with `mosaic run` |
| Pages | `navigator.geolocation` | Only with `https` or on the own computer, otherwise `.unsupported`. A page in another one needs `allow="geolocation"` |
| Terminal | Nothing | `.unsupported` |
| Library in another program | Nothing | `.unsupported`, so it needs no permission and no reason. The app around it can ask itself |

**What crosses into the runtimes** is two calls of an internal service: `location.allowed(exact, reason)`, which asks, and `location.measured(exact, since)`, which waits for a place that was measured later than that moment. All rules above are Mosaic code in `std/core/location.mos`, the same everywhere. `MOS_INTERFACE` is 55.

**Left out.** Distances: on a sphere they are wrong by up to 0.5 %, and the exact way takes a hundred lines. Height, speed and direction: many devices don't have them. Places in the background and "tell me when somebody comes near": they need other permissions and another review by the stores.

## Several forms on the clipboard

```mosaic
import std.binary.{Bytes}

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

### Pictures first

Pictures come before the rest of this section, because a chat can't do without them. `Clip`, `write`, `forms` and `read` stay as they are above, and don't change what is here.

```mosaic
service clipboard {
  async func read_picture() -> Bytes?
  async func write_picture(data: Bytes) -> bool
}

enum DropItem { case text(string), case file(File), case picture(Bytes) }

Column(on paste(items) => await attach(items)) { … }
```

- **Reading.** `read_picture` gives the bytes of a PNG file, whatever the other program has copied: systems and browsers convert it. The bytes come from strangers, so they go to `image.decode`, whose limits hold, or to `image.bytes`. The library doesn't look into them.
- **Writing.** `write_picture` takes the bytes of a PNG file, as `Pixels.png()` makes them. Something else isn't copied, and the answer is `false`.
- **A no is a value.** `none` stands for no picture, for a person who doesn't allow it, for a browser that wants a press first, and for a place without pictures, such as a terminal. A program can't do more about one than about another. `write_picture` says `false` then, as `write_text` does.
- **`on paste(items)`** is an event of every view, with the `List<DropItem>` of `on drop`. Ctrl+V or Command+V asks from the focus outward, and without a focus the outermost view. The innermost view with a handler gets it, also one around a field. Browsers don't ask the person for this.
- **Files first, then text, then pictures**, as in [typing](typing.md#4-copying-and-pasting). A text goes into the field that has the focus, and only without one to `on paste`, as `.text`. So the cells of a spreadsheet, which bring a picture of themselves, stay a text.
- **`.picture(data)` and no `File`:** a picture on the clipboard is in no file. Writing one for it would leave screenshots on the disk, and somebody would have to delete them. A `match` over `DropItem` needs the new case.
- **Files from a file manager** are `.file`, read with `files.read_bytes`, as dropped ones. Browsers give a copied picture as a file with the name `image.png`; that one is a `.picture`.
- **Tests.** `TestClipboard` has a `picture`, and `view.paste([.picture(data)])` does what the keys do while this is on the clipboard.
- **Left out:** a condition, as `on drop` has it. The handler can look at the items itself.

## What is selected, and the middle button

Linux only. The setting `middle_button = true` of an `app` lets its texts and fields take part: what is selected can be pasted with the middle button, here and in other programs. Without the setting nothing is offered and nothing is read, so a password that was selected stays where it is. A field that hides what is typed never takes part.

## What it costs

| | If it isn't used | If it is |
| --- | --- | --- |
| Accent, text size | nothing: the shells know both already | one cell each |
| Sleep, the end | no connection, no wait | a connection to the system's bus on Linux |
| Messages | the code isn't linked | one thread on Windows, from the first message on, or from the start with `to` or `ask` |
| Clipboard | text alone goes through the same code | nothing until it is used |
| Middle button | the protocol isn't bound | a request for each selection |

A test keeps this so: `hello` has the same operations and calls none of these functions of the shell (`nothing_happens_when_nobody_asks` is there for the shell already).

## Messages of the compiler

| Code | When |
| --- | --- |
| `app.setting` | `accent` or `text_scale` reads something else than `system`. There already, for other settings |
| `event.unknown` | An `on` in an `app` for something else. The list has the three new ones now |
| `app.reason` | A build for iOS, macOS or Android with `location`, `microphone` or `camera`, and without a sentence that says why. Everywhere, when the sentence is empty |
| `app.leave_alone` | A warning: `on leave` without `on sleep`, for phones or pages. The fix writes `on sleep` with the same block |
| `notification.buttons` | More than three buttons in a list that is written out |
| `notification.request` | `notifications.ask()` without anything: it was the question for permission once. The fix writes `request` |

## Who builds what

1. **`system.accent`, `system.text_scale` and the two settings** (medium): `mosaic_check`, the themes in `mosaic_ir`, the interpreter; then pages, where `accent` is `none` and `text_scale` is 1; then native programs. First, because every program of the library gains from it.
2. **`on sleep`, `on wake`, `on leave`** (small): beside `on stop` everywhere. Pages have `visibilitychange` and `pagehide`.
3. **`notifications.ask`** with buttons, and `to` for all messages (medium; being built on `local/answers`): the interpreter with `TestNotifications`, pages, native programs, phones.
4. **`clipboard.write`, `forms`, `read`** (small): pages have `ClipboardItem`.
5. **`middle_button`** (small): the shell and the fields.

Each step needs a number of `MOS_INTERFACE` for native programs, except for the last one.

## Questions

1. Is it right that every program follows the size of text by itself, and `text_scale = 1` turns that off? I propose it because people expect it of all programs on a phone. It means that a program with heights in pixels can cut its texts for them until somebody has looked at it with `mosaic render --text-scale 2`.
   And is it right that [titles grow less](#titles-grow-less)? I propose it because phones do it, and because long words break in the middle otherwise. The other way is to make them twice as large, too, as WCAG 1.4.4 says, and to let words break.
