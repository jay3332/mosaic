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

## Several windows

On a computer a program can have more than one `window`, each with a name and a size. All are opened at the start, and closing the first one ends the program. In a browser and on a phone there is only the first.

---

[Time and network](11-async.md) · [Contents](README.md) · Next: [Motion](13-motion.md)
