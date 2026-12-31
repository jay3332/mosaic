# 12 Screens

Larger programs have places to go to, and things that come to the front.

## Places

An `app` can have **routes**. Each has an address, as on a website, and says what is shown there:

```mosaic
import std.ui.{Link, Page}

struct Book {
  id: string
  title: string
  author: string
}

const books = [
  Book(id: "emma", title: "Emma", author: "Jane Austen"),
  Book(id: "dune", title: "Dune", author: "Frank Herbert"),
]

app Library {
  title = "Library"
  route "/" => BookList()
  route "/books/:id" => BookPage(id: route.id)
  route "/*rest" => NotFound()
  window Main(title: "Library", width: 720px, height: 560px, min_width: 320px) { Router() }
}

component BookList {
  Page(title: "Books") {
    for book in books { Link(book.title, href: "/books/${book.id}") }
  }
}

component BookPage {
  property id: string
  computed book = books.find(b => b.id == id)
  page(title: book?.title ?? "Library")

  if let found = book {
    Page(title: found.title, subtitle: found.author) { Link("All books", href: "/") }
  } else {
    NotFound()
  }
}

component NotFound {
  Page(title: "Nothing here") { Link("All books", href: "/") }
}
```

![A page with the title "Books" and two links](routes.png)

- `Router()` is where the place of the moment is shown. Around it goes what is always there, such as a bar.
- In a `Scroll(fill: true) { Router() }` each new page begins at its top, and going back leads to where it was. `Link("Prices", href: "#prices")` goes to the view with `id: "prices"`.
- `:id` stands for any one part of the address, and `route.id` is what it was. `*rest` stands for whatever is left. The first route that fits is taken, so this one comes last.
- In a browser these are real addresses: people can go back, and send them to each other. On a computer or a phone they work inside of the program.
- On a phone, people go back as in every other program: with the button or the gesture of Android, and on an iPhone with a finger that comes in from the edge. A dialog that is open closes first.
- `page(title: …)` is the title of the window and of the tab, for as long as the component is there. Other components keep the title of the window. It follows the state like everything else, as in `page(title: "$unread new letters")`. `description` says in a sentence what it is about: search engines show it below the title. Give the outermost component one, too, for places that have none. `picture` is shown where people share a link to the page, if the app says where it is with `site = "https://…"`.
- `Link` goes to a place. From a handler, use the service: `consume router`, then `router.push("/books/emma")`, and `router.back()`. After something is done, `router.back(to: "/books")` goes back to the list, however many pages came after it.

With many places, the link, the address and the page of one of them easily get apart. A function is a value, so a list can keep the three together:

```mosaic
import std.ui.{EmptyState, Link, Page}

struct Place {
  name: string
  title: string
  show: () -> View
}

/// Everything that the program has. One more place is one more line.
const places: List<Place> = [
  Place("read", "Read", () => Text("Emma, Dune")),
  Place("lent", "Lent", () => Text("Kindred, to Mara, since May")),
  Place("wishes", "Wishes", () => EmptyState(title: "Nothing to wish for", icon: .heart)),
]

app Library {
  title = "Library"
  route "/" => PlacePage(name: "read")
  route "/:name" => PlacePage(name: route.name)
  window Main(title: "Library", width: 720px, height: 560px, min_width: 320px) {
    Column(width: .fill, height: .fill) {
      Row(pad: space.lg, gap: space.lg) {
        for place in places { Link(place.title, href: "/${place.name}") }
      }
      Router()
    }
  }
}

component PlacePage {
  property name: string
  computed place = places.find(p => p.name == name)

  if let found = place {
    Page(title: found.title) { found.show() }
  } else {
    Page(title: "Nothing here") { Link("All books", href: "/") }
  }
}
```

![Three links, below them the title "Read" and the words "Emma, Dune"](places.png)

For a program with several places, `SidebarLayout` has a column with `NavItem`s, which becomes a menu on a narrow screen. With `main_places: Row { NavItem(…) … }`, the most important ones also stand in a bar at the bottom there. `Tabs` changes between parts of one page, `Breadcrumbs` shows the way back.

## A page for each item

When you write the program, you may already know what there is: the dishes of a restaurant, the articles of a blog. Then a `for` makes a route for each of them:

