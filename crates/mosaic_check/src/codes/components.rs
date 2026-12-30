//! `component`, `event`, `bind`, `state`, `computed`, `context`, `watch`, `view`, `layout` and `access`.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    error(
        "access.no_label",
        "The control has no name",
        "People who can't see the screen hear what a control is called. A text inside is enough. For a control with only a picture, say it with `label:`. A list whose rows can be pressed or chosen always needs a `label`, because the texts in it are those of its rows.",
        r#"
component Close {
  event close()
  Box(on click => close()) { Icon(.x) }
}
"#,
        r#"
component Close {
  event close()
  Box(label: "Close", on click => close()) { Icon(.x) }
}
"#,
    ),
    error(
        "access.small_target",
        "The control is too small to hit",
        "Controls are at least 24px wide and high, so that a finger, or a hand that trembles, can hit them. An icon may be smaller than the control around it.",
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(height: 16px, on click => save()) { "Save" }
}
"#,
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(height: 32px, on click => save()) { "Save" }
}
"#,
    ),
    warning(
        "access.small_view",
        "What can be pressed is too small to hit",
        "A view with `on click` is as hard to hit as a small button. Make it at least 24px wide and high. What is painted inside may be smaller.",
        r#"
import std.ui.{Base}

component Mark {
  event change()
  Box(width: 12px, height: 12px, role: .button, label: "Mark", background: color.accent, on click => change())
}
"#,
        r#"
import std.ui.{Base}

component Mark {
  event change()
  Box(width: 24px, height: 24px, role: .button, label: "Mark", align: .center, on click => change()) {
    Box(width: 12px, height: 12px, background: color.accent)
  }
}
"#,
    ),
    warning(
        "access.line_height",
        "The control is high enough in a terminal, but not elsewhere",
        "A line of a terminal is 16px high, and so is a button in it. In a window or a browser, controls need at least 24px. A token of the theme can be both: `control.target` is 16px in `TerminalTheme` and 24px in `Base`, and a theme may have tokens of its own for each. An app whose only target is `terminal` can write `16px`.",
        r#"
import std.ui.{Button}

app Notes {
  targets { terminal, linux }
  window Main() { Page() }
}

component Page {
  Button(height: 16px, on click => print("saved")) { "Save" }
}
"#,
        r#"
import std.ui.{Button}

app Notes {
  targets { terminal, linux }
  window Main() { Page() }
}

component Page {
  Button(height: control.target, on click => print("saved")) { "Save" }
}
"#,
    ),
    warning(
        "access.in_picture",
        "The control is inside of a picture",
        "People who only hear the program are told what a picture shows, and nothing about what is inside. Give the role `.image` only to the part that shows something, and put the controls next to it.",
        r#"
import std.ui.{Button}

component Map {
  event zoom()
  Box(role: .image, label: "The way to the station", width: 300px, height: 200px) {
    Button("Closer", on click => zoom())
  }
}
"#,
        r#"
import std.ui.{Button}

component Map {
  event zoom()
  Box(width: 300px, height: 200px) {
    Box(role: .image, label: "The way to the station", fill: true)
    Button("Closer", on click => zoom())
  }
}
"#,
    ),
    warning(
        "access.focus_ring",
        "Nothing shows who has the keyboard focus",
        "Whoever uses the keyboard has to see which view the next key is for. If the ring of the focus doesn't fit, change the view `when focus_visible` instead.",
        r#"
component Tile {
  event open()
  Box(label: "Open", width: 80px, height: 80px, focus_ring: .clear, on click => open())
}
"#,
        r#"
import std.ui.{Base}

component Tile {
  event open()
  Box(
    label: "Open",
    width: 80px,
    height: 80px,
    focus_ring: .clear,
    when focus_visible { set background = color.accent },
    on click => open(),
  )
}
"#,
    ),
    warning(
        "access.contrast",
        "The text can't be read well",
        "A text needs a contrast of 4.5 to what is behind it. For a large one 3 is enough: from 24px, or from 18.66px if it is bold. The colors of a theme are looked at in the theme, so they are the easier way.",
        r#"
component Note {
  Box(background: raw #ffffff) { Text("Closed on Monday", color: raw #dddddd) }
}
"#,
        r#"
import std.ui.{Base}

component Note {
  Box(background: color.surface) { Text("Closed on Monday", color: color.text_muted) }
}
"#,
    ),
    warning(
        "access.other_name",
        "The control has another name than the one on it",
        "Some people speak to the computer and say what they read: “click Mail it”. If the `label` of a button has none of the words on it, nothing happens. Without a `label`, a control is called by the texts in it, which is mostly right. A `label` that says more begins with the same words.",
        r#"
import std.ui.{Button}

component Letter {
  event send()
  Button(label: "Send", on click => send()) { "Mail it" }
}
"#,
        r#"
import std.ui.{Button}

component Letter {
  event send()
  Button(label: "Mail it to Ada", on click => send()) { "Mail it" }
}
"#,
    ),
    warning(
        "access.only_drag",
        "Nobody can do this without dragging",
        "Holding a button and moving at the same time is hard with a trembling hand, and impossible with a switch or by voice. So whatever dragging does needs another way: a press on the place where something goes, a button, or a key.",
        r#"
import std.ui.{Base}

component Marker {
  state x = 0px
  Box(width: 300px, height: 48px) {
    Box(size: 48px, offset_x: x, background: color.accent, on drag(d) => x += d.delta.x)
  }
}
"#,
        r#"
import std.ui.{Button}

component Marker {
  state x = 0px
  Column(gap: space.sm) {
    Box(width: 300px, height: 48px) {
      Box(size: 48px, offset_x: x, background: color.accent, on drag(d) => x += d.delta.x)
    }
    Button(on click => x += 24px) { "To the right" }
  }
}
"#,
    ),
    warning(
        "access.heading_jump",
        "The headings leave out a level",
        "Whoever can't see the screen jumps from heading to heading, and the levels say what belongs to what. After a heading of level 1, one of level 3 is a part of a part that isn't there. How large a heading is has nothing to do with it: that is its `font`. WCAG doesn't forbid it, so this is only a hint.",
        r#"
import std.ui.{Heading}

component Trip {
  Column {
    Heading("Lisbon", level: 1)
    Heading("Where to eat", level: 3)
  }
}
"#,
        r#"
import std.ui.{Heading}

component Trip {
  Column {
    Heading("Lisbon", level: 1)
    Heading("Where to eat", level: 2, font: font.subheading)
  }
}
"#,
    ),
    warning(
        "access.no_effect",
        "Nobody hears what is said here",
        "A button is called by its own `label`, or by the texts in it, and people who only hear the program aren't told more about what is inside. The value of a field is always the text in it.",
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(on click => save()) { Row(label: "Save the letter") { "Save" } }
}
"#,
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(label: "Save the letter", on click => save()) { "Save" }
}
"#,
    ),
    warning(
        "access.captions",
        "The video says nothing about captions",
        "Whoever can't hear a video, or watches it where it has to be silent, reads what is said in it. Give `Video` the text of a WebVTT file, which most programs for editing videos can write. A video in which nobody speaks and no other sound matters needs none: then write `captions: none`, so that whoever reads the program sees that somebody has thought of it. With `muted: true` nothing is asked.",
        r#"
import std.media.{Media, Video}
component Lesson {
  Video(Media.url("https://example.com/crane.mp4"), label: "Folding a paper crane")
}
"#,
        r#"
import std.media.{Media, Video}
const words = "WEBVTT\n\n00:01.000 --> 00:03.000\nFold it once"
component Lesson {
  Video(Media.url("https://example.com/crane.mp4"), label: "Folding a paper crane", captions: words)
}
"#,
    ),
    warning(
        "access.unasked_sound",
        "The program makes sound before anybody has asked for it",
        "Whoever hears a screen reader can't understand it any more when a song begins at the same time, and has to find the button that ends it without help. Everybody else is surprised, and browsers don't let a page begin before somebody has pressed something: then `player.blocked` is `true`. Begin when a button is pressed. A silent video may begin by itself after `player.set_muted(true)`, and so may a sound of `sounds` that is no longer than 3 seconds.",
        r#"
import std.media.{Media, player}
component Page {
  consume player
  mount { player.play(Media("song.mp3")) }
  Text("Needle")
}

app Needle { window Main(title: "Needle") { Page() } }
"#,
        r#"
import std.media.{Media, player}
import std.ui.{Button}
component Page {
  consume player
  Button("Play", on click => player.play(Media("song.mp3")))
}

app Needle { window Main(title: "Needle") { Page() } }
"#,
    ),
    error(
        "bind.property",
        "The property can't be bound",
        "`bind` passes a value and takes changes back, so the component has to tell about changes: with an event `change` for the property, or `name_change` for a property `name`. For others, pass the value and handle the event yourself.",
        r#"
import std.ui.{Progress}

component Volume {
  state level = 50%
  Progress(label: "Volume", value: bind level)
}
"#,
        r#"
import std.ui.{Progress}

component Volume {
  state level = 50%
  Progress(label: "Volume", value: level)
}
"#,
    ),
    error(
        "bind.target",
        "Nothing here can take the changes",
        "`bind` needs a place that this component may change: its `state`, a part of one, or a property of its own that can be bound. The item of a `for` is a copy, so go through the list: `value: bind items[i].text`.",
        r#"
import std.ui.{TextField}

component Name {
  state name = "Ana"
  computed shown = name.trim()
  TextField(label: "Name", value: bind shown)
}
"#,
        r#"
import std.ui.{TextField}

component Name {
  state name = "Ana"
  TextField(label: "Name", value: bind name)
}
"#,
    ),
    error(
        "bind.type",
        "The changes have another type",
        "The value goes in both directions, so the state has exactly the type that the event brings. Pass the value and handle the event to convert on the way.",
        r#"
import std.ui.{TextField}

component Name {
  state name: string? = none
  TextField(label: "Name", value: bind name)
}
"#,
        r#"
import std.ui.{TextField}

component Name {
  state name = ""
  TextField(label: "Name", value: bind name)
}
"#,
    ),
    error(
        "carry.drag",
        "The view is carried and dragged",
        "`carry` lets people take the view to another place, and `on drag` tells the program how the pointer moves. Both want the same movement. Put one of them on a view inside of the other: there the inner one wins.",
        r#"
struct Task {
  id: int
  title: string
}

component Board {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(task: Task, before: Task?) => tasks.place(task, before: before, by: t => t.id)) {
    for task in tasks key task.id {
      Row(carry: task, on drag(d) => print("${d.offset.x}")) { task.title }
    }
  }
}
"#,
        r#"
