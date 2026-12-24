# State, events and async

## One owner

A value lives in one place. The component that owns it has a `state`; others get it as a `property` and ask for changes with an `event`.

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
    Text("€${price.fixed(2)}")
  }
}
```

- **Anything that can be calculated is `computed`.** Two states that must agree will disagree one day.
- `bind` works for `property x` with `event change(x: T)` or `event x_change(…)`, and into paths: `bind form.email`, `bind items[i].done`.
- Handlers see the newest state, and every assignment is visible in the next line. There are no stale closures.
- Lists and structs are changed directly: `items.push(x)`, `items[i].done = true`, `form.name = ""`.
- Give a `for` a `key` when its items hold state, focus or transitions. The compiler asks for it.
- A component's state is made when it appears and lost when it goes away. To keep it, own it further out or in a service.

## Shared state: services

```mosaic
struct Product { id: int, name: string, price: float }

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

Only the service's own functions change its state. Use a service for what belongs to the whole app (session, cart, settings), not to avoid passing two properties.
A `context` is for a value that a part of the tree shares, such as a density or a "close this menu" function: `context compact: bool = false`, `provide compact = true { … }`, `consume compact`.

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

- `user.value` keeps the last result while reloading: use it to avoid a flash of skeletons.
- Always show all three cases, and something useful when a list is empty.

## Doing things

- Handlers may wait: `on click { saving = true  defer saving = false  await store.save(note) }`. Show it with `busy: saving` on the button.
- `watch query { await clock.sleep(300ms)  run_search(query) }` runs after a change and drops its previous run, which is all that debouncing needs.
- `mount { … }` runs once on the screen. `defer` inside it runs when the component goes away.
- `await (a(), b())` waits for both at once, `await ids.map_async(id => load(id), at_once: 4)` for a whole list. `spawn f()` doesn't wait.
- Everything a component started stops when it goes away. There is nothing to clean up by hand except with `defer`.
- Functions outside components that use a service say so: `needs { http, clock }`.

## Screens

```mosaic
app Shop {
  title = "Shop"
  route "/" => Home()
  route "/product/:id" => ProductScreen(id: route.id)
  window Main(width: 1000px) { Router() }
}

component Home {
  consume router
  Button(on click => router.push("/product/42")) { "Open" }
}

component ProductScreen {
  property id: string
  Text("Product $id")
}
```

`Link("Help", to: "/help")` and `NavItem` go to places too. `router.back()` returns. `route "/*rest" => NotFound()`, written last, shows something for every other address.

## The system

`files.choose(types: ["png"])` and `files.save_as(name, data)` open the system's dialogs, `clipboard.write_text(…)` copies, `notifications.show(…)` and `share.send(…)` do what their names say. All are services: `consume files`.