```mosaic
import std.ui.{Link, Page, Redirect}
import std.url

struct Dish {
  name: string
  text: string
}

const dishes = [Dish("Rice with beans", "From the pot."), Dish("Lemon cake", "With a thick crust.")]

app Restaurant {
  site = "https://ana.example"
  route "/" => MenuPage()
  for dish in dishes { route "/${url.slug(dish.name)}" => DishPage(dish: dish) }
  route "/cake" => Redirect(to: "/lemon-cake")
  route "/dishes.txt" => dishes.map(dish => url.full("/${url.slug(dish.name)}")).join("\n")
}

component MenuPage {
  Page(title: "Menu") {
    for dish in dishes { Link(dish.name, href: "/${url.slug(dish.name)}") }
  }
}

component DishPage {
  property dish: Dish
  Page(title: dish.name) { Text(dish.text) }
}
```

- The page gets the whole dish, and nobody has to look for it or to say what happens if there is none.
- `url.slug` makes a part of an address out of any text: `/lemon-cake`. If two dishes get the same address, Mosaic says so when the program is built.
- `Redirect` leads from an old address to the new one, so that links from elsewhere still work.
- A route with a text or `Bytes` is a **file**. In a browser it stands at its address, for other programs to read. In the program itself, `http.get("/dishes.txt")` gives it on every target, also without a network.
- `site` says where the program is on the web, and `url.full("/lemon-cake")` is the whole address of a page, for whatever leaves the program.

`page` can say more than the title, for search engines and for wherever people link to the page:

```mosaic
component CakePage {
  page(
    title: "Lemon cake",
    description: "A cake that stays fresh for a week.",
    picture: image.url("/lemon-cake.jpg"),
  )
  Text("Take three lemons.")
}
```

`listed: false` keeps a page out of search engines, and `also: ["/feed.xml"]` names other forms of it. `about` says what the page is about in a form that search engines read, and `std.facts` writes it: `about: facts.article(published: post.day, author: "Ana")`. It also has `product`, `restaurant`, `shop`, `event` and `questions`.

People can follow a site with a feed. It is a file like any other:

```mosaic
import std.feed
import std.time.{Date}

struct Post { title: string, address: string, day: Date }
const posts = [Post("Lemon cake", "/lemon-cake", Date(2026, 11, 2))]

app Kitchen {
  site = "https://ana.example"
  route "/" => Text("Ana cooks")
  route "/feed.xml" => feed.write(
    title: "Ana cooks",
    entries: posts.map(post => feed.Entry(title: post.title, address: post.address, day: post.day)),
  )
}
```

For a place with opening hours, `facts.is_open(hours, zone: "Europe/Vienna", at: now)` knows whether it is open, wherever the person is. The time comes from `mount { now = clock.now() }`, with `state now: Instant? = none`, because a view can't ask the clock itself.

`mosaic build` makes a file for each place that it knows, and more around them:

- `404.html` is what servers show for all other addresses. It has the view of `route "/*rest"`, if there is one.
- With `site`, each page has its own whole address in it, and there are a `sitemap.xml` and a `robots.txt`. A route for a file with one of these names takes its place.
- With `site`, a page in one language shows dates and prices to everybody as people write them in this language, so they are in the file. Without it, a page writes them as each visitor is used to.
- A link to a place that isn't there is a warning in `mosaic check` and an error of a build for the web: `/lemon-cakes`, or `/lemon-cake#oven` if no view on that page has `id: "oven"`.

The list has to be known when the program is built: a constant, or something in a file of the package. For what comes later, such as what somebody types, take `:id`.

## Ask first

A `Dialog` stands in front of everything until it is answered. Show it with `if`:

```mosaic
import std.ui.{Button, Dialog, IconButton, Page}

export component App {
  state books = ["Emma", "Dune"]
  state removing: string? = none

  Page(title: "Books") {
    for book in books key book {
      Row(gap: space.sm) {
        Text(book, fill: true)
        IconButton(icon: .trash, label: "Remove $book", on click => removing = book)
      }
    }
    if let book = removing {
      Dialog(
        title: "Remove “$book”?",
        on close => removing = none,
        actions: Button(
          use Danger,
          on click {
            books.remove_where(b => b == book)
            removing = none
          },
        ) { "Remove" },
      ) { "Your notes about it are removed too." }
    }
  }
}
```

![A question in front of a darkened page, with the buttons "Cancel" and "Remove"](dialog.png)

`removing` is the book in question, or nothing. So there is no dialog without a book, and no second state that says whether it is open.

The dialog takes the keyboard, and Escape closes it, which is the event `close`. A "Cancel" is added by itself.

For the question whether somebody really wants to leave a form, there is a view of its own. It asks when they close the window or go to another page, and only while there is something to lose:

```mosaic
import std.ui.{Button, Page, TextField, UnsavedChanges}

export component App {
  state name = "Ana"
  state draft = "Ana"

  Page(title: "Profile") {
    TextField("Name", value: bind draft)
    Button(use Primary, on click => name = draft) { "Save" }
    UnsavedChanges(when: draft != name, on save => name = draft)
  }
}
```