struct Task {
  id: int
  title: string
}

component Board {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(task: Task, before: Task?) => tasks.place(task, before: before, by: t => t.id)) {
    for task in tasks key task.id {
      Row(carry: task) { task.title }
    }
  }
}
"#,
    ),
    warning(
        "carry.nowhere",
        "Nothing takes what is carried",
        "People could pick this view up, but there is no place for it. A `drop` takes exactly the type that it names, so carrying an `id` where a `Task` is taken goes nowhere either.",
        r#"
struct Task {
  id: int
  title: string
}

component Board {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(task: Task, before: Task?) => tasks.place(task, before: before, by: t => t.id)) {
    for task in tasks key task.id {
      Row(carry: task) { Box(carry: task.title) { task.title } }
    }
  }
}
"#,
        r#"
struct Task {
  id: int
  title: string
}

component Board {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(task: Task, before: Task?) => tasks.place(task, before: before, by: t => t.id)) {
    for task in tasks key task.id {
      Row(carry: task) { task.title }
    }
  }
}
"#,
    ),
    warning(
        "carry.plain",
        "Different things are carried as the same plain type",
        "Where a view goes is decided by the type that it carries. Two that carry a `string` go to the same targets, whatever the strings mean. Carry the thing itself, such as the `Task`, or give its `id` a type of its own.",
        r#"
component Desk {
  state pen = "blue"
  state paper = "white"
  Column {
    Box(carry: pen) { "Pen" }
    Box(carry: paper) { "Paper" }
    Box(on drop(color: string) => pen = color) { "Color of the pen" }
  }
}
"#,
        r#"
struct Pen {
  color: string
}

component Desk {
  state pen = Pen("blue")
  Column {
    Box(carry: pen) { "Pen" }
    Box(on drop(other: Pen) => pen = other) { "The pen" }
  }
}
"#,
    ),
    error(
        "carry.type",
        "This can't be carried",
        "The view is compared with the others to find its place, so what it carries is `Equatable`: no function and no `View`, and nothing that holds one. Carry something without it, such as its `id`.",
        r#"
struct Step {
  name: string
  run: () -> void
}

component Steps {
  property steps: List<Step>
  Column(on drop(step: string) => print(step)) {
    for step in steps key step.name {
      Row(carry: step) { step.name }
    }
  }
}
"#,
        r#"
struct Step {
  name: string
  run: () -> void
}

component Steps {
  property steps: List<Step>
  Column(on drop(step: string) => print(step)) {
    for step in steps key step.name {
      Row(carry: step.name) { step.name }
    }
  }
}
"#,
    ),
    error(
        "component.assign_property",
        "A property belongs to the parent",
        "The parent decides the value of a property, so the component can't change it. Tell the parent with an event, or keep a value of your own in a `state`.",
        r#"
import std.ui.{Button}

component Counter {
  property count: int
  Button(on click => count += 1) { "$count" }
}
"#,
        r#"
import std.ui.{Button}

component Counter {
  property count: int
  event change(count: int)
  Button(on click => change(count + 1)) { "$count" }
}
"#,
    ),
    error(
        "component.default",
        "A default can't use what the component remembers",
        "The default of a property is found out before the component has its state. It may use other properties and tokens. What depends on the state is a `computed`. Parameters of events have no defaults.",
        r#"
import std.ui.{Button}

component Panel {
  state open = false
  property title: string = if open { "Less" } else { "More" }
  Button(on click => open = !open) { title }
}
"#,
        r#"
import std.ui.{Button}

component Panel {
  state open = false
  computed title = if open { "Less" } else { "More" }
  Button(on click => open = !open) { title }
}
"#,
    ),
    error(
        "component.duplicate_argument",
        "The argument is given twice",
        "Every property gets one value. Children stand either in the braces or after `children:`.",
        r#"
import std.ui.{Base}

component Title {
  Text("Hi", color: color.text, color: color.accent)
}
"#,
        r#"
import std.ui.{Base}

component Title {
  Text("Hi", color: color.accent)
}
"#,
    ),
    error(
        "component.duplicate_member",
        "Two members have the same name",
        "Properties, events, states, computed values and functions of a component share their names.",
        r#"
component Name {
  property name: string
  state name = ""
  Text(name)
}
"#,
        r#"
import std.ui.{TextField}

component Name {
  property name: string
  state draft = ""
  TextField(label: name, value: bind draft)
}
"#,
    ),
    error(
        "component.endless",
        "A component that never ends",
        "The component always shows itself, directly or through others, so there would be no end to what is shown. Something has to decide whether there is one more: an `if`, or a `for` over the parts that are left. A `Router` in the view of a `route` would show this view again, so it belongs to what a window shows.",
        r#"
import std.ui.{Base}

component Comment {
  property text: string
  Column(gap: space.sm) {
    Text(text)
    Comment(text)
  }
}
"#,
        r#"
import std.ui.{Base}

component Comment {
  property text: string
  property replies: List<string> = []
  Column(gap: space.sm) {
    Text(text)
    for reply in replies { Comment(reply) }
  }
}
"#,
    ),
    error(
        "component.missing_property",
        "A property has no value",
        "A property without a default has to be given where the component is used. If there is a value that mostly fits, give the property a default.",
        r#"
component Greeting {
  property name: string
  Text("Hello, $name")
}

component Page { Greeting() }
"#,
        r#"
component Greeting {
  property name: string
  Text("Hello, $name")
}

component Page { Greeting(name: "Ana") }
"#,
    ),
    error(
        "component.no_children",
        "The component takes no children",
        "Views in braces go to the property `children: View`, and this component has none.",
        r#"
import std.ui.{Divider}

component Header {
  Divider { "Mosaic" }
}
"#,
        r#"
import std.ui.{Divider}

component Header {
  Column { "Mosaic"; Divider() }
}
"#,
    ),
    error(
        "component.root",
        "A component has exactly one root view",
        "Sizes, colors and events that are given to a component go to its root view, so there has to be one, and only one. Put several views into a `Column`, a `Row` or a `Box`.",
        r#"
component Greeting {
  Text("Hello")
  Text("How are you?")
}
"#,
        r#"
component Greeting {
  Column {
    Text("Hello")
    Text("How are you?")
  }
}
"#,
    ),
    error(
        "component.self",
        "`self` isn't a value in a component",
        "In a component, `self` only stands in front of a member, as in `self.width`. A component can't be passed on. Pass the values that are needed.",
        r#"
component Name {
  property name: string
  computed me = self
  Text(name)
}
"#,
        r#"
component Name {
  property name: string
  computed me = self.name
  Text(me)
}
"#,
    ),
    error(
        "component.page",
        "`page` has something that doesn't belong there",
        "A component says once with `page(…)` what is true of the page that it is shown on: `title`, `description`, `picture`, `listed`, `about` and `also`. `title` is the title of the window too, on every target. What the page looks like is said by its views.",
        r#"
component Menu {
  page(titel: "Menu", background: color.surface)
  Text("Soup")
}
"#,
        r#"
component Menu {
  page(title: "Menu")
  Text("Soup", background: color.surface)
}
"#,
    ),
    error(
        "component.semantics",
        "`semantics` has something that doesn't belong there",
        "A component describes itself once with `semantics(…)`: with `role`, `label`, `hint`, `checked` and the other arguments about meaning. Looks and sizes go to the root view.",
        r#"
component Star {
  semantics(role: .image, label: "Star", width: 24px)
  Icon(.star)
}
"#,
        r#"
component Star {
  semantics(role: .image, label: "Star")
  Icon(.star, width: 24px)
}
"#,
    ),
    error(
        "component.unknown_argument",
        "The component has no such property",
        "The name is neither a property of the component nor one of the arguments that every view takes, such as `width`, `pad`, `background` and `label`. The message suggests what was probably meant.",
        r#"
component Title {
  Text("Hi", backgroundColor: color.surface)
}
"#,
        r#"
component Title {
  Text("Hi", background: color.surface)
}
"#,
    ),
    error(
        "computed.cycle",
        "The value needs itself",
        "A computed value can't depend on itself, directly or through others, in a component or in a type. A type may ask another value of the same type: `next.depth` in `depth` is fine. The message shows the way around.",
        r#"
component Rectangle {
  computed width_now = height_now * 2
  computed height_now = width_now / 2
  Box(width: width_now, height: height_now)
}
"#,
        r#"
component Rectangle {
  state width_now = 200px
  computed height_now = width_now / 2
  Box(width: width_now, height: height_now)
}
"#,
    ),
    error(
        "context.not_consumed",
        "The component doesn't say that it uses this",
        "Contexts and services come from outside, so a component names them with `consume`, and a function of a module with `needs { … }`. So everybody sees what it depends on.",
        r#"
component Now {
  state now = clock.now()
  Text("${now.ms}")
}
"#,
        r#"
component Now {
  consume clock
  state now = clock.now()
  Text("${now.ms}")
}
"#,
    ),
    error(
        "context.missing",
        "Nobody provides the context",
        "A context that is declared without a value has to be provided on the way to every component that consumes it: around the views, `provide today = … { … }`, in the `app` for all of them, or in a test after `with`. Give the context a value, `context today: Date = …`, if one is right everywhere else.",
        r#"
context currency: string

component Price {
  property amount: int
  consume currency
  Text("$amount $currency")
}

app Shop {
  window Main(title: "Shop") { Price(amount: 3) }
}
"#,
        r#"
context currency: string

component Price {
  property amount: int
  consume currency
  Text("$amount $currency")
}

app Shop {
  provide currency = "EUR"
  window Main(title: "Shop") { Price(amount: 3) }
}
"#,
    ),
    error(
        "context.type",
        "The value doesn't fit the context",
        "A context has one type everywhere, the one that it is declared with.",
        r#"
context locale: string = "en"

component Page {
  provide locale = 49 { Text("Hallo") }
}
"#,
        r#"
context locale: string = "en"

component Page {
  provide locale = "de" { Text("Hallo") }
}
"#,
    ),
    warning(
        "provide.outer",
        "This isn't the value that is provided here",
        "`provide` is for the components inside of its block. The code of the component that writes the block still has the value from around it, also in the block. A component of its own, which consumes the name, gets the new one.",
        r#"
context size: string = "normal"

component Card {
  consume size
  provide size = "small" {
    Text("This is $size")
  }
}
"#,
        r#"
context size: string = "normal"

component Card {
  provide size = "small" { Note() }
}

component Note {
  consume size
  Text("This is $size")
}
"#,
    ),
    warning(
        "drop.copies",
        "An item can end up in two lists",
        "The handler puts the item into the list of its own component. If there are several of this component, an item of one can be let go in another, and the first list keeps it as well. Take only items of the own list, or keep all lists in one place, which takes the item out of the others.",
        r#"
struct Task {
  id: int
  title: string
}

component Tasks {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(task: Task, before: Task?) => tasks.place(task, before: before, by: t => t.id)) {
    for task in tasks key task.id {
      Row(carry: task) { task.title }
    }
  }
}

