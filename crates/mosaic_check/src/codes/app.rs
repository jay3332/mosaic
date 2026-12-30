//! `app`, `route`, `test` and `explore`.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    error(
        "app.duplicate",
        "The package has two apps",
        "An `app` says what is built from the package, so there is one. Two apps that share code are two packages that depend on a third.",
        r#"
component Hello { Text("Hello") }

app First {
  window Main(title: "First") { Hello() }
}

app Second {
  window Main(title: "Second") { Hello() }
}
"#,
        r#"
component Hello { Text("Hello") }

app First {
  window Main(title: "First") { Hello() }
}
"#,
    ),
    error(
        "app.missing",
        "There is nothing to run",
        "A package is run by its `app`, or else by its component `App`, or else by the only component that it exports. That component must not need properties. Write one of them.",
        r#"
export component Greeting {
  property name: string
  Text("Hello, $name")
}
"#,
        r#"
component Greeting {
  property name: string
  Text("Hello, $name")
}

export component App { Greeting(name: "Ana") }
"#,
    ),
    error(
        "app.provide",
        "This can't be provided",
        "`provide` in an `app` gives the whole app an implementation of a service, or a value for a context. Each is there once.",
        r#"
component Hello { Text("Hello") }

app Greeter {
  provide Hello = "de"
  window Main(title: "Hello") { Hello() }
}
"#,
        r#"
context locale: string = "en"

component Hello {
  consume locale
  Text(if locale == "de" { "Hallo" } else { "Hello" })
}

app Greeter {
  provide locale = "de"
  window Main(title: "Hello") { Hello() }
}
"#,
    ),
    error(
        "app.run",
        "An app can't run this",
        "`run = main` makes a program for the command line. `main` gets the arguments as a `List<string>` and gives the exit code, an `int`, and may be `async`. Such an app shows no views, so it has no `window` and no `route`, and it runs on `linux`, `macos` and `windows`.",
        r#"
func main() { }

app Greeter { run = main }
"#,
        r#"
import std.cli.{cli}

func main(args: List<string>) -> int needs { cli } {
  cli.print("Hello")
  return 0
}

app Greeter { run = main }
"#,
    ),
    warning(
        "app.files_unasked",
        "The system opens files with the app, and nothing asks for them",
        "`file_types` in the `app` says which files the system opens with it. `await arrivals.opened()` gives them, in a loop, because more can come while the app runs. Without that, a file opens the app and nothing else happens.",
        r#"
import std.app.{FileType}

component Editor { Text("Nothing is open") }

app Todo {
  file_types = [FileType("To-do list", endings: ["todo"], mime: "application/x-todo", is_own: true)]
  window Main { Editor() }
}
"#,
        r#"
import std.app.{arrivals, FileType}

component Editor {
  consume arrivals
  state name = "Nothing"
  mount {
    while true {
      for file in await arrivals.opened() { name = file.name }
    }
  }
  Text("$name is open")
}

app Todo {
  file_types = [FileType("To-do list", endings: ["todo"], mime: "application/x-todo", is_own: true)]
  window Main { Editor() }
}
"#,
    ),
    error(
        "app.reason",
        "The app doesn't say why it wants what the system asks people about",
        "Before an app gets the place of the device, its microphone or its camera, the system asks the person, and shows a sentence of the app. Only its author can write that. So a build for iOS, macOS or Android needs `location_reason`, `microphone_reason` or `camera_reason` in the `app` if it uses these. Say what the person gets from it, and not how it works. `mosaic run`, tests, pages and other systems need no reason, but one that is there can't be empty.",
        r#"
component Hello { Text("Hello") }

app Weather {
  location_reason = ""
  window Main { Hello() }
}
"#,
        r#"
component Hello { Text("Hello") }

app Weather {
  location_reason = "To show the weather where you are."
  window Main { Hello() }
}
"#,
    ),
    error(
        "app.setting",
        "The app has no such setting, or it takes another value",
        "The settings are `id`, `title`, `version`, `icon`, `site`, `theme`, `dark_theme`, `terminal_theme`, `terminal_dark_theme`, `text_scale`, `fidelity`, `optimize`, `schemes`, `file_types`, `once`, `run`, and the reasons `camera_reason`, `location_reason` and `microphone_reason`. Each is given once, with a constant value, except for `run`, which names a function.",
        r#"
component Hello { Text("Hello") }

app Greeter {
  name = "Greeter"
  window Main(title: "Hello") { Hello() }
}
"#,
        r#"
component Hello { Text("Hello") }

app Greeter {
  title = "Greeter"
  window Main(title: "Hello") { Hello() }
}
"#,
    ),
    error(
        "app.target",
        "There is no such target",
        "The targets are `web`, `macos`, `windows`, `linux`, `ios`, `android`, `terminal` and `device`. Without `targets`, an app is made for all of them but `device`, which is a small chip with a screen.",
        r#"
component Hello { Text("Hello") }

app Greeter {
  targets { web, iphone }
  window Main(title: "Hello") { Hello() }
}
"#,
        r#"
component Hello { Text("Hello") }

app Greeter {
  targets { web, ios }
  window Main(title: "Hello") { Hello() }
}
"#,
    ),
    error(
        "app.window",
        "The window can't be made like this",
        "A window has a name of its own, and may have `title`, `width`, `height`, `min_width` and `min_height`, all constant. Two windows can't be the same value for `window.open`, as `NoteList` and `Note_List` would be. An app without a window needs a route, which is shown in a window that comes by itself.",
        r#"
component Hello { Text("Hello") }

app Greeter {
  window Main(title: "Hello", width: 300px, min_width: 600px) { Hello() }
}
"#,
        r#"
component Hello { Text("Hello") }

app Greeter {
  window Main(title: "Hello", width: 600px, min_width: 300px) { Hello() }
}
"#,
    ),
    error(
        "asset.constant",
        "The path of a file must be known while the program is built",
        "A file that `asset` names comes with the program, so its path must be known while compiling. The same is true of `asset.text`, `asset.bytes`, `asset.value`, `asset.names` and `markdown.files`. A path can be made of constants, and of what a `for` around it gives that goes through a constant: `for name in asset.names(\"photos\") { Image(asset(\"photos/$name\"), label: name) }`. Every path that can come out is read, also where an `if` leaves it out, so `filter` the list to leave files out. A function that opens a path from its parameter can only be called with something that is known. State and properties only have a value when the program runs. Give a component the picture instead of its name. To choose one while the program runs, make a constant with all of them: `const photos: List<image> = names.map(name => asset(\"photos/$name\"))`.",
        r#"
component Flag {
  property country: string
  Image(asset("$country.png"), label: country)
}
"#,
        r#"
component Flag {
  property country: string
  property flag: image
  Image(flag, label: country)
}
"#,
    ),
    error(
        "asset.content",
        "A file with data, or the head of a text, has a mistake",
        "`asset.value` reads JSON and TOML as `json.decode` does. Every field without a default must be there, and have the type that the program wants. The message is at the place in the file, and the second place is the call that reads it. A name that the type doesn't have is only a warning, because nobody reads what is written there. JSON has no comments and no comma after the last item, which TOML allows. `markdown.files` reads the head of each text in the same way, which stands between two lines `---` at the top of the file. It has lines with `name: value`, lists as `[a, b]` or with `- a` in lines of their own, and names with values below them, each behind two spaces. A value is what the type of its field says, so only a text that has signs such as `: ` or `#` in it needs quotes.",
        r#"
// file: main.mos
struct Dish { name: string; price: float }
const dishes: List<Dish> = asset.value("dishes.json")
export func count() -> int = dishes.count
// file: dishes.json
[
  { "name": "Rice", "price": "4.50" }
]
"#,
        r#"
// file: main.mos
struct Dish { name: string; price: float }
const dishes: List<Dish> = asset.value("dishes.json")
export func count() -> int = dishes.count
// file: dishes.json
[
  { "name": "Rice", "price": 4.50 }
]
"#,
    ),
    error(
        "asset.kind",
        "No kind of asset has this ending",
        "The ending of a file says what it is. Pictures end with `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif` or `.svg`, models for `scene3d` with `.glb`, and sounds and videos with `.mp3`, `.wav`, `.flac`, `.m4a`, `.ogg`, `.opus`, `.mp4` or `.webm`.",
        r#"
component Cover { Image(asset("cover.bmp"), label: "A desert under two moons") }
"#,
        r#"
component Cover { Image(image.url("https://example.com/cover.png"), label: "A desert under two moons") }
"#,
    ),
    error(
        "asset.media",
        "This file is no sound or video that can be played",
        "`asset(\"song.mp3\")` reads how long a recording is while the program is built. This file is damaged, or something else than its ending says. Open it in the program that it was made with, and save it again. A file that is only renamed keeps its old format.",
        r#"
// file: main.mos
import std.media.{sounds}
import std.ui.{Button}
component Coin { consume sounds; Button("Take it", on click => sounds.play(asset("coin.wav"))) }
// file: coin.wav
a text
"#,
        r#"
import std.media.{Media, sounds}
import std.ui.{Button}
component Coin { consume sounds; Button("Take it", on click => sounds.play(Media.url("https://example.com/coin.wav"))) }
"#,
    ),
    error(
        "asset.missing",
        "The package has no such file",
        "The path of an asset starts at the folder with `mosaic.toml`, has `/` between folders, and is written with the same capital letters as the file. It can't lead out of the package, also not through a link. A folder beside the package gets a name in `[assets]` of `mosaic.toml`, and then paths can begin with that. In a file that `asset.value` or `markdown.files` reads, the path of a picture is seen from that file. A picture in a text that isn't there is a warning, as are a link to another text that isn't there, `[beans](beans.md)`, and a folder without a text. A picture from the web is `image.url(\"https://…\")`.",
        r#"
component Cover { Image(asset("no_such_cover.png"), label: "A desert under two moons") }
"#,
        r#"
component Cover { Image(image.url("https://example.com/cover.png"), label: "A desert under two moons") }
"#,
    ),
    error(
        "asset.model",
        "This file is no model that can be shown",
        "A model is a file in the format glTF 2.0 that is complete by itself, with the ending `.glb`: programs for modelling call it glTF Binary. It is read when the program is built, so that nothing is wrong with it later. It has at most 256 MB. Compressed meshes and pictures in formats for one kind of graphics card aren't supported everywhere, and the message says what the file needs.",
        r#"
// file: main.mos
import std.scene3d.{Model, Scene3D}
component Shop { Scene3D("A chair") { Model(asset("chair.glb")) } }
// file: chair.glb
a text
"#,
        r#"
import std.scene3d.{Mesh, Scene3D}
component Shop { Scene3D("A box") { Mesh(.box(1, 1, 1)) } }
"#,
    ),
    error(
        "space.name",
        "The model has nothing with this name",
        "The names in `clip`, `poses`, `colors` and `materials` of a `Model`, and that of a `ModelPart`, are those that the file has. `asset(\"chair.glb\")` has all of them in its `clips`, `materials` and `parts`. A name that is only known while the program runs, or a model that somebody brings, isn't compared: there, a name that the file doesn't have does nothing.",
        r#"
// file: main.mos
import std.scene3d.{Model, Scene3D}
component Shop { Scene3D("A chair") { Model(asset("chair.glb"), clip: "Walk") } }
"#,
        r#"
import std.scene3d.{Mesh, Scene3D}
component Shop { Scene3D("A box") { Mesh(.box(1, 1, 1)) } }
"#,
    ),
    error(
        "asset.outside",
        "A package that others use reads files outside of its folder",
        "`[assets]` in `mosaic.toml` has names for folders outside of the package. Only the package that is built can have it. One that others use comes to them without what is around it, so the files would be missing there. Put them into the package, or let the program read them and hand them to a function of the package.",
        r#"
# file: mosaic.toml
name = "site"
version = "1.0.0"
source = "."
dependencies.manual = { path = "manual" }
# file: manual/mosaic.toml
name = "manual"
version = "1.0.0"
source = "."
assets = { guide = "../guide" }
# file: guide/start.md
Hello
"#,
        r#"
# file: mosaic.toml
name = "site"
version = "1.0.0"
source = "."
dependencies.manual = { path = "manual" }
# file: manual/mosaic.toml
name = "manual"
version = "1.0.0"
source = "."
# file: manual/guide/start.md
Hello
"#,
    ),
    error(
        "asset.type",
        "Nothing says what a file with data is",
        "`asset.value` reads a file by its ending, `.json` or `.toml`, and as the type that is expected there: `const menu: Menu = asset.value(\"menu.toml\")`. Where nothing is expected, the type stands in the call: `asset.value<Menu>(\"menu.toml\")`. It can't be a type that whoever calls a function chooses. A TOML file is always a table with names, so it can't be read as a list. The same is true of the heads of texts, as in `markdown.files<Post>(\"posts\")`.",
        r#"
// file: main.mos
const menu = asset.value("menu.toml")
// file: menu.toml
name = "Lunch"
"#,
        r#"
// file: main.mos
struct Menu { name: string }
const menu: Menu = asset.value("menu.toml")
export func name() -> string = menu.name
// file: menu.toml
name = "Lunch"
"#,
    ),
    error(
        "asset.unreadable",
        "This file can't be part of the program",
        "`asset.text` takes a text in UTF-8 of at most 1 MB, and makes it part of the program. `asset.bytes` and `asset.value` also take at most 1 MB, and `markdown.files` takes this much for each text. A longer file is better loaded while the program runs. A picture is `asset(\"logo.png\")`. `asset.names` takes a folder in which no link leads to a folder around it.",
        r#"
component Cover { Text(asset.text("cover.png")) }
"#,
        r#"
component Cover { Image(image.url("https://example.com/cover.png"), label: "A desert under two moons") }
"#,
    ),
    error(
        "explore.judge",
        "This can't be judged",
        "`judge` names what is looked at in the pictures: `contrast`, `alignment`, `rhythm`, `hierarchy`, `balance` and `density`, joined by `&&`.",
        r#"
component Hello { Text("Hello") }

explore Hello {
  across self.width in [320px, 768px]
  judge beauty
}
"#,
        r#"
component Hello { Text("Hello") }

explore Hello {
  across self.width in [320px, 768px]
  judge hierarchy && balance
}
"#,
    ),
    error(
        "explore.target",
        "This can't be explored",
        "`explore` names a component, and each line in it something that can be changed from outside: a property, `self.width`, `self.height`, or a token such as `theme.color.accent`. Each of them stands there once.",
        r#"
component Hello { Text("Hello") }

explore Hello {
  across self.depth in [1px, 2px]
}
"#,
        r#"
component Hello { Text("Hello") }

explore Hello {
  across self.width in [320px, 768px]
}
"#,
    ),
    error(
        "notification.request",
        "This asks something without words",
        "`notifications.ask(…)` shows a message, and says which of its buttons somebody has pressed. Once it was the question for permission, which is `notifications.request()` now. Every message asks for permission by itself, but browsers allow that only right after a press: call `request` first in the handler of the button that turns messages on.",
        r#"
import std.ui.{Button}

component Reminders {
  consume notifications
  state is_on = false
  Button(on click => is_on = await notifications.ask()) {
    if is_on { "Messages are on" } else { "Remind me" }
  }
}
"#,
        r#"
import std.ui.{Button}

component Reminders {
  consume notifications
  state is_on = false
  Button(on click => is_on = await notifications.request()) {
    if is_on { "Messages are on" } else { "Remind me" }
  }
}
"#,
    ),
    error(
        "notification.buttons",
        "More buttons than a message can have",
        "Phones show at most three buttons on a message, and others not many more. Whoever presses a button wants one quick thing. With `to`, a click on the message opens a page of the program, which has room for everything else.",
        r#"
import std.ui.{Button}

component Tea {
  consume notifications
  Button(
    "Start",
    on click => await notifications.ask("Tea is ready", buttons: ["1 min", "2 min", "5 min", "10 min"]),
  )
}
"#,
        r#"
import std.ui.{Button}

component Tea {
  consume notifications
  Button("Start", on click => await notifications.ask("Tea is ready", buttons: ["1 min", "5 min"]))
}
"#,
    ),
    warning(
        "link.broken",
        "No page has this address",
        "The link leads to a place in the program that no route has. That `/*rest` fits isn't enough, because it is for places that aren't there. While you write, this is a warning, so the program runs before all of its pages are there. A build for the web is finished only without broken links: it also looks at those whose addresses are put together, and at the name behind a `#`, which has to be the `id` of a view on that page.",
        r##"
import std.ui.{Link}

component Home { Link("Menu", href: "/menus") }
component Menu { Text("Rice") }

app Restaurant {
  route "/" => Home()
  route "/menu" => Menu()
}
"##,
        r##"
import std.ui.{Link}

component Home { Link("Menu", href: "/menu") }
component Menu { Text("Rice") }

app Restaurant {
  route "/" => Home()
  route "/menu" => Menu()
}
"##,
    ),
    warning(
        "markdown.html",
        "HTML in Markdown is shown as text",
        "`Markdown` shows no HTML, so the text of a stranger can't bring any into the program. In a file that `markdown.files` reads, this is said once for each file, at the first place. A line that ends with `\\` goes on in a new one, `**` and `*` make words bold and slanted, and for everything else there are tags: `::video{name=\"pan\"}` in a line of its own can be any component, and `show` of `Markdown` says which. A sign that is meant stands in code, `` `<b>` ``, or as `\\<b>`.",
        r#"
// file: main.mos
import std.markdown.{Markdown}
import std.markdown
const posts = markdown.files<Map<string, string>>("posts")
export component Post { Markdown(posts[0].text) }
// file: posts/rice.md
Wash it <b>twice</b>.
"#,
        r#"
// file: main.mos
import std.markdown.{Markdown}
import std.markdown
const posts = markdown.files<Map<string, string>>("posts")
export component Post { Markdown(posts[0].text) }
// file: posts/rice.md
Wash it **twice**.
"#,
    ),
    warning(
        "media.format",
        "A target can't always play this file",
        "The `app` names the systems that it is for, and one of them can play files of this kind only with something that isn't on every computer. MP3, Vorbis in `.ogg`, FLAC and WAV are read by the program itself, so they play everywhere. For the others it asks the system: on Linux that is GStreamer, which most desktops have. Without it, `player.problem` is `.unsupported`.",
        r#"
import std.media.{Media, player}
import std.ui.{Button}
component Song { consume player; Button("Play", on click => player.play(Media("song.m4a"))) }

app Needle {
  targets { linux }
  window Main(title: "Needle") { Song() }
}
"#,
        r#"
import std.media.{Media, player}
import std.ui.{Button}
component Song { consume player; Button("Play", on click => player.play(Media("song.mp3"))) }

app Needle {
  targets { linux }
  window Main(title: "Needle") { Song() }
}
"#,
    ),
    warning(
        "media.long",
        "A long recording is played as a short sound",
        "`sounds` is for a click or a coin: it reads the whole recording into the memory before it begins, and nobody can pause it. A song or a talk is for a `player`, which reads it bit by bit, says where it is, and has buttons for it. The limit is 30 s.",
        r#"
import std.media.{Media, sounds}
import std.ui.{Button}
const talk = Media("talk.mp3", length: 5min)
component Talk { consume sounds; Button("Play", on click => sounds.play(talk)) }
"#,
        r#"
import std.media.{Media, player}
import std.ui.{Button}
const talk = Media("talk.mp3", length: 5min)
component Talk { consume player; Button("Play", on click => player.play(talk)) }
"#,
    ),
    warning(
        "markdown.unknown",
        "Nothing shows this tag",
        "A tag in Markdown, `::forecast{city=\"Oslo\"}`, is shown by the function that `Markdown` gets as `show`: `case tag(\"forecast\", values, _) => Forecast(city: values[\"city\"] ?? \"\")`. If the name stands nowhere in the code, no function can look for it. Then only what is in the tag is shown. `note`, `important`, `tip`, `warning` and `caution` are shown by `markdown.notes`, which is there without a `show`.",
        r#"
// file: main.mos
import std.markdown.{Block, Markdown}
import std.markdown
const posts = markdown.files<Map<string, string>>("posts")
func shown(block: Block, usual: View) -> View = match block {
  case tag("forecast", values, _) => Text(values["city"] ?? "")
  case _ => markdown.notes(block, usual)
}
export component Post { Markdown(posts[0].text, show: shown) }
// file: posts/trip.md
::forcast{city="Oslo"}
"#,
        r#"
// file: main.mos
import std.markdown.{Block, Markdown}
import std.markdown
const posts = markdown.files<Map<string, string>>("posts")
func shown(block: Block, usual: View) -> View = match block {
  case tag("forecast", values, _) => Text(values["city"] ?? "")
  case _ => markdown.notes(block, usual)
}
export component Post { Markdown(posts[0].text, show: shown) }
// file: posts/trip.md
::forecast{city="Oslo"}
"#,
    ),
    warning(
        "link.nowhere",
        "The link leads nowhere",
        "A place in the program begins with `/`, as in `/about`, and a part of the page that is shown is `#` with the `id` of a view, as in `#prices`. An address outside begins with `https:`, `http:`, `mailto:`, `tel:` or `sms:`. No target follows anything else: not `example.org` without its `https://`, not `about` without its `/`, and not `#` alone. What does something without leading anywhere is a `Button` with `on click`.",
        r##"
import std.ui.{Link}

component Foot {
  Link("About us", href: "about")
}
"##,
        r##"
import std.ui.{Link}

component Foot {
  Link("About us", href: "/about")
}
"##,
    ),
    error(
        "site.address",
        "This is no address of a site",
        "`site` says where the app is on the web: `https://`, the name of the host, and perhaps a folder. A `?` or `#` doesn't belong there, because the addresses of the pages come after it.",
        r#"
component Page { property name: string; Text(name) }

app Notes {
  site = "ana.example"
  route "/" => Page(name: "a")
}
"#,
        r#"
component Page { property name: string; Text(name) }

app Notes {
  site = "https://ana.example"
  route "/" => Page(name: "a")
}
"#,
    ),
    error(
        "site.missing",
        "Nobody has said where the site is",
        "`url.full(\"/menu\")` puts the address of the site before `/menu`, and `feed.write` does that with all of its addresses. The `app` says it with `site = \"https://…\"`.",
        r#"
import std.url

component Page { Text(url.full("/menu")) }

app Notes {
  route "/" => Page()
}
"#,
        r#"
import std.url

component Page { Text(url.full("/menu")) }

app Notes {
  site = "https://ana.example"
  route "/" => Page()
}
"#,
    ),
    warning(
        "zone.unknown",
        "This is no time zone",
        "`facts.is_open` asks the system which time it is where the place is, and systems know such places by the names of the time zone database: a continent and a large city with the same clocks, such as `Europe/Vienna` or `America/New_York`. Nothing is open where nobody knows the time. `CET` or `+01:00` say nothing about summer.",
        r#"
import std.facts
import std.time.{Instant}

func is_open(hours: List<facts.Hours>, now: Instant) -> bool =
  facts.is_open(hours, zone: "Vienna", at: now)
"#,
        r#"
import std.facts
import std.time.{Instant}

func is_open(hours: List<facts.Hours>, now: Instant) -> bool =
  facts.is_open(hours, zone: "Europe/Vienna", at: now)
"#,
    ),
    error(
        "shortcut.text",
        "This is no text of a shortcut",
        "A `Shortcut` has one small letter, digit or sign, and says everything else beside it: `shift: true`, `alt: true`. Without that it is Command and the letter on Apple's systems, and Control and the letter elsewhere. `Shortcut.types(\"n\")` is a letter alone, and `Shortcut.key(.f5)` a key that has a name.",
        r#"
import std.input.{Shortcut}
import std.ui.{Keys}

component Bar {
  Keys(shortcut: Shortcut("Ctrl+Shift+Z"))
}
"#,
        r#"
import std.input.{Shortcut}
import std.ui.{Keys}

component Bar {
  Keys(shortcut: Shortcut("z", shift: true))
}
"#,
    ),
    error(
        "route.address",
        "This can't be an address",
        "An address begins with `/`, has something between any two `/`, and doesn't end with one. A `?` begins a query and a `#` the name of a part of the page, so neither can be in it. `url.slug(\"What now?\")` makes `what-now`, which can.",
        r#"
component Page { property name: string; Text(name) }

app Notes {
  for name in ["what now?"] { route "/$name" => Page(name: name) }
}
"#,
        r#"
import std.url

component Page { property name: string; Text(name) }

app Notes {
  for name in ["what now?"] { route "/${url.slug(name)}" => Page(name: name) }
}
"#,
    ),
    error(
        "route.circle",
        "These routes lead to each other",
        "Each `Redirect` leads on to another one, so nobody ever sees a page. One of them has to lead to a page.",
        r#"
import std.ui.{Redirect}

app Notes {
  route "/a" => Redirect(to: "/b")
  route "/b" => Redirect(to: "/a")
}
"#,
        r#"
import std.ui.{Redirect}

component Page { property name: string; Text(name) }

app Notes {
  route "/a" => Redirect(to: "/b")
  route "/b" => Page(name: "b")
}
"#,
    ),
    error(
        "route.constant",
        "The pages must be known while the program is built",
        "A `for` around routes makes a page for each item, and all of them are known when the program is built. So the list is a constant, or comes from a file: `asset.value<List<Post>>(\"posts.json\")`. For what only the running program knows, a route has a name: `route \"/notes/:id\" => Note(id: route.id)`.",
        r#"
func names() -> List<string> {
  print("names")
  return ["a"]
}
component Page { property name: string; Text(name) }

app Notes {
  for name in names() { route "/$name" => Page(name: name) }
}
"#,
        r#"
const names = ["a"]
component Page { property name: string; Text(name) }

app Notes {
  for name in names { route "/$name" => Page(name: name) }
}
"#,
    ),
    error(
        "route.duplicate",
        "Two pages have one address",
        "Two items of a `for` give the same address, or one that another route has. Only one of them could be shown. Addresses that differ only in upper and lower case are one file on many systems, and a file can't be a folder with others in it. A build for the web has files of its own too, such as `/app.js`.",
        r#"
component Page { property name: string; Text(name) }

app Notes {
  for name in ["a", "b", "a"] { route "/$name" => Page(name: name) }
}
"#,
        r#"
component Page { property name: string; Text(name) }

app Notes {
  for name in ["a", "b", "c"] { route "/$name" => Page(name: name) }
}
"#,
    ),
    error(
        "route.file_name",
        "A file has no names in its address",
        "A route that gives a text or `Bytes` is a file, which is written when the program is built. So its address is known then. For several files, put the route into a `for`.",
        r#"
app Notes {
  route "/:name" => "Hello"
}
"#,
        r#"
app Notes {
  for name in ["ana", "bo"] { route "/$name.txt" => "Hello $name" }
}
"#,
    ),
    error(
        "route.kind",
        "A route can't give this",
        "A route shows a view, as in `route \"/\" => Home()`, or it is a file with a text or `Bytes`. `json.encode(value)` makes a text of nearly everything.",
        r#"
app Notes {
  route "/numbers.json" => [1, 2]
}
"#,
        r#"
import std.json

app Notes {
  route "/numbers.json" => json.encode([1, 2])
}
"#,
    ),
    error(
        "route.none",
        "There is nothing to show in the `Router`",
        "`Router()` shows the view of the current route, and the app has none. Add routes, or put the view where the `Router` stands.",
        r#"
app Notes {
  window Main(title: "Notes") { Router() }
}
"#,
        r#"
component Home { Text("Notes") }

app Notes {
  route "/" => Home()
  window Main(title: "Notes") { Router() }
}
"#,
    ),
    error(
        "route.pattern",
        "The route isn't written correctly",
        "A route starts with `/` and has no `/` at its end. A part `:id` stands for any one part, and `*rest` at the end for all that follow.",
        r#"
component Home { Text("Notes") }

app Notes {
  route "home" => Home()
}
"#,
        r#"
component Home { Text("Notes") }

app Notes {
  route "/home" => Home()
}
"#,
    ),
    warning(
        "route.unreachable",
        "The route is never used",
        "Routes are tried from the top, and one above fits every place that this one is for. Move it up.",
        r#"
component Home { Text("Notes") }
component Note { property id: string; Text(id) }

app Notes {
  route "/:id" => Note(id: route.id)
  route "/home" => Home()
}
"#,
        r#"
component Home { Text("Notes") }
component Note { property id: string; Text(id) }

app Notes {
  route "/home" => Home()
  route "/:id" => Note(id: route.id)
}
"#,
    ),
    error(
        "route.value",
        "The route has no such value",
        "`route.id` is the part of the address that stands for `:id` in this route. Other components get it as a property.",
        r#"
component Note { property id: string; Text(id) }

app Notes {
  route "/notes/:id" => Note(id: route.note)
}
"#,
        r#"
component Note { property id: string; Text(id) }

app Notes {
  route "/notes/:id" => Note(id: route.id)
}
"#,
    ),
    error(
        "test.duplicate",
        "Two tests have the same name",
        "The name tells which test failed, so each needs its own.",
        r#"
test "adds" { expect 1 + 1 == 2 }
test "adds" { expect 2 + 2 == 4 }
"#,
        r#"
test "adds small numbers" { expect 1 + 1 == 2 }
test "adds larger numbers" { expect 2 + 2 == 4 }
"#,
    ),
    error(
        "test.motion",
        "Motion without a clock that the test can move",
        "In a test, whatever moves is at its end at once. With `motion: true` it takes its time, and that only passes when the test says so: with `clock.advance`, `settle`, or `drag` with `over`.",
        r#"
component Hello { Text("Hello", enter: Transition(opacity: 0%)) }

test "comes in" {
  let view = render Hello() with { motion: true }
  expect view.text == "Hello"
}
"#,
        r#"
import std.test.{TestClock}

component Hello { Text("Hello", enter: Transition(opacity: 0%)) }

test "comes in" {
  let clock = TestClock()
  let view = render Hello() with { clock, motion: true }
  clock.advance(100ms)
  expect view.text == "Hello"
}
"#,
    ),
    error(
        "test.outside_test",
        "This only works in a test",
        "`render` makes a component without a window, and `expect` fails a test. Neither is part of a program. To stop a program that has gone wrong, use `panic(\"…\")`.",
        r#"
func half(n: int) -> int {
  expect n % 2 == 0
  return n / 2
}
"#,
        r#"
func half(n: int) -> int = n / 2

test "halves even numbers" { expect half(4) == 2 }
"#,
    ),
    error(
        "test.with",
        "This can't be given to a test",
        "`with` gives implementations of services, values of contexts, and settings such as `theme`, each with its own type.",
        r#"
component Hello { Text("Hello") }

test "greets" {
  let view = render Hello() with { colour: 3 }
  expect view.text == "Hello"
}
"#,
        r#"
import std.test.{TestClock}

component Hello { Text("Hello") }

test "greets" {
  let view = render Hello() with { clock: TestClock() }
  expect view.text == "Hello"
}
"#,
    ),
    error(
        "cli.options",
        "Arguments can't be read into this type",
        "`cli.parse<T>` reads words, so `T` is a struct whose fields can be written as one word each, or an enum with values in its cases, which are subcommands. An argument that takes all others is the last one, and what comes after one that may be missing may be missing too. An option is a field with a default.",
        r#"
import std.cli.{cli}

struct Options {
  sizes: Map<string, int>
}

func main(args: List<string>) -> int needs { cli } = match cli.parse<Options>(args) {
  case ok(options) => options.sizes.count
  case error(code) => code
}

app Sizes { run = main }
"#,
        r#"
import std.cli.{cli}

struct Options {
  sizes: List<int>
}

func main(args: List<string>) -> int needs { cli } = match cli.parse<Options>(args) {
  case ok(options) => options.sizes.count
  case error(code) => code
}

app Sizes { run = main }
"#,
    ),
    error(
        "window.unknown",
        "The app has no window with this name",
        "`window.open` takes one of the windows that the `app` declares: `window NoteList { … }` is `.note_list`. A package without an `app` has no windows. What it wants to open is up to the program that uses it, which gets an `event` or gives a `Command`.",
        r#"
import std.ui.{Button}

component Settings { Text("Settings") }
component Home {
  consume window
  Button("Settings", on click => window.open(.setings))
}

app Notes {
  window Main { Home() }
  window Settings(width: 480px) { Settings() }
}
"#,
        r#"
import std.ui.{Button}

component Settings { Text("Settings") }
component Home {
  consume window
  Button("Settings", on click => window.open(.settings))
}

app Notes {
  window Main { Home() }
  window Settings(width: 480px) { Settings() }
}
"#,
    ),
    warning(
        "window.unopened",
        "Nothing opens this window",
        "Only the first window of an `app` is there when the program starts. Each of the others opens when some code calls `window.open` with its name. For a window that is there from the start, call it in the `mount` of the component in the first one.",
        r#"
component Settings { Text("Settings") }
component Home { Text("Home") }

app Notes {
  window Main { Home() }
  window Settings(width: 480px) { Settings() }
}
"#,
        r#"
import std.ui.{Button}

component Settings { Text("Settings") }
component Home {
  consume window
  Column {
    Text("Home")
    Button("Settings", on click => window.open(.settings))
  }
}

app Notes {
  window Main { Home() }
  window Settings(width: 480px) { Settings() }
}
"#,
    ),
];
