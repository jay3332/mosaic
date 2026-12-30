# What a program asks the system for

**This is designed, and not built**, except for [what comes before a window closes](#before-a-window-closes). [Addresses and files](#addresses-and-files-that-the-system-opens) are being built. What the shells can do for it is there on all systems: [`desktops-2`](../work/local/desktops-2.md).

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

## Addresses and files that the system opens

**Being built** on `local/arriving`.

```mosaic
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
| Pages | The address of the page | See below |

**Pages** need nothing for places. For schemes and files, a page has to be installed, and Mosaic writes no manifest yet. With one: [`protocol_handlers`](https://wicg.github.io/manifest-incubations/) (only `web+todo` and a list of known schemes are allowed), `file_handlers` with `launchQueue`, and `launch_handler` for `once`. All three are experimental and not in all browsers.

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
| `await location.follow(precision = .rough, moved) -> LocationError` | Calls `moved` with the place and with each new one, as long as it waits, so it ends with its component. That it ends by itself means that nothing more comes |
| `Place` | `latitude` and `longitude` in degrees (WGS 84), `accuracy` in meters, and `at`, the moment when it was measured |
| `Precision` | `.rough` for the weather or the next shop, about 1 to 5 km, and `.exact` for a map. It says what is enough: the system can give more or less, and the person can have allowed only a rough place |
| `LocationError` | `.refused`: the person or the system has said no. `.unsupported`: there is nothing here that knows. `.unavailable`: nothing was found, such as indoors, or it is switched off. Each has a `message` |
| `TestLocation()` in tests | `move(latitude, longitude, accuracy: 10)`, `fail(.refused)`, and `is_followed`, whether the program wants to know now |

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

**What crosses into the runtimes** is two calls of an internal service: `location.allowed(exact, reason)`, which asks, and `location.measured(exact, since)`, which waits for a place that was measured later than that moment. All rules above are Mosaic code in `std/core/location.mos`, the same everywhere. `MOS_INTERFACE` is 52.

**Left out.** Distances: on a sphere they are wrong by up to 0.5 %, and the exact way takes a hundred lines. Height, speed and direction: many devices don't have them. Places in the background and "tell me when somebody comes near": they need other permissions and another review by the stores.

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
| `app.reason` | A build for iOS, macOS or Android with `location`, `microphone` or `camera`, and without a sentence that says why. Everywhere, when the sentence is empty |
| `app.leave_alone` | A warning: `on leave` without `on sleep`, for phones or pages. The fix writes `on sleep` with the same block |
| `notification.buttons` | More than three buttons |

## Who builds what

1. **`system.accent`, `system.text_scale` and the two settings** (medium): `mosaic_check`, the themes in `mosaic_ir`, the interpreter; then pages, where `accent` is `none` and `text_scale` is 1; then native programs. First, because every program of the library gains from it.
2. **`on sleep`, `on wake`, `on leave`** (small): beside `on stop` everywhere. Pages have `visibilitychange` and `pagehide`.
3. **`notifications.ask`** with buttons (medium; `withdraw(id)` is built, with `schedule`): pages can do it only with a service worker, so there it is `refused` until one is there.
4. **`clipboard.write`, `forms`, `read`** (small): pages have `ClipboardItem`.
5. **`middle_button`** (small): the shell and the fields.

Each step needs a number of `MOS_INTERFACE` for native programs, except for the last one.

## Questions

1. Is it right that `text_scale` is a line in each program, which `mosaic new` writes, and not what every program does by itself? I propose it because of the rule that nothing happens without being asked for. It means that older programs stay small for people who need large text, until somebody adds the line.