component Day {
  Column {
    Tasks()
    Tasks()
  }
}
"#,
        r#"
struct Task {
  id: int
  title: string
}

component Tasks {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(task: Task, before: Task?) if tasks.contains(task) => tasks.place(task, before: before, by: t => t.id)) {
    for task in tasks key task.id {
      Row(carry: task) { task.title }
    }
  }
}

component Day {
  Column {
    Tasks()
    Tasks()
  }
}
"#,
    ),
    error(
        "drop.items",
        "There are no places between items here",
        "A `drop` with a second parameter puts something between the items of a list: the views of the one `for` in it that carry the type of the second parameter. Each item is one view, and they stand in a `Column`, `Row`, `Flow` or `Grid`. To take something as a whole, leave out the second parameter.",
        r#"
struct Task {
  id: int
  title: string
}

component Board {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(task: Task, before: Task?) => tasks.place(task, before: before, by: t => t.id)) {
    for task in tasks key task.id {
      Text(task.title)
    }
  }
}

component Page {
  Column {
    Board()
    Box(carry: Task(3, "Rest")) { "Rest" }
  }
}
"#,
        r#"
struct Task {
  id: int
  title: string
}

component Board {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(task: Task, before: Task?) => tasks.place(task, before: before, by: t => t.id)) {
    for task in tasks key task.id {
      Row(carry: task) { task.title }
    }
  }
}
"#,
    ),
    warning(
        "drop.nothing",
        "Nothing brings what is taken",
        "No view of the program has a `carry` of this type, so the handler never runs. It takes exactly the type that it names.",
        r#"
struct Task {
  id: int
  title: string
}

component Board {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(title: string) => print(title)) {
    for task in tasks key task.id {
      Row { task.title }
    }
  }
}
"#,
        r#"
