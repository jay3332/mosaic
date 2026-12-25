# State, events and async

## One owner

The component that owns a value has a `state`. Others get it as a `property` and ask for changes with an `event`.

```mosaic
component Stepper {
  property value: int
  event change(value: int)
  Row(gap: space.sm) {
    IconButton(icon: .minus, label: "Less", on click => change(value - 1))
    Text("$value", font: font.label.numeric)
    IconButton(icon: .plus, label: "More", on click => change(value + 1))
  }
}

component Order {
  state count = 1
  computed price = 4.5 * float(count)       // derived, so not a state
  Column(gap: space.md) {
    Stepper(value: bind count)               // same as: value: count, on change(v) => count = v
    Text(price.money("EUR"))
  }
}
```

- **Anything that can be calculated is `computed`**, so that nothing can disagree.
- `bind` works for `property x` with `event change(x: T)` or `event x_change(…)`, and into paths: `bind form.email`, `bind items[i].done`.
- Handlers always see the newest state.
- Change lists and structs in place: `items.push(x)`, `items[i].done = true`. An `item` from `for`, `find` or a parameter is a copy, and changing it does nothing to the list.
- Give a `for` a `key` when its items hold state, focus or transitions: an `id`, or whatever stays the same while the item changes.
- State is lost when its component goes away. To keep it, own it further out or in a service.
- A component keeps its state when it gets another item. To begin anew, give it a key: `for one in [shown] key one.id { Details(monitor: one) }`.
- `bind` doesn't go into a part of a property. A form owns its draft: `state draft = given`, `value: bind draft.title`, and `event save(draft: Person)` at the end.
- A state can't hold a `View`, but a function that makes one: `state body: (() -> View)? = none`.

## Shared state: services

```mosaic
export struct Product { id: int, name: string, price: float }

export service cart {
  state items: List<Product> = []
  computed total: float = items.map(i => i.price).sum()
  func add(item: Product) { items.push(item) }
}

component CartButton {
  consume cart
  property product: Product
  Button(on click => cart.add(product)) { "Add (${cart.items.count})" }
}
```

A service can leave to its implementations what differs: `func logout()` without a body, and beside such a function `state token: string?` and `computed signed_in: bool` without a value. `service Local for session { … }` must have them all.

Only its own functions change the state of a service. Use one for what belongs to the whole app (session, cart, settings), not to avoid passing two properties.
A `context` is a value for a part of the tree: `context compact: bool = false`, `provide compact = true { … }`, `consume compact`.

## Loading

```mosaic
struct User { id: int, name: string }

async func load_user(id: int) -> Result<User, HttpError> needs { http } {
  let answer = await http.get("https://api.example.com/users/$id")?
  return json.decode<User>(answer.body).map_error(e => .failed(e.message))
}

component Profile {
  property id: int
  consume http
  async computed user = load_user(id)      // runs again when `id` changes, and drops the old call

  match user {
    case loading => Skeleton(rows: 3)
    case failed(e) => ErrorNote(message: e.message, on retry => user.reload())
    case ready(person) => Text(person.name, font: font.title)
  }
}
```

- A service that writes `firstName` or `first-name`: `json.decode<User>(text, names: .camel)`, or `.kebab`, `.pascal`. The same argument for `json.encode`.
- `Instant`, `Date` and `Time` in a struct are texts such as `"2026-12-25T09:30:00Z"`. For what has no fixed shape there is `json.Json`; `image: json.Json?` with `.null` sends a `null`, and with `none` nothing.
- Show all three cases, and something useful when a list is empty. `user.value` keeps the last result while reloading, without a flash of skeletons.
- `await f()?` is all that a `?` needs. Anything else goes behind parentheses: `(await http.get(url)).map_error(e => e.message)?`.
- Functions outside of components say which services they use: `needs { http, clock }`.

## Doing things