Whoever answers "Save" leaves as soon as `when` is false, so saving may take a while. In a browser, closing the tab brings up the question of the browser instead.

Buttons say what they do: "Remove", not "OK". And ask rarely. People who are asked all the time click without reading. Better do it, and offer a way back:

```mosaic
import std.ui.{IconButton, Page, Toasts, toasts}

export component App {
  state books = ["Emma", "Dune", "Kindred"]
  consume toasts

  func remove(book: string) {
    let place = books.index_of(book) else { return }
    books.remove(at: place)
    toasts.show("Removed “$book”", action: "Undo", run: () => books.insert(book, at: min(place, books.count)))
  }

  Page(title: "Books") {
    for book in books key book {
      Row(gap: space.sm) {
        Text(book, fill: true)
        IconButton(icon: .trash, label: "Remove $book", on click => remove(book))
      }
    }
    Toasts()
  }
}
```

![Two books, and at the lower edge a dark bar with 'Removed "Dune"' and the button "Undo"](undo.png)

"Undo" puts back this one book, at its old place. Don't keep the whole list from before for that: the message stays for some seconds, and whoever adds a book meanwhile would lose it. The `min` is for books that were removed since.

## Opened from outside

A program that is installed can have addresses of its own, so that a mail, a page or another program can open a place in it. Say how they begin:

```mosaic
app Shelf {
  id = "com.example.shelf"
  schemes = ["com.example.shelf"]
  route "/" => Text("All books")
  route "/books/:title" => Text(route.title)
  window Main(title: "Shelf") { Router() }
}

test "a link opens the book" {
  let view = render Router()
  expect view.open("com.example.shelf:/books/Emma")
  expect view.text == "Emma"
}
```

The packages that `mosaic build` makes tell the system about it. From then on, `com.example.shelf:/books/Emma` opens the program at the route `/books/Emma`, and starts it first if it isn't running. `mosaic run` doesn't tell the system anything, so there you try it with `view.open` in a test.

A short name such as `shelf` works too, and reads better in a mail. But nobody makes sure that only one program has it. If there are two, the system chooses one, or asks. The web address that you have turned around for the `id` is yours, so take that one for everything that matters.