struct Task {
  id: int
  title: string
}

component Board {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(title: string) => print(title)) {
    for task in tasks key task.id {
      Row(carry: task.title) { task.title }
    }
  }
}
"#,
    ),
    error(
        "drop.place",
        "The last place has no item behind it",
        "The second parameter of a `drop` is the item behind the new place. At the end of the list there is none, so its type is an optional.",
        r#"
struct Task {
  id: int
  title: string
}

component Board {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(task: Task, before: Task) => tasks.place(task, before: before, by: t => t.id)) {
    for task in tasks key task.id {
      Row(carry: task) { task.title }
    }
  }
}
"#,
        r#"
struct Task {
  id: int
  title: string
}

component Board {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(task: Task, before: Task?) => tasks.place(task, before: before, by: t => t.id)) {
    for task in tasks key task.id {
      Row(carry: task) { task.title }
    }
  }
}
"#,
    ),
    error(
        "drop.type",
        "`drop` says what it takes",
        "Many things can be let go on a view: what the program carries itself, and files and text from other programs. The type of the parameter decides which of them the view takes. One thing is carried at a time, so a list is only taken from other programs, as `List<DropItem>`.",
        r#"
component Files {
  state count = 0
  Box(on drop(items) => count += items.count) { "$count files" }
}
"#,
        r#"
import std.input.{DropItem}

component Files {
  state count = 0
  Box(on drop(items: List<DropItem>) => count += items.count) { "$count files" }
}
"#,
    ),
    error(
        "event.duplicate",
        "The event has two handlers",
        "Put both into one handler: `on click { save(); close() }`. Only `key` can have several, each with a condition, and at most one without comes last: `on key(k) if k.is(.escape) => close()`. The same goes for the `drop`s of a view that take the same type.",
        r#"
import std.ui.{Button}

component Save {
  event save()
  event close()
  Button(on click => save(), on click => close()) { "Save" }
}
"#,
        r#"
import std.ui.{Button}

component Save {
  event save()
  event close()
  Button(on click { save(); close() }) { "Save" }
}
"#,
    ),
    error(
        "event.forward",
        "There is no event to pass this one on to",
        "`on save` alone calls the event `save` of the component where it is written. Without such an event, say what happens: `on save => …`. A handler for `key` always needs that, because it answers whether the key is used.",
        r#"
import std.ui.{Button}

component Editor {
  Button(on click) { "Save" }
}
"#,
        r#"
import std.ui.{Button}

component Editor {
  event click()
  Button(on click) { "Save" }
}
"#,
    ),
    error(
        "event.guard",
        "Only handlers for `key`, `wheel` and `drop` have a condition",
        "A key and the wheel go on to the next handler if the condition is false, and a view that is carried to the next target. Every other event arrives in any case, so ask in the handler: `on click { if ready { … } }`. The condition of a `drop` is asked while the view is still on its way: what other programs bring, and `before`, are known only when it is let go.",
        r#"
import std.ui.{Button}

component Save {
  event save()
  state ready = false
  Button(on click if ready => save()) { "Save" }
}
"#,
        r#"
import std.ui.{Button}

component Save {
  event save()
  state ready = false
  Button(on click => if ready { save() }) { "Save" }
}
"#,
    ),
    error(
        "event.parameters",
        "The handler takes more than the event brings",
        "A handler can leave out parameters, but not have more than the event.",
        r#"
import std.ui.{TextField}

component Name {
  state name = ""
  TextField(label: "Name", value: name, on change(old, new) => name = new)
}
"#,
        r#"
import std.ui.{TextField}

component Name {
  state name = ""
  TextField(label: "Name", value: name, on change(new) => name = new)
}
"#,
    ),
    error(
        "event.unhandled",
        "Nobody handles the event",
        "An event that nobody listens to is mostly forgotten, and then a button does nothing. Handle it with `on name => …`. If a component can do without, declare the event with a `?`: `event close?()`.",
        r#"
import std.ui.{Button}

component Page {
  Button { "Save" }
}
"#,
        r#"
import std.ui.{Button}

component Page {
  state saved = false
  Button(on click => saved = true) { if saved { "Saved" } else { "Save" } }
}
"#,
    ),
    warning(
        "event.unheard",
        "Nobody hears this event",
        "A `defer` in `mount` and a handler of `disappear` run when the component is removed already, and then its events do nothing. Tell a service instead, or let the parent do it where it removes the component.",
        r#"
component Editor {
  event closed()
  "Text"
  mount { defer closed() }
}
"#,
        r#"
service desk {
  state is_open = false
  func set_open(open: bool) { is_open = open }
}
component Editor {
  consume desk
  "Text"
  mount {
    desk.set_open(true)
    defer desk.set_open(false)
  }
}
"#,
    ),
    error(
        "event.unknown",
        "There is no such event",
        "Neither the component nor any view has an event with this name. The message suggests what was probably meant.",
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(on clik => save()) { "Save" }
}
"#,
        r#"