```mosaic
component Editor {
  property name: string
  consume clock, files, toasts
  state text = ""
  state saving = false

  async func save() {
    saving = true
    defer saving = false          // at the end, whatever happens
    if let .error(_) = await files.write(name, text) { toasts.show("$name isn't saved", tone: .danger) }
  }
  mount {                         // once on the screen; a `defer` in it runs when the component goes away
    if let .ok(old) = await files.read(name) { text = old }
  }
  watch text {                    // after a change. The next one stops a run that still waits,
    await clock.sleep(300ms)      // which is all that debouncing needs
    await save()
  }
  Column(gap: space.md, on key(k) {
    if !k.shortcut("s") { return false }
    save()                        // goes on by itself: a `key` handler answers at once, so it can't `await`
    return true
  }) {
    TextArea(label: name, value: bind text)
    Button(busy: saving, on click => save()) { "Save" }
  }
}
```

- A `watch` that changes what it watches starts again too, and so stops itself at the next `await`. Let it watch something else, such as a counter.
- A `watch` doesn't run at the beginning. For a loop that runs while something holds: `state on_screen = false`, `mount { on_screen = true }` and `watch on_screen && playing { while playing { … } }`.
- `await (a(), b())` waits for both at once, `await ids.map_async(id => load(id), at_once: 4)` for a whole list. `spawn f()` doesn't wait.
- Everything a component started stops when it goes away.
- That includes a request that an `async` function of a service makes for it. What has to outlive the screen, as in "save, then close", begins in a function of the service that isn't `async`.
- `await` stands on a line of its own: `let passed = await clock.frame()`, then `elapsed += passed`. `elapsed += await …` reads `elapsed` before it waits, and loses what changes meanwhile.
- Clocks count from a moment, `clock.now().since(began)`. `sleep(1s)` in a loop comes a little later each time; `next = next.plus(1s)`, then `await clock.until(next)`, doesn't.
- A component that only does something needs a view that takes no place: `mount { … }` and `if false { Spacer() }`. A box of 0px counts for the `gap` around it.
- An event that is sent while a component goes away, in the `defer` of a `mount` or on `disappear`, doesn't arrive. A function of a service does: `mount { defer desk.set_typing(false) }`.

## Undo

```mosaic
component Shopping {
  state items: History<List<string>> = History(["Bread"])
  Column(gap: space.sm) {
    for (i, item) in items.value.enumerated() key item {
      Text(item)
      IconButton(icon: .x, label: "Remove $item", on click {
        items.step()                       // before the change: what is there now can come back
        items.value.remove(i)
      })
    }
    Row(gap: space.sm) {
      Button(disabled: !items.can_undo, on click => items.undo()) { "Undo" }
      Button(disabled: !items.can_redo, on click => items.redo()) { "Redo" }
    }
  }
}
```

- One `step()` for all that a person sees as one change: before the first change of a drag, not for each movement. No `step()` for what isn't undone, such as a selection.
- `History<EditedText>` is for a text that the program edits itself: `text.step(more, over)`, then `text.value.write(more, over)`. Then a word is one step, and so are letters that are deleted one behind the other.
- What is in one history goes back together. What has to be saved compares: `items.value != saved`.
- It keeps 200 steps. A `TextInput` has its own undo and needs nothing.

## Screens

```mosaic
app Shop {
  title = "Shop"
  route "/" => Home()
  route "/product/:id" => ProductScreen(id: route.id)
  route "/*rest" => EmptyState(title: "Nothing here")     // every other address
  window Main(width: 1000px) { Router() }
}

component Home {
  Button(href: "/product/42") { "Open" }
}

component ProductScreen {
  property id: string
  Text("Product $id")
}
```

`Link("Help", href: "/help")` goes to a place, and so do `Button`, `ListRow` and `NavItem` with `href`. In a handler, `router.push("/done")` and `router.back()` do it, with `consume router`. `router.back(to: "/")` leaves a flow of several pages at once.

A `Scroll` around the `Router` stays where it is when the page changes. With `for path in [router.path] key path { Scroll(fill: true) { Router() } }` each page begins at its top.

## The system

These are services too: `files.choose(types: ["png"])` and `files.save_as(name, data)` open the system's dialogs, `storage` keeps small texts, and `clipboard`, `notifications` and `share` do what they say.

- `files.write(path, text, overwrite: false)` only makes a new file, and gives `.error(.already_exists)` otherwise.
- `await storage.changed("key")` and `await files.changed(path)` wait for the next change by another window or program, in a `while true` of a `mount`. Its own changes don't count.
- `share.send(…)` gives `.shared`, `.copied` or `.cancelled`. After `.copied`, say so: nothing else is seen.
