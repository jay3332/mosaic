#import "../lib/spec.typ": *

= Tests and exploration <tests>

A test runs a part of a program without a window, with a clock that stands still, and says what must be true. An exploration shows variants of a component next to each other.
Neither is part of a program that is built. A test has the same outcome on every machine.

== Running tests <tests-running>

`test "name" { … }` declares a test. Its block is the body of an `async` function without parameters and result, so it may use `await`.
`test "name" with { … } { … }` gives it services and contexts of its own. The entries are written as for `render` (#sec("tests-render")), and are evaluated once, before the block runs.

#error-rule("test.duplicate")[Two tests of a module have the same name.]

#algorithm("Run a test", takes: [a test], gives: [_passed_ or _failed_])[
  + Make a new program without windows. Nothing from other tests is in it. Its services are those that the test has after `with`, and for all others the ones in the table below.
  + Run the body from the top. What it calls of the things that it has rendered are causes, each with its own turns (#sec("execution-turns")). The body itself is outside of all turns. If it changes something itself, such as through a function of a service, that is the cause of a turn before the next thing that it does with the program, and before the end.
  + If the body waits, let the program go on with what is ready, one turn after the other. If nothing is left to do and the body still waits, the test fails.
  + When the body ends, remove what the test has rendered, the last first, and then its services, like at the end of a program.
  + The test has passed if nothing in these steps failed.
]

A test fails at the first of these. The rest of it doesn't run:

#stop-rule("test.expect")[The expression of an `expect` is `false`.]
#stop-rule("test.not_found")[A function that must find a view finds none, or more than one. The message lists the views that there are, with roles and labels.]
#stop-rule("test.gone")[Something is done with a view that has been removed, or that people can't reach: a `layout` hides it, it is behind another view, or it is outside of the window with no `Scroll` that could show it.]
#stop-rule("test.waits")[The test waits for something that never happens, such as a clock that nobody advances.]
#stop-rule("test.outside")[The program calls something outside that tests don't have.]
#stop-rule("program.unsupported")[A handler that a test has given advances a test clock or does something with a rendered view. Only the body of a test can do that, because it is outside of all turns.]
#stop-rule("program.interrupted")[A test takes more steps than the implementation allows.]

A stop of the program (#sec("execution-stopping")) fails the test too, with its own code. Tests can't influence each other, so an implementation may run them in any order and at the same time. It reports them in the order of the source.

#limit("Steps of one test", "at least 500 million")[A test can make 500 million calls and rounds of loops. An implementation may stop one that makes more. The time doesn't count, so a test ends in the same way on every machine.]

#choice[How many more steps a test may take.]

*Services in a test.* What the block calls itself, and what it renders, gets the services after the `with` of the test. The `with` of a `render` is a level inside of that (#sec("async-provide")). Where neither gives anything else, these take the place of the built-in ones:

#table(
  columns: (auto, 1fr),
  table.header[Service][In a test],
  [`clock`], [`TestClock()`: stands still at `Instant(0.0)`, in UTC],
  [`random`], [`TestRandom()`],
  [`storage`, `files`, `clipboard`], [work in memory, and are empty at the start of the test. `choose` gives an empty list, `choose_folder` and `choose_place` give `none`, and `save_as` gives `false`. Folders have no `changed`],
  [`notifications`, `share`], [nothing happens. `request` and `show` of `notifications` give `false`, `ask` and `schedule` give `.refused`, and `share.send` gives `.cancelled`],
  [`haptics`], [nothing happens],
  [`speech`], [nothing is heard, and `say` gives `.ok` at once],
  [`http`, `location`], [none: a call is the failure #code-ref("test.outside"). The message suggests a fake],
  [`window`], [nothing happens, except that `open` shows a window that covers the component (#sec("apps-more-windows")). `announce` gives `true`, and `v.announced` has its texts. A window is visible and active until the test hides it, and others that are rendered don't change that. `set_full_screen` gives `true`, and the window fills the screen then. `keep_awake` waits, and holds up neither the test nor the closing of the window],
  [`sounds`, `player`], [nothing is heard. A recording takes as long as its `length`, or 1min if that is `none`, by the `clock` that the player finds],
  [`microphone`], [nothing is recorded. `record` gives silence that is as long as it was waiting, by its `clock`],
  [`camera`], [nothing is opened. It sees gray with 640 #sym.times 480 pixels, and has both sides],
  [`system`], [`platform()` is `"web"`, `language()` is `"en-US"`],
  [`router`, `focus`, `log`], [as in a program. The router starts at `"/"`. Lines of `log` and `print` are shown if the test fails],
)

Writing works there: `write_text` gives `true`, and `storage.problem` is `none`. For a program that has to cope with something else, a test can give one of these, which are written in Mosaic:

#table(
  columns: (auto, 1fr),
  table.header[Service][What it is for],
  [`TestStorage(fails: p)`], [A `storage` of its own. With a `fails` it can't keep anything, for this reason. `fail(p)` changes that, and `values` is what is stored],
  [`TestClipboard(allowed: b)`], [A `clipboard` of its own, which refuses every text and picture if `allowed` is `false`. `text` and `picture` are what is on it: the last one that was copied],
  [`TestSounds()`], [A `sounds` whose `played` lists what was played (#sec("async-sound"))],
  [`TestPlayer(fails: e, waits: d)`], [A `player` whose recordings begin after `d`, or have the problem `e` if there is one],
  [`TestMicrophone(fails: e, loudness: r)`], [A `microphone` that has the problem `e` if there is one, and otherwise the `level` `r` while it records],
  [`TestCamera(fails: e, sees: d, has: l)`], [A `camera` that has the problem `e` if there is one, and otherwise sees the picture in the file `d`, with the sides `l`],
  [`TestHttp(status: n, headers: m)`], [An `http` together with its server, which gives its answers in parts (see below)],
  [`TestSecrets(fails: p, kept: m)`], [From `std.test`, a `secrets` of its own (#sec("async-secrets")). With a `fails`, everything fails for this reason. `fail(p)` changes that, and `values` is what is kept, at first `m`],
  [`TestSocket(hello: s)`], [A `socket` together with its server (#sec("async-sockets"))],
  [`TestLocation()`], [A `location` whose person allows it, and whose device is where the test says (#sec("async-location"))],
  [`TestHaptics()`], [From `std.test`, a `haptics` whose `taps` lists what was wanted, the last one at the end],
  [`TestSpeech(waits: b, fails: p)`], [From `std.test`, a `speech` that notes in `said` and `languages` what was begun. With a `fails`, `say` fails for this reason. With `waits`, a text goes on until `finish()`, and `now` is the one that is being read, or `none`],
  [`TestGamepad(sleep: f)`], [A `gamepad` with one gamepad of the kind `xbox` (#sec("async-gamepads"))],
  [`TestFiles(m, chosen: l)`], [A `files` of its own, with the data in `m` at the paths in it. The paths in `l` are what the user chooses, also for `save_as`, which writes to the first where nothing is yet, or else over the first file. `change(path, data)` writes as another program would, and removes the file if `data` is `none`],
  [`TestCli(reads: s, at_terminal: b, called_with: l)`], [From `std.cli`, a `cli` with this input and these arguments. `written` and `complaints` are what was written (#sec("apps-cli"))],
  [`TestNotifications(allowed: b)`], [`request` and `show` give `allowed`. `ask` gives `.refused` unless `allowed`, and otherwise waits for `answer(what, id)`, which answers the last message in `open`, or the one with this `id`, and stops the test if there is none, or no such button. With `.opened`, the `to` of the message opens in the view that was rendered last. `open` lists what can be answered or clicked: messages of `ask`, and others with a `to`. `shown` lists what was shown. `schedule` gives `.while_running` if `allowed`, and `scheduled` lists what is planned, the next one first. With `until: clock.until`, where `clock` is a `TestClock`, a planned message goes to `shown` when its time has come],
)

The body of a test can call functions with `needs`, without a declaration. A function of its own service is called on an instance: `let clock = TestClock()`, `clock.advance(1s)`. The `with` of the test gives such an instance, too: in the block, the name of the service also has what only its implementation has, and by itself it is this instance. So `test "…" with { clock: TestClock() } { clock.advance(1s) }` moves the clock of all functions that the block calls.
Foreign functions run as in the program. If one can't run where the tests run, that is `test.outside`.

A `TestHttp` answers each request with `status` and `headers`. `arrive(text)` and `arrive_bytes(data)` send a part of the answer, `finish()` ends it, and `drop(why)` breaks it with an error, `.offline` if nothing else is said. What comes before a request is for the next one. `requests` lists what was asked, also where a redirect leads, and `is_open` says whether the program still waits for more of the answer. `refuse(status, headers)` answers the next request, or the one after those that were refused before, with this status and without a body. `take(size)` says how much of the body the server has got, for `http.upload`: it has all of it when it sends something itself. After each of these functions but `refuse` the program runs until it is idle. `http.send` gets its answer at `finish()`.

*Time.* Everything that this text measures in time, also the 400ms before a tooltip, uses the clock that the `with` of the `render` gives, or else that of the test, or else the one in the table.
Motion takes no time in a test: transitions, `enter` and `exit` are at their end in the frame in which they start, and repeating motion stays at its start. With `motion: true` it takes its time, as in #sec("tests-moments").

=== The test clock <tests-clock>

`TestClock(at: t)` implements `clock`. `now()` gives its time, `sleep(d)` waits for its time, and `frame()` is `sleep(16ms)` and gives the time that has passed. `utc_offset` is `0s`, and `today` the date of its time in UTC. In `advance` the date changes 1ms before midnight, so that what waits for midnight finds the new one, and in `skip` before the time passes. If another implementation of `clock` has no `today`, it is the date of the platform.

Work in the background (#sec("async-background")) is done when the action ends that has started it, as everything else that waits for nothing. `TestClock(work: d)` lets it take time instead: each work arrives $d$ after its call, by this clock, and works that are due at the same time arrive in the order of their calls.

#algorithm("Advance a test clock", takes: [a time $d >= 0$])[
  + Let $e$ be the time of the clock $+ d$.
  + While a timer of this clock is due at $e$ or before:
    + Set the clock to the time $t$ at which the first of them is due, or leave it if it is later already.
    + Go through all timers that are due by then, in the order of the time at which they are due and then of their making. Each is the cause of a turn. A timer that these turns add waits for the next round.
    + Run until idle.
  + Set the clock to $e$.
]

#algorithm("Run until idle")[
  + While a frame is needed (#sec("execution-layout")), make it, at most 100 times.
]

So code that sleeps for 100ms in a loop runs ten times in `advance(1s)`, at the right times.

`clock.skip(d)` is what happens to a program while a computer sleeps, or a browser holds a page in the background: a long time passes at once.

#algorithm("Skip time on a test clock", takes: [a time $d >= 0$])[
  + Let $e$ be the time of the clock $+ d$. Set the clock to $e$.
  + Advance the clock by 0.
]

So code that sleeps for 100ms in a loop runs once in `skip(1s)`, at the end of it. Code that waits for moments, with `clock.until`, catches up: it runs ten times at the end, one turn after the other, unless it looks at the time and leaves some out. And `frame()` gives `1s`.
A program that never becomes idle stops with #code-ref("turn.endless"): after 100 frames in a row, or after 10 000 rounds of "Advance" at the same time.

If two rendered components are given the same clock, its time passes in both, and the order of timers is common to them.

#limit("Rounds of a test clock at one time", "10 000")[A test in which more rounds come due without time passing, as in `while true { await clock.sleep(0s) }`, is stopped.]
#limit("Frames in a row in a test", "100")[A program that needs another frame after 100 without new input is stopped.]

=== The test numbers <tests-random>

`TestRandom(seed: s)` implements `random` with numbers that are the same every time, everywhere. They come from the generator SplitMix64. Its state is 64 bits, $s$ at first. All operations on it wrap around, and shifts fill with zeros.

#algorithm("The next number", gives: [`float()`])[
  + Add `0x9e3779b97f4a7c15` to the state, and let $x$ be the new state.
  + Set $x$ to ($x$ xor ($x$ shifted right by 30)) times `0xbf58476d1ce4e5b9`.
  + Set $x$ to ($x$ xor ($x$ shifted right by 27)) times `0x94d049bb133111eb`.
  + Set $x$ to $x$ xor ($x$ shifted right by 31).
  + The result is the number that the 53 highest bits of $x$ stand for, divided by $2^53$.
]

#example[With the seed 1, which is the default, the first six calls of `random.int(1, 6)` give 4, 5, 6, 3, 3 and 5.]

`secret` is made in the same way as outside of a test, of bytes that are the results of `int(0, 255)`.

A `TestRandom` has all functions of `random`. Outside of tests, the struct `Random(seed: s)` gives the same numbers in the same order.

== Rendering <tests-render>

`render C(args) with { … } at (w, h)` makes a live instance of `C` in a window that nobody sees. It can stand only in tests.

- The arguments are those of a normal call, evaluated once. No handler is needed for events, also not for those that the component demands.
- The window has the size `w` by `h`, or 1280px by 800px. It has one device pixel per `px`, isn't dark, and goes from left to right. The theme is that of the app, or the one of a program without an `app`.
- `with` lists services and contexts, and stands before `at`. `name: value` gives one a value; `name` alone is short for `name: name`. `dark`, `reduced_motion`, `can_hover`, `direction` and `motion` can be given too. Without them, `can_hover` is `true` and the others are `false` or `.left_to_right`. `theme` sets the theme.
- An entry whose value is a call of a service makes a new instance, when it is first needed. One with an instance, such as `clock` above, uses this one.

It has the type `TestView<C.Event>`. #term("event type")[`C.Event`] is an enum with one case for each event of `C`, in the order of declaration, whose payload has the parameters of the event. If `C` has type parameters, the enum has the ones that the call infers.

After `render`, and after each function in this chapter that does something, the program runs until it is idle, as defined in #sec("tests-clock"). So the next line of the test sees the outcome.

#error-rule("test.outside_test")[`render` or `expect` is used outside of a test.]
#error-rule("test.with")[An entry of `with` is neither a service, a context nor one of the names above, or is there twice, or its value has another type.]

#example[
```mosaic
import std.test.{TestClock}

component Search {
  consume clock
  state query = ""
  event search(query: string)
  TextInput(label: "Search", value: query, on change(v) { query = v })
  watch query {
    await clock.sleep(300ms)
    search(query)
  }
}

test "searches once after typing stops" {
  let clock = TestClock()
  let view = render Search() with { clock } at (390px, 844px)
  view.find(.text_field, "Search").type("rust")
  clock.advance(299ms)
  expect view.events == []
  clock.advance(1ms)
  expect view.events == [.search("rust")]
}
```]

The value `v` that `render` gives has these members:

#table(
  columns: (auto, 1fr),
  table.header[Member][Meaning],
  [`v.events`], [The events that the component has sent, oldest first, also those with a handler],
  [`v.text`], [All texts, as below],
  [`v.find(r, l)` `v.find_all(r)` `v.has(r, l)` `v.by_id(s)`], [See #sec("tests-finding")],
  [`v.press(k, m)`], [The key `k` with the modifiers `m` goes down and up (#sec("input-keyboard"))],
  [`v.hold(k, m)`, `v.release(k)`], [The same in two steps. A key that is held doesn't repeat, and one that isn't held can't be let go: then nothing happens],
  [`v.shortcut(s, shift)`], [The same for the key that types `s`, with the shortcut key, and with Shift if `shift` is `true`. It is `false` by default],
  [`v.press_text(s, m)`], [The key that types `s` goes down and up with the modifiers `m`, which are none by default. With Shift, `s` is in capitals. With Alt, Control or Meta, nothing is typed; without them it is as with `v.type`],
  [`v.type(s)`], [Each grapheme cluster of `s` is typed, one after the other, as with a keyboard. `"\n"` is Enter],
  [`v.select(a, b)`], [In the `TextInput` with the focus, the user selects from the place $a$ to the place $b$, where the caret is then],
  [`v.compose(s)`, `v.finish(s)`], [An input method shows `s` in the `TextInput` with the focus, in place of what it showed before, and then ends composing with the text `s`. An empty `s` takes back what is composed (#sec("text-editing"))],
  [`v.paste(items)`], [The user pastes while these `DropItem`s are on the clipboard (#sec("input-paste")). No handler for `key` hears of it],
  [`v.resize(w, h)`], [The window gets this size],
  [`v.hide()`, `v.show()`], [`window.visible` and `window.active` become `false`, or `true` again, in one turn (#sec("apps-windows")). Then `hide` lets go of the keys that are held. If it is so already, nothing happens. A hidden window can still be used and looked at],
  [`v.close()`], [Whether the window would close if the user closed it. It is `false` if a call of `window.closing()` waits in it, and all of these end then (#sec("async-builtin")). The window stays in both cases, and so do those of other values],
  [`v.open(s)`], [The system opens the address `s` with the program (#sec("apps-arrivals")). `false`, and nothing happens, if it isn't an address of the app, or the program uses neither `router` nor `arrivals`],
  [`v.open_files(p)`], [The system opens the files with the paths `p` together with the program (#sec("apps-arrivals"))],
  [`v.restart()`], [Closes the program and opens it again, as below],
  [`v.settle()`], [Time passes until nothing moves, as in #sec("tests-moments")],
  [`v.spoken`], [What a screen reader says, as below],
  [`v.announced`], [A list of what a screen reader was told with `window.announce` (#sec("async-builtin")), and while something was carried without a button (#sec("input-carry")), the last at the end. It has at most the last hundred],
  [`v.title`], [What components say with `page(title: …)`, by the rule in #sec("components-page"), or `""` if none says a title],
  [`v.matches_picture(s)`], [Compares pixels, as in #sec("tests-expect")],
)

=== Closing and opening again <tests-restart>

`v.restart()` shows what a program remembers. Whoever has `v` sees the new instance through it.

#algorithm("Restart a rendered component", takes: [the value $v$ of a `render`])[
  + Run until idle.
  + Remove the instance and all that belongs to it, as when a window is closed.
  + Remove the services that this `render` has made because neither its `with` nor the test gives them, the last made first. `clock`, `random` and services that another component on a screen uses stay.
  + Render the component again, in a window of the size that the old one had at last, with the arguments, services and contexts that the `render` was given. They aren't evaluated again.
  + Run until idle.
]

What `storage`, `files` and `clipboard` hold isn't a part of the program, so it is still there. `v.events` begins anew, the router is at its start, and a `Found` from before is gone.

#example[
```mosaic
component Editor {
  consume storage
  state text = storage.get("draft") ?? ""
  TextInput(label: "Letter", value: text, on change(new) {
    text = new
    storage.set("draft", new)
  })
}

test "the draft is still there" {
  let view = render Editor()
  view.find(.text_field, "Letter").type("Dear Ana")
  view.restart()
  expect view.find(.text_field, "Letter").value == "Dear Ana"
}
```]

== Moments of a motion <tests-moments>

With `motion: true` after `with`, motion in a test takes its time (#sec("views-motion")). That time is the one of the test clock. It passes only in `clock.advance`, `clock.skip`, `v.settle()` and `f.drag` with `over`.

"Advance a test clock" makes more frames then. While something moves, there is one each 16ms from the time at which it begins, in one order with the timers, and one at its end. Views that repeat their motion get only the last of these, because what they look like follows from the time alone.
In "Run until idle", a frame isn't needed because something moves.

`v.settle()` advances the clock by 16ms as long as a transition, `enter`, `exit`, a view on its way to its place, or a scroll isn't at its end. Repeating motion doesn't count. After 10s the test fails with `test.waits`, and the message names what still moves.

`f.shown` is what is painted as of the last frame:

#table(
  columns: (auto, 1fr),
  table.header[Member][Meaning],
  [`box`], [The box in the window with all that moves, scales and turns it. If it is turned, the smallest box around it],
  [`opacity`], [That of the view times those of all views around it, up to the layer that it is in],
  [`scale` `rotate`], [Those of the view itself, with its `enter` or `exit`],
)

`f.bounds` is the box that the view has when all that moves is at its end, repeating motion is at its start, and views on their way out are gone. Conditions about widths hold as they do at the moment.

A view on its way out isn't found any more, but `shown` of one that was found before works until it is gone.

#error-rule("test.motion")[`motion` is given and isn't `false`, and neither this `with` nor that of the test gives a `TestClock` as `clock`.]
#limit("Time that `settle` waits", "10s")[A motion that takes longer needs `clock.advance`.]

== Finding views <tests-finding>

=== The accessibility tree <tests-accessibility>

Tests find views in the same way as assistive technology: by role and label. The #term[accessibility tree] is made from the nodes on the screen. It is part of the observable behavior.

Left out are nodes with `hidden` or `inert`, those that a `layout` hides, those on their way out, all nodes inside of these, and everything behind a modal layer.
Each other node becomes an _item_ if it has a role by this table. If not, the items inside it take its place.

#table(
  columns: (1fr, auto),
  table.header[Node][Role],
  [any with a `role` other than `.generic`], [that one],
  [`TextInput`], [`.text_field`, or `.search_field` with `input: .search`],
  [has an `href`], [`.link`],
  [has a handler for `click`], [`.button`],
  [`Text` with a `level`], [`.heading`],
  [other `Text` that isn't empty], [`.text`],
  [`Image` or `Icon` with a label that isn't empty], [`.image`],
  [other `Image` or `Icon`], [none],
  [`Scene3D` and things in space], [see #sec("space-picture")],
  [any other with a label that isn't empty], [`.group`],
)

- _Label:_ the argument `label`. Without it, for `.text`, `.heading`, `.link`, `.button`, `.checkbox`, `.switch`, `.radio`, `.option`, `.tab`, `.menu_item`, `.tree_item`, `.cell` and `.column_header`, the texts and the labels of pictures inside, in tree order, with a space in between, but not what is in a `Layer`. For others it is `""`.
- _Value:_ for a text field its text, or as many `•` as a `secure` one shows. For others `value_text`, or else `value_now` as text, unless it is 0 and `value_min` equals `value_max`: then nothing was given.
- _Inside_ an item whose label comes from its texts, only controls are items. So a clickable row with a button has the button inside, and not its texts. A `Layer` inside has all of its items.
- `hint`, `level`, `checked`, `selected`, `expanded`, `disabled`, `focused`, `value_min`, `value_max` and `live` are given as they are. `disabled` holds for everything inside too.

#choice[What assistive technology is told in addition: the text next to a control as its name if it has none of its own, a description, what a control opens or changes, which one of how many an item is, and places in texts. `find` doesn't use any of it.]

=== Searching <tests-searching>

- `find(r, l)` gives the item with the role `r` whose label is equal to `l`. If `l` is `""`, any label fits. If there isn't exactly one, the test fails.
- `find_all(r)` gives all items with this role, in tree order.
- `has(r, l)` is `true` if `find` would find at least one.
- `by_id(s)` gives the node with the `id` `s`, also if it is no item. If there isn't exactly one, the test fails.

The result has the type `Found`. It stands for the node, not for a copy: `text`, `checked` and so on are read anew each time. If the node is removed later, using it is #code-ref("test.gone").

#table(
  columns: (auto, 1fr),
  table.header[Member][Meaning],
  [`f.click()`], [The mouse goes to the middle of the part of the box that can be seen; the primary button goes down and up],
  [`f.click(at: p)`], [The same at a place in the box: `p` counts from its start and its top, so `x` grows toward the end. If that place can't be seen, it is `test.gone`],
  [`f.context_menu()` `f.context_menu(at: p)`], [The same with the secondary button],
  [`f.double_click()`], [Two clicks at the same time, the second with `clicks: 2`],
  [`f.hover()`], [The mouse goes there],
  [`f.focus()`], [The view gets the focus as from code. If it can't have it, that is `test.gone`],
  [`f.type(s)`], [For a text field: gives it the focus, selects all of its text, and types `s` over it. With `""` the text is deleted],
  [`f.drag(by: p, over: d, to: g)`], [The mouse goes to the middle, presses, moves by `p` in ten equal steps, and lets go. With another view `g` as `to`, it moves to the middle of what can be seen of that, and `p` further. Without `by`, `p` is no movement. As in events, `x` grows toward the end. With an `over` that isn't `0ms`, there is a step for each 16ms or part of that, and before each of them the clock goes on by an equal part of `d`],
  [`f.drop(items)`], [Files and text from another program, a `List<DropItem>`, are dragged to the middle and let go there],
  [`f.scroll(by: p, modifiers: m)`], [The wheel turns by `p` while the mouse is over the middle, and `x` grows toward the end too. The keys in `m` are held],
  [`f.pinch(times: t)`], [Two fingers go down beside each other, as far on both sides of the middle. In ten equal steps they move until they are `t` times as far apart, and are lifted],
  [`f.find(r, l)` `f.find_all(r)`], [The same as for the whole screen, among the items inside this view. The view itself isn't one of them],
  [`f.text`], [All texts inside it, or its own],
  [`f.label` `f.value`], [As in the accessibility tree],
  [`f.checked` `f.selected` `f.disabled` `f.focused`], [Whether it is. `.mixed` counts as not checked],
  [`f.bounds`], [Its box in the window, before rounding, where it is without motion (#sec("tests-moments")), with the offsets, `scale` and `rotate` of itself and of the views around it. If it is turned, the smallest box around it],
  [`f.shown`], [How it is painted at the moment, as in #sec("tests-moments")],
)

Before the mouse goes to a view, each `Scroll` around it moves as little as needed to show it. If the view is somewhere else when the mouse has come, because something that the mouse has left is smaller now, the mouse goes there too. If then something is hit there that neither is the view nor in it, the test fails with `test.gone`, because a person couldn't do it either.
Clicking a disabled control is possible, and nothing happens, as in reality.

*Text.* `text` has the texts of all `Text` nodes in tree order, and for each text field what it shows: its text, one `•` for each grapheme cluster of a `secure` one, or its placeholder. Nodes that are left out of the accessibility tree are left out here too. But a view that a test has found is looked at even if a modal layer is in front of it.
Between two texts there is a space if they are next to each other, that is, if the heights at which their boxes are have more than half of the height of the less high box in common. Otherwise there is a line break. Texts are given in full, also where they are cut.

*Spoken.* `spoken` has one text for each item, in tree order. It has these parts, without the empty ones, joined by `", "`:

+ the label;
+ the role as a word, with spaces for `_`, but not for `.text`, `.image` and `.group`; for a heading with a level, `heading level 2`;
+ the value;
+ `checked`, `not checked` or `partly checked`, `selected`, `expanded` or `collapsed`, `disabled`, as far as they are set;
+ the hint.

So a checkbox is `Buy milk, checkbox, not checked`. Real screen readers use other words and orders.

== Expectations <tests-expect>

`expect e` evaluates `e`, which has the type `bool`, once. If it is `false`, the test fails.
The message shows the source of `e`. If `e` is a comparison, also one with `== none`, it also has the values of both sides, and for `&&` the first part that is `false`.

*Pictures.* `matches_picture("name")` paints the window as with `.exact` fidelity and compares it with the file `name.png` in the folder of the module. The result is `true` if both have the same size and the same colors in all pixels. Pictures that the program names with `asset` are there in a test, and those from addresses aren't.
If there is no such file, it is written, and the result is `true`. If the result is `false`, the new picture is written to `name.new.png`.

== Exploration <tests-explore>

`explore C { … }` is an instruction for `mosaic explore`. It doesn't change the program.

#table(
  columns: (auto, 1fr),
  table.header[Clause][Meaning],
  [`vary p in xs`], [Make a variant for each value of the list `xs`. Several `vary` give all combinations, the last one changing fastest],
  [`across p in xs`], [Show every variant with each of these values],
  [`judge a && b`], [What the variants are ranked by],
)

`p` is a property of the component, a token as in `theme.color.accent`, an input of the theme's look as in `theme.look.hue`, `self.width` or `self.height`, or one of `dark`, `direction`, `reduced_motion`, `can_hover` and `theme`. `xs` is a constant list with at least one value of its type.
Properties without a default and without a `vary` or `across` get a sample value.

#error-rule("explore.target")[What stands after `explore` isn't a component of the program, or it has type parameters. Or the name after `vary` or `across` is none of the above or appears twice, or its list is empty.]
#error-rule("explore.judge")[`judge` has something else than names from this list, joined by `&&`: `contrast`, `alignment`, `rhythm`, `hierarchy`, `balance`, `density`.]

The outcome is a picture of the variants with numbers, and for each number the edits to the source that would make it the actual look. A variant is left out, and counted in the report, if it breaks a rule of #sec("specs-always"), if text is cut without a sign or sticks out of its container, or if it looks the same as an earlier one at all sizes.

#limit("Variants in an exploration", "at least 256")[An implementation accepts explorations with at most 256 variants, counted with `across`.]

#choice[How the measures for `judge` are computed. They must be computed from the boxes and colors alone, the same each time, and the report shows their numbers. Which sample values are used.]
