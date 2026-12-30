#import "../lib/spec.typ": *

= Components and state <components>

A component describes a part of the screen: what it is given, what it remembers, what it tells its parent, and which views it shows.
This chapter defines the members of a component and the life of an instance. #Sec("views") defines the views.

== Instances <components-instances>

A #term[component] is declared with `component` (#sec("grammar-components")).
A call of it, such as `Counter(step: 2)`, is a #term[view]: a value that describes something to show.
Where the program shows that value, it makes an #term[instance] of the component. Two places that show it make two instances, and each has everything below for itself:

- one cell for each property, state, computed value and consumed name (#sec("execution-cells")),
- the tasks that its code has started and that haven't ended (#sec("async-tasks")),
- the views that its body shows.

The declarations in the body are the component's members.
The instance whose code shows an instance is its #term[owner]. The instance around it on the screen is its #term[parent].
They are often the same, but not for what is passed to another component: in `Card { Chart() }`, the owner of the chart is the component where this is written, and the chart is inside the card.

Members can be written in any order and mixed with views. A member can be used before the place where it is declared; the first value of a `state` is the exception (#sec("components-state")).

*Names.* The members of a component share one set of names. Within the component a name means, in this order: a local name or parameter; a member; a group of tokens such as `color` (#sec("style-tokens")); a name of the module (#sec("declarations-lookup")). If a member has the name of a group, `color.accent` is still the token, provided that the group has one called `accent`. Everything else, such as `color` alone or `color.faded(50%)`, means the member.
`self.name` always means the member. `self` alone isn't a value.

#error-rule("component.duplicate_member")[Two members have the same name.]
#error-rule("component.self")[`self` is used in a component without a member name after it, other than in a spec.]

*The root view.* The views in the body of a component are its root block. It must show exactly one thing, the #term("root view")[root view]:

+ Of the statements among the members, exactly one isn't a `let`. This is the root statement. A component with a `mount` or a `watch` can do without: it works in the background and shows nothing.
+ The root statement is a call of a component, a string, a call of a function that returns a `View` or a `ScenePart` and whose own result fits this list, or an `if`, `match` or `provide`.
+ Each block of such an `if`, `match` or `provide` holds `let`s and at most one other statement, which fits this list too.

A branch without a view is allowed. The instance then shows nothing, but it exists, with its state, tasks and watches. It takes no place, and the `gap` of a container isn't put around it.

#error-rule("component.root")[A component without `mount` and `watch` shows no view, or one has two views next to each other, a `for`, or a `View` that was passed to it, where its root view belongs.]
#error-rule("component.endless")[A component always shows itself, directly or through other components. What stands in an `if`, in a `for`, in a `match` with several arms or in a property that another component shows only sometimes isn't shown always.]

#example[The first component is right. The second one needs a `Column` around its views.
```mosaic
component Notice {
  property text: string = ""
  if text != "" { Text(text) }
}
```
```mosaic-part
component Pair { "one"; "two" }        // error component.root
```]

=== Making and removing instances <components-life>

#algorithm("Make an instance", takes: [a component, arguments and a place on the screen])[
  + Set the properties to the arguments. A property without one gets its default.
  + Connect every consumed name with its provider (#sec("components-contexts")).
  + Give each `state` its first value, in the order of the declarations.
  + Show the root block: make its views from first to last. Each view is made completely, with everything inside it, before the next.
  + For each `watch`, remember what its expression is now.
  + After the next layout, run each `mount`, in the order of the declarations (#sec("components-effects")).
]

Each `async computed` is `loading` from the first step on. It starts when all views are made and the turn comes to it (#sec("async-load"), #sec("execution-turns")).
What needs the size of the instance waits until it is known (#sec("execution-size")).

An instance is removed together with the instances in its views, which go before it, from last to first. Its views are gone at once. What it does last runs when the views are up to date, before anything is painted (#sec("execution-life")):

#algorithm("End an instance", takes: [an instance that is removed])[
  + Cancel its tasks, the newest first (#sec("async-cancellation")).
  + Send `disappear` to the views it owned that listen to it, in reverse tree order.
  + Run the `defer`s of every `mount` that has ended, those of the one that ended last first, and in it the last `defer` first.
]

So no code of the program that can write a cell runs while views are made, updated or removed, and one instance is ended before the next.

Code of a removed instance can still run in three cases: the handler of `disappear` and a `defer` at its end, and a function value that something else has kept, such as the one behind an "Undo" button.
Such code reads the values that the cells had last, and can write them. Nothing shows them any more, no `watch` starts, and an event that it sends has no effect.
A task that it starts runs until its first wait and is cancelled there.

== Properties and slots <components-properties>

A #term[property] is a value that comes from the owner. The component can read it, but not change it.
Whenever the owner's views are updated, the property gets the new value of its argument (#sec("execution-updates")).

#infer(
  name: "C-Call",
  $"component" C #code("{") #code("property") p_i : T_i ... #code("}")$,
  $Gamma tack e_i : T_i "for each given" p_i$,
  $"each other" p_i "has a default"$,
  $Gamma tack C#code("(") p_1 #code(":") e_1 #code(",") ... #code(")") : code("View")$,
)

In words: a call of a component is a `View` if each argument fits the type of its property and every property without a default has an argument. If the component is a thing in space, it is a `ScenePart` instead (#sec("space-kinds")).
Implicit conversions apply (#sec("types-conversions")).

- The first property declared may be given without its name, as the first argument: `Text("Hi")`. All others need their name.
- Arguments are evaluated in the order in which they are written.
- What isn't the name of a property is an argument for the root view (#sec("views-arguments")).
- A default may use constants, tokens, pure functions of modules and types, other properties and consumed contexts, but no state and no computed value. While no argument is given it acts like a computed value: it follows the properties it uses. Defaults can't use each other in a circle.

#error-rule("component.missing_property")[A property without a default has no argument.]
#error-rule("component.unknown_argument")[An argument's name is neither a property of the component nor a universal argument.]
#error-rule("component.duplicate_argument")[An argument is given twice, or children are given both in braces and as `children:`.]
#error-rule("component.default")[The default of a property uses a state, a computed value or a service.]
#error-rule("component.assign_property")[A property is assigned to.]

*Children and slots.* A property whose type is `View`, `View?`, or a function that returns `View` is a #term[slot]. So is one with `ScenePart` in the place of `View`, and all that follows holds for it too.

- What stands in braces after the call is the argument for the property named `children`, whose type must be `View` or `View?`.
- Braces can also be the argument for any other property or parameter of the type `View` or `View?`, as in `Panel(actions: { Edit(); Delete() })`. What is in them is shown as in the braces after a call. For another type, this is the error `syntax.block_value`.
- A slot of type `View` without an argument and without a default is empty: it shows nothing. All other types need a default or an argument, also `View?`.
- A slot of type `View?` with the default `none` tells whether something was given.
- A slot is shown by naming it where a view can stand: `children`, or `row(track)` for a function.

Code in a slot belongs to the component where it is written. It reads and writes that component's cells, and `self` means that component.
But it is shown where the slot is: from that place, its views take the theme and inherit colors and fonts, and the components among them get their contexts and services. What the code itself consumes comes from the place of the component where it is written.

#error-rule("component.no_children")[Braces with views follow a call of a component without a property `children`.]

#example[The button changes `open` of `Page`, though `Card` shows it.
```mosaic
import std.ui.{Button, Divider}

component Card {
  property header: View? = none
  property children: View
  Column(pad: space.md) {
    if let shown = header {
      shown
      Divider()
    }
    children
  }
}

component Page {
  state open = false
  Card(header: Text("Q3")) {
    Button(on click => open = !open) { "Details" }
    if open { Text("12% more than in Q2") }
  }
}
```]

*Generic components.* `component Picker<T: Equatable>` has type parameters. They are inferred from the arguments or written, as for functions (#sec("types-generics")).
`Picker<int>` and `Picker<string>` count as different components when views are compared (#sec("views-identity")).

== Events <components-events>

An #term[event] tells the owner that something happened. `event change(count: int)` declares it, and the component calls it like a function: `change(3)`. The result has the type `void`.

A #term[handler] is the code after `on` in the arguments of a view: `on change(n) => total = n`.

- A handler may leave out parameters at the end: `on change => save()`. `_` skips one.
- `on open` alone passes the event on: it calls the event `open` of the component where it is written, also where another thing in the code has that name. That event gets as many of the first values that arrive as it has parameters, each converted to the type of its parameter. So `on change` means `on change(v) => change(v)` if `change` has one parameter. Not for the universal event `key`, whose handler has an answer.
- A handler belongs to the component where it is written. It sees the current values of that component's cells, not those from when the view was made.
- At most one handler for an event can be in the arguments of one call.
- A handler gives no value. The one exception is `key` (#sec("input-keys")).
- `event change(…)` must have a handler wherever the component is used. `event change?(…)` is optional. An `event click()` needs none in a call that has `href`, because the click leads there.

A call of an event runs like this:

+ The arguments are evaluated.
+ If there is no handler, nothing happens.
+ Otherwise the handler runs at once, as a part of the code that called the event. State that it writes can be seen as soon as the call returns.
+ A handler that contains `await` runs up to its first wait. The rest of it is a task of the instance that the handler belongs to, and the call returns (#sec("async-tasks")).

Events can be called from handlers, functions, `watch`, `mount` and tasks, but not while a value is computed or views are made (#sec("statements-purity")).
The name of an event without a call is a function value, as in `run: retry`. Calling that function calls the event.

`back != none` and `back == none` say whether an event declared with `?` is handled. The value is a `bool` that belongs to the call of the component, and can be read wherever a property can, except in the default of one.

- It is `true` if the call has a handler for the event, whatever that handler does.
- A handler that does nothing but call an optional event of the component that it is written in, as `on back => back()` does, only counts if that event is handled. So a component can pass an event on without claiming that somebody listens.
- An event without `?` is never `none`, and asking is an error.

#error-rule("event.unhandled")[A call of a component has no handler for an event that isn't optional.]
#error-rule("event.unheard", severity: "warning")[An event is called directly in a `defer` that stands directly in the block of a `mount`, or in the handler of `disappear` for a view that is there as long as the component: a view that isn't in an `if`, `match`, `for` or in the children of another component. By then the component is removed (#sec("execution-life")).]
#error-rule("event.unknown")[A handler names an event that neither the component nor a view has.]
#error-rule("event.duplicate")[Two handlers for the same event are in one call. Of the universal `key`, there can be any number with a condition (#sec("input-keys")), and after them one without. The same is true of the universal `drop` for each type that is taken (#sec("input-carry")).]
#error-rule("event.guard")[A handler for something else than the universal `key`, `wheel` or `drop` has a condition. Or the condition of a `drop` uses `before` or what comes from another program.]
#error-rule("event.parameters")[A handler has more parameters than the event. Or an event is passed on with `on name` alone, and the component's own event has more parameters, or one with a type that the value doesn't fit.]
#error-rule("event.forward")[`on name` stands alone, and the code belongs to no component with an event of that name. Or the event is the universal `key`.]

#example[A click on "Add" shows 1 and then calls `change(1)`. The call has returned before `count` is read again.
```mosaic
import std.ui.{Button}

component Adder {
  event change(count: int)
  state count = 0
  Button(on click {
    count += 1
    change(count)
  }) { "Add $count" }
}
```]

== Binding <components-bind>

`p: bind t` gives a property a value and also stores what comes back. It is a short form for an argument with a handler:

#table(
  columns: (1fr, 2fr),
  table.header[Written][Means],
  [`p: bind t`], [`p: t, on `_e_`(v) => t = v`],
  [`p: bind q`, where `q` is a property], [`p: q, on `_e_`(v) => `_f_`(v)`],
)

Here _e_ is the event that reports changes of `p`: `p_change` if the component has it, and otherwise `change`, if it has exactly one parameter and that has the name `p`. _f_ is the event for `q`, found in the same way in the component where `bind` is written.
A property with such an event is #term[bindable].

The target `t` is one of these:

- a `state` of the component where `bind` is written, or a path into one: `draft`, `draft.name`, `rows[i].done`, `point.0`,
- a bindable property of that component. A path into a property isn't a target.

If the target has the type $U$, the property the type $T$ and the event's parameter the type $V$, then $U$ must fit $T$, and $V$ must fit $U$ (#sec("types-conversions")).

A path is evaluated twice: when the property gets its value, and again when the event arrives, as in any assignment. An index that is outside the list by then stops the program (#sec("statements-assignment")).
With `bind` and a handler for the same event in one call, the value is stored first, and then the handler runs.

#error-rule("bind.property")[`bind` is used for a property that isn't bindable.]
#error-rule("bind.target")[The target of `bind` isn't state or a bindable property: it is a `let`, the item of a `for`, a computed value, a constant, state of a service, a part of a property, or an expression.]
#error-rule("bind.type")[The value that the event brings doesn't fit the target.]

#example[The item of a `for` is a copy, so it can't be bound. The path into the state can.
```mosaic
import std.ui.{TextField}

component Names {
  state people: List<string> = ["Ana", "Ben"]
  Column {
    for i in 0..<people.count {
      TextField(label: "Name ${i + 1}", value: bind people[i])
    }
  }
}
```]

== State <components-state>

`state name: T = e` declares a cell that belongs to the instance.

- `e` is evaluated once, when the instance is made. If `e` uses a property and the property changes later, the state stays.
- `e` may use properties, consumed names, constants, and the states declared before it. This includes what it uses through computed values and functions. It must be pure, with the exceptions that #sec("statements-purity") allows here.
- Without `: T`, the type is that of `e`. A type that doesn't follow from `e`, as for `[]` and `none`, must be written.
- Only code of the same component can assign to a state: its functions, handlers, `watch` and `mount`, wherever the views with the handlers are shown.
- An assignment takes effect at once. Code that runs later in the same turn sees the new value. The views follow at the end of the turn (#sec("execution-turns")).
- A state holds a value, not a reference. After `let before = items`, a change to `items` doesn't change `before`.

The type of a state can't contain `View`, because a view belongs to the place that shows it. Functions are allowed. Where a type parameter is a part of the type of a state, a call can't give it a type that contains `View`.

#error-rule("state.order")[The first value of a state uses a state that is declared later, directly, through a computed value or through a function.]
#error-rule("state.view")[The type of a state, a context or a service's state contains `View`, or a call gives a type parameter a type that brings one into a state.]
#error-rule("state.not_owner")[Code assigns to a state of another component or of a service.]
#error-rule("state.in_view")[A state is assigned to, or an event is called, while a value is computed or views are made.]

#example[`draft` keeps what was typed when `name` changes. The parent makes a new `Editor`, with a new `draft`, by giving it another key.
```mosaic
import std.ui.{TextField}

component Editor {
  property name: string
  state draft = name
  TextField(label: "Name", value: bind draft)
}

component Editors {
  property chosen: string
  Column { for name in [chosen] key name { Editor(name: name) } }
}
```]

When an instance is kept and when it is made anew, and so when state is kept or lost, is defined in #sec("views-identity").

== Computed values <components-computed>

`computed name: T = e` declares a cell whose value is always the value of `e`.

#infer(
  name: "C-Computed",
  $sigma tack e arrow.b.double v$,
  $code("computed") x #code("=") e "in" C$,
  $sigma tack x arrow.b.double v$,
)

In words: reading a computed value gives what its expression gives at that moment, with the cells $sigma$ as they are.

- `e` is pure. It may use everything in the component except `await`.
- `e` is evaluated only when something reads the value. A computed value that nothing reads can't stop the program.
- Computed values, defaults of properties, and the functions they call can't need each other in a circle. Every use in the text counts, also one that is never reached.

#error-rule("computed.cycle")[A computed value or a default needs its own value, directly or through others. The compiler follows every use in the text, also one that would never run. In a type, only uses of `self` count: a tree can add up the sizes of its children.]

#choice[An implementation may keep the value until something that it was made from changes, and may evaluate `e` again at any time. Only `print` shows the difference.]

`async computed name = f(…)` starts an asynchronous call and holds how far it is, as a `Load<T, E>`. #Sec("async-load") defines it.

#example[Reading `average` for an empty list would divide by zero, so nothing may read it then.
```mosaic
component Marks {
  property marks: List<int>
  computed average = marks.sum() / marks.count
  Text(if marks.is_empty { "No marks" } else { "$average on average" })
}
```]

== Contexts <components-contexts>

A #term[context] is a value that a view gives to everything inside it. `context name: T = e` declares it in a module, with the value it has where nothing gives another one. `e` is a constant expression (#sec("expressions-constants")). `context name: T` declares a #term[required context]: it has no value of its own, so something has to provide it wherever it is used.

- `provide name = e { … }` is a statement among views. It gives the context a value for the views in its block, at any depth.
- `provide name = e` in the `app` gives it a value for the whole program. `e` is a constant expression. The code of `on stop` and default implementations of services have this value too. The `locale` of the library can't be provided there, because the window follows it.
- `with { name: e }` gives it one in a test (#sec("tests-render")). What the `app` provides doesn't count in tests.
- `consume name` is a member of a component. It makes the name a cell that can be read like a property.

#algorithm("Look up a context", takes: [a context and an instance], gives: [its value])[
  + Start at the place where the instance is shown, and go outward through everything it is inside.
  + At the first `provide` for this context, the value is what its expression gave when the views around it were updated last.
  + If there is none, the value is the one from the `app`, or in a test the one after `with`.
  + If there is none either, the value is that of the declaration. A required context has none, and the program stops with a message that names it.
]

Going outward follows the places where things are shown, not where they are written. So a component can provide a context for its children, although its owner wrote them.
A component that provides a context doesn't see its own `provide`. Code in a slot reads the consumed cells of the component where it is written, which are looked up from that component's place.

A provided value changes only when the views of its provider are updated (#sec("execution-updates")), as a property does, and every instance that reads the context follows. So a handler that changes what a value is made of still reads the old one from the context. Whoever needs the new one at once reads the state itself.

#example[A click prints "outside 1" and then "inside 0". After it, `level` is 1.
```mosaic
import std.ui.{Button}

context level: int = 0

component Steps {
  event next()
  consume level
  Button("Up", on click {
    next()
    print("inside $level")
  })
}

component App {
  state count = 0
  provide level = count {
    Steps(on next {
      count += 1
      print("outside $count")
    })
  }
}
```]

#error-rule("context.not_consumed")[A member of a context or service is used in a component without `consume`, or in a function without `needs`.]
#error-rule("context.type")[The value of a `provide` doesn't fit the type of the context.]
#error-rule("context.missing")[A place where a required context is used can be reached from the app or a `render` of a test, and nothing on the way provides it. Or the code of a test or of `on stop` uses it by itself, and `with` or the `app` gives it no value.]
#error-rule("provide.outer", severity: "warning")[In the block of `provide name = …`, the component that writes the block uses `name` itself, in a value, a handler or a lambda. It has the value from around it.]

`context.missing` is decided from the text, in the same way as #code-ref("service.missing"). For an exported component of a library, the contexts it needs are part of its interface instead.

#example[`Badge` shows "small". `Outer` itself still sees "normal".
```mosaic
context density: string = "normal"

component Badge {
  consume density
  Text(density)
}

component Outer {
  consume density
  provide density = "small" {
    Column {
      Badge()
      Text(density)    // warning provide.outer
    }
  }
}
```]

Services are consumed and provided in the same way. #Sec("async-services") and #sec("async-provide") define them.

== Watch and mount <components-effects>

`watch e { … }` or `watch e => s` runs its block or statement after the value of `e` has changed. `mount { … }` runs its block once, after the instance has appeared.

*Watch.*
+ When the instance is made, the value of `e` is remembered, and nothing runs. If `e` needs the size of the instance, this happens as soon as the size is known (#sec("execution-size")).
+ When no other code is ready to run in a turn, `e` is evaluated. If the value differs from the one remembered, it is remembered instead, the previous run of the block is cancelled if it hasn't ended, and the block starts.
+ Several changes in between are seen as one. A value that changes and changes back isn't seen.

#Sec("types-values") says when a value differs from another. The type of `e` must be `Equatable`, which leaves out functions and views (#sec("types-traits")).
#Sec("execution-watches") defines the order in which the watches of several instances run, and how a chain of them that never ends is stopped.

*Mount.*
+ The block runs after the first layout that includes the instance, and before that frame is painted. `self.width` and `self.height` are known by then, unless the component shows nothing.
+ A `defer` that stands directly in the block runs when the instance is removed. Those in inner blocks run at the end of their block, as everywhere.
+ If the block is waiting when the instance is removed, it is cancelled, and its `defer`s run then.

Both blocks may use `await`, and may write state, call events and use services. `needs { … }` after the keyword names services that only this block uses.

#error-rule("watch.type")[The expression after `watch` has a type whose values can't be compared.]
#error-rule("watch.never_starts", severity: "warning")[The value after `watch`, or a part of the tuple after it, is also the condition of a `while` that stands directly in the block. It is `true` with the first values of the states and the default values of the properties, and no `mount` of the component reads or writes what it depends on.]
#error-rule("watch.stops_itself", severity: "warning")[The value after `watch` is a state, a part of one, how many items a state has, or a tuple with one of these. The block changes it, itself or by a call, and can come to an `await` after that, where the run is cancelled because the next one starts. The `await`s in a `while` whose condition asks for a state that is a `bool`, an enum or an optional don't count, since a change mostly ends that loop.]

#example[Every second, until the clock is removed.
```mosaic
component Clock {
  property running: bool
  consume clock, log
  state seconds = 0
  Text("$seconds s")
  watch running {
    while running {
      await clock.sleep(1s)
      seconds += 1
    }
  }
  mount {
    log.info("started")
    defer log.info("stopped")
  }
}
```
If `running` is `true` from the start, nothing counts: a `watch` doesn't run for the first value. Calling the same function in `mount` does it.]

== Semantics <components-semantics>

`semantics(role: .slider, value_text: "$volume percent")` says what the component is for assistive technology.
Its arguments are the universal arguments of the group "Meaning" (#sec("views-arguments")). They act as if they were the last arguments of the root view, whichever is shown: they win over what the root view sets itself, and arguments where the component is used win over them.

#error-rule("component.semantics")[A component has more than one `semantics`, or one with an argument that isn't in the group "Meaning".]

== Page <components-page>

`page(title: "Menu", description: "What we cook this month.")` says what is true of the page that the component is shown on. A page is what a window shows. This has no layout and no effect, and each argument can be left out.

#table(
  columns: (auto, auto, 1fr),
  table.header[Argument][Type][Meaning],
  [`title`], [`string`], [The title of the window, on every target],
  [`description`], [`string`], [What the page is about, in a sentence or two, for search engines and wherever people link to it],
  [`picture`], [`image?`], [What is shown where people link to it. `none` means that there is no picture],
  [`listed`], [`bool`], [`false`: search engines don't list the page],
  [`about`], [`Json?`], [Structured data, as search engines read it],
  [`also`], [`List<string>`], [Addresses of other forms of the page, such as `/feed.xml`],
)

*Which one counts.* For each fact, the last component in tree order that says it. A component comes before what it shows, so an inner one wins over the one around it. If no component says a `title`, it is that of the window (#sec("apps-windows")).
At the end of each turn, a window whose title is another one now gets it. The other facts are for whoever reads the page as a file: a running program doesn't change them.

`page` is a word only in front of a bracket at the start of a member. Everything else can have this name, also a property.

#error-rule("component.page")[A component has more than one `page`, or one with an argument that isn't in this table or has no name.]

#example[The window is called "Mail", "(2) Mail" while there are two unread letters, and "Rice that never sticks" while that letter is open.
```mosaic
import std.ui.{Heading}

component Mail {
  state unread = 2
  state open: string? = none
  page(title: if unread == 0 { "Mail" } else { "($unread) Mail" })
  if let name = open { Letter(name) } else { Text("Choose a letter") }
}

component Letter {
  property name: string
  page(title: name)
  Heading(name)
}
```]
