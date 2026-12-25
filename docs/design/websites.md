# Web sites

How a program in Mosaic becomes a web site: many pages, each of them a file that can be read without a script. This is number 11 of the list in [additions 19](additions.md#19-what-the-web-site-and-a-second-look-at-the-library-asked-for).

**Where it stands.** Designed, nothing of it is built. The programs below were checked with today's `mosaic check`, after a small script had taken out what doesn't exist yet and put stand-ins in its place. What the additions have decided and nobody has built yet (`clock.today`, values in `storage`, `if` behind `on key`, `LanguagePicker`) was replaced in the same way. So the rest of the views, services and functions is right today. What is new was never run. Browsers and other tools are described from their documentation, and no page was measured for this text. Numbers with "today" are those of the site that a program in JavaScript makes now (`site/build.mjs`).

**What it is, in ten lines**

| | |
| --- | --- |
| [Pages](#1-pages) | `for post in posts { route "/blog/${post.name}" => PostPage(post: post) }` makes a page for each post |
| [Files](#2-files-that-a-program-writes) | A route that gives a text is a file: `route "/llms.txt" => overview()` |
| [Contents](#3-contents) | `asset.text`, `asset.names`, `asset.value<T>` and `markdown.files<T>` read files while the program is built |
| [The head](#4-what-a-page-says-about-itself) | `page(title: …, description: …, picture: …)` in a component |
| [The address](#5-where-the-site-is) | `site = "https://ana.example/"` stands in one place, and links in a program begin with `/` |
| [HTML](#6-what-is-in-the-html) | Everything that is known is in the file, also what depends on the size of the window |
| [Script](#8-what-needs-a-script) | Only for what can change. The compiler finds it, nobody marks it |
| [Going on](#9-from-page-to-page) | Links are links. If something around the page has to live on, the script exchanges the page |
| [Links](#10-links-are-checked) | A link that leads nowhere is an error of the build |
| [Markdown](#11-markdown) | `Markdown(post.text)`, with components of one's own in the text |

## Five programs

### The site of Mosaic

648 pages today: the guide, tutorials, the reference, the specification and all examples. Each has a second form in Markdown for agents. There is a search, a list of all pages, and a page for wrong addresses.

```mosaic
//! The site of Mosaic.

import document.{Document, FirstPage, Missing}
import frame.{Around}
import json
import pages.{all_pages, found, overview}
import theme.{Site}

app Website {
  title = "Mosaic"
  site = "https://mosaic.example/docs/"
  theme = Site
  targets { web, macos, windows, linux }

  route "/" => FirstPage()
  for page in all_pages {
    route "${page.path}" => Document(page: page)
    route "${page.path}.md" => page.text
  }
  route "/search.json" => json.encode(found)
  route "/llms.txt" => overview()
  route "/*rest" => Missing()

  window Main(width: 1280px, min_width: 320px) { Around { Router() } }
}
```

```mosaic
//! Which pages there are. All of it is known when the program is built.

import markdown
import url

export struct Page {
  path: string
  title: string
  summary: string
  /// Markdown.
  text: string
  /// Where it comes from.
  file: string
}

/// What stands at the top of a file.
struct Head { summary: string? = none }

/// The files of a folder. `05-state.md` is at `/guide/state`.
func in_folder(folder: string, at: string) -> List<Page> = markdown.files<Head>(folder).map(file => Page(
  path: "$at/${file.name.split("-").drop(1).join("-")}",
  title: file.title,
  summary: file.head.summary ?? markdown.summary(file.text),
  text: file.text,
  file: file.file,
))

export const all_pages: List<Page> = in_folder("guide", at: "/guide")
  .concat(in_folder("tutorials", at: "/tutorials"))
  .concat(asset.value<List<Page>>("reference.json"))

/// For the search.
export struct Found { path: string  title: string  parts: List<markdown.Part> }
export const found: List<Found> = all_pages.map(page =>
  Found(path: page.path, title: page.title, parts: markdown.parts(page.text)))

/// For agents: all pages, one in each line.
export func overview() -> string {
  let lines = all_pages.map(page => "- [${page.title}](${url.full("${page.path}.md")}): ${page.summary}")
  return "# Mosaic\n\n${lines.join("\n")}\n"
}

/// Links between files lead to the pages that were made from them.
export func page_at(link: string, from: string) -> string {
  let to = url.parts(url.join(from, link))
  for page in all_pages { if page.file == to.path { return "${page.path}${to.part}" } }
  return link
}
```

```mosaic
//! The pages.

import frame.{SideList, TopBar}
import markdown.{Markdown}
import markdown
import pages.{Page, page_at}

export component Document {
  property page: Page
  computed parts = markdown.parts(page.text).filter(part => part.title != "")

  page(
    title: "${page.title} · Mosaic",
    description: page.summary,
    picture: asset("card.png"),
    also: ["${page.path}.md"],
  )

  Scroll {
    TopBar()
    Row(align: .start, gap: space.xxl, pad: space.lg) {
      if window.width >= 1000px { SideList(open: page.path) }
      Column(role: .main, fill: true, gap: space.lg) {
        if window.width < 1000px { Disclosure("All pages") { SideList(open: page.path) } }
        Heading(page.title, level: 1)
        Markdown(page.text, link: to => page_at(to, from: page.file))
      }
      if window.width >= 1300px {
        Column(role: .navigation, label: "On this page", width: 220px, gap: space.xs, sticky: .top) {
          for part in parts key part.id { Link(part.title, href: "#${part.id}") }
        }
      }
    }
  }
}

export component FirstPage {
  page(title: "Mosaic", description: "A language for user interfaces.", picture: asset("card.png"))
  Scroll {
    TopBar()
    Heading("A language for user interfaces", level: 1)
    Link("Read the guide", href: "/guide/start")
  }
}

export component Missing {
  page(title: "Nothing is here · Mosaic")
  Scroll {
    TopBar()
    EmptyState("Nothing is here", text: "Perhaps the search knows where it went.")
  }
}
```

```mosaic
//! What is around the pages: the bar, the list at the side, and the search.

import json
import pages.{Found, all_pages}

/// Whether the search is open.
service finder {
  state is_open = false
  func open() { is_open = true }
  func close() { is_open = false }
}

export component Around {
  property children: View
  consume finder
  Box(on key(k) if k.shortcut("k") => finder.open()) {
    children
    if finder.is_open { Search() }
  }
}

export component TopBar {
  consume finder
  Row(role: .banner, sticky: .top, background: color.surface, pad: space.md, gap: space.md) {
    Link("Mosaic", href: "/")
    Spacer()
    Button(on click => finder.open()) { "Search" }
  }
}

export component SideList {
  property open: string
  Column(role: .navigation, label: "Pages", width: 240px, sticky: .top) {
    for page in all_pages key page.path {
      NavItem(page.title, href: page.path, selected: page.path == open)
    }
  }
}

async func read_index() -> Result<List<Found>, string> needs { http } {
  let answer = (await http.get("/search.json")).map_error(e => e.message)?
  return json.decode<List<Found>>(answer.body).map_error(e => e.message)
}

component Search {
  consume finder, http
  state query = ""
  async computed index = read_index()
  computed hits = (index.value ?? []).filter(page => query != "" && page.title.lower().contains(query.lower()))

  Dialog(title: "Search", on close => finder.close()) {
    SearchField(value: bind query, label: "Search")
    for page in hits.take(20) key page.path { Link(page.title, href: page.path, on click => finder.close()) }
  }
}
```

The script of a page has the button in the bar, the search and its shortcut. The side list, the text and the list of its parts are HTML and nothing else. On a phone the side list is in a `Disclosure`, which opens without a script.

### A blog

One file for each post, in the folder `posts`:

```markdown
---
title: Rice that never sticks
day: 2026-11-02
picture: rice.jpg
---
Wash it until the water is clear.

![A pot of rice](rice.jpg)
```

This is all of it, with a feed:

```mosaic
//! A blog: one file for each post, in `posts`.

import facts
import feed
import markdown.{Markdown}
import markdown

struct Post {
  title: string
  day: Date
  picture: image? = none
  draft: bool = false
}

const posts = markdown.files<Post>("posts")
  .filter(post => !post.head.draft)
  .sorted(by: post => post.head.day)
  .reversed()

app Blog {
  title = "Ana cooks"
  site = "https://ana.example/"
  route "/" => Home()
  for post in posts { route "/${post.name}" => PostPage(post: post) }
  route "/feed.xml" => feed.write(title: "Ana cooks", entries: posts.map(entry))
  window Main { Scroll { Router() } }
}

func entry(post: markdown.File<Post>) -> feed.Entry =
  feed.Entry(title: post.head.title, address: "/${post.name}", day: post.head.day, summary: markdown.summary(post.text))

component Home {
  page(title: "Ana cooks", description: "Plain food, written down.", also: ["/feed.xml"])
  Page(title: "Ana cooks", max_width: 720px) {
    for post in posts key post.name {
      Column(gap: space.xs) {
        Link(post.head.title, href: "/${post.name}")
        Text(post.head.day.text(.long), font: font.small, color: color.text_muted)
      }
    }
  }
}

component PostPage {
  property post: markdown.File<Post>
  page(
    title: "${post.head.title} · Ana cooks",
    description: markdown.summary(post.text),
    picture: post.head.picture,
    about: facts.article(published: post.head.day, author: "Ana"),
  )
  Page(title: post.head.title, subtitle: post.head.day.text(.long), max_width: 720px) {
    Markdown(post.text)
  }
}
```

This site has no JavaScript, because nothing in it can change.

### Documentation with components in the text

Somebody who writes a text wants a live forecast in the middle of it, and a note:

```markdown
---
order: 3
---
# Watering

The next days in Oslo:

::forecast{city="Oslo" days="5"}

:::note{title="Not at noon"}
Drops on a leaf in the sun burn it.
:::
```

`show` gets each block, and the view that it usually has. It gives the view that is shown. For a tag, the usual view is what stands in it:

```mosaic
//! A handbook for gardeners.

import forecast.{Forecast}
import markdown.{Block, Markdown}
import markdown

struct Chapter { order: int = 0 }

const chapters = markdown.files<Chapter>("chapters").sorted(by: chapter => chapter.head.order)

app Handbook {
  title = "The garden"
  site = "https://garden.example/"
  for chapter in chapters { route "/${chapter.name}" => ChapterPage(chapter: chapter) }
  route "/" => Redirect(to: "/${chapters[0].name}")
  window Main {
    SidebarLayout(title: "The garden", navigation: Column {
      for chapter in chapters key chapter.name { NavItem(chapter.title, href: "/${chapter.name}") }
    }) { Router() }
  }
}

component ChapterPage {
  property chapter: markdown.File<Chapter>
  page(title: chapter.title, description: markdown.summary(chapter.text))
  Page(title: chapter.title) { Markdown(chapter.text, show: own_parts) }
}

func own_parts(block: Block, usual: View) -> View = match block {
  case tag("forecast", values, _) => Forecast(city: values["city"] ?? "", days: int.parse(values["days"] ?? "") ?? 3)
  case tag("note", values, _) => Callout(values["title"] ?? "Note") { usual }
  case _ => usual
}
```

On each page a small script opens the menu of `SidebarLayout` in narrow windows. Only the page with the forecast has the script of the forecast.

### A shop with a thousand articles

`articles.json` comes out of the shop's own books. `photo` is the name of a file beside it.

```mosaic
//! A shop. What it sells is in `articles.json`, and the cart stays in the browser.

import facts
import url

struct Article {
  id: string
  name: string
  kind: string
  price: float
  about: string
  photo: image
  in_stock: bool = true
}

const articles = asset.value<List<Article>>("articles.json")
const kinds = articles.map(article => article.kind).unique().sorted()
/// Addresses of the old shop, and where they lead now.
const moved = asset.value<Map<string, string>>("moved.json")

app Shop {
  title = "Clay & Fire"
  site = "https://clay.example/"
  route "/" => Front()
  for kind in kinds { route "/${url.slug(kind)}" => Shelf(kind: kind) }
  for article in articles { route "/articles/${article.id}" => ArticlePage(article: article) }
  for (old, now) in moved { route "$old" => Redirect(to: now) }
  route "/cart" => CartPage()
  route "/*rest" => Lost()
  window Main {
    Scroll {
      TopBar()
      Router()
    }
  }
}

struct Line { id: string  name: string  price: float  count: int = 1 }

service cart {
  state lines: List<Line> = []
  consume storage
  mount { lines = storage.get<List<Line>>("cart") ?? [] }
  func add(id: string, name: string, price: float) {
    if let i = lines.find_index(line => line.id == id) {
      lines[i].count += 1
    } else {
      lines.push(Line(id: id, name: name, price: price))
    }
    storage.set("cart", lines)
  }
}

component TopBar {
  consume cart
  computed count = cart.lines.map(line => line.count).sum()
  Row(pad: space.md, gap: space.md) {
    Link("Clay & Fire", href: "/")
    Spacer()
    Link(if count == 0 { "Cart" } else { "Cart ($count)" }, href: "/cart")
  }
}

component Front {
  page(title: "Clay & Fire", description: "Pots, plates and bowls from Bristol.")
  Page(title: "Clay & Fire") {
    for kind in kinds key kind { Link(kind, href: "/${url.slug(kind)}") }
  }
}

component Shelf {
  property kind: string
  page(title: "$kind · Clay & Fire", description: "All our ${kind.lower()}.")
  Page(title: kind) {
    Grid(columns: .fit(min: 220px), gap: space.lg) {
      for article in articles.filter(article => article.kind == kind) key article.id {
        Card {
          Image(article.photo, label: article.name, width: 100%, aspect: 1)
          Link(article.name, href: "/articles/${article.id}")
          article.price.money("EUR")
        }
      }
    }
  }
}

component ArticlePage {
  property article: Article
  consume cart
  page(
    title: "${article.name} · Clay & Fire",
    description: article.about,
    picture: article.photo,
    about: facts.product(price: article.price, currency: "EUR", in_stock: article.in_stock),
  )
  Page(title: article.name, subtitle: article.price.money("EUR")) {
    Image(article.photo, label: article.name, width: 100%, aspect: 1.5)
    article.about
    Button(
      disabled: !article.in_stock,
      on click => cart.add(id: article.id, name: article.name, price: article.price),
    ) { "Add to cart" }
  }
}

component CartPage {
  consume cart
  page(title: "Your cart · Clay & Fire", listed: false)
  Page(title: "Your cart") {
    for line in cart.lines key line.id { Text("${line.count} × ${line.name}") }
  }
}

component Lost {
  page(title: "Not here · Clay & Fire")
  Page(title: "Not here") { Link("To all our pots", href: "/") }
}
```

A page of an article gets the script for its button and for the number beside "Cart". With it come three values: `id`, `name` and `price` of this article. The other 999 articles aren't in it, and neither are the texts and photos.

### A restaurant in two languages

`menu.toml` is in English, `menu.de.toml` in German. The cook can write them:

```toml
[[courses]]
name = "Soups"

[[courses.dishes]]
name = "Clear soup with pancake strips"
price = 6.8
```

The texts of the program itself are translated in `languages/de.toml`, as everywhere ([languages.md](languages.md)).

```mosaic
//! A restaurant: what there is to eat, when it is open, and where it is.

import facts

struct Dish { name: string  about: string = ""  price: float }
struct Course { name: string  dishes: List<Dish> }
struct MenuCard { courses: List<Course> }

const card = asset.value<MenuCard>("menu.toml")
const hours = [
  facts.Hours(days: [.tuesday, .wednesday, .thursday], from: Time(18, 0), to: Time(23, 0)),
  facts.Hours(days: [.friday, .saturday], from: Time(18, 0), to: Time(23, 45)),
]

app Restaurant {
  title = "Zur Linde"
  site = "https://linde.example/"
  languages = .paths
  route "/" => House()
  route "/menu" => Menu()
  window Main {
    Scroll {
      Row(role: .navigation, pad: space.lg, gap: space.lg) {
        Link("Zur Linde", href: "/")
        Link("Menu", href: "/menu")
        Spacer()
        LanguagePicker()
      }
      Router()
    }
  }
}

component House {
  page(
    title: "Zur Linde, Vienna",
    description: "Austrian food under an old tree, in the ninth district of Vienna.",
    picture: asset("garden.jpg"),
    about: facts.restaurant(
      street: "Lindengasse 9", postal_code: "1090", city: "Vienna", country: "AT",
      phone: "+43 1 5550123", hours: hours, menu: "/menu",
    ),
  )
  Page(title: "Zur Linde", subtitle: "Food under an old tree") {
    Image(asset("garden.jpg"), label: "Tables under a linden tree", width: 100%, aspect: 1.6)
    OpenNow()
    Button(href: "tel:+4315550123") { "Call for a table" }
  }
}

/// Depends on the clock, so it is there as soon as the script is.
component OpenNow {
  consume clock
  state now = clock.time()
  mount {
    while true {
      await clock.sleep(1min)
      now = clock.time()
    }
  }
  computed is_open = facts.is_open(hours, on: clock.today, at: now)
  Badge(if is_open { "Open now" } else { "Closed now" }, min_height: 28px)
}

component Menu {
  page(title: "Menu · Zur Linde", description: "What we cook this month.")
  Page(title: "Menu") {
    for course in card.courses key course.name {
      Heading(course.name)
      for dish in course.dishes key dish.name {
        Row(gap: space.md) {
          Column(fill: true) {
            dish.name
            Text(dish.about, font: font.small, color: color.text_muted)
          }
          dish.price.money("EUR")
        }
      }
    }
  }
}
```

This makes `/`, `/menu/`, `/de/` and `/de/menu/`. Each knows the others.

## 1 Pages

**What for.** Today `route "/guide/*rest" => Document()` shows every page, but nobody can say which pages there are. So the build makes one empty page for all of them, and a wrong address is found only after the program has asked for its text.

**A `for` around routes makes a route for each item of a list.**

```mosaic
for post in posts { route "/blog/${post.name}" => PostPage(post: post) }
```

The list says which pages there are, and each page gets its item. So nothing has to be looked up by its address, and there is no "not found" to write inside of `PostPage`.

```grammar
App         = "app" <same-line> name "{"
                (";" | Setting | Targets | Route | Routes | AppProvide | Window)* "}"
Route       = "route" string "=>" Expr
Routes      = "for" Pattern "in" <head> Expr "{" (";" | Route | Routes)* "}"
```

**Rules**

1. The list is anything that a `for` in a view can go through: a list, a map, a set, a range. It is a constant expression, so it is computed while the program is built.
2. The pattern can have holes, `"/blog/${post.name}"`, with what `for` around it gives. A hole takes what every text takes. What comes out of it is text: a `:`, a `*` or a `%` in it has no meaning, and a `/` divides parts as always.
3. A pattern may have holes and names together: `route "/blog/${post.name}/:tab"`.
4. In the call after `=>`, the values of the `for` are constants of their own types, and `route.x` is the value of the name `x`, a `string`, as before.
5. The app has the routes that come out, in the order in which they are written and in the order of the list. The first one that fits wins, as today.
6. **Each address is a route of its own.** Going from one post to the next removes the old view and makes a new one, at its top and with its first state. With a name, `route "/notes/:id"`, the instance stays, as today. So on the web it makes no difference whether the browser loads the next page or the script exchanges it.
7. A route without names is a **page**: the build writes a file for it. A route with a name has no file, because nobody knows its addresses.

**At the edges**

| | |
| --- | --- |
| Nothing in the list | No pages, and no message. A link to one of them is a [broken link](#10-links-are-checked) |
| Two items with one address | `route.duplicate`. Also if two addresses differ only in upper and lower case, because that is one file on macOS and Windows |
| An address that can't be one | `route.address`: it doesn't begin with `/`, ends with `/`, has an empty part, `.` or `..` as a part, `?`, `#` or a control character |
| Spaces and other letters | Allowed. `/Crème brûlée` is written as `/Cr%C3%A8me%20br%C3%BBl%C3%A9e` in links, and the file has its real name. `url.slug("Crème brûlée")` gives `crème-brûlée`: small letters, `-` between words, no punctuation, as GitHub does it for headings |
| The same address as a route before it | `route.unreachable`, as today |
| An address of the list, and `/blog/*rest` after it | The page for the one, the other route for all the rest. That is a good place for old addresses |
| The list changes while `mosaic run` shows a page | The page is made anew from its new item. If its address is gone, the next route that fits is shown |

**For drafts, filter the list.** There is no `if` between routes, because `posts.filter(…)` says it, and then the feed and the list on the first page have the same posts.

**Why not like others.** Astro and Next.js have a function that gives the parameters of all pages, and the page gets a text and looks its data up again. In [elm-pages](https://elm-pages.com/docs/file-based-routing), too, `pages` gives the names, and `data` finds what belongs to each. That is two places that can disagree. Routes from the names of files, as nearly everybody has them now, hide what an app consists of. In Mosaic, `app` shows it at one glance.

## 2 Files that a program writes

**A route that gives a text is a file.** `route "/llms.txt" => overview()` writes `llms.txt`. So does one that gives `Bytes`. That is the whole rule, and with it a program writes its feed, its search index, its pages for agents, and whatever its host asks for:

```mosaic
route "/feed.xml" => feed.write(title: "Ana cooks", entries: posts.map(entry))
route "/search.json" => json.encode(found)
for page in all_pages { route "${page.path}.md" => page.text }
for name in asset.names("public") { route "/$name" => asset.bytes("public/$name") }
```

The last line copies a folder as it is: `CNAME`, a menu as PDF. There is no folder with a special name.

- The value is a constant expression of the type `string`, `Bytes` or `View`. Anything else is `route.kind`.
- Its pattern has no names (`route.file_name`). It needs no ending, and the text can be empty: `route "/.nojekyll" => ""`. The server and the runtime tell from the ending what it is.
- A file can't have the name of a folder: `route "/a" => "…"` beside `route "/a/b" => …` is `route.duplicate`.
- **An address that begins with `/` is one of the program's own, everywhere.** `http.get("/search.json")` reads the file, on the web from the server, and in a native program or a terminal from the program itself, without the network. For an address that isn't a file of the program, a native program asks the server at [`site`](#5-where-the-site-is). Without `site` the result is `HttpError.status(404, "")`. `image.url("/photos/a.jpg")` follows the same rule.
- A link to a file, `href: "/feed.xml"`, opens the file: the browser does it, and elsewhere the system opens `site` with this address. `router.push("/feed.xml")` does the same, and leaves `router.history` as it is.

**By themselves**, unless the program has a route with the same address:

| File | When | What is in it |
| --- | --- | --- |
| `404.html` | always | The view of the route that fits an address without a page, `/*rest`, and without such a route a line with a link to `/`. If the program has routes with names, it is what is around `Router`, and the script shows the rest |
| `sitemap.xml` | `site` is set | All pages with `listed: true`, with whole addresses, and their other languages. More than 50,000 go into several files with an index |
| `robots.txt` | `site` is the root of its host | Two lines: everybody may read everything, and where the map is. Below a folder nobody would read it |

`feed.write(title:, entries:, about: "")` gives Atom. An `Entry` has `title`, `address`, `day` and `summary`. The library makes the addresses whole.

**Redirects.** `Redirect(to: "/new")` is a component of the library: when it is made, it calls `router.replace(to)`, and it shows nothing. Its page on the web leads on without a script:

```html
<!DOCTYPE html><html lang=en><meta charset=utf-8><title>Rice that never sticks</title>
<link rel=canonical href="https://ana.example/rice/"><meta name=robots content=noindex>
<meta http-equiv=refresh content="0;url=../rice/"><a href="../rice/">Rice that never sticks</a></html>
```

`to` is an address of the program. A circle of redirects is `route.circle`. A host that can answer with the status 301 needs a file of its own form, such as `_redirects`, and a program can write that with a route.

**Why not like others.** Next.js has special file names for the map, `robots.txt` and the picture of a page, Astro has endpoints with a function `GET`, and both have a folder `public`. Here one rule does all of it.

## 3 Contents

A program reads files of its package while it is built. What it reads is a constant like any other.

| | Gives | From |
| --- | --- | --- |
| `asset("a.jpg")` | `image` and others, by the ending | [additions 15](additions.md#15-sound) |
| `asset.text("a.txt")` | `string` | additions 19 |
| `asset.names("photos")` | `List<string>`: the files in the folder and in those below it, as `summer/lake.jpg`, sorted. Names that begin with a point are left out, because a Mac puts such files everywhere | additions 19, exact here |
| `asset.bytes("a.pdf")` | `Bytes` | new |
| `asset.value<T>("menu.toml")` | A `T` out of JSON or TOML, by the ending | new |
| `markdown.files<T>("posts")` | `List<markdown.File<T>>` | new |

**`asset.value<T>`** reads as `json.decode<T>` does: names of fields, defaults, what is missing and what is too much. A mistake is an error of the build with its place in the file, `asset.content`. `T` has to be written or expected.

**`image` can be read and written as JSON.** It is its address. In a file of the package, an address that isn't whole and doesn't begin with `/` is the path of a picture, seen from this file. So `"photo": "mug.jpg"` gives what `asset("mug.jpg")` gives, with its size, and a picture that isn't there is `asset.missing` with its line in `articles.json`. The same holds for `Media`. Nobody has to put a path together in a view.

**`markdown.files<T>(folder)`** reads all files that end with `.md`:

```mosaic
/// A file with Markdown in it. `T` is what stands between the two lines `---` at its top.
export struct File<T> {
  /// Its path in the package: `posts/2026/rice.md`.
  file: string
  /// The path in the folder without the ending: `2026/rice`.
  name: string
  /// The heading of level 1, if the text begins with one. It isn't in `text` then.
  title: string
  head: T
  text: string
}
```

- The head is a small part of YAML, as GitHub and all editors know it: `name: value` in each line, texts with or without quotes, numbers, `true` and `false`, dates, lists as `[a, b]` or with a `-` in front of each item, and one more level by two spaces. The type decides what a value is, so `title: 2026` is a text if `title` is a `string`, and the country `no` never becomes `false`. Everything else of YAML is `asset.content`.
- A file without a head is read with an empty one. So all fields of `T` need defaults, or it is `asset.content` for the first field that has none.
- Pictures in the text, `![A pot](rice.jpg)`, are found from the file and packed. In `text` stands their address in the program then, `/assets/rice.3f2a.jpg`.
- `README.md` and `index.md` have no special meaning.

**Which paths.** Additions 15 asks for a path without computed parts. That was too strict: a list of files is good for nothing if nobody may open them. The rule is now: *the path has to be known while the program is built.*

- In a constant, a route, the default of a property and an argument that is constant, it may be computed.
- A function that opens a path from its parameter, as `in_folder` above, can only be called there. The checker finds this as it finds effects, through calls. Elsewhere the call is `asset.constant`.

**Folders outside of the package** get a name in `mosaic.toml`. Mosaic's own site needs it, because its texts are in `docs/`:

```toml
[assets]
guide = "../docs/guide"
```

`markdown.files<Head>("guide")` reads it then. Only the package that is built can have this section. In a dependency it is `asset.outside`, so a package from a stranger can't read the computer on which it is built. A path with `..`, or a link of the file system that leads out of the package, is `asset.missing`.

**What the build doesn't do.** It runs no commands and asks no network. If contents come out of another program, that program writes them into a file first, in a line before `mosaic build`: `mosaic docs --all --json > reference.json`. So a build gives the same site each time, and a package can't run anything on somebody's computer.

**How large it may get.** The checker gives up on a constant after 5 million steps, and a build after 100,000, both without a message. A site reads some megabytes of text. So constants that a route needs are computed by the interpreter, without this limit, each one once, and independent ones side by side. What came out is kept under a hash of the code and of the files that were read, beside the answers of the prover. This is another thing than the task `constants` on the board, which is about small ones in the middle of a program. Nobody knows yet how fast this is: the first step of the work measures it, and [step 1](#19-in-which-order) says what to do if it is too slow.

**Why not like others.** Astro's [content collections](https://docs.astro.build/en/guides/content-collections/) are the best of their kind: a schema for each folder, checked when the site is built. They need a file of their own, a library for schemas and a query language. Here the schema is a `struct`, and the query is `filter` and `sorted`.

## 4 What a page says about itself

```mosaic
page(
  title: "${post.head.title} · Ana cooks",
  description: markdown.summary(post.text),
  picture: post.head.picture,
  about: facts.article(published: post.head.day, author: "Ana"),
)
```

`page(…)` is a member of a component, like `semantics(…)`. `page` is a word only there, in front of a bracket at the start of a member. A property can have this name.

```grammar
Member      = … | PageFacts
PageFacts   = "page" <same-line> Args
```

| Argument | Type | On the web |
| --- | --- | --- |
| `title` | `string` | `<title>` and `og:title`, exactly as it stands there |
| `description` | `string` | `description` and `og:description` |
| `picture` | `image?` | `og:image` with its size, and a large card where links are shown with a preview |
| `listed` | `bool`, `true` without it | `false`: `noindex`, and the page isn't in the map |
| `about` | `Json?` | Structured data, as JSON-LD |
| `also` | `List<string>` | `rel=alternate` for other forms of the page, with their kind by the ending: `.md`, `.xml` as Atom, `.json` |

**Rules**

1. A component has at most one `page(…)` (`component.page`). All arguments can be left out.
2. **For each fact, the last component that says it wins**, in the order in which the views stand in the tree. A component comes before what is in it, so the inner one wins over the outer one: the window says the `picture` for all pages, and a page says its own `title`. `none` for a `picture` says "no picture".
3. If nobody says a `title`, it is that of the window, and then that of the app.
4. `title` follows the state on every target: `title: if unread == 0 { "Mail" } else { "($unread) Mail" }`. It is the title of the window on desktops and in terminals. The other facts are only for whoever reads the file, so the script never changes them.
5. A fact that needs something unknown isn't in the file. This is on the [list of the build](#6-what-is-in-the-html).
6. `window.set_title` goes. It says the same in another way, needs a `mount` and a `watch`, and a static page can't know it. `mosaic check` says what to write instead.

**By itself** come `<html lang>`, the icon from `icon` of the app, the canonical address, the addresses in [other languages](#13-languages), `og:url`, `og:type` (`article` if `about` is one), `theme-color` from `color.background` for light and dark, and fonts of the first screen that are loaded early. If no view on the page has the role `.main`, what `Router` shows has it, on every target, so that screen readers find it.

**Structured data.** The module `facts` has functions that give `Json`:

| | Arguments |
| --- | --- |
| `facts.article` | `published`, `changed`, `author` |
| `facts.product` | `price`, `currency`, `in_stock`, `brand`, `rating`, `ratings` |
| `facts.restaurant`, `facts.shop` | `street`, `postal_code`, `city`, `country`, `phone`, `hours`, `menu` |
| `facts.event` | `from`, `to`, `place`, `street`, `city`, `country`, `price`, `currency` |
| `facts.questions` | a list of questions and answers |

The build adds what the page says anyway: name, description, picture, address. Everything else can be written as `Json` by hand. `facts.is_open(hours, on:, at:)` tells whether a place is open.

**Pictures for previews** are files: `mosaic render Card --size 1200x630 -o card.png` makes one. A picture of its own for each page, painted while building, [waits](#23-what-waits).

This is the file of a post in the example, with `{…}` where it is shortened here:

```html
<!DOCTYPE html><html lang=en><head><meta charset=utf-8>
<title>Rice that never sticks · Ana cooks</title>
<meta name=viewport content="width=device-width">
<meta name=description content="Wash it until the water is clear.">
<link rel=canonical href="https://ana.example/rice/">
<meta property=og:type content=article><meta property=og:url content="https://ana.example/rice/">
<meta property=og:title content="Rice that never sticks · Ana cooks">
<meta property=og:description content="Wash it until the water is clear.">
<meta property=og:image content="https://ana.example/assets/rice.3f2a.jpg">
<meta property=og:image:width content=1600><meta property=og:image:height content=1067>
<meta name=twitter:card content=summary_large_image>
<script type=application/ld+json>{"@context":"https://schema.org","@type":"BlogPosting","headline":"Rice that never sticks",{…}}</script>
<link rel=icon href="../assets/icon.77ab.svg"><link rel=stylesheet href="../app.7c1d.css">
<script type=speculationrules>{…}</script></head>
<body class="C P"><div class="m C Y"><main class="m C a">{…}</main></div></body></html>
```

What comes from the program is escaped for its place: `<`, `&` and `"` in attributes, and `<` as `\u003c` in JSON, so that no text can end the `<script>`.

**Why not like others.** Next.js exports an object `metadata` or a function beside the page, which has to find the same data again. React, Svelte and Vue have a component into which one writes tags of the head: everybody has to know the tags, and two parts can write the same one. Here a page says facts, and the target makes of them what it needs.

## 5 Where the site is

`site = "https://ana.example/"` in `app` is the only place that knows it. `mosaic build --site https://test.ana.example/` wins over it, for a copy to look at.

- It is a constant: `https://`, or `http://` for one's own computer, a host, and perhaps a folder. No `?` and no `#` (`site.address`). The `/` at the end can be left out.
- **In a program, addresses always begin with `/`**, also if the site is at `https://mosaic.example/docs/`. `router.path` there is `/guide/state`.
- **In the files, links are relative**: `../effects/`. So the same files work at every address, in a folder, and in a copy. Whole addresses are only where they have to be: canonical address, previews, map, feed, structured data. `404.html` is shown at any depth, so it has a `<base href="/docs/">`.
- `url.full("/rice")` gives `https://ana.example/rice/`, for a feed, a mail or "Share". Without `site` it is an error, `site.missing`.
- Without `site`, everything else works. The build says once that there is no map and that no page has a canonical address.

**The files.** A page `/guide/state` is `guide/state/index.html`, and links to it are `/guide/state/`. A route that gives a text is at exactly its address. This works on every server there is, also on one that only gives out files. The other form, `guide/state.html` with links to `/guide/state`, needs a server that adds the ending. GitHub Pages does, nginx and Apache don't unless somebody sets it up, and then every page of a restaurant but the first one would be missing. `router.path` never ends with `/`, whatever the browser shows.

The rest of the output is as in [web.md](web.md): `app.3f2a.js`, `app.7c1d.css` and `assets/`, named by their content, so that they can be kept forever.

## 6 What is in the HTML

Chapter 20 leaves out every block that depends on the window. For a site that is nearly everything: today's `site/src` asks for `window.width` in 38 lines. So this rule changes: **what a style sheet can ask is in the file.**

**A value can have cases.** The build doesn't run a page for one size of window. It computes with values such as "below 1000px: `false`, from 1000px: `true`", or "12px and 1.2% of the width".

| Asked in the program | In the file |
| --- | --- |
| `window.width`, `window.height` | `@media (width >= 1000px)` |
| `self.width` | `@container (width < 800px)`, and `cqw` in a length, where [css-mapping.md](css-mapping.md) allows it. Elsewhere the part needs the script, which measures it, as today |
| `dark` | `@media (prefers-color-scheme: dark)`, and `light-dark()` for colors ([themes.md](themes.md#the-web)) |
| `reduced_motion`, `high_contrast`, `can_hover` | their media features |

1. A *line* is `a + b × width + c × height`. Lines can be added, subtracted, and multiplied with or divided by a number that is known. In CSS it is `calc(12px + 1.2vw)`. These are the lengths that [a theme](themes.md#3-when-in-a-theme) may make from the window too, so both need one piece of code.
2. Comparing a line with a line, `min`, `max` and `clamp` give a value with cases. The border lies where the lines meet.
3. Everything else is computed for each case by itself. If both sides have cases, there is one for each range in which nothing changes.
4. What can't be a line in a case is *unknown*: `(window.width / 300px).floor()`, or the width given to a `layout`.
5. A value with more than 24 cases is unknown, with the warning `page.cases`.

**What becomes of a value with cases**

- As an argument that CSS knows (sizes, colors, fonts, gaps, columns): a media rule for each case.
- In `if`, `match` and `for`: the blocks of all cases stand in the file, and rules hide those that don't apply, with `display: none`. Inside of such a block only the cases count that are left.
- For the `source` of an `Image`: `<picture>` with a `<source media=…>` for each case, so that a browser loads only one.
- For a text, a role or anything else that CSS can't change: the view stands there once for each case.

```mosaic
if window.width >= 1000px { SideList() }
Text(if window.width < 600px { "Menu" } else { "All pages" }, font: font.body.with(size: 12px + window.width * 1.2%))
```

```html
<style>@media(width<1000px){.a{display:none}}@media(width>=600px){.b{display:none}}@media(width<600px){.c{display:none}}
.d{font-size:calc(12px + 1.2vw)}</style>
<nav class="m C a">…</nav><p class="m d b">Menu</p><p class="m d c">All pages</p>
```

Screen readers and the search in a page skip what isn't displayed. An `id` that would be there twice is on an empty `<a>` in front of the first one, which takes no part in the layout.

**What isn't known** is what only the browser can tell: `clock`, `random`, `storage`, `locale` of somebody, `router.path` on the page 404, and what is loaded.

- In a text, a picture, an `if`, a `match` or a `for`, this view or block is left out, and the script adds it. This is as today.
- In any other argument the view is written as if the argument weren't there, and the script puts it right before its first frame. Until now, one unknown color removed everything inside the view.
- `async computed` is `loading`, as today, and shows what the program shows then.
- `mount`, `watch` and handlers don't run, as today. So a cart that `mount` reads from the storage is empty in the file.
- **Light or dark, chosen by a person and kept in `storage`**, has to be known before anything is painted, or the page flashes. The outermost view says it with its `theme`, and a small script in the head reads the choice, as [themes.md](themes.md#the-web) has it. In the file stands the form for "as the device".

`mosaic build` lists these places, each once, with what they need. It is no warning, because "Open now" is right as it is. For example:

```
made 214 pages and 3 files, 2 of them new
  only in the browser: `OpenNow` (src/main.mos:49), because it reads the clock
    Give it a size, such as `min_height: 28px`, so that nothing moves when it appears.
```

**Pictures.** Width and height of an `asset` are known, so they are in the file and nothing jumps. The first three pictures of a page are loaded at once, the others with `loading=lazy`. If a photo is more than twice as wide as the largest size at which the page shows it, `mosaic check --strict` says so. Smaller copies [wait](#23-what-waits).

**Styles.** The first page of the site has all of its rules inside. The others share `app.css`, and have those that only they need inside.

**The new text for chapter 20**

> There is one page for each route without names, at its address, and one for all other places, for which `router.path` is unknown. To make a page, compute the first turn with `router.path` as its address. Values that depend on the size of the window, `self.width`, `dark`, `reduced_motion`, `high_contrast` or `can_hover` have cases. The results of all other services are unknown. Leave out blocks that need an unknown value. A page may leave out more than it must. It must not write anything that is only true for some visitors, unless its styles or its first script turn it right before anybody can see it.

**Who computes it.** Not the interpreter alone: it knows numbers and no lines. The optimizer has an evaluator that already gives up where something isn't known (`mosaic_ir/src/opt/eval.rs`). It gets unknown values, lines and cases, and a part that goes through views. A call whose arguments are all known, such as `markdown.parse(page.text)`, goes to the interpreter, which is quick and has no limit. The interpreter also stays the judge: [tests](#18-tests) compare both.

**Why not like others.** Next.js, Astro and the others render a page once, without a size, and leave the rest to classes with breakpoints that people write. Who writes `if (width < 600)` there gets a page that jumps, or a warning about "hydration". Here people write one condition, and the compiler decides where it is answered.

## 7 The scroll of the page

Today the body is as large as the window, and a `Scroll` in it scrolls. For a site that is wrong: a phone never hides its address bar, printing gives one page, and `#part` and going back need a script.

**The outermost vertical `Scroll` that fills the window is the scroll of the page.** On the web it is the scroll of the document itself.

It is one if, from the window to it, there are only components, `provide`, `if`, `match`, `for` with one view, `Router`, and views of the kinds `Box`, `Column` and `Row` that have no other child beside layers, no padding, border, `clip`, `transform`, `opacity` or animation, and no size but `.fill` and `100%`. The compiler decides this from the program. If one page has such a `Scroll` and another doesn't, each page is right by itself.

- `<body class="C P">` with `P { min-height: 100dvh; height: auto }`, and the same for the views in between. The `Scroll` is only its content, `<div class="m C Y">`. `sticky` is relative to the window. The scroll bar is that of the browser.
- **On every target** it begins at the top for each new place, at the part if the address has one, and at its old place when somebody goes back. Until now `SidebarLayout` did this alone ([additions 9](additions.md#9-scrolling-to-a-place)).
- `position:`, `on change` and `stick_to_end` work as with every `Scroll`.
- **`#part`** leads to the first view of the page with this `id`. The browser finds it by itself. `scroll-padding-top` on `<html>` is the height of what sticks at the top, if that is constant, and otherwise the script sets it. A link `#part` alone is an address in this page: additions 18 said it leads nowhere, and that changes.
- In a program with `site`, a page whose text scrolls in a box inside of the window gets the note `page.inner_scroll`, with the view that is in the way.

## 8 What needs a script

Nobody marks anything. The compiler divides each page:

- **Fixed** is a view if everything that it reads is known in the file, with or without cases, and nothing in it has a handler that a link or CSS can't do.
- **Live** is the smallest part around a state, a handler, a `watch`, a `mount`, an `async computed`, a reader of a service that can change, or anything unknown. If two parts share a state, the component with this state is around both, and it is the live part. Its views that don't depend on the state are fixed again.

**For fixed parts there is no code and no data in the script.** Not even their texts are sent a second time, as it happens when React, Vue or Svelte take over a page that was made before.

**Live parts go on from the HTML.** At the end of the page stands what each one needs: which component it is, and the values that its code reads.

```html
<button class="m R b" _>Add to cart</button>
<script type=application/json id=_>[[3,"mug-01","Mug with a blue rim",24.5]]</script>
<script type=module src="../../app.3f2a.js"></script>
```

- *Only the fields that the code reads.* `ArticlePage` has the whole article, and its button needs three fields. If the code gives the article away as a whole, it needs all of it.
- A value that already stands on the page as the whole text of a view is not written twice. Its place is written instead. So a button "Copy" doesn't double the program beside it.
- Contexts that a live part reads count as its values.
- What a live part can show later and is fixed, such as the menu behind a button, stands in the page as a `<template>`, and the script copies it. So the list of all chapters isn't in the script.
- The script finds its nodes in order, as today ([README of the runtime, 16](../../crates/mosaic_js/runtime/README.md)). Fixed nodes have no mark, and are skipped. In live parts it first removes the blocks of the cases that don't apply. Fixed parts keep theirs, and CSS goes on choosing when the window changes.
- One file has the runtime and what most pages use. What only the pages of one route use, and is more than 2 kB, is a file of its own.
- A page without a live part has no script, except as [the next section](#9-from-page-to-page) says.

**Without a script** (switched off, not loaded yet, or a program that only reads):

| In the program | Works by |
| --- | --- |
| `href` on any view, `#part` | `<a href>` |
| `hovered`, `pressed`, `focused`, `dark`, sizes | CSS |
| `Disclosure` | `<details>`. The web target knows this component, and it stays `<details>` with a script |
| `sticky`, `Scroll` | CSS |
| `enter` with `.in_sight` ([motion.md](motion.md#3-coming-and-going)) | Everything is there at once |
| A view with `on click` and without `href` | It can do nothing, so `@media (scripting: none)` hides it |
| `TextInput` | The same |

**Budgets.** For Mosaic's own site, compressed: script at most 12 kB, first page with style and script at most 40 kB, fonts at most 60 kB. Today it is 14 kB for the first page with everything but 24 kB of fonts, with a script that knows only this site. 12 kB is an estimate: the parts of the runtime that the search needs add up to about 9 kB in its README, and the program comes on top.

**A script that is too large has a reason, and the build says it.** If a constant of more than 30 kB is in the script, there is the warning `script.large`, which names who reads it and proposes a file.

**Why not like others.** In Astro one marks islands (`client:load`, `client:visible`). It is easy to forget one, and state can't be shared between them without a library. Qwik finds by itself what can go on, and cuts the code into many small files that are loaded when they are needed. Mosaic's compiler sees the whole program, so it finds the parts by itself, and what is left is small enough for one file.

## 9 From page to page

A link is a link. How it is followed depends on one question that the compiler can answer: **is there anything around the pages that would be lost?**

**Nothing around `Router` is live, and no service that the program uses has a `state`** (`router` itself doesn't count): the browser loads the next page. No script is needed for it. Each page has *speculation rules*, so that browsers which know them load a page while the pointer rests on its link: today [Chrome and Edge](https://caniuse.com/wf-speculation-rules). The others load it after the click, about 12 kB. The blog and the restaurant above are such sites. `mosaic build` says which way it is, and why: "The script exchanges pages, because the service `cart` has a state."

**Something would be lost**, such as the text in the search, the music that plays, or what is in a cart: the script exchanges the page. It loads *the same file* that the browser would load, and takes out of it

1. what `Router` shows,
2. the fixed views around `Router` that depend on `router.path`, such as the place that is marked in a list. They are marked in the HTML,
3. the head, except for styles and scripts that are there already,
4. the values of the live parts.

So there is one form of a page and not a second one as JSON, and what is on a page never depends on the way that led to it.

**In order**

1. A click on a link runs `on click` as always. Then the page is loaded, if it isn't there. Until then nothing changes.
2. In one turn `router.history` gets the place, the old view is removed, with its `exit`, and the new nodes are adopted, with their `enter`. The address bar changes at the same time.
3. The scroll of the page goes to the top, to the part, or to the old place. The focus goes to the page's first heading, without a ring, and screen readers say the new title.

**At the edges**

| | |
| --- | --- |
| Several clicks, one after another | The last one counts, and the others are given up |
| `router.push` in the program | `router.path` changes at once, because the next line may read it. The old view stays until the new one is there, and with it the address bar |
| The page can't be loaded | The browser goes there itself, and shows what it shows then |
| The site was changed in the meantime | The new page names another script. Then the browser goes there itself |
| Back and forward | The same way, usually out of the browser's cache. The page is made anew, and its scroll is where it was |
| A route with a name, or an address without a page | The script makes the view without loading anything |
| Shift, Control, the middle button, `download`, a file, another host | The browser does it |
| Pointer on a link for 65ms, a finger that touches it, the focus | The page is loaded early, but not if somebody saves data |

**Two pages that fade into each other** do so with `enter` and `exit`, if the script exchanges them. CSS can do it between two loaded pages too, but Firefox has [only a part of it](https://caniuse.com/cross-document-view-transitions). This waits.

**Why not like others.** Next.js and SvelteKit load data and code for the next page and make it in the browser, so each page exists in two forms. Turbo exchanges HTML as here, but people have to mark what stays. The compiler knows it.

## 10 Links are checked

After all pages are made, the build looks at every address on them:

- An address with `/` leads to a page, a file, or a route with a name. That only `/*rest` fits isn't enough. Otherwise it is `link.broken`, with the address that is most like it.
- `#part` is the `id` of a view on that page (`link.part`), if the page has nothing that only the browser adds.
- An address of the site itself, written as a whole, is treated in the same way, with the short form as the fix.
- What a live part shows only after the start isn't in a file, so it isn't looked at.
- Other hosts aren't asked. A build doesn't depend on whether somebody else's server is awake.

The message shows where the address stands in the program or, if it comes out of a file, in the file. Each address is reported once, with the number of its pages.

`mosaic check` finds what needs no pages: patterns, contents, addresses twice. `mosaic build` finds the rest. Today's site has 93,000 links, and a script of its own that checks them (`site/check.mjs`). No site can do without it, so it isn't an option but a part of the build.

## 11 Markdown

`Markdown` is a component in the module `markdown`, written in Mosaic, for every target. It is as good for the answer in a chat as for a page.

```mosaic
/// Shows Markdown: headings, texts, lists, tables, pictures, quotes and code in colors.
export component Markdown {
  property text: string
  /// Where a link leads. It gets the address as it stands in the text.
  property link: (string) -> string = to => to
  /// Gets each block and its usual view, and gives the one that is shown.
  property show: (Block, View) -> View = (_, usual) => usual
}
```

| Function | |
| --- | --- |
| `markdown.files<T>(folder)` | [Files](#3-contents) with their heads |
| `markdown.parse(text)` | `List<Block>`, for a program that draws all of it itself |
| `markdown.parts(text)` | `List<Part>`: `id`, `title` and plain `text` from each heading to the next. The first one has no title and is what stands before the first heading |
| `markdown.summary(text)` | The first paragraph as plain text, at most 160 characters, and only whole words |

```mosaic
export enum Block {
  case heading(level: int, id: string, text: List<Piece>)
  case paragraph(text: List<Piece>)
  case list(items: List<Item>, first: int?)
  case quote(blocks: List<Block>)
  case code(language: string, text: string)
  case table(columns: List<Align>, head: List<List<Piece>>, rows: List<List<List<Piece>>>)
  case picture(address: string, label: string)
  case line
  case tag(name: string, values: Map<string, string>, blocks: List<Block>)
}
/// `first` of a list is `none` if it has points and no numbers. `done` is for lists with boxes.
export struct Item { blocks: List<Block>  done: bool? = none }
export struct Piece { text: string  bold: bool = false  italic: bool = false  code: bool = false  struck: bool = false  href: string? = none }
```

**What it reads** is CommonMark with GitHub's tables, boxes, `~~`, addresses without brackets, and notes (`> [!NOTE]`, which is a `tag("note", …)`). Headings get the `id` that GitHub gives them, with `-1` for the second of the same name. The parser of the port [`glow`](../../examples/ports/glow) is the beginning, and the 652 examples of CommonMark are its test, except that HTML stays text.

**Components in the text.** `::name{a="1" b="two words"}` is a block of its own. `:::name{…}` until `:::` has blocks in it, and more colons go around fewer. It is what the CommonMark forum has proposed for years and what several tools for documentation read.

- `show` decides what it is. The usual view of a tag is what stands in it.
- If `show` gives the usual view of a tag back as it is, nobody knows this name. On a page of the build that is the error `markdown.unknown`, with its line in the file. While a program runs, what stands in the tag is shown, without the name.
- Values are texts. A component that needs a number reads it with `int.parse`.

**HTML in Markdown isn't HTML.** It is shown as the text that it is, and for files of the package there is the warning `markdown.html`. Links follow the [rule for addresses](additions.md#18-what-eight-more-programs-asked-for), so `javascript:` leads nowhere. So the text of a stranger can do no harm, on any target.

**While building**, all of it is computed, and the parser isn't in the script. If a live part shows Markdown, the parser is in the script. That may be some 10 kB, compressed: the source of the one in `glow` has 12.

**Why not MDX.** It puts programs into texts: a translator breaks them, no other tool can show the file, and nobody can take a text from a stranger. A tag has a name and values, and the program decides.

## 12 Code in colors

`Code(text, block: true, language: "mosaic")` has colors. Fenced code in Markdown uses it with the language that stands behind the fence.

- `code.parts(text, language) -> List<CodePart>` in the module `code` is what it uses: `text`, and a `kind` out of `word`, `name`, `type`, `text`, `number`, `comment`, `sign` and `plain`.
- Languages: `mosaic`, `sh`, `toml`, `json`, `yaml`, `js`, `ts`, `swift`, `kotlin`, `c`, `rust`, `go`, `python`, `html`, `css`, `sql`, `diff`. An unknown name shows the text without colors.
- Rules for each language are a small table: words, how texts, numbers and comments begin and end. Mosaic's own come from its lexer. The port `glow` has such a table for many of them (`languages.mos`).
- The theme gets a group `code` with a color for each kind, for light and dark, at least 4.5:1 on `color.fill`.
- `link: (string) -> string?` makes a name a link, as the site does with the names of components.
- While building, the result is `<i class=k>` in the HTML, and no table is in the script. A program that colors while it runs has the tables of the languages that it names, or all of them if the name isn't constant.
- A block of code scrolls sideways, can have the focus then, and has the label "Code in Swift".

This finds words and not meaning. Editors know more, but a page needs no more, and a parser for each language would be a hundred times larger.

## 13 Languages

`languages = .paths` in `app` ([languages.md](languages.md)) makes every page once for each language: `/menu` in the program's own, `/de/menu` in German.

- **The program doesn't see the language in the address.** `router.path` is `/menu` in both, and `href: "/menu"` leads to the page in the language of the page on which it stands. `locale` says which one it is.
- **Contents**: `asset`, `asset.text`, `asset.bytes`, `asset.value` and `markdown.files` take the file with the language before the ending, if there is one: `menu.de.toml`, `posts/rice.de.md`. Without one they take the usual file. `asset.names` gives the usual names only. This holds only for languages that the program has.
- So a constant that reads a file has a value for each language, as constants with texts have it already.
- `markdown.files` for German has the same items as for English, unless a file exists only in German: `herbst.de.md` without `herbst.md` is a page of the German site alone.
- A text that isn't translated is shown in the program's own language, inside of `lang=en`. `mosaic languages de` lists files that are missing beside the texts.
- **In the head** are all languages of the page as `hreflang`, itself too, with the program's own as `x-default`. Each page is its own canonical address.
- `LanguagePicker()` is made of links to the same page then, and needs no script. If the page doesn't exist there, it leads to the first page of that language.
- **Nobody is sent anywhere by the language of the browser.** Somebody who follows a link to the English page gets it. This is what search engines ask for, too.
- Files that a program writes are made once for each language as well: `/de/feed.xml`. `404.html` exists once: hosts know only one. It is in the program's own language, and a script of two lines turns to `/de/404/` if the address begins with `/de/`.
- Addresses are the same in all languages: `/de/menu`, not `/de/karte`. A list can have names of its own for each language, but then the build can't tell which pages belong together. This waits.

## 14 Other targets

The same program is a native one, and one for the terminal. The pages are in it.

| | Web | Native, terminal, interpreter |
| --- | --- | --- |
| Pages | Files | Constants in the program. `Router` finds the address in a sorted table and makes the view |
| Files that the program writes | Files | Packed, for `http.get("/…")` |
| Contents | In the pages, and the pictures in `assets/` | Packed with the program, texts compressed. 1,000 articles with photos are as large as their photos |
| `title` | Title of the page | Title of the window. In a terminal, its title |
| Other facts, `sitemap.xml`, `404.html` | Yes | Nothing |
| Link to a page | [Section 9](#9-from-page-to-page) | `router.push` |
| Link to a file | The file | The system opens it at `site`. Without `site` it leads nowhere, and `mosaic check` says so |
| Values with cases | Yes | No. The window is there |

- `mosaic run --target web` makes only the page that is open, when somebody opens it, and each page anew when its contents or its code change. State stays, as with every change.
- `mosaic render Website --at /menu` and `mosaic try` take an address for apps. This is new, and small.
- With `fidelity = .exact`, a page has its head and the text of the fixed parts in the elements for screen readers, and is painted by the script.

## 15 Inside

**Syntax tree.** `App::routes` becomes `Vec<AppRoute>`: `One { pattern, shows }` or `Each { pattern, list, routes }`. `ComponentMember::Page(Args)`. Both grammars in `editors/`, the formatter and `mosaic outline`, which shows `route "/blog/${post.name}" for post in posts`.

**`mosaic_ir`**

```rust
pub struct App {
    // … as before, and in place of `routes`:
    /// In the order in which they are tried.
    pub routes: Vec<Route>,
    /// Where the web site is.
    pub site: Option<String>,
}
pub struct Route {
    /// The `for`s around it, the outer one first: what each goes through, and the locals that it binds.
    pub each: Vec<(Expr, Vec<LocalId>)>,
    pub pattern: Vec<RoutePart>,
    pub shows: Shows,
    pub span: Span,
}
pub enum RoutePart { Text(String), Hole(Expr), Name(Symbol), Rest(Symbol) }
pub enum Shows {
    /// Its properties are the locals that the call uses, and then the names of the pattern.
    View(CompId),
    /// A function with the same parameters that gives a text or bytes.
    File(FuncId),
}
pub struct Comp {
    // … and:
    pub page: Vec<(PageFact, Code)>,
}
pub enum PageFact { Title, Description, Picture, Listed, About, Also }
```

**Places.** `mosaic_interp` turns the routes into a list, `Place { path, route, values }`, with `route.duplicate` and `route.address`. All targets take this list. `mosaic_abi::Address` gets the kind `Part` for `#part`, and one function for the form of the files, `Address::file(path)`, which the generator, the runtime for the web and the check of links share.

**A new crate, `mosaic_site`**: goes through all places, makes the pages, checks the links, writes map, feed addresses, head and 404. It uses the evaluator of `mosaic_ir::opt`, which gets `Value::Line { base: f64, width: f64, height: f64 }`, `Value::Cases(Rc<Vec<(Range, Value)>>)` and `Value::Unknown`, and the CSS and HTML of `mosaic_js`. `mosaic_js` gets from it which parts are live, and with which values. Pages are made side by side, and kept under a hash of what they were made from.

**ABI.** Nothing in `PropId`, `EventId` or `Interaction`. `Host::set_title(window, text)` is there already, as the wish `Title`. A new line in the interface of a host: `own_file(path) -> Option<&[u8]>`.

**C interface.** `mos_window_set_title` stays, and the generated code calls it for `title`, once for each turn in which it changed. New at the end of `mos_app`:

```c
const char *site;                     /* or NULL */
const struct mos_place *places;       /* sorted by path */
const struct mos_own_file *own_files; /* sorted by path */
uint32_t place_count, own_file_count;

struct mos_place { const char *path; uint32_t path_length; uint16_t route; const void *values; };
struct mos_own_file { const char *path; uint32_t path_length; const uint8_t *bytes; size_t length; uint8_t packed; };
```

and one function, `int32_t mos_place_find(mos_str path)`, which gives the index in `places`, or -1. Routes with names are tried in generated code, as now. The number of the interface goes up by one.

**Runtime for the web.** A new module `pages.js`: `resume(parts)` starts the live parts of a page, `followPages(router, at)` exchanges pages. `parts` are functions in the order of their numbers in the page. Aim: 900 bytes, only in programs that need it.

**Library.** New modules `markdown`, `code`, `feed`, `facts`, `url` (`full`, `slug`, `join`, `parts`, besides `encode` from additions 19), and the component `Redirect`. `Disclosure` has no change in its source.

## 16 Proving

- A route gives its component constants, but a component is proved for all values of its types, as today. A spec that needs a limit for a title says so with a type, `title: string where count <= 80`, and `asset.content` checks the files against it.
- Sizes of windows are all sizes, as today. That a page has cases changes nothing: the rules in the file show the same views as the program at each size.
- `page(…)` has no layout and no effect. Its arguments can't stop: the checks that every expression gets hold here too.
- The scroll of the page is a `Scroll` like any other.
- `fits(Website)` of the library goes through all pages of an app, with their real contents. It proves nothing about other contents, and says so.

## 17 Messages

| Code | | Message | Help or fix |
| --- | --- | --- | --- |
| `route.constant` | error | the pages of this `for` have to be known when the program is built, and `loaded.value` isn't | read the list from a file, with `asset.value<…>("…")`, or use a name: `route "/blog/:id" => …` |
| `route.duplicate` | error | two pages have the address `/rice`: the items 3 and 17 of `posts` | put something into the address in which they differ. *Or:* `/Rice` and `/rice` are one file on many systems |
| `route.address` | error | `/what?` can't be the address of a page, because a `?` begins a query there | `url.slug(…)` makes a part of an address out of any text |
| `route.kind` | error | a route shows a view, or is a file with a text or `Bytes`. This is a `List<Post>` | `json.encode(posts)` makes a text of it |
| `route.file_name` | error | a route that gives a text is a file, so its address can't have the name `:id` | |
| `route.circle` | error | `/a` leads to `/b`, and `/b` leads to `/a` | |
| `route.no_pages` | note, in the build | `/guide/*rest` has no pages in the site, because nobody has said which addresses it has | `for page in pages { route "/guide/${page.name}" => … }` |
| `asset.constant` | error | this path is only known when the program runs, and files are read when it is built | read all of them in a constant: `const photos = asset.names("photos")` |
| `asset.content` | error, in the file | `price` has to be a number, and this is a text | *label in the program:* read as a `List<Article>` here |
| `asset.outside` | error | a package that others use can't read files outside of its folder | |
| `component.page` | error | a component can have only one `page(…)` | put them together |
| `window.set_title` | error | `window.set_title` is gone. A component says its title with `page(title: …)` | fix, if it stands alone in a `mount` or a `watch` |
| `page.no_title` | warning | the page `/menu` has no title, so its tab says "Zur Linde" like all others | `page(title: "…")` in `Menu` |
| `page.same_title` | warning | 12 pages have the title "Mugs", so nobody can tell them apart in a list. The first are `/a` and `/b` | |
| `page.no_description` | warning with `--strict` | the page `/menu` has no description, so a search engine picks some of its text | |
| `page.stops` | error | the page `/articles/mug-01` can't be made, because an index isn't in its list | |
| `page.cases` | warning | this has more than 24 cases for windows of different sizes, so it isn't in the file | |
| `page.inner_scroll` | note, in the build | the text of `/docs` scrolls in a box inside of the window, because this `Column` has padding. Phones keep their address bar, and only one page can be printed | move the padding into the `Scroll` |
| `link.broken` | error | `/guide/efects` leads nowhere: the site has no such page. It is on 4 pages, the first is `/guide/state` | fix: `/guide/effects` |
| `link.part` | error | the page `/guide/state` has no part `#wach` | fix: `#watch` |
| `site.address` | error | `site` has to be a whole address, such as `"https://ana.example/"` | |
| `site.missing` | error | `url.full` needs to know where the site is | `site = "https://…/"` in `app` |
| `script.large` | warning | 214 kB of `articles` are in the script, because `Search` reads them while the program runs | write a file, `route "/articles.json" => json.encode(articles)`, and read it with `http.get("/articles.json")` when somebody needs it |
| `markdown.unknown` | error | nothing shows the tag `forcast` | fix, if `show` has a similar one: `forecast` |
| `markdown.html` | warning, in the file | HTML in Markdown is shown as text | a tag, `::name{…}`, can be any component |

`route posts => …` without quotes says: "the address of a route is a text in quotes: `route "/${…}" => …`".

## 18 Tests

The ones that would find real mistakes, not all that are needed:

1. **The file says the same as the program.** Random programs with `window.width`, `self.width` and `dark` in arguments, conditions, contexts and loops. For 20 sizes, light and dark: open the page in Chromium with scripts switched off, and compare boxes and texts with those of the interpreter at this size. The borders of all cases, and 1px on both sides of them, are among the sizes.
2. **Starting changes nothing.** The same programs with a script: no box moves when it starts, no node of a fixed part is touched (a `MutationObserver` sees all), and afterwards the same recording of clicks gives the same frames as in the interpreter.
3. **Resizing over a border after the start**, with a live part in one of the blocks. Its state is gone after going there and back, as in the interpreter.
4. **Both ways to a page.** Each page loaded, and reached by exchange from three others: the same HTML, head and values. Ten clicks within 100ms on a slow network end on the page of the last one. Back leads to the old place, also if a picture above it wasn't loaded yet.
5. **Nothing twice, nothing for nothing.** The blog above has no script at all. For each other example, the files are searched for texts of fixed parts: each stands in the HTML and not in a script.
6. **Contents of strangers.** `</script>`, `"`, `&`, `]]>`, right-to-left marks and `javascript:` in titles, heads, tags, addresses and feeds. A page with `Content-Security-Policy: script-src 'self'` and the hashes of its own inline scripts runs.
7. **Markdown**: the 652 examples of CommonMark, those of GitHub for tables, and 1 MB of random bytes that must not stop it. Time grows with the length of the text: `[[[[…`, `****…` and nested quotes are the classic traps.
8. **Addresses**: random texts in holes. Either a message, or a file that a simple server finds under each link that leads to it, also below a folder, with spaces and `%` in it, and on a system that doesn't tell upper from lower case.
9. **A site in two languages** where files are missing on both sides.
10. **1,000 articles**: time of the first build and of one after changing one article, memory, and the size of the script of one page.
11. **Mosaic's own site**: all 648 old addresses exist or lead on, all links, axe, HTML checker, Lighthouse 100 in four categories, budgets. These checks exist (`site/test`), and stay.

For people who write sites, contents are constants, so an ordinary test sees all of them: `test "every post has a picture" { for post in posts { expect post.head.picture != none } }`.

## 19 In which order

Small is under 500 lines with tests, medium up to 1,500, large more.

| Step | What | Size | Needs |
| --- | --- | --- | --- |
| 1 | `asset.text`, `names`, `bytes`, `value`, computed paths, `[assets]`, `image` as JSON. Constants of routes in the interpreter. **Measure**: 3 MB of Markdown through the parser of `glow`. If that takes more than 10 s, `markdown.parse` and `code.parts` get a second body in Rust, held to the first one by the CommonMark examples, as kernels are | medium | |
| 2 | `for` and `route`, files, `Redirect`, `site`, places in all targets, `http.get("/…")` | medium | 1 |
| 3 | `page(…)`, and `window.set_title` goes | small | |
| 4 | Scroll of the page | medium | css-mapping.md |
| 5 | `mosaic_site`: values with cases, pages, head, 404, map, check of links. After this step a site without a script is complete | large | 2, 3, 4 |
| 6 | `markdown`, `code`, `feed`, `facts`, `url` | medium | 1; tables in texts |
| 7 | Fixed and live parts, values in the page, two scripts, `Disclosure` | large | 5 |
| 8 | From page to page | medium | 7 |
| 9 | Languages by address, contents by language | medium | 5, `languages` |
| 10 | The site of Mosaic out of `site/src`, compared with today's, then `site/lib` goes. `mosaic new --template site` makes the blog above | medium | 1 to 8 |

Steps 1, 3, 4 and 6 can go on side by side. The blog and the restaurant work after 5 and 6.

## 20 What takes the place of today's generator

| Today, in `site/` | Here |
| --- | --- |
| `lib/content.mjs`: which pages, from which files | `for page in all_pages { route … }`, `markdown.files` |
| Pages for agents, `llms.txt`, `search.json` | Routes that give a text |
| `lib/markdown.mjs`, `lib/highlight.mjs` | `markdown`, `code` |
| Links between files of the repository, and the check of links | `link:` of `Markdown`, and the build |
| `lib/layout.mjs`: head, map, 404, `<base>` | `page(…)` and `site` |
| Relative links | The build |
| `script.js`: 203 lines for search, colors, copying, the current part | The program, and the compiler finds what needs a script |
| `lib/render.mjs`: two forms of pictures for light and dark | `Image(if dark { … } else { … })` |
| Data out of `mosaic docs`, `explain`, `help` | Three lines in the workflow write files first |
| `lib/specification.mjs`: chapters from Typst, 21 of them with formulas as MathML | **Not covered.** Texts and tables can become Markdown. Mosaic can't show formulas inside of a sentence yet ([additions 19](additions.md#19-what-the-web-site-and-a-second-look-at-the-library-asked-for), later) |

So 627 of the 648 pages can come out of the program after step 10. The other 21 need formulas. Until then, what makes them today goes on making them, frame and all, and one line copies them into the site. A file `/spec/types/index.html` answers for the address `/spec/types` too, so links to it are checked:

```mosaic
for name in asset.names("chapters") { route "/spec/$name" => asset.bytes("chapters/$name") }
```

## 21 What it costs where it isn't used

A program without `site`, without `for` around routes and without `page(…)` is what it was, with two differences: more of it is in the HTML, because of cases, and its script gets smaller, because of fixed parts. A native program gets 32 bytes in `mos_app`. `markdown`, `code`, `facts` and `feed` are only in programs that import them.

## 22 Decisions to look at

Each is decided as written above.

1. **`for` around `route`** ([1](#1-pages)). *Recommended*: it is a word that everybody knows, and it can't disagree with the data. The other way would be a list in the pattern, `route "/blog/:post in posts"`, a second kind of loop.
2. **The word `page(…)`, and `window.set_title` goes** ([4](#4-what-a-page-says-about-itself)). *Recommended* now, while six programs in the repository use the old one. `head(…)` is what the web says, but a window has no head.
3. **A route that gives a text is a file** ([2](#2-files-that-a-program-writes)). *Recommended*: one rule for feeds, indexes, agents and whatever a host wants. It means that a component and a text after `=>` do quite different things.
4. **Addresses end with `/`** ([5](#5-where-the-site-is)). *Recommended*, because it works on every server. The addresses of Mosaic's own site change from `/guide/state` to `/guide/state/`. GitHub Pages leads old links there by itself.
5. **What depends on the window is in the file in all its forms** ([6](#6-what-is-in-the-html)). *Recommended*: pages get somewhat larger, and nobody writes breakpoints twice. It is the largest part of the work, and most of what makes these pages good.
6. **`::name{…}` and `show:` for components in Markdown** ([11](#11-markdown)). *Recommended.* Read the handbook above aloud, and see whether `show` says it.
7. **The browser loads pages where nothing gets lost** ([9](#9-from-page-to-page)), so a small site has no script at all. *Recommended.* The price: whoever adds a state around `Router` changes how the site moves. The build says which of the two it is.
8. **Files of a language by their name**, `menu.de.toml` ([13](#13-languages)). *Recommended* over folders, because both texts are beside each other when somebody changes one.
9. **A build runs no commands and asks no network** ([3](#3-contents)). *Recommended.* Shops with their articles behind an address need a line before the build.
10. **Formulas** ([20](#20-what-takes-the-place-of-todays-generator)). The goal "no other generator" isn't reached for 21 pages. *Recommended*: a design for formulas as the next one after this, and Typst for these pages until then.

## 23 What waits

- **Pages that a server makes for each request.** Nothing here has to change for them: a route with a name would be made by the same code that makes pages, with the values of its names, and `http`, `clock` and a cookie would be known instead of unknown. What is missing is a server, and an answer to who may read what. Until then these routes work in the browser, and `404.html` starts them. Search engines see the status 404 there, so nothing that should be found belongs behind a name.
- **Pictures of their own for each page**, painted while building: `picture: Card(post)`. It needs the painter in the build, and nothing else.
- **Smaller copies of photos**, `srcset`, and newer formats. `mosaic_image` reads all formats, and needs a good encoder first. A shop with 1,000 photos wants this soon, so it is the first of these.
- **Addresses in the language of a page**, `/de/karte`.
- **CSS transitions between loaded pages**, as soon as Firefox has them.
- **A finished search** in the library. The site of Mosaic has a good one in `site/src/search.mos`. After a second program has written one, we know what they have in common.
- **Code that is loaded when somebody needs it**, inside of a page.

**Left out on purpose**

- *Marks for islands* and settings such as `client:visible`: the compiler knows it.
- *Routes from names of files*: `app` shows them.
- *A layout for each folder of pages*: components do that.
- *HTML in Markdown*, and MDX.
- *A canonical address by hand*: two pages with the same content are one page and a `Redirect`.
- *Writing Markdown out of blocks*: the pages for agents take the text as it is.
- *Redirects by the language of the browser.*
- *A folder with a special name* for files that are copied.