import std.ui.{Button}

component Save {
  event save()
  Button(on click => save()) { "Save" }
}
"#,
    ),
    warning(
        "focus.no_view",
        "Nothing here has this `id`",
        "`focus.to` looks among the views that the component writes itself, and at the outermost views of the components that it uses. An `id` inside of another component belongs to that one. If there is none, nothing gets the focus. Nothing is said about a component with an `id` that is computed, or whose own `id` can come from outside.",
        r#"
import std.ui.{Button}

component Search {
  consume focus
  Column {
    Box(id: "query", focusable: true) { "Search" }
    Button(on click => focus.to("qeury")) { "Look for something" }
  }
}
"#,
        r#"
import std.ui.{Button}

component Search {
  consume focus
  Column {
    Box(id: "query", focusable: true) { "Search" }
    Button(on click => focus.to("query")) { "Look for something" }
  }
}
"#,
    ),
    error(
        "grip.alone",
        "There is nothing to pick up",
        "A view with `grip: true` is the handle of the innermost view around it that has a `carry`. Without one, holding it does nothing.",
        r#"
struct Task {
  id: int
  title: string
}

component Board {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(task: Task, before: Task?) => tasks.place(task, before: before, by: t => t.id)) {
    for task in tasks key task.id {
      Row { Box(carry: task) { task.title }; Icon(.grip_vertical, label: "Move", grip: true) }
    }
  }
}
"#,
        r#"
