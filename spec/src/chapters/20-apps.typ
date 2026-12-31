#import "../lib/spec.typ": *

= Apps, targets and fidelity <apps>

An `app` says what is built: its name, its theme, its windows and places, and the targets it runs on.
This chapter defines them, what may differ between targets, and what `optimize` may and can't change.

== The app <apps-declaration>

```mosaic
app Notes {
  id = "com.example.notes"
  title = "Notes"
  targets { web, macos, terminal }
  route "/" => NoteList()
  route "/notes/:id" => Note(id: route.id)
  window Main(width: 960px, height: 640px, min_width: 320px) { Router() }
}
component NoteList { "All notes" }
component Note { property id: string = ""; "Note $id" }
```

Settings have the form `name = e`, with a constant expression, except for `text_scale` and `run`:

#table(
  columns: (auto, auto, 1.1fr, 1.6fr),
  table.header[Setting][Type][Without it][Meaning],
  [`id`], [`string`], [`"app."` and the name of the package], [Tells the app apart from others on a device: parts of letters, digits and `-`, joined by dots. The texts of `storage` and the relative paths of `files` belong to it, also where several apps are on one site: another `id` begins with nothing],
  [`title`], [`string`], [the name of the `app`], [Its name for people],
  [`version`], [`string`], [that of the package], [Its version for people],
  [`icon`], [`string`], [a plain icon], [A PNG or SVG file, relative to the package],
  [`site`], [`string`], [none], [Where the app is on the web, such as `https://ana.example` or `https://example.com/notes`. See `url.full` in #sec("apps-files")],
  [`theme`], [`Theme`], [`Plain`], [See #sec("style-themes")],
  [`dark_theme`], [`Theme`], [made from `theme`], [See #sec("style-themes")],
  [`terminal_theme`], [`Theme`], [`TerminalTheme`], [The theme for the target `terminal`],
  [`terminal_dark_theme`], [`Theme`], [made from `terminal_theme`], [The same for terminals that say that their background is dark. `dark` says there what the terminal says, and is true if it says nothing],
  [`text_scale`], [`float`], [`system.text_scale`], [That, or `1` for an app that doesn't follow the size of text of the person: see below],
  [`fidelity`], [`Fidelity`], [`.balanced`], [See #sec("apps-fidelity")],
  [`optimize`], [`Optimize`], [`.balanced`], [See #sec("apps-optimize")],
  [`schemes`], [`List<string>`], [`[]`], [How the app's own addresses begin: with `["todo"]`, the system opens `todo:/lists/7` with it. See #sec("apps-arrivals")],
  [`file_types`], [`List<FileType>`], [`[]`], [The kinds of files that the system opens with it. See #sec("apps-arrivals")],
  [`once`], [`bool`], [whether there are `schemes`], [Starting the app again gives the one that runs what the second was started for. See #sec("apps-arrivals")],
  [`camera_reason`, `location_reason`, `microphone_reason`], [`string`], [none], [Why the app wants what the system asks the person about, as a sentence for them. See below],
  [`run`], [a function], [windows], [The program is this function, for the command line: see #sec("apps-run")],
)

`provide s = e` gives the whole app an implementation of the service `s` (#sec("async-provide")), or a value for the context `s` (#sec("components-contexts")).
`on stop(p) { … }` runs when the program has stopped (#sec("execution-last-moment")).

*The size of text of the person.* Texts and controls are as large as the person has chosen for all programs of the device, unless the app says `text_scale = 1`. Let $s$ be the size that is chosen there, where 1 is the usual one. The program takes the nearest of the steps 1, 1.15, 1.3, 1.5, 1.75 and 2. In all themes, also in those of parts, the lengths of the tokens `control.*` are the values of the theme multiplied by this step $k$ and rounded to half a pixel. So are the fields `size` and `line` of the tokens `font.*` whose `size` $f$ is at most 16 px. In a larger font, for a $k$ above 1, both are multiplied by $max(f, 16 k + (f - 16) / 2) / f$ instead, so that titles grow less than text to read. A token that is made from others is made from their new values, except for those of `font.*` and `control.*` themselves, which are larger once and not twice. When the person chooses another size, the tokens change as they do between light and dark. Nothing else in a program is larger, such as a font that it makes itself.

On a page the step is always 1, because the browser makes its texts larger by itself, and in a terminal, which has one size of text. `mosaic prove` shows for an app that follows the size of text, and has a target whose system says one, that a statement holds in every step. For a package without an `app` it shows that for the usual size.

#error-rule("app.setting")[A setting has another name, appears twice, isn't constant, or has a value that it can't have. A value of another type is a `type.mismatch`.]
*Reasons.* The build of an app for `ios`, `macos` or `android` needs `location_reason` if the app uses the service `location` there, and the same for `camera` and `microphone`. It uses a service there if one of its functions can be reached from the windows, routes, `provide`s and `on stop` of the `app`, without what a comparison of `system.platform()` with a constant leaves out. The system shows the reason to the person, in the language of the app that fits. Nothing else needs a reason.

#error-rule("app.reason")[An app without the reason is built for such a system, or a reason is there and has no characters but white space.]
#error-rule("app.duplicate")[The package that is built has more than one `app`. Those of dependencies don't count.]
#error-rule("app.provide")[`provide` in an `app` names something that is neither a service nor a context, or something that was given before, or the `locale`.]

*Without an `app`,* the program consists of one component $C$, with the defaults of all settings, and one window that shows `C()`:

+ the component with the name `App`, if there is exactly one in the package;
+ otherwise the only exported component of the package.

#error-rule("app.missing")[A package without an `app` is run or built, and there is no such component, or it has a property without a default. A package without `app` can be checked, tested and used by others.]

== Routes <apps-routes>

A #term[route] is a pattern for places in the app, and the view that is shown there. A route can also be a file (#sec("apps-files")).

The place is a text like `/notes/17?sort=date#end`: `router.path`. `router.push`, `replace` and `back` change it.
A text for them that doesn't begin with `/` is relative to the current place, as the address of a link is on a page of a browser (RFC 3986). At this place, `?sort=name` means `/notes/17?sort=name`, `#top` means `/notes/17?sort=date#top`, `18` means `/notes/18`, and `../` means `/`. So the current place always begins with `/`.
`push(p)` does nothing if `p` is the current place. `back()` goes to the place before, if there is one. `back(to: p)` goes to the last time that `p` was shown and forgets what came after it, and if `p` isn't in the history, it is the only place in it afterwards.
These three are wishes: a watch of the service carries them out, in the order of the calls. So it happens in the turn of the call and after the code that called them, and this code still reads the old place.
A link whose `href` begins with `/` or `#` (#sec("input-controls")) goes to `router.push`, on every target. For addresses that the system opens with the program, see #sec("apps-arrivals"). So `href: "/notes"` is all that a link needs.
A pattern starts with `/`. Between its `/`s, each part is either a fixed text or `:` and a name. The last part can also be `*` and a name.

#algorithm("Match a route", takes: [a pattern and a place], gives: [the values of the names, or no match])[
  + Cut off the place at the first `?` or `#`. If more than `/` is left and it ends with `/`, cut that off too.
  + Split both at each `/`. The numbers of parts must be equal. If the pattern ends with a `*` part, the parts before this one are matched with as many parts of the place, which can't have fewer.
  + Decode the `%` sequences in each part of the place, and in the fixed parts of a pattern with values (see below). If one isn't valid UTF-8 afterwards, there is no match.
  + A fixed part must be equal to the part of the place, also in upper and lower case. A name after `:` takes the part, which can't be empty. A name after `*` takes all parts that are left, joined by `/`, or `""` if there are none.
]

The first route of the app that matches the place is the _current_ one. The expression after `=>` is a call of a component. In it, `route.x` is the value of the name `x`, a `string`. Apart from this, the arguments are constant expressions.

*The scroll of the page.* `router.position` is where the page is scrolled to, and `router.scrolled(p)` remembers it. When `router.history` changes, the position of the place that is left is kept with it, and the new one is, by the first of these that holds:
- for a place that is in the history already, or that the user goes forward to: the position kept with it, as `ScrollPosition.at` (#sec("layout-scroll")), so that it waits for content that isn't there yet;
- for a place that replaces the last one, has the same path and no `#`, and differs in what is after `?`: the position as it is;
- for a place with a `#`: the first view whose `id` is the text behind it, without its `%` sequences, at the top edge. If there is none, a new page begins at its top until there is one, and a page that was shown already stays where it is;
- otherwise the start.
`push(p)` with the current place goes to its part again, if it has one.

*`PageScroll`* of the library is a `Scroll` with this position. A `Scroll` in whose block `Router()` is written, not inside another `Scroll` or a `Layer` and without `position`, `stick_to_end`, `axis` and `use`, is a `PageScroll`. `SidebarLayout` has one around its content. One whose content isn't higher than itself remembers nothing.

The built-in component `Router` shows the view of the current route. It has no root view of its own. In the view of a route, a `Router` would show this view again, without an end, so a view that always shows one is an error (`component.endless`).

- If another route becomes the current one, the old view is removed, and the new one is made.
- If the same route stays, but its values differ, the instance stays and gets the new properties. So a component for `/notes/:id` can load the next note with `async computed` alone.
- If no route matches, `Router` shows nothing, and says so in a development build.

#error-rule("route.pattern")[A pattern doesn't start with `/`, has an empty part, ends with `/`, has `?`, `#` or `%`, has a `:` in another place than at the start of a part or a `*` in another place than at the start of the last one, or has a name twice. The pattern `/` is allowed.]
#error-rule("route.value")[`route.x` is used for a name that the pattern doesn't have, or `route` outside of a route.]
#error-rule("route.unreachable", severity: "warning")[An earlier pattern matches every place that this one matches, or in a `for` every place of all items. This isn't said of files, which are there at their addresses whatever `Router` shows.]
#error-rule("route.none")[`Router` is used, and the app has no route.]

*Routes for each item of a list* stand in a `for`, which can stand in another one: `for p in e { route … }`. The list and the values in the patterns, such as `route "/${post.name}" => …`, are constant expressions. They can use the names of the loops around them, and so can the expression after `=>`.

- The route stands for one pattern for each item, in the order of the items, at the place where it is written. A value is put into its pattern as it is: a `/` in it begins another part, and any other sign means itself, also `:`, `*` and `%`. So a pattern can begin with a value that begins with `/`.
- The view of each item is a page of its own. When the place changes from one item to another, the old view is removed and a new one is made.
- `if` and `match` can't stand around routes. `for post in posts.filter(p => !p.draft)` leaves some out.

#error-rule("route.constant")[The list of a `for` around routes, or a value in a pattern, isn't a constant expression or can't be computed by the compiler. This is also the error for what is in a file.]
#error-rule("route.address")[With its values, a pattern isn't an address: it doesn't begin with `/`, has nothing between two `/` or behind the last one, has a part `.` or `..`, or has a `?`, a `#`, a `\` or a control character.]
#error-rule("route.duplicate")[A route in a `for` gives an address that it or another route has given, or one that differs from such an address only in upper and lower case. A file has the address of another route. Or a route has an address inside of that of a file, as `/a/b` is inside of `/a`. In a build for the web, this is also the error for a route with the name of a file or a folder that the build writes itself, such as `/app.js`.]

*Before the page changes.* While a call of `router.leaving()` waits, a wish that leads to another page isn't carried out, whether it comes from the program, from a link or from the buttons of a browser. Another page is a place that differs before the first `?` or `#`. If something still waits when the turn of the wish is over, all these calls end in the next turn with a value `Leaving`, whose `path` is the place that was wished for, and the place stays as it is. If nothing waits any more, the wish is carried out then. Of several wishes in one turn, the last one is given.
`router.leave(way)` carries out the wish in a `Leaving` without asking, whoever waits. A `Leaving` that is dropped does nothing. When the user goes back or forward in a browser and the page stays, the browser goes back to the address of the page that is shown.

*`Redirect(to: p)`* of the library is a view that calls `router.replace(p)` when it is made and shows nothing. `for (old, now) in moved { route "$old" => Redirect(to: now) }` keeps old addresses alive.

#error-rule("route.circle")[Routes that show only a `Redirect`, with addresses that are written out, lead to each other in a circle. What stands behind a `?` or a `#` and a `/` at the end make no difference.]

*Links.* An address that begins with `/`, up to the first `?` or `#`, is _there_ if it is that of a file (see below), or if a route matches it whose pattern isn't only `*` and a name. So `/*rest` shows something for places that aren't there.

#error-rule("link.broken", severity: "warning")[The app has a route whose pattern is more than `*` and a name, and an `href` or the `to` of a `Redirect` is a written-out address that begins with `/` and isn't there.]

A build for release on the web looks at every address on the pages that it writes, `404.html` among them, and at those that a `Redirect` leads to, also if the program puts them together or writes them with the `site` in front. One that isn't there is an error of the build, with the same code. So is an address with a `#` and a name behind it if no view on that page has this `id`, as long as the page needs no script.

*On the web* the place is the part of the address after the host. The program starts at the place that was opened. Each entry of `router.history` is one in the history of the browser. If the user goes back or forward there, this is a cause that sets `router.history`.
*Elsewhere* the program starts at `/`. If it was started for an address of its own, that arrives as soon as the first window is open (#sec("apps-arrivals")).

#example[`/files` and `/files/a/b.txt` show `Folder`, with the paths `""` and `"a/b.txt"`. Every place that nothing else matches shows `NotFound`.
```mosaic-part
route "/" => Home()
route "/files/*path" => Folder(path: route.path)
route "/*rest" => NotFound()
```]

=== Routes that are files <apps-files>

If the expression after `=>` is no call of a component, the route is a #term[file] of the program: a constant expression with a `string` or `Bytes`. In a `for` there is one for each item.

```mosaic
import std.json
import std.url

struct Post { name: string, title: string, text: string }
const posts = [Post("rice", "Rice", "Wash it first.")]
component PostPage { property post: Post; Text(post.text) }
app Blog {
  site = "https://ana.example"
  for post in posts {
    route "/${post.name}" => PostPage(post: post)
    route "/${post.name}.txt" => post.text
  }
  route "/all.json" => json.encode(posts.map(post => url.full("/${post.name}")))
}
```

- `http.get(a)` with an address $a$ of a file gives a `Response` with the status 200 and what is in the file, on every target and in tests, without a network. A query and a fragment of $a$ don't count. Its `body` follows from the bytes as that of any other answer (#sec("async-builtin")).
- On the web each file is also written beside the pages, at its address, and the browser opens a link to it. The type that a server gives it follows from the end of its name.
- A file is no place in the app: `Router` never shows one.

`url.full(p)` is the setting `site` without a `/` at its end, followed by $p$, if $p$ begins with a single `/`, and otherwise $p$. For an address that begins with `/` and is that of no file, `http.get` and `http.post` ask the server that the page came from on the web, and elsewhere `url.full` of the address. Without `site`, the answer elsewhere is the error `status` with 404.

`url.join(f, l)` is the address of the link $l$ on the page $f$, by the rules of the URL standard for an address with a base. If $f$ begins with a single `/`, so does the result, unless $l$ has a host of its own.

#error-rule("route.kind")[The expression of a route is neither a view nor a `string` or `Bytes`.]
#error-rule("route.file_name")[The pattern of a file has a part with `:` or `*`.]
#error-rule("site.address")[`site` doesn't begin with `https://` or `http://` and the name of a host, or has a `?`, a `#` or white space.]
#error-rule("site.missing")[The package uses `url.full` or `feed.write`, and its `app` has no `site`.]

=== Feeds and facts <apps-feeds>

`feed.write` of `std.feed` gives a feed in Atom (RFC 4287), with an element `entry` for each item of `entries`, in their order. The address $a$ of an entry, or of the feed, is `url.full(a)`, with a `/` at the end of its path if $a$ begins with a single `/`: that is where the page has its file (#sec("apps-first-screen")). It is the `id` and the `link`. `updated` is midnight in UTC of the day of an entry, and for the feed that of the latest one. `feed.escape(s)` writes `&`, `<`, `>`, `"` and `'` as entities, and leaves out the characters that XML 1.0 doesn't allow.

The other functions of `std.facts` give `Json` in the words of schema.org, for `about` in #sec("components-page"). A text that is empty and a value that is `none` have no field.

`facts.is_open(hours, zone: z, at: t)` is `true` if one of the `hours` holds at the day $d$ and the time $u$ that clocks in the time zone $z$ show at $t$. An `Hours` with `from < to` holds if `days` contains the weekday of $d$ and `from <= u && u < to`. Any other goes on into the next day: it holds if `days` contains the weekday of $d$ and `from <= u`, or that of the day before and `u < to`.

$z$ is a name of the time zone database, such as `Europe/Vienna`, and the system says how far its clocks are from UTC at $t$. If it doesn't know the name, the result is `false`. #choice[Systems have different versions of that database, so the result can differ for a time zone whose rules have changed.]

#error-rule("zone.unknown", severity: "warning")[The argument `zone` of `facts.is_open` is a literal that is no name of the time zone database.]

== What the system opens <apps-arrivals>

Outside of the web, the system can open an address or files with the program, while it runs or to start it. The packages register the `schemes` and `file_types` of the `app` for that.

A _scheme_ is a small letter and then at least one more small letter, digit, `+`, `-` or `.`. An #term[address of the app] is a text of at most 65536 bytes without control characters that has, after spaces at both ends are taken away, one of the `schemes`, whose letters may be large there, and a colon. What follows the colon, without the slashes that it begins with, is a place in the app when one `/` is put before it, unless it begins with `\\`. So `todo:/lists/7`, `todo://lists/7` and `TODO:lists/7` all lead to `/lists/7`. Any other address does nothing.

When the system opens an address of the app, `arrivals.arrive(p)` is called with the place $p$, in a turn of its own. A program that doesn't use the service `arrivals` gets `router.push(p)`, and one that uses neither gets nothing. By default, `arrive` does this:

- If calls of `arrivals.place(q)` wait, and the parts of $p$ and $q$ before the first `?` or `#` are the same, the one of them that has waited longest ends with $p$, and nothing else happens. The next address goes to the next one.
- Otherwise it calls `router.push(p)`, so a call of `router.leaving()` can keep the page.

`arrivals.listen(q, w)` is for an answer that comes through a browser on the same computer. It opens a port that the platform chooses, which only this computer can reach, and calls the function $w$ with the address `http://127.0.0.1:`$n$$q'$, where $n$ is the port and $q'$ the part of $q$ before the first `?` or `#`. The call gives what $w$ gives, and the port is closed when $w$ has ended or is cancelled. Meanwhile:

- If a browser asks for a place with the part $q'$ with `GET`, it gets a page that says that people can go back to the app, with nothing of the place in it and `Cache-Control: no-store`. If a call of `arrivals.place` waits for $q'$, it ends with the place, as above. Otherwise the place is forgotten, and `router` never gets it.
- Everything else is answered with 404 or not at all, and the port stays open.

#choice[A connection has 10 seconds and 64 KiB to say what it wants, and 16 can be open at once.] On `web`, `ios` and `android`, and where no port can be opened, the call gives `none` and never calls $w$. In a test the port is 51004, nothing is opened, and `arrivals.arrive(p)` or `v.open(s)` takes the place of the browser.

`FileType(name, endings, mime, is_own)` is a kind of file, with at least one ending of letters and digits. `is_own` says that the program has invented it. When the system opens files with the program, `arrivals.arrive_files(paths)` is called once for those that were opened together. `arrivals.opened()` waits for such a group and gives its files, as `files.entry` gives them, without those that aren't there. If none of them is, it waits for the next group. Groups wait until somebody asks, in their order. At most 100 wait: when another one comes, the oldest is forgotten.

With `once`, whoever starts the program on `linux` or `windows` while it runs already for the same user gets the one that runs, with the addresses and files that the second start was for, and the second one ends before it has done anything. #choice[If the one that runs doesn't answer soon, the second one goes on as if it were alone.] The other systems start a program only once anyway.
While the program is ending, it takes nothing any more, so the second one goes on; while `window.closing()` keeps its window, it takes what comes as always, and whoever ends it after that has seen it.

Anybody can have the system open an address, whatever is in it. #note[So an app must not change, send or buy anything only because it was opened at a place.]

#error-rule("app.files_unasked", severity: "warning")[The app has `file_types`, and nothing in the package mentions `arrivals.opened`.]

== Windows <apps-windows>

`window Name(args) { … }` declares a window with its content. The content is a block that shows one thing, like the root block of a component (#sec("components-instances")). `state`, `consume` and other members belong in a component.

#table(
  columns: (auto, auto, auto, 1fr),
  table.header[Argument][Type][Without it][Meaning],
  [`title`], [`string`], [the title of the app], [Shown where the platform shows titles. A component can say another one with `page` (#sec("components-page"))],
  [`width` `height`], [`px`], [1280 and 800], [Size of the content when it is opened for the first time. If the screen is smaller, as large as it allows],
  [`min_width` `min_height`], [`px`], [0], [People can't make it smaller than this],
)

An app without a `window` has one with `Router()` as its content.

#error-rule("app.window")[A window has another argument, one that isn't constant, or a minimum above the size; or an app has neither a window nor a route; or two windows have the same name, or names that are the same value of `AppWindow`.]

- The first window is there when the program starts. Making it is the first turn. The others open when `window.open` asks for them (#sec("apps-more-windows")).
- A window has its `width` and `height` on `macos`, `windows` and `linux`. On the other targets there is one window. It has the size that the device or browser gives it, and the sizes above have no effect.

- The content of a window lies beside what the system covers: a clock, a camera, rounded corners, a keyboard on the screen. The background of the window goes to its edges.
- Each window has its own scene, focus, size, `dark` and `direction`. `window.width` and so on are those of the window in which the instance is. Services are common to all.
- `window.visible` is `false` while the window is minimized, or is in a tab or a program in the background. A window behind another one is visible. `window.active` is `true` if the window is visible and has the keyboard, so at most one window of a program is active. In a service, each of them is `true` if it is for any window; while no window is open, they stay as they were.
- `window.full_screen` says whether the window fills the screen, without a title bar. The user can change that at any time, so what a view shows must come from this cell, and not from the last `window.set_full_screen`. In a service, it is `true` if it is for any window. It is `false` in a terminal, and where the window isn't the program's own.
- `window.visible` and `window.active` are `true` when a window opens in front. They change in a turn of the window. If the window loses the keyboard with that, keys are let go (#sec("input-keys")) after this turn. Where the system stops programs in the background, as on phones, it does so after the turn in which `window.visible` becomes `false`: what a `watch` gives to `storage` there is kept.
- In a terminal these two are `true`, except while the terminal reports that it doesn't have the keyboard, or the program is suspended.
- Closing a window removes its content (#sec("execution-life")). Closing the first one ends the program, and closing another one doesn't.

=== Windows that open later <apps-more-windows>

`window.open(which: AppWindow)` opens a window of the app, or brings it to the front if it is open. A value of `AppWindow` is one of the windows that the `app` of the package declares. `.settings` is `window Settings`, and `.note_list` is `window NoteList`: the name of the value is that of the window with small letters, and with `_` where a new word begins. Such a value can be kept, compared and given on.

```mosaic
import std.ui.{Button}

app Notes {
  window Main { App() }
  window Settings(width: 480px, height: 560px) { SettingsPage() }
}

component App {
  consume window
  Button("Settings", on click => window.open(.settings))
}

component SettingsPage { Text("Settings") }
```

#error-rule("window.unknown")[A value of `AppWindow` has a name that isn't one of a window of the `app`, or the package has no `app` with windows.]
#error-rule("window.unopened", severity: "warning")[No code has the value of a window that isn't the first one.]

- There is at most one of each window. A window that is opened again after it was closed begins anew: its content has the states of a new instance.
- On `macos`, `windows` and `linux`, the window opens after the turn that asks for it, with its title and size, and has the keyboard if the system gives it.
- Elsewhere, and in tests, it _covers_ the first window. So it does in a program that is a part of another one. The content is then in a modal layer that is as large as the first window, with the role `.dialog` and the title of the window as its label, and with a button that closes it. Escape closes it too, and so does going back on Android. `window.width` and the other values are those of the first window.
- Several can cover the first one. The one that was opened last is in front, and `window.open` puts one that is there already in front. `window.open` with the first window asks all that cover it to close.
- `window.close()` and `window.closing()` of an instance in a window that covers are about what covers. A press on its button, Escape and going back want to close it like the button of a window. If the first window is to be closed, the calls of `closing()` in it end too, as when the program ends.
- When what covers has closed, the view that had the focus before has it again.
- In a test, each component that is rendered has the windows of the `app` of the package. One that a tool shows alone, without the `app`, has none: `window.open` does nothing there.

== Programs for the command line <apps-run>

With `run = f`, the program has no window and no routes. $f$ is a function or a lambda of the type `async (List<string>) -> int` or `(List<string>) -> int`. It can have `needs`.

- The program calls $f$ in its first turn. The list has the words that the program was called with, without its own name.
- When $f$ has given a number, the program ends: running tasks are cancelled and their `defer`s run. The number is the exit code. If it is below 0 or above 255, the code is 1.
- The app runs on `linux`, `macos` and `windows`. Without `targets`, these are all.
- A relative path of `files` begins in the folder in which the program was started. `storage` is where it is for every app.
- `print` and `log` write to the standard error, so that the output has only what `cli` writes.

The program also ends, with the code that is the custom of the system, when it gets one of these signals or when nobody reads its output any more. Tasks are cancelled as above. If the program hasn't ended a second later, or if a second signal comes, it is ended at once.

#table(
  columns: (1fr, auto),
  table.header[Cause][Code],
  [Ctrl+C (`SIGINT`)], [130],
  [`SIGTERM`], [143],
  [`SIGHUP`], [129],
  [The output is a pipe that is closed], [141],
  [The output can't be written for another reason. The program says why], [1],
)

#error-rule("app.run")[The function takes or gives something else, an app with `run` has a window or a route too, or it names a target without a command line.]

=== The module `std.cli` <apps-cli>

#table(
  columns: (auto, 1fr),
  table.header[Of the service `cli`][Meaning],
  [`arguments`, `name`], [What $f$ gets, and how the program was called, without folders],
  [`is_terminal`, `is_typed`], [Whether the output is a terminal, and whether the input is one],
  [`print(s)`, `write(s)`], [Write to the output, with and without a line break at the end],
  [`complain(s)`], [Writes a line to the standard error],
  [`line()`], [Waits for the next line of the input, and gives it without its line break (`\n` or `\r\n`), or `none` at the end],
  [`input()`], [Waits for all that is left of the input. Bytes that aren't UTF-8 become U+FFFD],
  [`styled(s, ink, bold)`], [`s` in one of the colors of the terminal. It is `s` itself if the output isn't a terminal with colors or `NO_COLOR` is set],
)

In a program without `run`, there are no arguments and no input, `is_terminal` and `is_typed` are `false`, and what is written goes where `print` writes.

`cli.parse<T>(args)` reads the arguments into a value of `T`, which is a struct, or an enum with a value in at least one case.

- A field without a default is an argument by its position. It may be missing if its type is optional.
- A field with a default is an option. `dry_run` is written `--dry-run`, with its value in the next word or after `=`. A `bool` has no value: `--dry-run` is `true` and `--no-dry-run` is `false`.
- A list takes several arguments, or an option several times.
- An enum with a value in at least one case is a subcommand: the name of the case, and then the arguments for its values. Options of what is around it come before that name.
- After the word `--`, no word is an option.
- `--help` writes the help, which is made from the documentation comments, to the output and gives `.error(0)`.
- A mistake is written to the standard error, and gives `.error(2)`.

`cli.show<T>(view)` shows the view that `view(answer)` makes below the prompt, with the themes and the rules of the target `terminal`. It takes the whole width, and as many lines as it needs.

- The first call of `answer(v)` ends it: the result is `v`. `T` is `Codable`. The view is drawn once more after that turn, without the focus, and these lines stay where they are.
- The key Escape ends it with `none`, if nothing in the view handles that key.
- Ctrl+C ends the program as `SIGINT` does.
- It is drawn on the output if that is a terminal, and otherwise on the standard error. If neither is one, or there is no terminal to type in, the result is `none` at once, and `view` isn't called.
- One view is shown at a time. Another call waits until it has ended.
- If its argument is a lambda without types, `T` isn't written, and no optional is expected of the call, there is no answer: in `cli.show(close => view)`, `close` is a `() -> void` that ends it, and so does Escape. The result is a `bool`: `false` where the result would be `none` at once, and otherwise `true`.
- What the program writes meanwhile is written afterwards, in its order.

In a test, `render CliView()` renders what is shown at the moment.

#error-rule("cli.options")[`T` isn't such a type, or a field has a type that can't be written as one word, comes after an argument that takes all others, or is an option whose name is taken.]

#example[`remind --count=3 "Water the plants"`
```mosaic
import std.cli.{cli}
app Remind { run = main }
struct Options {
  /// What to say
  text: string
  /// How often
  count: int = 1
}
func main(args: List<string>) -> int needs { cli } {
  let options = match cli.parse<Options>(args) {
    case ok(options) => options
    case error(code) => return code
  }
  for _ in 0..<options.count { cli.print(options.text) }
  return 0
}
```]

== Targets <apps-targets>

`targets { … }` lists the targets that the app is made for: `web`, `macos`, `windows`, `linux`, `ios`, `android`, `terminal` and `device`. Without it, these are all but `device`, which is a small chip with a screen, and for which a program is only built if somebody asks for it.

#error-rule("app.target")[A name in `targets` isn't one of these or appears twice, or a build is asked for a target that the app doesn't list.]

All rules of the language are the same on all targets, unless they name one. The rest of this section lists these places.

#table(
  columns: (auto, 1fr),
  table.header[Target][Differences],
  [`web`], [The place is the address (#sec("apps-routes")). The first screen comes as HTML (#sec("apps-first-screen")). `window.close()` works only where the browser allows it. While `window.closing()` waits, the browser asks the user in its own words before it leaves the page, and the call goes on waiting],
  [`macos`], [The shortcut key is Command, elsewhere it is Control (#sec("input-keyboard"))],
  [`ios` `android`], [One window, without a mouse unless one is attached. Going back on Android calls `router.back()` if `can_go_back`, and otherwise leaves the app, which `window.closing()` can keep from happening. Nothing else that ends an app there waits for it],
  [`terminal`], [Lengths are whole cells (#sec("layout-rounding")). All fonts are the one of the terminal. Pictures, shadows, blur, `rotate` and `scale` can be left out or shown in a simpler way. Colors are the nearest ones that the terminal has],
  [`device`], [One window, as large as the screen. A build fails with `program.unsupported` if the program uses a function or a property that a chip can't do, such as `blur`, pictures or files. There are no views of the platform],
)

What a target doesn't have never stops a running program. A function that can't do its work says so by its result, as in the table of #sec("async-builtin").

== Fidelity <apps-fidelity>

`fidelity` says how alike the frames of one program are on its targets. Everything that isn't a matter of looks is the same at every level.

*The same at every level:* the nodes of the scene, their order and their properties; the texts; the accessibility tree; which events are sent for the same input to the same views; and the order of all effects.

#table(
  columns: (auto, 1fr, 1fr, 1fr),
  table.header[][`.native`][`.balanced`][`.exact`],
  [Layout], [Edges within 1px], [Edges within 1px], [The same edges],
  [Fonts], [Those of the platform], [Those of the theme], [Those of the theme],
  [Text is painted by], [the platform], [the platform], [Mosaic],
  [Controls of `std/ui`], [look and size of the platform], [the theme], [the theme],
  [Scrolling feels like], [the platform], [the platform], [the same everywhere],
  [On the web], [HTML and CSS, with form controls of the browser], [HTML and CSS], [a canvas, with elements for assistive technology],
)

To compare two targets, give both the same recording, window size and theme, and compare frames at the same moments when nothing moves.

+ *Edges within 1px.* Let $R$ be the edges that #sec("layout") gives without rounding, if the texts have the sizes that the platform measures. Each edge of each box differs from $R$ by at most 1px.
+ *Fonts of the theme.* With `.balanced`, the width of a line of text differs from the one with `.exact` by at most 0.5px or 0.5%, whichever is more. This holds for fonts that come with the program and not for `system` fonts.
+ *The same edges.* With `.exact`, each edge differs by at most 1/64px from $R$, and texts have the same sizes everywhere. One implementation has identical edges on all of its targets.
+ *The same pixels.* With `.exact`, on screens with the same number of device pixels to a `px`, each channel of each pixel differs by at most 8 of 255. Where an edge is within 1/64px of the middle between two device pixels, it can be painted at either.

So with `.balanced`, boxes on two targets match within 1px as long as texts break into lines at the same words and have the same widths. A text that is just a little too wide on one of them takes one more line there, and what is below it moves.

`Exact { … }` shows its content as with `.exact`, on every target. Its own box is laid out as everything around it.

*What no level promises:* how many frames are painted and when; how the platform draws title bars, menus, file dialogs, the cursor, selections and the keyboard on the screen; how far a flick of a finger scrolls, except for `.exact`; and what `platform` views show.

#note[`.balanced` is right for most apps. `.native` is for those that should look like the others on a device; their specs hold for all sizes of controls and texts, so test on each target. `.exact` costs more on the web: the page is larger, and text in it can't be found by the browser's search.]

== The first screen on the web <apps-first-screen>

A page contains the first screen as HTML, so that it can be seen before the script has been loaded. For the program this can't be noticed:

#judgment($"first"(p, v)$)[The first frame of the program $p$ for the visitor $v$, as #sec("execution") defines it, without any HTML.]

+ *When the script starts,* the program begins from its first turn, with the time, storage, fonts, size and address of the visitor. After this turn and its frame, the page shows $"first"(p, v)$, and everything goes on as without HTML. `mount`, tasks and requests run once, in the browser.
+ *Adoption.* The script uses the elements that are there instead of making new ones, where they fit. Where they don't, it corrects them before the browser paints the first frame of the program. It never shows a message or stops because of a difference.
+ *Input before that.* What was typed into a text field, chosen or scrolled is kept: after the first turn, it is given to the program as `change`. Links work as links. Other input is lost.

#algorithm("Make the HTML", takes: [a program and a place], gives: [elements])[
  + Make the root instance as in the first turn, in the interpreter, with the cells of the window, `dark`, `reduced_motion`, `can_hover`, the sizes from `Font.measure` (#sec("text-measure")), which are those of the visitor's fonts, and the results of all services _unknown_. `system.platform()` is `"web"`, `window.visible` and `window.active` are `true`, and `window.full_screen` is `false`.
  + No `mount`, `watch` or handler runs. `async computed` values are `loading`, and nothing is called for them.
  + If a block, or a `state` that a block shows, needs an unknown value, leave out this block.
  + Write the rest as HTML, with the styles that it needs.
]

There is one page for each pattern of a route without names, also for each item of a `for`, and one for all other places, for which `router.path` is unknown. Its name is `404.html`, because servers give a file of this name for addresses that they don't know.

*What stands in the head* of a page are the facts of #sec("components-page"): the title, the description, `listed: false` for search engines, `about` as `application/ld+json`, and a link for each address of `also`. With the setting `site`, there are also the address of the page as the only one that counts (`<link rel=canonical>`), and what is shown where people link to it, with whole addresses. A fact that needs an unknown value isn't in the page.

*The language.* In a program with `site` and one language, `locale` on a page is this language, for every visitor. Without `site`, and in a program with several languages, it is the nearest one for the visitor, with the visitor's region.

*With `site`* the build also writes `sitemap.xml`, with the addresses of all pages but those with `listed: false`, and `robots.txt`, which says where that is, if the site has no folder in its address. A route that is a file with one of these three names takes the place of what the build would write.

The page of a route that shows only a `Redirect` sends browsers to the other address by itself, without a script, and is in no `sitemap.xml`.

#choice[An implementation may write a block that depends on the size of the window or on `dark` in several forms, of which the styles show the right one. It may leave out more than it must, up to an empty page. It must not write anything that is only true for some visitors.]

== Optimization <apps-optimize>

`optimize` is `.balanced`, `.speed`, `.size` or `.memory`. `mosaic build --optimize size` wins over the app.

It is a wish and not a promise: it says what to prefer where speed, the size of the program and memory pull in different directions. It can't change the #t[observable behavior].
So at each setting, overflows, indexes and other reasons to stop are checked, with the same codes, and calculations with `float` give the same bits. A check can be left out only where it can't fail.

A build for release differs from a development build in one way only: messages for developers aren't shown, and a stop shows less about its cause.

#choice[A development build can go on with changed source files while the program runs. How much state it keeps isn't defined; it says when it starts anew. If the new version isn't valid, the old one goes on.]