A page can have such addresses too, once somebody has installed it from the browser: see [chapter 19](19-shipping.md#build). Browsers take only names of letters, and put `web+` in front of them. So `shelf` is `web+shelf:/books/Emma` there, and `com.example.shelf` is nothing. If you need both, write `schemes = ["com.example.shelf", "shelf"]`.

Anybody can open such an address: a page can do it as soon as somebody looks at it. So a page of your program must not do anything just because it was opened. `/books/Emma/remove` can ask whether the book should go, but not remove it.

### Signing in

Many services let people sign in on a page of theirs, and then open an address of your program with the answer. The answer is for whoever has asked, and not a place to show, so wait for it:

```mosaic
import std.app.{arrivals}
import std.binary.{Bytes}
import std.hash.{sha256}
import std.ui.{Button}
import std.url.{UrlQuery}

app Shelf {
  id = "com.example.shelf"
  schemes = ["com.example.shelf"]
  window Main(title: "Shelf") { SignIn() }
}

const back_here = "com.example.shelf:/signed-in"

component SignIn {
  consume arrivals, http, random, window
  state status = "Not signed in"

  async func sign_in() {
    let state = random.secret()
    let secret = random.secret()
    let asked = UrlQuery.from([
      ("response_type", "code"),
      ("client_id", "shelf"),
      ("redirect_uri", back_here),
      ("state", state),
      ("code_challenge", for_address(sha256(secret.to_bytes()))),
      ("code_challenge_method", "S256"),
    ])
    window.open_url("https://books.example/authorize?${asked.text}")
    status = "Go on in the browser"

    var code: string? = none
    while code == none {
      let answer = UrlQuery((await arrivals.place("/signed-in")).split("?").get(1) ?? "")
      // Anybody can open this address. Only the page that we have opened knows the state.
      if answer.get("state") == state { code = answer.get("code") ?? "" }
    }

    let sent = await http.post(
      "https://books.example/token",
      .form([
        ("grant_type", .text("authorization_code")),
        ("client_id", .text("shelf")),
        ("redirect_uri", .text(back_here)),
        ("code", .text(code ?? "")),
        ("code_verifier", .text(secret)),
      ]),
    )
    status = match sent {
      case ok(_) => "Signed in"
      case error(e) => "That didn't work: ${e.message}"
    }
  }

  Column(gap: space.md) {
    Button(use Primary, on click => sign_in()) { "Sign in" }
    Text(status)
  }
}

/// Base64 without the signs that mean something in an address.
func for_address(data: Bytes) -> string =
  data.base64().replace("+", with: "-").replace("/", with: "_").replace("=", with: "")
```

Two things in it look as if they could be left out, and must not be:

- **`state`** is a word that nobody can guess. An answer without it isn't one to our question: somebody else has opened the address, perhaps to sign you in as themselves. The loop goes on waiting then.
- **`code_challenge`** is for the case that another program gets the answer. It is made of a secret that stays here, and the service gives the key only to whoever shows the secret. This is called PKCE, and good services insist on it.

`arrivals.place` waits as long as the component is there. A phone can end a program while its user is in the browser. Then nobody waits any more, and the answer goes to the route `/signed-in`. Have one that says so, with a button to begin again.

`mosaic run` doesn't tell the system about `schemes`, and some services don't take them. On computers there is another way: `arrivals.listen` has an address such as `http://127.0.0.1:51004/signed-in` for as long as its function runs. The browser shows a short page there, which says that one can go back to the program, and `arrivals.place` gets the place as always. The system chooses another port each time, so the service has to allow any. On pages and phones `listen` gives `none` at once.

```mosaic
import std.app.{arrivals}
import std.url.{UrlQuery}

/// The answer of the service, or `none` where there is no such address.
async func answer_here(state: string) -> string? needs { arrivals, window } = await arrivals.listen(
  "/signed-in",
  async address => {
    let asked = UrlQuery.from([("redirect_uri", address), ("state", state)])
    window.open_url("https://books.example/authorize?${asked.text}")
    while true {
      let place = await arrivals.place("/signed-in")
      if UrlQuery(place.split("?").get(1) ?? "").get("state") == state { return place }
    }
  },
)
```

You don't have to write any of this: the package [`sign_in`](https://github.com/jay3332/mosaic/tree/main/packages/sign-in) does it, keeps the keys in `secrets`, and renews them.

### Files

`file_types` says which files the program opens. The system then offers it for them, and gives the files to whoever asks:

```mosaic
import std.app.{FileType, arrivals}
import std.test.{TestFiles}

app Shelf {
  id = "com.example.shelf"
  file_types = [FileType("Book list", endings: ["books"], mime: "application/x-books", is_own: true)]
  window Main(title: "Shelf") { Lists() }
}

component Lists {
  consume arrivals
  state names: List<string> = []

  mount {
    while true {
      for file in await arrivals.opened() { names.push(file.name) }
    }
  }

  Scroll {
    Column {
      for name in names key name { Text(name) }
    }
  }
}

test "shows the lists that are opened" {
  let view = render Lists() with { files: TestFiles(["/summer.books": "Emma".to_bytes()]) }
  view.open_files(["/summer.books"])
  expect view.text == "summer.books"
}
```

Files wait until somebody asks, up to a hundred at a time that were opened one by one. After that, the oldest are forgotten.

`is_own` is for a kind of file that you have invented. Leave it out for others, such as `txt`.

A program with `schemes` is there only once: starting it again brings the one that runs to the front, with the address. Without them, each file opens a program of its own on Windows and Linux. `once = true` or `once = false` in the `app` says it the other way round. Leave it alone if people sign in as above, or the answer reaches a second program that has never asked.

## Attached to something

Menus, tooltips and popovers belong to the view that they are written in, and appear beside it:

```mosaic
import std.ui.{Button, MenuButton, MenuItem, MenuLine, Popover}

enum Order { case title, case author }

export component App {
  state order: Order = .title
  state shows_help = false

  Row(pad: space.xl, gap: space.sm) {
    MenuButton(label: "Order") {
      MenuItem(text: "By title", checked: order is .title, on click => order = .title)
      MenuItem(text: "By author", checked: order is .author, on click => order = .author)
      MenuLine()
      MenuItem(text: "Help", icon: .circle_question_mark, on click => shows_help = true)
    }
    Button(on click => shows_help = !shows_help) {
      "Help"
      if shows_help {
        Popover(on close => shows_help = false) { "Books can be ordered by title or author." }
      }
    }
  }
}
```

![An open menu with two choices, the first one checked, and "Help" below a line](menu.png)

| Use | For |
|---|---|
| `Tooltip("…")` | The name of a button with only an icon. `IconButton` has one by itself |
| `Menu`, `MenuButton` | A few things to do with something. A `Submenu` in it holds more of them, and `Menu(at_pointer: true)` opens where the right button of the mouse was pressed |
| `Popover` | A small form or an explanation |
| `Sheet` | Details, or a longer task beside the page |
| `Dialog` | A question that must be answered now |
| `CommandPalette` | Everything the program can do, found by typing |

## The menu bar and settings

A program for the desktop puts everything that it can do into a `MenuBar` at the top of its window, and what people can choose into a window of its own:

```mosaic
import std.input.{Command, Shortcut}
import std.ui.{BarMenu, MenuBar, Page, Switch}

app Notes {
  title = "Notes"
  window Main(width: 640px, height: 480px) { NotePage() }
  window Settings(title: "Settings", width: 400px, height: 240px) { SettingsPage() }
}

/// What people have chosen. Both windows see it.
service settings {
  consume storage
  state newest_first: bool = storage.load("newest_first") ?? false

  func set_newest_first(on: bool) {
    newest_first = on
    storage.save("newest_first", on)
  }
}

component SettingsPage {
  consume settings
  Page(title: "The list") {
    Switch(
      label: "Newest first",
      value: settings.newest_first,
      on change(on) => settings.set_newest_first(on),
    )
  }
}

component NotePage {
  consume settings, window
  state notes = ["Note 1", "Note 2"]
  computed shown = if settings.newest_first { notes.reversed() } else { notes }
  computed create = Command("New note", keys: Shortcut("n"), run: () => notes.push("Note ${notes.count + 1}"))
  computed clear = Command("Delete all", group: "delete", disabled: notes.is_empty, run: () => notes = [])
  computed choose = Command("Settings…", keys: Shortcut(","), run: () => window.open(.settings))

  Column(align: .stretch) {
    MenuBar(menus: [BarMenu("File", [create, clear])], settings: choose)
    Column(pad: space.lg, gap: space.sm) {
      for note in shown key note { Text(note) }
    }
  }
}

test "the settings open with their keys" {
  let view = render NotePage()
  view.shortcut(",")
  expect view.has(.dialog, "Settings")
  view.find(.switch, "Newest first").click()
  view.press(.escape)
  expect !view.has(.dialog) && view.text.contains("Note 2\nNote 1")
}
```

`Shortcut(",")` is ⌘, on Apple's systems and Ctrl+, on others. The keys of all commands work while the menus are closed, and also in a settings window beside this one, if nothing there uses them. A line separates commands of different groups, and `BarMenu("File", […], menus: [BarMenu("Share", […])])` has a menu in a menu.

In programs for Windows and Linux, F10 or Alt brings the keyboard into the row, and Alt+F opens *File*. On pages these keys belong to the browser, and Tab leads there. While a `Dialog` is open, nobody can choose these commands, neither with their keys nor in the bar of macOS.

Only the first window is there at the start. `window.open(.settings)` opens `window Settings`, or brings it to the front if it is open already. The same program looks right everywhere:

| Where | The menus | The settings |
|---|---|---|
| macOS | In the bar at the top of the screen, and nothing in the window. *Settings…* is in the menu with the name of the program. *Edit* and *Window* come by themselves | A window of their own |
| Windows and Linux | A row at the top of the window. *Settings…* comes last in the first menu | A window of their own |
| Phones and tablets | The same row. An iPad with a keyboard also shows them as its own menus | They cover the first window, with their title and a cross. Going back on Android closes them |
| Pages | The same row. A browser keeps some keys for itself, such as Ctrl+N | They cover the page. The cross and Escape close them. The button of the browser that goes back doesn't: it leaves the page or goes to the place before |
| Terminals | The same row | They cover the first window. Escape closes them |

If the row is too much for a phone, because there are buttons for everything, write `if system.platform() == "macos" { MenuBar(…) }` and give the command to a button: `IconButton(command: choose)`, with an `icon` in the command. Then the keys belong into `commands: […]` of the view around everything.

## Several windows

A program can have as many windows as it declares, and one of each. The rules are those of the settings above:

- `window NoteList` is `.note_list` in `window.open`. A name that isn't there is an error, and a window that nobody opens is a warning. For a window that is there from the start, call `window.open` in the `mount` of the first one.
- What two windows share is in a [service](10-shared-state.md). A window gets no properties.
- `window.close()` closes the window that calls it, and [`window.closing()`](../design/asks-the-system.md#before-a-window-closes) waits until somebody wants to close it. This is so too where it covers another one. Closing the first window ends the program.
- A test has one window, so there the others cover it, as on a phone: `view.has(.dialog, "Settings")` finds one by its title. `mosaic render` and `mosaic tree` show all windows of a program, and `mosaic try` opens them as a phone does: `mosaic try src/main.mos 'click "File"; click "Settings…"'`.

---

[Time and network](11-async.md) · [Contents](README.md) · Next: [Motion](13-motion.md)