struct Task {
  id: int
  title: string
}

component Board {
  state tasks = [Task(1, "Write"), Task(2, "Send")]
  Column(on drop(task: Task, before: Task?) => tasks.place(task, before: before, by: t => t.id)) {
    for task in tasks key task.id {
      Row(carry: task) { Text(task.title); Icon(.grip_vertical, label: "Move", grip: true) }
    }
  }
}
"#,
    ),
    warning(
        "key_up.unused",
        "Nothing here uses a key",
        "Only the view that used the key hears when it is let go, so `on key_up` needs an `on key` beside it that gives `true`. The views around it and those inside don't count.",
        r#"
component Game {
  state speed = 0
  Column(focusable: true, on key_up(_) => speed = 0) { "$speed" }
}
"#,
        r#"
import std.input.{Key}

component Game {
  state speed = 0
  Column(focusable: true, on key(k) => go(k), on key_up(_) => speed = 0) { "$speed" }
  func go(k: Key) -> bool {
    if k.is(.right) {
      speed = 1
      return true
    }
    return false
  }
}
"#,
    ),
    warning(
        "command.run",
        "The view doesn't know that it has a command",
        "Every view takes a `command`. A click does it, and so do its keys. The view is `disabled` while the command is, and a press on it leaves the keyboard in the field where somebody types. A handler that only runs the command does the first of these.",
        r#"
import std.input.{Command, Shortcut}
import std.ui.{Button}

component Bar {
  state count = 0
  computed add = Command("Add one", keys: Shortcut("j"), run: () => count += 1)
  Button(on click => add.run()) { "$count" }
}
"#,
        r#"
import std.input.{Command, Shortcut}
import std.ui.{Button}

component Bar {
  state count = 0
  computed add = Command("Add one", keys: Shortcut("j"), run: () => count += 1)
  Button(command: add) { "$count" }
}
"#,
    ),
    warning(
        "command.unheard",
        "The keys of this command do nothing most of the time",
        "The keys of a command are heard while a view with it is there, and the entries of a menu are only there while it is open. With `commands` on a view that is always there, they are heard at any time.",
        r#"
import std.input.{Command, Shortcut}
import std.ui.{Button, Menu, MenuItem}

component Bar {
  state count = 0
  state is_open = false
  computed add = Command("Add one", keys: Shortcut("j"), run: () => count += 1)
  Row {
    Button(on click => is_open = true) {
      "$count"
      if is_open { Menu(on close => is_open = false) { MenuItem(command: add) } }
    }
  }
}
"#,
        r#"
import std.input.{Command, Shortcut}
import std.ui.{Button, Menu, MenuItem}

component Bar {
  state count = 0
  state is_open = false
  computed add = Command("Add one", keys: Shortcut("j"), run: () => count += 1)
  Row(commands: [add]) {
    Button(on click => is_open = true) {
      "$count"
      if is_open { Menu(on close => is_open = false) { MenuItem(command: add) } }
    }
  }
}
"#,
    ),
    error(
        "shortcut.twice",
        "Two commands have the same keys",
        "Of the commands in one list, the first one that has a key gets it. So no key does another one with the same keys.",
        r#"
import std.input.{Command, Shortcut}

component Bar {
  state count = 0
  computed add = Command("Add one", keys: Shortcut("j"), run: () => count += 1)
  computed clear = Command("Clear", keys: Shortcut("j"), run: () => count = 0)
  Row(commands: [add, clear]) { "$count" }
}
"#,
        r#"
import std.input.{Command, Shortcut}

component Bar {
  state count = 0
  computed add = Command("Add one", keys: Shortcut("j"), run: () => count += 1)
  computed clear = Command("Clear", keys: Shortcut("j", shift: true), run: () => count = 0)
  Row(commands: [add, clear]) { "$count" }
}
"#,
    ),
    warning(
        "shortcut.browser",
        "Somebody else hears these keys first",
        "Browsers keep the keys for their windows and tabs, such as Ctrl+N, Ctrl+Shift+T and Ctrl+Tab, and on a Mac ⌘Q, ⌘H and ⌘M belong to the system. A program that has one of these as its target, by name in `targets`, needs other `keys` there. The old ones can stay in `more_keys`, for where they are free.",
        r#"
import std.input.{Command, Shortcut}
import std.ui.{Button}

component Bar {
  state count = 0
  computed add = Command("New one", keys: Shortcut("n"), run: () => count += 1)
  Button(command: add)
}

app Counter {
  targets { web }
  window Main(title: "Counter") { Bar() }
}
"#,
        r#"
import std.input.{Command, Shortcut}
import std.ui.{Button}

component Bar {
  state count = 0
  computed add = Command("New one", keys: Shortcut("j"), more_keys: [Shortcut("n")], run: () => count += 1)
  Button(command: add)
}

app Counter {
  targets { web }
  window Main(title: "Counter") { Bar() }
}
"#,
    ),
    error(
        "layout.column_span",
        "Nobody knows whether there are so many columns",
        "With `.fit` and `.fill`, a `Grid` has as many columns as fit, and that can be one. So a view in it covers one column, or the whole line with `.all`. For any other number, say how many columns there are: `columns: 3`, and another number in a `when` for narrow windows.",
        r#"
import std.ui.{Base}

component Shelf {
  Grid(columns: .fit(min: 200px), gap: space.md) {
    Text("New books", column_span: 2)
    "Dune"
    "Emma"
  }
}
"#,
        r#"
import std.ui.{Base}

component Shelf {
  Grid(columns: .fit(min: 200px), gap: space.md) {
    Text("New books", column_span: .all)
    "Dune"
    "Emma"
  }
}
"#,
    ),
    error(
        "layout.cyclic",
        "The size depends on the content, and the content on the size",
        "`self.width` and `self.height` can be read only if the root view says that its size comes from outside: with `.fill`, a length or a percentage. Otherwise the content could decide the size that decides the content. Being stretched by the parent isn't enough, because another parent might not do that. What a component shows has no say in a size that it reads, so it takes the space that there is and asks for none. In a view that is only as wide as what is in it, as with `width: .hug`, nothing gives it a width.",
        r#"
component Name {
  Row(width: .hug) { if self.width > 200px { "Ana Lopez" } else { "Ana" } }
}
"#,
        r#"
component Name {
  Row(width: .fill) { if self.width > 200px { "Ana Lopez" } else { "Ana" } }
}
"#,
    ),
    error(
        "layout.function",
        "The layout or drawing has no function that does it",
        "A `draw` paints with `func paint(canvas: Canvas, size: Size)`, or gives each point its color with `func pixel(at: Point, size: Size) -> Color`. A `layout` places its children with `func arrange(children: Children, limits: Limits) -> Size`. Without this function, or with another name or other parameters, nothing would be there.",
        r#"
import std.drawing.{Canvas, Rect, Size}

draw Bar(part: Ratio, tint: Color) {
  func painting(canvas: Canvas, size: Size) {
    canvas.fill_rect(Rect(0px, 0px, size.width * part, size.height), tint)
  }
}
"#,
        r#"
import std.drawing.{Canvas, Rect, Size}

draw Bar(part: Ratio, tint: Color) {
  func paint(canvas: Canvas, size: Size) {
    canvas.fill_rect(Rect(0px, 0px, size.width * part, size.height), tint)
  }
}
"#,
    ),
    error(
        "layout.no_component",
        "Only a component knows its own size",
        "`self.width` and `self.height` are the size of a component. A `draw` gets its size as a parameter of `paint` and `pixel`, a `layout` gets the limits and says how large it is, and the handlers of a `gesture` find the size of the view in `view_size` of the pointer.",
        r#"
import std.drawing.{Canvas, Size}

draw Dot(tint: Color) {
  func paint(canvas: Canvas, size: Size) {
    canvas.fill_circle(size.center, self.width / 4, tint)
  }
}
"#,
        r#"
import std.drawing.{Canvas, Size}

draw Dot(tint: Color) {
  func paint(canvas: Canvas, size: Size) {
    canvas.fill_circle(size.center, size.width / 4, tint)
  }
}
"#,
    ),
    warning(
        "layout.no_size",
        "The line has no length",
        "A `Divider` is as long as the view around it lets it be. In a `Row` that is nothing, unless it stands upright with `axis: .vertical`, or takes the free space with `fill: true`. In a `Column` it lies, and is as wide as the `Column` if that stretches it.",
        r#"
import std.ui.{Divider}

component Tools {
  Row(gap: space.sm) { "Pen"; Divider(); "Paper" }
}
"#,
        r#"
import std.ui.{Divider}

component Tools {
  Row(gap: space.sm) { "Pen"; Divider(axis: .vertical); "Paper" }
}
"#,
    ),
    warning(
        "layout.overflow",
        "The children can stick out",
        "For some texts and sizes of the window, the children need more space than there is. The message shows an example. Let one of them shrink with `overflow: .ellipsis` and `fill: true`, wrap them with `Flow`, or put them into a `Scroll`. A list that gets longer in a window needs a `Scroll` around it too, because what doesn't fit is cut off.",
        r#"
component Person {
  property name: string
  Row(width: .fill) { Box(width: 400px, height: 40px); Text(name) }
}
"#,
        r#"
component Person {
  property name: string
  Row(width: .fill) { Box(width: 40px, height: 40px); Text(name, fill: true, overflow: .ellipsis) }
}
"#,
    ),
    error(
        "state.in_view",
        "Views can't change anything while they are made",
        "Views and computed values are made whenever something they read has changed. If this changed a state, it would never end. Change states in a handler, a `watch` or `mount`. What follows from a state is a `computed`.",
        r#"
component Counter {
  state count = 0
  func next() -> int { count += 1; return count }
  Text("${next()}")
}
"#,
        r#"
import std.ui.{Button}

component Counter {
  state count = 0
  func next() { count += 1 }
  Button(on click => next()) { "$count" }
}
"#,
    ),
    error(
        "state.not_owner",
        "Only the owner changes a state",
        "The state of a service is changed by the functions of the service, so there is one place to look when it is wrong. Add a function to the service, and call it.",
        r#"
import std.ui.{Button}

service cart { state count = 0 }

component Add {
  consume cart
  Button(on click => cart.count += 1) { "Add" }
}
"#,
        r#"
import std.ui.{Button}

service cart {
  state count = 0
  func add() { count += 1 }
}

component Add {
  consume cart
  Button(on click => cart.add()) { "Add" }
}
"#,
    ),
    error(
        "state.order",
        "The state isn't there yet",
        "States get their first values from top to bottom, and this one uses one further down. Change their order.",
        r#"
component Range {
  state end = start + 10
  state start = 5
  Text("$start to $end")
}
"#,
        r#"
component Range {
  state start = 5
  state end = start + 10
  Text("$start to $end")
}
"#,
    ),
    error(
        "state.view",
        "Views can't be kept",
        "A view belongs to the place where it is made, so a state can't hold one. Keep what the view shows, such as an `enum` or a number, and make the view from it.",
        r#"
component Panel {
  state content: View = Text("Hello")
  Box { content }
}
"#,
        r#"
component Panel {
  state content = "Hello"
  Box { Text(content) }
}
"#,
    ),
    warning(
        "view.duplicate_key",
        "Two items have the same key",
        "Keys tell the items of a list apart, so that each keeps its state when the list changes. Two of them had the same one while the program ran. Use something that is different for each, such as an `id`.",
        r#"
component Names {
  state names = ["Ana", "Ben", "Ana"]
  Column {
    for name in names key name { Text(name, enter: .fade) }
  }
}
"#,
        r#"
component Names {
  state names = [(1, "Ana"), (2, "Ben"), (3, "Ana")]
  Column {
    for (id, name) in names key id { Text(name, enter: .fade) }
  }
}
"#,
    ),
    error(
        "view.key",
        "The items need a key",
        "Something in the loop has a memory: a state, a text field, a transition, or a gesture or service with a state. When the list changes, a key tells which item is which. Write one that stays the same: `for item in items key item.id { … }`.",
        r#"
component Names {
  property names: List<string>
  Column {
    for name in names { Text(name, enter: .fade) }
  }
}
"#,
        r#"
component Names {
  property names: List<string>
  Column {
    for name in names key name { Text(name, enter: .fade) }
  }
}
"#,
    ),
    warning(
        "view.lazy",
        "All items are made at once",
        "A column with `lazy` makes only the items that can be seen, if each of them is exactly one view. Put a `Column` or `Row` around everything that belongs to an item.",
        r#"
import std.ui.{Divider}

component Names {
  property names: List<string>
  Scroll {
    Column(lazy: true) {
      for name in names { Text(name); Divider() }
    }
  }
}
"#,
        r#"
import std.ui.{Divider}

component Names {
  property names: List<string>
  Scroll {
    Column(lazy: true) {
      for name in names { Column { Text(name); Divider() } }
    }
  }
}
"#,
    ),
    error(
        "view.statement",
        "Only views belong here",
        "Between the braces of a view stand views, texts, `if`, `match`, `for`, `let` and `provide`. Other statements go into a function or a handler.",
        r#"
component Count {
  property names: List<string>
  Column {
    var count = names.count
    Text("$count")
  }
}
"#,
        r#"
component Count {
  property names: List<string>
  Column {
    let count = names.count
    Text("$count")
  }
}
"#,
    ),
    error(
        "view.type",
        "This isn't a view",
        "Every expression between the braces of a view is shown, so it is a view or a text. Put a number into a text: `\"$count\"`.",
        r#"
component Count {
  property count: int
  Row { count }
}
"#,
        r#"
component Count {
  property count: int
  Row { "$count" }
}
"#,
    ),
    warning(
        "watch.never_starts",
        "A `watch` doesn't run at the beginning",
        "A `watch` runs when its value changes, and not for the first value. Here the condition is `true` from the start, so nothing changes, and the loop waits for a change that may never come. Give the `watch` something that becomes `true` when the component appears: a state that starts with `false`, and a `mount` that sets it.",
        r#"
component Stopwatch {
  consume clock
  state elapsed = 0s
  Text("${(elapsed / 1s).fixed(1)}")
  watch elapsed < 10s {
    while elapsed < 10s {
      let passed = await clock.frame()
      elapsed += passed
    }
  }
}
"#,
        r#"
component Stopwatch {
  consume clock
  state elapsed = 0s
  state on_screen = false
  Text("${(elapsed / 1s).fixed(1)}")
  mount { on_screen = true }
  watch on_screen && elapsed < 10s {
    while elapsed < 10s {
      let passed = await clock.frame()
      elapsed += passed
    }
  }
}
"#,
    ),
    warning(
        "watch.stops_itself",
        "A `watch` stops itself",
        "When the watched value changes, the `watch` starts again, and what is left of the old run stops at its next `await`. If the block changes the value itself and waits after that, it stops itself. Change the value as the last thing, or watch something that the block doesn't change, such as a number that counts what is new.",
        r#"
import std.ui.{TextField}

component Search {
  consume clock
  state query = ""
  state shown = ""
  Column {
    TextField(label: "Search", value: bind query)
    Text(shown)
  }
  watch query {
    query = query.trim()
    await clock.sleep(300ms)
    shown = query
  }
}
"#,
        r#"
import std.ui.{TextField}

component Search {
  consume clock
  state query = ""
  state shown = ""
  Column {
    TextField(label: "Search", value: bind query)
    Text(shown)
  }
  watch query {
    await clock.sleep(300ms)
    shown = query.trim()
  }
}
"#,
    ),
    error(
        "watch.type",
        "Changes of this can't be seen",
        "`watch` runs when a value is no longer equal to the one before, and functions and views can't be compared. Watch what they are made from.",
        r#"
component Search {
  property load: () -> int
  state count = 0
  Text("$count")
  watch load { count += 1 }
}
"#,
        r#"
component Search {
  property query: string
  state count = 0
  Text("$count")
  watch query { count += 1 }
}
"#,
    ),
];
