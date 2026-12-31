# Web sites

How a program in Mosaic becomes a web site: many pages, each of them a file that can be read without a script. This is number 11 of the list in [additions 19](additions.md#19-what-the-web-site-and-a-second-look-at-the-library-asked-for).

**Where it stands.** Contents, routes, `page(…)`, the wishes of the router, the modules of step 7, and the files of step 8 are built, and [section 23](#23-what-is-built-and-what-is-different) says how they differ. The [table of steps](#21-in-which-order) says what is built of which step. The rest is designed only. This is how it was when it was designed: The programs below went through today's `mosaic check`, after a small script had put stand-ins in the place of what doesn't exist yet. So the other views, services and functions are right today, and what is new was never run. The CSS that needs a careful browser was tried as small pages in Chromium 159: the switch for light and dark, the bars that stay, a part that asks for its own width, views that wait for the script, and the list of visited pages. Firefox and Safari are still to be tried. Nothing was measured. Numbers with "today" are those of the site that a program in JavaScript makes now (`site/build.mjs`).

**What it is, in ten lines**

| | |
| --- | --- |
| [Pages](#1-pages) | `for post in posts { route "${post.address}" => PostPage(post: post) }` makes a page for each post |
| [Files](#2-files-that-a-program-writes) | A route that gives a text is a file: `route "/llms.txt" => overview()` |
| [Contents](#3-contents) | `asset.text`, `asset.names`, `asset.value<T>` and `markdown.files<T>` read files while the program is built |
| [The head](#4-what-a-page-says-about-itself) | `page(title: …, description: …, picture: …)` in a component |
| [The address](#5-where-the-site-is) | `site = "https://ana.example/"` stands in one place, and links in a program begin with `/` |
| [HTML](#6-what-is-in-the-html) | Everything that is known is in the file, also what depends on the size of the window |
| [Script](#8-what-needs-a-script) | Only for what can change. The compiler finds it, nobody marks it |
| [Going on](#9-from-page-to-page) | Links are links. Only if something around the page would be lost, the script exchanges the page |
| [Links](#10-links-are-checked) | A link that leads nowhere is an error of the build |
| [Markdown](#11-markdown) | `Markdown(post.text)`, with components of one's own in the text |

[Five programs](#five-programs) · [1 Pages](#1-pages) · [2 Files](#2-files-that-a-program-writes) · [3 Contents](#3-contents) · [4 The head](#4-what-a-page-says-about-itself) · [5 Addresses](#5-where-the-site-is) · [6 HTML](#6-what-is-in-the-html) · [7 Scrolling](#7-the-scroll-of-the-page) · [8 Script](#8-what-needs-a-script) · [9 Page to page](#9-from-page-to-page) · [10 Links](#10-links-are-checked) · [11 Markdown](#11-markdown) · [12 Code in colors](#12-code-in-colors) · [13 Languages](#13-languages) · [14 Other targets](#14-other-targets) · [15 Inside](#15-inside) · [16 Proving](#16-proving) · [17 Messages](#17-messages) · [18 Tests](#18-tests) · [19 Today's generator](#19-what-takes-the-place-of-todays-generator) · [20 What waits](#20-what-waits) · [21 Order](#21-in-which-order) · [22 Decisions](#22-decisions-to-look-at) · [23 What is built](#23-what-is-built-and-what-is-different)

## Five programs

### A blog

One file for each post, in the folder `posts`:

```markdown
---
title: Rice that never sticks
day: 2026-11-02
picture: rice.jpg
---
Wash it until the water is clear. After that, [beans](beans.md) are easy.

![A pot of rice](rice.jpg)
```

This is all of it, with a feed:

```mosaic
//! A blog: one file for each post, in `posts`.

import std.facts
import std.feed
import std.markdown.{Markdown}
import std.markdown
import std.time.{Date}
import std.ui.{Link, Page}

struct Post {
  day: Date
  picture: image? = none
  draft: bool = false
}

const posts = markdown.files<Post>("posts", at: name => "/$name")
  .filter(post => !post.head.draft)
  .sorted(by: post => post.head.day)
  .reversed()

app Blog {
  title = "Ana cooks"
  site = "https://ana.example/"
  route "/" => Home()
  for post in posts { route "${post.address}" => PostPage(post: post) }
  route "/feed.xml" => feed.write(title: "Ana cooks", entries: posts.map(entry))
  window Main { Scroll { Router() } }
}

func entry(post: markdown.Document<Post>) -> feed.Entry =
  feed.Entry(title: post.title, address: post.address, day: post.head.day, summary: markdown.summary(post.text))

component Home {
  page(title: "Ana cooks", description: "Plain food, written down.", also: ["/feed.xml"])
  Page(title: "Ana cooks", max_width: 720px) {
    for post in posts key post.name {
      Column(gap: space.xs) {
        Link(post.title, href: post.address)
        Text(post.head.day.text(.long), font: font.small, color: color.text_muted)
      }
    }
  }
}

component PostPage {
  property post: markdown.Document<Post>
  page(
    title: "${post.title} · Ana cooks",
    description: markdown.summary(post.text),
    picture: post.head.picture,
    about: facts.article(published: post.head.day, author: "Ana"),
  )
  Page(title: post.title, subtitle: post.head.day.text(.long), max_width: 720px) {
    Markdown(post.text)
  }
}
```

This site has no JavaScript, because nothing in it can change. The link `beans.md` in the text leads to `/beans`.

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
import std.markdown.{Block, Markdown}
import std.markdown
import std.ui.{Callout, NavItem, Page, Redirect, SidebarLayout}

struct Chapter { order: int = 0 }

const chapters = markdown.files<Chapter>("chapters", at: name => "/$name").sorted(by: chapter => chapter.head.order)

app Handbook {
  title = "The garden"
  site = "https://garden.example/"
  for chapter in chapters { route "${chapter.address}" => ChapterPage(chapter: chapter) }
  route "/" => Redirect(to: chapters[0].address)
  window Main {
    SidebarLayout(title: "The garden", navigation: Column {
      for chapter in chapters key chapter.name { NavItem(chapter.title, href: chapter.address) }
    }) { Router() }
  }
}

component ChapterPage {
  property chapter: markdown.Document<Chapter>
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

### The site of Mosaic

648 pages today: the guide, tutorials, the reference, the specification and all examples. Each has a second form in Markdown for agents. There is a search, a list of all pages, and a page for wrong addresses.

```mosaic
//! The site of Mosaic.

import docs.{all_docs, for_agents, found, overview}
import document.{DocPage, FirstPage, Missing}
import frame.{Around}
import std.json
import theme.{Site}

app Website {
  title = "Mosaic"
  site = "https://mosaic.example/docs/"
  theme = Site
  targets { web, macos, windows, linux }

  route "/" => FirstPage()
  for doc in all_docs {
    route "${doc.path}" => DocPage(doc: doc)
    route "${doc.path}.md" => for_agents(doc)
  }
  route "/search.json" => json.encode(found)
  route "/llms.txt" => overview()
  route "/*rest" => Missing()

  window Main(width: 1280px, min_width: 320px) { Around { Router() } }
}
```

```mosaic
//! docs.mos: which pages there are. All of it is known when the program is built.

import std.markdown
import std.url

export struct Doc {
  /// The list at the side that it is in, such as "Guide".
  group: string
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

/// `05-state` without its number. `from-react` has none.
func without_number(name: string, by: string) -> string {
  let parts = name.split(by)
  return if int.parse(parts[0]) != none { parts.drop(1).join(by) } else { name }
}

func address(folder: string, name: string) -> string =
  if name == "README" { "/$folder" } else { "/$folder/${without_number(name, by: "-")}" }

func in_folder(folder: string, group: string) -> List<Doc> =
  markdown.files<Head>(folder, at: name => address(folder, name)).map(file => Doc(
    group: group,
    path: file.address,
    title: without_number(file.title, by: " "),
    summary: file.head.summary ?? markdown.summary(file.text),
    text: file.text,
    file: file.file,
  ))

export const all_docs: List<Doc> = in_folder("guide", group: "Guide")
  .concat(in_folder("tutorials", group: "Tutorials"))
  .concat(asset.value<List<Doc>>("reference.json"))

/// For the search.
export struct Found { path: string, title: string, parts: List<markdown.Part> }
export const found: List<Found> = all_docs.map(doc =>
  Found(path: doc.path, title: doc.title, parts: markdown.parts(doc.text)))

/// A link between two files of the repository leads to the page that was made from the second one.
export func page_at(link: string, from: string) -> string {
  let to = url.parts(url.join(from, link))
  for doc in all_docs { if doc.file == to.path { return "${doc.path}${to.part}" } }
  return link
}

/// For agents: a page with its title, and with whole addresses.
export func for_agents(doc: Doc) -> string {
  let text = markdown.with_links(doc.text, link: to => url.full(page_at(to, from: doc.file)))
  return "# ${doc.title}\n\n$text"
}

/// For agents: all pages, one in each line.
export func overview() -> string {
  let lines = all_docs.map(doc => "- [${doc.title}](${url.full("${doc.path}.md")}): ${doc.summary}")
  return "# Mosaic\n\n${lines.join("\n")}\n"
}
```

```mosaic
//! document.mos: a page of text. `FirstPage` and `Missing` are short, and left out here.

import docs.{Doc, page_at}
import frame.{SideList, TopBar}
import std.markdown.{Markdown}
import std.markdown
import std.ui.{Disclosure, Heading, Link}

export component DocPage {
  property doc: Doc
  computed parts = markdown.parts(doc.text).filter(part => part.title != "")

  page(
    title: "${doc.title} · Mosaic",
    description: doc.summary,
    picture: asset("card.png"),
    also: ["${doc.path}.md"],
  )

  Column(fill: true) {
    TopBar()
    Scroll(fill: true) {
      Row(align: .start, gap: space.xxl, pad: space.lg) {
        if window.width >= 1000px { SideList(open: doc) }
        Column(role: .main, fill: true, gap: space.lg) {
          if window.width < 1000px { Disclosure(doc.group) { SideList(open: doc) } }
          Heading(doc.title, level: 1)
          Markdown(doc.text, link: to => page_at(to, from: doc.file))
        }
        if window.width >= 1300px {
          Column(role: .navigation, label: "On this page", width: 220px, gap: space.xs, sticky: .top) {
            for part in parts key part.id { Link(part.title, href: "#${part.id}") }
          }
        }
      }
    }
  }
}
```

```mosaic
//! frame.mos: what is around the pages, which is the bar, the list at the side and the search.

import docs.{Doc, Found, all_docs}
import std.json
import std.ui.{Button, Dialog, Link, NavItem, SearchField}

/// Whether the search is open.
service finder {
  consume router
  state is_open = false
  func open() { is_open = true }
  func close() { is_open = false }
  watch router.path { is_open = false }
}

export component Around {
  property children: View
  consume finder
  Box(fill: true, on key(k) if k.shortcut("k") => finder.open()) {
    children
    if finder.is_open { Search() }
  }
}

export component TopBar {
  consume finder
  Row(role: .banner, background: color.surface, pad: space.md, gap: space.md) {
    Link("Mosaic", href: "/")
    Spacer()
    Button(on click => finder.open()) { "Search" }
  }
}

/// The pages of the group in which the open one is. All 648 on each page would be 99 kB of links.
export component SideList {
  property open: Doc
  Column(role: .navigation, label: open.group, width: 240px, sticky: .top) {
    for doc in all_docs.filter(doc => doc.group == open.group) key doc.path { NavItem(doc.title, href: doc.path) }
  }
}

async func read_index() -> Result<List<Found>, string> needs { http } {
  let answer = (await http.get("/search.json")).map_error(e => e.message)?
  return json.decode<List<Found>>(answer.text).map_error(e => e.message)
}

component Search {
  consume finder, http
  state query = ""
  async computed index = read_index()
  computed hits = (index.value ?? []).filter(doc => query != "" && doc.title.lower().contains(query.lower()))

  Dialog(title: "Search", on close => finder.close()) {
    SearchField(value: bind query, label: "Search")
    for doc in hits.take(20) key doc.path { Link(doc.title, href: doc.path) }
  }
}
```

The script of a page has the button in the bar, the search and its shortcut. The list at the side, the text and the list of its parts are HTML and nothing else. On a phone the list at the side is in a `Disclosure`, which opens without a script.

### A shop with a thousand articles

`articles.json` comes out of the shop's own books. `photo` is the name of a file beside it. The first page, the page of the cart and the one for wrong addresses are like the others and left out here.

```mosaic
//! A shop. What it sells is in `articles.json`, and the cart stays in the browser.

import std.facts
import std.url
import std.ui.{Button, Card, Link, Page, Redirect}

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

struct Line { id: string, name: string, price: float, count: int = 1 }

service cart {
  consume storage
  state lines: List<Line> = storage.get("cart") ?? []
  watch lines { storage.set("cart", lines) }
  func add(id: string, name: string, price: float) {
    if let i = lines.find_index(line => line.id == id) {
      lines[i].count += 1
    } else {
      lines.push(Line(id: id, name: name, price: price))
    }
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

import std.facts
import std.time.{Time}
import std.ui.{Badge, Button, Heading, Link, Page}

struct Dish { name: string, about: string = "", price: float }
struct Course { name: string, dishes: List<Dish> }
struct MenuCard { courses: List<Course> }

const card = asset.value<MenuCard>("menu.toml")
const hours = [
  facts.Hours(days: [.tuesday, .wednesday, .thursday], from: Time(18, 0), to: Time(23, 0)),
  facts.Hours(days: [.friday, .saturday], from: Time(18, 0), to: Time(1, 0)),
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
  state now = clock.now()
  mount {
    while true {
      await clock.sleep(1min)
      now = clock.now()
    }
  }
  computed is_open = facts.is_open(hours, zone: "Europe/Vienna", at: now)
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

Today `route "/guide/*rest" => Document()` shows every page, but nobody can say which pages there are. So the build makes one empty page for all of them.

**A `for` around routes makes a route for each item of a list.**

```mosaic
app Blog {
  for post in posts { route "${post.address}" => PostPage(post: post) }
}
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
3. A pattern may have holes and names together, `route "/blog/${post.name}/:tab"`. In the call after `=>`, the values of the `for` are constants of their own types, and `route.x` is the value of the name `x`, a `string`, as before.
4. The first route that fits wins, as today: in the order in which they are written, and in the order of the list.
5. **Each address is a route of its own.** Going from one post to the next removes the old view and makes a new one, at its top and with its first state. With a name, `route "/notes/:id"`, the instance stays, as today. So on the web it makes no difference whether the browser loads the next page or the script exchanges it.
6. A route without names is a **page**: the build writes a file for it. A route with a name has no file, because nobody knows its addresses.

**At the edges**

| | |
| --- | --- |
| Nothing in the list | No pages, and no message. A link to one of them is a [broken link](#10-links-are-checked) |
| Two items with one address | `route.duplicate`. Also if two addresses differ only in upper and lower case, because that is one file on macOS and Windows |
| An address that can't be one | `route.address`: it doesn't begin with `/`, ends with `/`, has an empty part, `.` or `..` as a part, `?`, `#` or a control character |
| Spaces and other letters | Allowed. `/Crème brûlée` is written as `/Cr%C3%A8me%20br%C3%BBl%C3%A9e` in links, and the file has its real name. `url.slug("Crème brûlée")` gives `crème-brûlée`: small letters, `-` between words, no punctuation, as GitHub does it for headings |
| An address of the list, and `/blog/*rest` after it | The page for the one, the other route for all the rest. That is a good place for old addresses |
| The list changes while `mosaic run` shows a page | The page is made anew from its new item. If its address is gone, the next route that fits is shown |

**For drafts, filter the list.** There is no `if` between routes, because `posts.filter(…)` says it, and then the feed and the list on the first page have the same posts.

**Why not like others.** Astro and Next.js have a function that gives the parameters of all pages, and the page gets a text and looks its data up again. In [elm-pages](https://elm-pages.com/docs/file-based-routing), too, `pages` gives the names, and `data` finds what belongs to each. That is two places that can disagree. Routes from the names of files, as nearly everybody has them now, hide what an app consists of.

## 2 Files that a program writes

**A route that gives a text is a file.** `route "/llms.txt" => overview()` writes `llms.txt`. So does one that gives `Bytes`. That is the whole rule, and with it a program writes its feed, its search index, its pages for agents, and whatever its host asks for:

```mosaic
import std.feed
import std.json

app Blog {
  route "/feed.xml" => feed.write(title: "Ana cooks", entries: posts.map(entry))
  route "/search.json" => json.encode(found)
  for name in asset.names("public") { route "/$name" => asset.bytes("public/$name") }
}
```

The `for` copies a folder as it is: `CNAME`, `_redirects`, `.well-known/security.txt`, a menu as PDF. There is no folder with a special name.

- The value is a constant expression of the type `string`, `Bytes` or `View`. Anything else is `route.kind`.
- Its pattern has no names (`route.file_name`). It needs no ending, and the text can be empty: `route "/.nojekyll" => ""`. The server and the runtime tell from the ending what it is.
- A file can't have the name of a folder: `route "/a" => "…"` beside `route "/a/b" => …` is `route.duplicate`.
- **An address that begins with `/` is one of the program's own, everywhere.** `http.get("/search.json")` reads the file, on the web from the server, and in a native program or a terminal from the program itself, without the network. For an address that isn't a file of the program, a native program asks the server at [`site`](#5-where-the-site-is). Without `site` the result is `HttpError.status(404, "")`. `image.url("/photos/a.jpg")` follows the same rule.
- A link to a file, `href: "/feed.xml"`, opens the file: the browser does it, and elsewhere the system opens `site` with this address. `router.push("/feed.xml")` does the same, and leaves `router.history` as it is.

**By themselves**, unless the program has a route with the same address:

| File | When | What is in it |
| --- | --- | --- |
| `404.html` | always | The view of `/*rest`, and without such a route a line with a link to `/`. If the program has routes with names, it is what is around `Router`, and the script shows the rest |
| `sitemap.xml` | `site` is set | All pages with `listed: true`, with whole addresses, and their other languages. More than 50,000 go into several files with an index |
| `robots.txt` | `site` is the root of its host | Two lines: everybody may read everything, and where the map is. Below a folder nobody would read it |

`feed.write(title:, entries:, about: "")` gives Atom. An `Entry` is a page with `title`, `address`, `day` and `summary`. The library makes the addresses whole, with the `/` at the end that [a page has](#5-where-the-site-is). For anything else in XML, `feed.escape(text)` makes a text safe between two tags and in an attribute.

**Redirects.** `Redirect(to: "/new")` is a component of the library: when it is made, it calls `router.replace(to)`, and it shows nothing. Its page on the web leads on without a script:

```html
<!DOCTYPE html><html lang=en><meta charset=utf-8><title>Rice that never sticks</title>
<link rel=canonical href="https://ana.example/rice/"><meta name=robots content=noindex>
<meta http-equiv=refresh content="0;url=../rice/"><a href="../rice/">Rice that never sticks</a></html>
```

`to` is an address of the program. A circle of redirects between pages is `route.circle`. In a route with a name, `to` can use it: `route "/latest/*rest" => Redirect(to: "/v3/${route.rest}")`, which the script follows. An old address with a `?` in it can't be a file. Only the server can lead it on, and most have a file for that, such as `_redirects`, which a route can write.

**Why not like others.** Next.js has special file names for the map, `robots.txt` and the picture of a page, Astro has endpoints with a function `GET`, and both have a folder `public`. Here one rule does all of it.

## 3 Contents

A program reads files of its package while it is built. What it reads is a constant like any other.

| | Gives | From |
| --- | --- | --- |
| `asset("a.jpg")` | `image` and others | [additions 15](additions.md#15-sound) |
| `asset.text("a.txt")` | `string` | additions 19 |
| `asset.names("photos")` | `List<string>`: the files in the folder and in those below it, as `summer/lake.jpg`, sorted. Only what systems put there by themselves is left out: `.DS_Store`, `Thumbs.db`, `desktop.ini`, `._…` | additions 19, exact here |
| `asset.bytes("a.pdf")` | `Bytes` | new |
| `asset.value<T>("menu.toml")` | A `T` out of JSON or TOML, by the ending | new |
| `markdown.files<T>("posts", at: …)` | `List<markdown.Document<T>>` | new |

**`asset.value<T>`** reads as `json.decode<T>` does: names of fields, defaults, what is missing. A mistake is an error of the build with its place in the file, `asset.content`. A field that `T` doesn't have is a warning there with the name that is most like it, because these files are written by hand. `T` has to be written or expected.

**`image` in a file with data** is its address. (While the program runs, `json.decode` and `json.encode` don't have it yet: a program that gets addresses writes `image.url(…)`.) In a file of the package, an address that isn't whole and doesn't begin with `/` is the path of a picture, seen from this file. So `"photo": "mug.jpg"` gives what `asset("mug.jpg")` gives, with its size, and a picture that isn't there is `asset.missing` with its line in `articles.json`. The same holds for `Media`. Nobody has to put a path together in a view.

**`markdown.files<T>(folder, at:)`** reads all files that end with `.md`:

```mosaic
/// A file with Markdown in it. `T` is what stands between the two lines `---` at its top.
export struct Document<T> {
  /// Its path in the package: `posts/2026/rice.md`.
  file: string
  /// The path in the folder without the ending: `2026/rice`.
  name: string
  /// Where its page is: what `at` made of `name`. Empty without `at`.
  address: string
  /// `title` in the head. Without it the heading of level 1, if the text begins with one, and otherwise the name.
  title: string
  head: T
  /// Without the head, and without a heading that is the title.
  text: string
}
```

- **`at` says once where the pages are**: `at: name => "/blog/$name"`. The route, the links on other pages and the feed take `post.address`. A link in a text to another file of the folder, `[beans](beans.md#cooking)`, is what editors and GitHub understand, and it becomes that address: `/blog/beans#cooking`.
- The head is a small part of YAML, as GitHub and all editors know it: `name: value` in each line, texts with or without quotes, numbers, `true` and `false`, dates, lists as `[a, b]` or with a `-` in front of each item, and one more level by two spaces. The type decides what a value is, so `title: 2026` is a text, and the country `no` never becomes `false`. Everything else of YAML is `asset.content`.
- A file without a head is read with an empty one. So all fields of `T` need defaults or a `?`, or it is one `asset.content` at the first line that names all fields without one.
- Pictures in the text, `![A pot](rice.jpg)`, are found from the file and packed. In `text` stands what `image.url` shows on the target: `assets/posts/rice.jpg` in a browser, and the name of the picture elsewhere. One that isn't there is a warning.
- `README.md` and `index.md` have no special meaning.

**Which paths.** Additions 15 asks for a path without computed parts. That was too strict: a list of files is good for nothing if nobody may open them. The rule is now: *the path has to be known while the program is built.* It is made of constants, and of what a `for` around it gives that goes through a constant. So both work:

```mosaic
const photos: List<image> = asset.names("photos").map(name => asset("photos/$name"))

Grid(columns: .fit(min: 240px)) {
  for name in asset.names("photos") key name { Image(asset("photos/$name"), label: name) }
}
```

- For the second form the compiler makes a table with what each path gives, in which the program looks up the path. So a path in an `if` in the `for` is read for every item. Filter the list, if some of its files are something else.
- After the checker, each call of `asset` in a program has a path that is written out, and `asset.text` and `asset.names` aren't called any more. `validate` in `mosaic_ir` holds every program to that. So the interpreter and the generators know nothing of computed paths, and what they get is a constant, or a table of constants.
- A function that opens a path from its parameter, as `in_folder` above, can only be called with something that is known: a constant, an item of such a `for`, or a parameter of a function for which the same holds. The checker finds this through calls. Elsewhere the call is `asset.constant`, where the part stands that isn't known. A `const func` can open one too: files are read before its calls are computed.
- All paths of one call together may need three times the work of a constant ([below](#3-contents)), and 200,000 combinations of values. What is more is `asset.constant` too, so that nobody waits for minutes at each check.
- What a lambda gets depends on what is done with it. There the compiler computes the whole expression around it, all of `names.map(…)`, and takes the paths that come up. It skips what is too much work and opens no file, so `names.map(name => markdown.parse(asset.text("docs/$name")))` is right however long the texts are.
- **What `asset(…)` gives** is what is expected at its place: `image`, `Media`, `string` or `Bytes`. A file of another kind is `asset.content`. If nothing is expected, the ending decides, and with a computed path that is `asset.type`: write `let photo: image = …`.

**Folders outside of the package** get a name in `mosaic.toml`. Mosaic's own site needs it, because its texts are in `docs/`:

```toml
[assets]
guide = "../docs/guide"
```

`markdown.files<Head>("guide")` reads it then, and `file` is `guide/05-state.md`. Only the package that is built can have this section. In a dependency it is `asset.outside`, so a package from a stranger can't read the computer on which it is built. A path with `..`, or a link of the file system that leads out of the package, is `asset.missing`.

**What the build doesn't do.** It runs no commands and asks no network. If contents come out of another program, that program writes them into a file first, in a line before `mosaic build`: `mosaic docs --all --json > reference.json`. So a build gives the same site each time, and a package can't run anything on somebody's computer.

**How large it may get.** The checker and the optimizer give up on a constant after 2 million steps, and the optimizer keeps none that is larger than 50,000 parts (a text of 32 bytes is one), unless it is no larger than what it is made of. Such a constant is no mistake. It is computed when the program needs it for the first time, once, on every target. The interpreter has no limit for that. (`mosaic test` and `mosaic render` stop a program after 500 and 100 million steps. A megabyte of Markdown needs fewer than 5 million of them.) So a site can read some megabytes of text, and what its routes need is computed by the interpreter in the build. What came out is kept under a hash of the code and of the files that were read, beside the answers of the prover.

Measured with the Markdown files of this repository, in a build for development, in seconds of one processor:

| | Check | Compute in the interpreter | Memory |
| --- | --- | --- | --- |
| `markdown.parse(asset.text("$file.md"))`, one file with 1 MB | 4.0 | 0.6 | 123 MB |
| `names.map(…)` over 235 files with 3.2 MB, `markdown.parse` and `markdown.summary` for each | 1.7 | 3.0 | 136 MB |

This is far below the 10 seconds of [step 1](#21-in-which-order), so Markdown needs no second body in Rust. The step "Pages" still needs:

- **Constants as data.** The interpreter turns what it has computed into an expression, as the evaluator does with `to_expr`, and the generators for JavaScript and C write that. Until then a program for the browser has the texts in it and parses them there.
- **The files that belong to a value.** `Checked.seen` has all files of a program. The hash needs those of one constant.
- **No work that leads nowhere.** Checker and optimizer both try 2 million steps with each large constant, and the editor does so after each change. When the limit was 10 million, that was most of the 4 seconds above. A mark at the constant, "this is much work", would save the second attempt, and a hash of its code and files the next ones.

**Why not like others.** Astro's [content collections](https://docs.astro.build/en/guides/content-collections/) are the best of their kind: a schema for each folder, checked when the site is built. They need a file of their own, a library for schemas and a query language. Here the schema is a `struct`, and the query is `filter` and `sorted`.

## 4 What a page says about itself

```mosaic
page(
  title: "${post.title} · Ana cooks",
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
5. A fact that needs something unknown isn't in the file. This is on the [list of the build](#what-isnt-known). One that asks for the window gets 1280 × 800, light.
6. `window.set_title` goes. It says the same in another way, needs a `mount` and a `watch`, and a static page can't know it. `mosaic check` says what to write instead.

**By itself** come `<html lang dir>`, the icon from `icon` of the app, the canonical address, the addresses in [other languages](#13-languages), `og:url`, `og:type` (`article` if `about` is one), `theme-color` from `color.background` for light and dark, and fonts of the first screen that are loaded early. If no view on the page has the role `.main`, what `Router` shows has it, on every target, so that screen readers find it. If something can have the focus before `.main`, the page begins with the link "Skip to the content", which is seen only while it has the focus. The library has these words in all languages.

**Structured data.** The module `facts` has functions that give `Json`:

| | Arguments |
| --- | --- |
| `facts.article` | `published`, `changed`, `author` |
| `facts.product` | `price`, `currency`, `in_stock`, `brand`, `rating`, `ratings` |
| `facts.restaurant`, `facts.shop` | `street`, `postal_code`, `city`, `country`, `phone`, `hours`, `menu` |
| `facts.event` | `from`, `to`, `place`, `street`, `city`, `country`, `price`, `currency` |
| `facts.questions` | a list of questions and answers |

The build adds what the page says anyway: name, description, picture, address. Everything else can be written as `Json` by hand.

`facts.is_open(hours, zone: "Europe/Vienna", at: clock.now())` tells whether a place is open. `zone` can't be left out, or a guest in Tokyo would read the wrong thing. If `to` isn't after `from`, it is on the next day. The clock of a zone comes from the system, which knows them all: `Intl` in a browser, the tables of macOS and Linux, ICU on Windows. So no table is in the program. A name that no system knows is an error where it is a constant.

**Pictures for previews** are files: `mosaic render Card --size 1200x630 -o card.png` makes one. A picture of its own for each page, painted while building, [waits](#20-what-waits).

This is the file of a post in the example, with `{…}` where it is shortened here:

```html
<!DOCTYPE html><html lang=en><head><meta charset=utf-8>
<title>Rice that never sticks · Ana cooks</title>
<meta name=viewport content="width=device-width">
<meta name=description content="Wash it until the water is clear. After that, beans are easy.">
<link rel=canonical href="https://ana.example/rice/">
<meta property=og:type content=article><meta property=og:url content="https://ana.example/rice/">
<meta property=og:title content="Rice that never sticks · Ana cooks">
<meta property=og:description content="Wash it until the water is clear. After that, beans are easy.">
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
- `url.full("/rice.md")` gives `https://ana.example/rice.md`, for a mail, "Share" or a text for agents. It puts the two together and adds nothing. What doesn't begin with `/` stays as it is. Without `site` it is an error, `site.missing`.
- Without `site`, everything else works. The build says once that there is no map, that no page has a canonical address or a picture for previews, and that `404.html` believes to be at `/`.

**The files.** A page `/guide/state` is `guide/state/index.html`. A route that gives a text is at exactly its address. This works on every server there is, also on one that only gives out files. The other form, `guide/state.html` with links to `/guide/state`, needs a server that adds the ending. GitHub Pages does, nginx and Apache don't unless somebody sets it up, and then every page of a restaurant but the first one would be missing.

**Three kinds of addresses.** A program writes all of them alike, and a `/` at the end is ignored. In the files one can tell them apart:

| | In the program | In a link of the files |
| --- | --- | --- |
| A page | `/guide/state` | `/guide/state/`, always with a `/` at the end |
| A file | `/feed.xml` | `/feed.xml` |
| A route with a name | `/notes/7` | `/notes/7` |

An address that is made while the program runs, `router.push("/$version/$name")`, isn't in a file. If a route with a name fits, the script makes this view. Everything else it asks the server for, exactly as it stands there: a server leads `/guide/state` on to `/guide/state/` by itself, a file opens as a file, and for an address that isn't there the page 404 comes. If a page or a file has an address that a route with a name fits too, its address stands in the script, before the patterns.

The rest of the output is as in [web.md](web.md): `app.3f2a.js`, `app.7c1d.css` and `assets/`, named by their content, so that they can be kept forever.

## 6 What is in the HTML

Chapter 20 leaves out every block that depends on the window. For a site that is nearly everything: today's `site/src` asks for `window.width` in 38 lines. So this rule changes: **what a style sheet can ask is in the file.**

```mosaic
if window.width >= 1000px { SideList(open: doc) }
Text(if window.width < 600px { "Menu" } else { "All pages" }, font: font.body.with(size: 12px + window.width * 1.2%))
```

```html
<style>@media(width<1000px){.a{display:none}}@media(width>=600px){.b{display:none}}@media(width<600px){.c{display:none}}
.d{font-size:calc(12px + 1.2vw)}</style>
<nav class="m C a">…</nav><p class="m d b">Menu</p><p class="m d c">All pages</p>
```

### One page for all windows

**The build runs the program once for each kind of window, and puts together what came out.** It is the interpreter that runs, so a page can't mean anything else than the program.

In such a run, `window.width` has no fixed value. It is a *line*, `a + b × width + c × height`, and calculating with lines gives lines. When the program compares it with something, there is a *border*. The run goes on below the border, and another run above it is made later. In the end each run knows for which windows it holds. The two lines above need three: below 600px, from 600px to 1000px, and from 1000px.

1. Lines can be added, subtracted, and multiplied with or divided by a known number. `min`, `max`, `clamp` and `abs` compare, so they work by themselves.
2. `dark`, `reduced_motion`, `high_contrast` and `can_hover` are asked in the same way: one run for yes, one for no. Only code that asks makes runs. What the style sheet says anyway isn't asked: constants, tokens, which are `var(--text)` there ([themes.md](themes.md#the-web)), and every `when`.
3. A component that asks for `self.width` is made once for each range of its own width, inside of the same run. In the file these are container queries, where [css-mapping.md](css-mapping.md#what-a-view-says-about-its-content) allows them: around it, nothing may be as wide as its content.
4. Everything else that is made from a line is [unknown](#what-isnt-known): `(window.width / 300px).floor()`, a text with the number in it, a comparison in which both width and height count, `self.width` where rule 3 ends.
5. After 64 runs, further questions of this page are unknown, with the warning `page.cases`. The pages of Mosaic's own site need about six.

**Putting together.** Two views of two runs are the same one if they come from the same place in the program, with the same keys of the `for`s around them.

| In the runs | In the file |
| --- | --- |
| Everything is the same | Once, without a rule |
| An argument is different that CSS knows: sizes, gaps, columns, fonts, colors, looks | One view, and a rule for each case |
| Lines | `calc(12px + 1.2vw)`, and `cqw` for `self.width` |
| The view is only in some of them | One view, which `display: none` hides in the others. The search in a page and screen readers skip it |
| A text, a role or an address is different | One view for each, of which one is shown |
| The `source` of an `Image` | `<picture>` with a `<source media=…>` for each case, so that a browser loads only one |
| A `for` has its items in another order | The whole `for` for each order |

An `id` that would be there twice is on an empty `<a>` in front of the outermost view that can be hidden.

**This makes a page larger.** `if wide { A } else { B }` around half a page writes this half twice. If more than 20 kB of a page are for windows of another size, `page.hidden` names the `if`. The way out is to let the container change and not its content:

```mosaic
Grid(columns: if window.width >= 1000px { [1fr, 1fr] } else { [1fr] }) { Story(); Pictures() }
```

**`dark` follows the theme around the view**, not only the device: a dark tile on a light page is dark. Colors do it by `light-dark()`. For everything else there is a switch, two properties that are set wherever a theme sets `color-scheme`:

```css
:root{--d:;--l:initial}
@media(prefers-color-scheme:dark){:root{--d:initial;--l:}}
[data-theme=Ink]{--d:initial;--l:}
.a{display:var(--d,none)var(--l,flex)}  /* only in the light */
.b{gap:var(--d,4px)var(--l,8px)}        /* 4px in the dark, 8px in the light */
```

`initial` means "not set", so `var(--l, flex)` gives `flex` in the light, and the empty one gives nothing. Dark in light in dark is right without more rules. Where only one theme can be around a view and it is always dark or always light, `dark` is a constant and none of this is written. For `Image(if dark { … } else { … })` it is `<picture>` where the device decides, and otherwise two pictures of which the browser loads the one that is shown.

### What isn't known

Only the browser can tell the time (`clock`), `random`, what is in the `storage`, what is loaded, and `router.path` on the page 404.

| In the program | In the file |
| --- | --- |
| An `if`, `match` or `for`, a text or a picture that needs something unknown | It is left out, and the script adds it |
| An unknown color, border, shadow or theme | The view without it. The script adds it |
| Any other unknown argument | The view without the argument. It keeps its place, and **can't be seen until the script is there** |
| What depends on the `storage` | What the program shows with an empty storage. A color, border, shadow or theme can be seen. Everything else keeps its place, and can't be seen until the script is there |
| `async computed` | It is `loading`, as today |
| `mount`, `watch`, handlers | They don't run, as today |
| `draw` | An `<svg>`, if its arguments and its size are known in each case, and it has only shapes. Otherwise its place stays free, and the script paints |
| `layout` | Its children, one after another as in a `Flow`, until the script places them |

- *Can't be seen until the script is there* is one class: `.g{animation:g 0s 4s both}@keyframes g{from{visibility:hidden}to{visibility:visible}}`, and in `@media(scripting:none)` no animation. The script takes the class away. So nobody reads "Cart" for a moment and then "Cart (3)", and nothing moves. If the script never comes, the view appears after 4 seconds.
- The shop above works like this, because the first value of `lines` reads the storage ([additions 10](additions.md#10-storage-keeps-values)). A `mount` that reads it is too late: the file says "Cart", and then it jumps. `storage.in_mount` says how to write it.
- The look that a person has chosen is there before the first frame: a script in the head remembers it ([themes.md](themes.md#the-web)).
- **`locale` is known.** In a program with `site`, it is the language of the page with the region that belongs to it, for everybody and for as long as the page is open. So "2 November 2026" and "€6.80" are in the file, and a German who reads the English page reads English dates. A native program follows the person, as before. *Built* for programs in one language. With several, a page still follows the person, until each language has its addresses ([13](#13-languages)).
- If a page stops the program, for example by an index, the build stops too: `page.stops`.

`mosaic build` lists these places, each once, with what they need. It is no warning, because "Open now" is right as it is:

```
made 214 pages and 3 files, 2 of them new
  only in the browser: `OpenNow` (src/main.mos:49), because it reads the clock
    Give it a size, such as `min_height: 28px`, so that nothing moves when it appears.
```

**The library.** `Bar` and `Disclosure` use a `layout` today, and they are on every second site. `Bar` becomes a `Flow`, as `PageHead` is. The `layout`s in `Disclosure` and in lists only let a line reach out to both sides, so **`pad` may be less than 0** where a `-` stands in front of it: `pad_x: -space.sm`. The compiler has to see it, because in CSS that is a negative margin on the children. Every other `pad` below 0 counts as 0, as today.

**Pictures.** Width and height of an `asset` are known, so they are in the file and nothing jumps. The first three pictures of a page are loaded at once, the others with `loading=lazy`. If a photo is more than twice as wide as the largest size at which the page shows it, `mosaic check --strict` says so. Smaller copies [wait](#20-what-waits).

**Styles.** The first page of the site has all of its rules inside. All other pages share `app.css`. It is written last, with the rules of all pages, and no page has rules of its own: their order decides which one wins, and two sheets would mix it up. A value that is different from page to page, such as the width of a bar in a chart, stands in the `style` of the view, `style="--a:37%"`, and so do the values of its cases, `--a` and `--b`, of which the rule takes one.

**The new text for chapter 20.** Steps 1 and 3 of "Make the HTML" become:

> 1. Make the root instance as in the first turn, in the interpreter, for each size of the window and each value of `dark`, `reduced_motion`, `high_contrast` and `can_hover`. The styles of the page show the one that applies. `router.path` is the address of the page, and `storage` is empty. The results of all other services are _unknown_. `system.platform()` is `"web"`.
> 3. Leave out a block, a text or a picture that needs an unknown value. A view with another unknown argument, and all that depends on `storage`, keeps its place and can't be seen before the first frame of the program.

The choice below them ends with: "It must not *show* anything that is only true for some visitors." And before them: "In an app with a `site`, `locale` is that of the page, for every visitor."

**Why not like others.** Next.js, Astro and the others render a page once, without a size, and leave the rest to classes with breakpoints that people write. Who writes `if (width < 600)` there gets a page that jumps, or a warning about "hydration". Here people write one condition, and the compiler decides where it is answered. A second evaluator that computes with all cases at once would make fewer runs. But it would be a second interpreter, with mistakes of its own.

## 7 The scroll of the page

Today the body is as large as the window, and a `Scroll` in it scrolls. For a site that is wrong: a phone never hides its address bar, printing gives one page, and `#part` and going back need a script.

**The outermost vertical `Scroll` that fills the window is the scroll of the page, and what stands beside it stays where it is.** On the web, it is the scroll of the document itself. So these are right as everybody writes them:

```mosaic
window Main { Scroll { TopBar(); Router() } }                          // the bar scrolls away
window Main { Column { TopBar(); Scroll(fill: true) { Router() } } }   // the bar stays
window Main { Column { Scroll(fill: true) { Router() }; Player() } }   // the player stays below
window Main { SidebarLayout(title: "…", navigation: …) { Router() } }  // the list stays at the side
```

**Which one it is.** The compiler goes from the window inwards. On its way may be components, `provide`, blocks, `Router`, a `Box` with layers beside, a `Column` with others above and below, and a `Row` with others beside. If two in a `Row` could be it, it is the one around `Router` or in it, and otherwise the one with the role `.main`. A view on the way may have a background, but no padding, gap, border, `clip`, `transform`, `opacity` or animation, and no size but the whole. If there is none on a page, the page is as today, and in a program with `site` the note `page.inner_scroll` says what is in the way.

**In CSS**

- `<body class="C P">` with `P{min-height:100dvh;height:auto}`, and the same for the views on the way. The `Scroll` is only its content, `<div class="m C Y">`. The scroll bar is that of the browser.
- What stands above has `position:sticky;top:0`, what stands below `bottom:0`. What stands beside has `top:0;height:100dvh;align-self:flex-start`, or `top` and less height if there is a bar above it. In a scroll of its own, only that part scrolls.
- The text now passes behind them, so if one has no background, it gets that of the window.
- `sticky` inside of the `Scroll`, and `scroll-padding-top` on `<html>`, count the height of what stays above. If the program doesn't fix this height, the build measures it, and the script, if the page has one, keeps it exact.

**On every target**

- It begins at the top for each new place, at the part if the address has one, and at its old place when somebody goes back. Until now `SidebarLayout` did this alone ([additions 9](additions.md#9-scrolling-to-a-place)).
- `position:`, `on change` and `stick_to_end` work as with every `Scroll`.
- **`#part`** leads to the first view of the page with this `id`. The browser finds it by itself. A link `#part` alone is an address in this page: additions 18 said it leads nowhere, and that changes.

## 8 What needs a script

Nobody marks anything. **A component on a page is live or fixed.** It is live if

- it has a state, a `watch`, a `mount` or an `async computed` that does something on this page,
- there is a handler in it that a link or CSS can't replace,
- it reads something [unknown](#what-isnt-known), or a service or context that can change,
- or it gives a function to a live one.

All others are fixed. So are the views in a live component that never change, and what is in it but comes from a fixed one.

**For what is fixed there is no code and no data in the script.** Not even its texts are sent a second time, as it happens when React, Vue or Svelte take over a page that was made before.

**Live components go on from the HTML.** At the end of the page stands what each one needs: which one it is, and the values that its code reads.

```html
<button class="m R b" _>Add to cart</button>
<script type=application/json id=_>[[3,"mug-01","Mug with a blue rim",24.5]]</script>
<script type=module src="../../app.3f2a.js"></script>
```

- *Only the fields that the code reads.* `ArticlePage` has the whole article, and its button needs three fields. If the code gives the article away as a whole, it needs all of it.
- A value that already stands on the page as the whole text of a view is not written twice. Its place is written instead. So a button "Copy" doesn't double the program beside it.
- What a live component can show later and is fixed, such as the menu behind a button, stands in the page as a `<template>`, and the script copies it. So the list of all chapters isn't in the script.
- The script finds its nodes in order, as today ([README of the runtime, 16](../../crates/mosaic_js/runtime/README.md)). Fixed nodes have no mark, and are skipped.
- **An `if` about the window with something live in it is live itself.** The page has all its forms. The script asks `matchMedia`, starts the one that applies, and removes the others. When the window crosses the border, it removes and makes them as the interpreter does, so a state in there begins anew. Forms without anything live are left to CSS for ever.
- One file has the runtime and what most pages use. What only the pages of one route use, and is more than 2 kB, is a file of its own.
- A page without a live component has no script, except as [the next section](#9-from-page-to-page) says.

**Without a script** (switched off, not loaded yet, or a program that only reads):

| In the program | Works by |
| --- | --- |
| `href` on any view, `#part` | `<a href>` |
| `hovered`, `pressed`, `focused`, `dark`, sizes | CSS |
| `Disclosure` | `<details>`. The web target knows this component, and it stays `<details>` with a script. If the window crosses the border of an `if` around it, it keeps being open |
| `sticky`, `Scroll` | CSS |
| `enter` with `.in_sight` ([motion.md](motion.md#3-coming-and-going)) | Everything is there at once |
| A `Button` that only has a name, a field | It can do nothing, so `@media(scripting:none)` hides it |
| Another view with `on click` | It is there, without the role of a button and without a pointer |

**How large.** For Mosaic's own site, compressed: the first page with its style and script at most 40 kB, fonts at most 60 kB. Today it is 14 kB for the first page and 24 kB for fonts, with a script that knows only this site. The script should have at most 16 kB. That is a guess: the parts of the runtime that a search needs add up to 12.6 kB in its README, and the program comes on top. So before the work begins, somebody writes this search by hand for the runtime of today, and counts.

If a constant of more than 30 kB is in the script, the warning `script.large` names who reads it and proposes a file.

**Why not like others.** In Astro one marks islands (`client:load`, `client:visible`). It is easy to forget one, and state can't be shared between them without a library. Qwik finds by itself what can go on, and cuts the code into many small files that are loaded when they are needed. Mosaic's compiler sees the whole program, so it finds the parts by itself, and what is left is small enough for one file.

## 9 From page to page

A link is a link. How it is followed depends on one question that the compiler can answer: **does a state around `Router` have another value than the next page would begin with?**

It goes through every `state` in a service and in a component around `Router`. It doesn't matter if

- nothing reads it, or nothing on a page can change it,
- `watch router.path { open = false }` in the same component sets it back, as `SidebarLayout` does with its menu,
- it begins with what is in the `storage`, and a `watch` writes every change there, as the cart above,
- only its own `mount` changes it. That is the time, for example, and it begins again by itself,
- its component is only there while a state says so that one of these rules sets back, as `Search` is while `finder.is_open`.

A sound that plays, and a task that a handler has started in a service or around `Router`, matter as well.

**Nothing matters: the browser loads the next page.** All five programs above are such sites. No script is needed for it. Each page has *speculation rules*, so that a browser which knows them loads a page while the pointer rests on its link. Today that is [Chrome and Edge](https://caniuse.com/wf-speculation-rules), and Safari and Firefox are [working on it](https://groups.google.com/a/mozilla.org/g/dev-platform/c/gBZYcVxrJN4). The others load it after the click, about 12 kB. In the program, `router.push` is `location.assign`, `router.back` is `history.back`, and `router.history` begins with the places in `navigation.entries()`. So a button "Back" that asks `router.can_go_back` is right. Browsers from before [January 2026](https://web.dev/blog/baseline-navigation-api) know only the open page there.

When somebody goes back, browsers often show the page as it was left, with its states. That is good for a half-written text, but the number beside "Cart" would be old. So the script then gives every state that begins with the `storage` its first value again (`pageshow` with `persisted`).

**Something matters: the script exchanges the page.** That is a player whose music goes on, or a field around `Router` with a half-written text:

```mosaic
service player {
  state episode: string? = none
  func play(name: string) { episode = name }
}
```

`mosaic build` says which way it is, and why: "The script exchanges pages, because `player.episode` would be lost." It loads *the same file* that the browser would load, and takes out of it

1. what `Router` shows,
2. the fixed views around `Router` that depend on `router.path`, such as the place that is marked in a list. They are marked in the HTML,
3. the head and the classes of `<html>` and `<body>`. Coming from the first page, `app.css` takes the place of the rules that stood in it,
4. the values of the live components.

So there is one form of a page and not a second one as JSON, and what is on a page never depends on the way that led to it.

**In order**

1. A click on a link runs `on click` as always. Then the page is loaded, if it isn't there. Until then nothing changes. After 300ms a thin line in `color.accent` runs along the upper edge, and screen readers say "Loading".
2. In one turn `router.history` gets the place, the old view is removed, with its `exit`, and the new nodes are adopted, with their `enter`. The address bar changes at the same time.
3. The scroll of the page goes to the top, to the part, or to the old place. The focus goes to the page's first heading, without a ring, and screen readers say the new title.

**`router.push`, `replace` and `back` are wishes, on every target.** They are carried out after the turn that calls them, one after another and before the next frame, as a link is. Only for a page that has to be loaded it takes longer. So `router.path` and what `Router` shows always change together, also when a page takes three seconds, and the marked place in a list never runs ahead. A handler that reads `router.path` right after `push` gets the old place. No program in the repository does that today.

**At the edges**

| | |
| --- | --- |
| Several clicks, one after another | The last one counts, and the others are given up |
| No connection | Nothing changes, and below stands "No connection" with the button "Try again". The browser would throw the state away |
| The server answers with something else than a page of this build | The browser goes there itself. That is a file, or the site was changed in the meantime |
| The page 404 | It is exchanged as every page, and shows `/*rest` |
| Back and forward | The same way, usually out of the browser's cache. The page is made anew, and its scroll is where it was |
| A route with a name | The script makes the view without loading anything |
| Another language | The browser loads it, because all texts, the direction and the script change |
| Shift, Control, the middle button, `download`, a file, another host | The browser does it |
| Pointer on a link for 65ms, a finger that touches it, the focus | The page is loaded early, but not if somebody saves data |

**Two pages that fade into each other** do so with `enter` and `exit`, if the script exchanges them. CSS can do it between two loaded pages too, but Firefox has [only a part of it](https://caniuse.com/cross-document-view-transitions). This waits.

**Why not like others.** Next.js and SvelteKit load data and code for the next page and make it in the browser, so each page exists in two forms. Turbo exchanges HTML as here, but people have to mark what stays. The compiler knows it.

## 10 Links are checked

After all pages are made, the build looks at every address on them, and in the Markdown files that routes write:

- An address with `/` leads to a page, a file, or a route with a name. That only `/*rest` fits isn't enough. Otherwise it is `link.broken`, with the address that is most like it.
- **So does every other address without a `:`**, such as `effects.md` or `../spec/types.md` in a text. In a program it leads nowhere. Links between the files of one folder are right by `at:` of [`markdown.files`](#3-contents), and `link:` of [`Markdown`](#11-markdown) is for the others.
- `#part` is the `id` of a view on that page (`link.part`), if the page has nothing that only the browser adds.
- An address of the site itself, written as a whole, is treated in the same way, with the short form as the fix.
- What a live component shows only after the start isn't in a file, so it isn't looked at.
- Other hosts aren't asked. A build doesn't depend on whether somebody else's server is awake.

The message shows where the address stands in the program or in the file. Each address is reported once, with the number of its pages. `mosaic check` finds what needs no pages: patterns, contents, addresses twice. `mosaic build` finds the rest. This can't be switched off: today's site has 93,000 links, and no site can do without a check.

## 11 Markdown

`Markdown` is a component in the module `markdown`, written in Mosaic, for every target. It is as good for the answer in a chat as for a page.

```mosaic
import std.markdown.{Block, Pictures}
import std.markdown

/// Shows Markdown: headings, texts, lists, tables, pictures, quotes and code in colors.
export component Markdown {
  property text: string
  /// Where a link leads. It gets the address as it stands in the text.
  property link: (string) -> string = to => to
  /// Gets each block and its usual view, and gives the one that is shown.
  property show: (Block, View) -> View = markdown.notes
  /// Which pictures are loaded. One that isn't is a link with its label.
  property pictures: Pictures = .all
  /// Of the paragraphs. Headings, tables and all else are as much larger or smaller as it is.
  property font: Font = font.body
  /// Of all words and links, for a ground with a color, such as a bubble of a chat.
  property color: Color? = none
}
```

| Function | |
| --- | --- |
| `markdown.files<T>(folder, at:)` | [Files](#3-contents) with their heads |
| `markdown.parse(text, pictures:)` | `List<Block>`, for a program that draws all of it itself |
| `markdown.parts(text)` | `List<Part>`: `id`, `title` and plain `text` from each heading to the next. The first one has no title and is what stands before the first heading |
| `markdown.summary(text)` | The first paragraph as plain text, at most 160 characters, and only whole words |
| `markdown.with_links(text, link:)` | The same text, with only the addresses of links and pictures changed. One that is shown itself, `<https://example.com>`, stays |
| `markdown.notes(block, usual)` | GitHub's five notes as a `Callout`, and all else as usual. A `show` of one's own ends with `case _ => markdown.notes(block, usual)` |

```mosaic
import std.style.{Align}

export enum Block {
  case heading(level: int, id: string, text: List<Piece>)
  case paragraph(text: List<Piece>)
  case list(items: List<Item>, first: int?)
  case quote(blocks: List<Block>)
  case code(language: string, text: string)
  case table(columns: List<Align>, head: List<List<Piece>>, rows: List<List<List<Piece>>>)
  case picture(picture: image, label: string)
  case line
  case tag(name: string, values: Map<string, string>, blocks: List<Block>)
}
/// `first` of a list is `none` if it has points and no numbers. `done` is for lists with boxes. `loose` says that empty lines
/// stand between the items, so they need more room.
export struct Item { blocks: List<Block>, done: bool? = none, loose: bool = false }
export struct Piece { text: string, bold: bool = false, italic: bool = false, code: bool = false, struck: bool = false, href: string? = none }
```

A `picture` from a file of the package knows its size, so nothing jumps.

**What it reads** is CommonMark with GitHub's tables, boxes, `~~`, addresses without brackets, and notes (`> [!NOTE]`, which is a `tag("note", …)`). Headings get the `id` that GitHub gives them, with `-1` for the second of the same name. The parser of the port [`glow`](../../examples/ports/glow) is the beginning, and the 652 examples of CommonMark are its test, except that HTML stays text. They aren't in the repository, because their license is another one: [`tools/commonmark.py`](../../tools/commonmark.py) loads them, compares them, and lists each difference with its reason. What isn't in the specification, or is decided here:

- **Pictures.** One alone in its paragraph is a `picture`, and several alone in one are several blocks. In a sentence, a heading, a cell or a link, a picture is its label. One that isn't loaded is a link with its label, or with its address if it has none.
- **Notes.** `values["title"]` is the kind, `Tip`, or what stands behind `[!TIP]` in the same line.
- **`www.example.com`** leads to `https:`, where GitHub says `http:`.
- **Entities** are the 252 names of HTML 4 and all numbers. HTML 5 has 2,000 more that nobody types, and they would be in the script of each page.
- **Limits.** Blocks are in each other up to 32 levels, where a list counts as two, and what is deeper is text. A row of a table with fewer cells than columns gets empty ones, up to 50,000 in a text. So the time grows with the length alone, and no text stops the program.
- **Parts** begin at the headings of the text itself, and not at those in a quote or a list.
- **The head of a file** isn't read by `parse`. The checker splits it off and reads it, for `markdown.files`. A comment in it is a mistake with its line, as is all of YAML that isn't in [section 3](#3-contents).

**How it looks** follows from the theme and from `font`: more room in front of a heading than behind it, close lists close, points and numbers in a margin of their own, and small texts in tables and notes. Links are underlined, because color alone doesn't tell them from the words around them. The columns of a table are as wide as a guess from their longest text says, since rows can't share widths yet, and a small table isn't pulled apart in a wide window. A word that is longer than its column breaks. A table or code that is too wide scrolls by itself. With `color`, boxes and lines have that color, too, only weaker. In a column a `Markdown` fills the width, and in a bubble of a chat it is only as wide as its words. All text can be selected.

**Components in the text.** `::name{a="1" b="two words"}` is a block of its own. `:::name{…}` until `:::` has blocks in it, and more colons go around fewer: a tag ends at a line with exactly as many as it began with, or with the text. Several tools for documentation read this form.

- `show` decides what it is. The usual view of a tag is what stands in it.
- If `show` gives the usual view of a tag back as it is, nobody knows this name. The checker warns with `markdown.unknown`, at its line in the file. While a program runs, what stands in the tag is shown, without the name.
- Values are texts. A component that needs a number reads it with `int.parse`.

**HTML in Markdown isn't HTML.** It is shown as the text that it is, and for files of the package there is the warning `markdown.html`. Links follow the [rule for addresses](additions.md#18-what-eight-more-programs-asked-for), so `javascript:` leads nowhere, and if `link` gives `""`, the words are no link. So the text of a stranger runs nothing, on any target. Its pictures are loaded from where it says, and that place learns that somebody reads it, and when. `pictures: .own` loads only those that come with the program: their address names no scheme and no host, also after what a browser leaves out or takes for a `/`. With [`site`](#5-where-the-site-is), those under its address are the program's own, too. `pictures: .off` loads none.

**While building**, all of it is computed, and the parser isn't in the script. If a live component shows Markdown, the parser is in the script. That may be some 10 kB, compressed: the source of the one in `glow` has 12.

**Why not MDX.** It puts programs into texts: a translator breaks them, no other tool can show the file, and nobody can take a text from a stranger. A tag has a name and values, and the program decides.

## 12 Code in colors

`Code(text, block: true, language: "mosaic")` has colors. Fenced code in Markdown uses it with the language that stands behind the fence.

- `code.parts(text, language) -> List<CodePart>` in the module `code` is what it uses: `text`, and a `kind` out of `word`, `name`, `type`, `text`, `number`, `comment`, `sign` and `plain`. Together the parts are the text, letter for letter. The time grows with the length alone.
- `code.language_name("js")` is "JavaScript". For `text` and `plain`, which name no language, it is empty.
- Languages: `mosaic`, `sh`, `toml`, `json`, `yaml`, `js`, `ts`, `swift`, `kotlin`, `c`, `rust`, `go`, `python`, `html`, `css`, `sql`, `diff`. Other names that stand behind fences lead to the same ones, such as `bash`, `py` and `tsx`. An unknown name shows the text without colors.
- Fixed values are `number` too: `.center`, `#ff8800`, and the options of a command. Variables of a shell are `type`. In a `diff`, lines that came are `text` and lines that went are `number`; `Code` shows them in `color.text_success` and `color.text_danger`, so they are green and red whatever the accent is.
- Rules for each language are a small table: words, how texts, numbers and comments begin and end. Mosaic's own are written there too, because a program that runs has no lexer. The port `glow` has such a table for many of them (`languages.mos`).
- The theme gets a group `code` with a color for each kind, for light and dark, at least 4.5:1 on `color.fill`. The accent gives its hue to words and names, and types, texts and numbers stand at fixed distances from it.
- `link: (string) -> string?` makes a name a link, as the site does with the names of components. It is asked for each `name` and `type`. The link keeps the color of its kind, and has a line below it under the pointer and with the focus.
- While building, the result is `<i class=k>` in the HTML, and no table is in the script. A program that colors while it runs has the table of its language if all its `Code` have the same constant one, and otherwise all of them. That is nine thousand letters before they are packed. Without a `language` there is none.
- A `Markdown` that is shown while the program runs has them only if one of its texts can have a language. Where all texts that it can get stand in the program, as those of `markdown.files` do, the optimizer knows it (`languages_of_code.rs`): it follows them through properties, constants and fields of structs, and takes everything else for any text.
- A block of code scrolls sideways, can have the focus then and only then, and has the label "Code in Swift", or "Code" without a language and with `text`.
- `import code` finds the module, and the theme has a group of the same name. What stands behind the point decides: `code.parts(…)` is the function, `code.word` the color.

This finds words and not meaning, which is enough for a page. A parser for each language would be a hundred times larger.

## 13 Languages

`languages = .paths` in `app` ([languages.md](languages.md)) makes every page once for each language: `/menu` in the program's own, `/de/menu` in German.

- **The program doesn't see the language in the address.** `router.path` is `/menu` in both, and `href: "/menu"` leads to the page in the language of the page on which it stands. `locale` says which one it is, and `<html lang dir>` follows it.
- **An address that begins with the tag of one of the languages is the page in that language**: `Text("العربية", href: "/ar/menu")`. `/en/menu` leads to `/menu`, if English is the program's own. In a native program such an address changes the language and then goes to `/menu`. So no route can begin with such a tag (`route.language`).
- `LanguagePicker()` is made of such links then, and needs no script. If the page doesn't exist in a language, its link leads to the first page there.
- **Contents**: `asset`, `asset.text`, `asset.bytes`, `asset.value` and `markdown.files` take the file with the language before the ending, if there is one: `menu.de.toml`, `posts/rice.de.md`. Without one they take the usual file. `asset.names` gives the usual names only. This holds only for languages that the program has.
- So a constant that reads a file has a value for each language, as constants with texts have it already. The list behind a `for` around routes can be a different one for each language, and then so are the pages.
- `markdown.files` for German has the same items as for English, unless a file exists only in German: `herbst.de.md` without `herbst.md` is a page of the German site alone.
- A text that isn't translated is shown in the program's own language, inside of `lang=en`. `mosaic languages de` lists files that are missing beside the texts.
- **In the head** are all languages of the page as `hreflang`, itself too, with the program's own as `x-default`. Each page is its own canonical address.
- **Nobody is sent anywhere by the language of the browser.** Somebody who follows a link to the English page gets it. This is what search engines ask for, too.
- A file that a program writes is there a second time only if it is different in this language: `/de/feed.xml`, but one `/CNAME`. `http.get("/search.json")` on a German page reads `/de/search.json`, if there is one.
- `404.html` exists once: hosts know only one. It is in the program's own language, and a script of two lines turns to `/de/404/` if the address begins with `/de/`.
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
| `locale` | That of the page, if there is a `site` | That of the person |

- `mosaic run --target web` makes only the page that is open, when somebody opens it, and each page anew when its contents or its code change. State stays, as with every change.
- `mosaic render Website --at /menu` and `mosaic try` take an address for apps. This is new, and small.
- With `fidelity = .exact`, a page has its head and the text of the fixed components in the elements for screen readers, and is painted by the script.

**What it costs where it isn't used.** A program without `site`, without `for` around routes and without `page(…)` is what it was, with two differences on the web: more of it is in the HTML, and its script gets smaller, because of fixed components. A native program gets 32 bytes in `mos_app`. `markdown`, `code`, `facts` and `feed` are only in programs that import them.

## 15 Inside

**Syntax tree.** `App::routes` becomes `Vec<AppRoute>`: `One { pattern, shows }` or `Each { pattern, list, routes }`. `ComponentMember::Page(Args)`. Both grammars in `editors/`, the formatter and `mosaic outline`, which shows `route "${post.address}" for post in posts`.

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

/// In a new module `page`: what the interpreter made of a page in one run, and what the generator writes.
pub struct Run { pub when: When, pub root: Made, pub facts: Vec<(PageFact, Shown)> }
/// For which windows. `None` if nobody asked.
pub struct When {
    pub width: Range<f64>, pub height: Range<f64>,
    pub dark: Option<bool>, pub reduced_motion: Option<bool>, pub high_contrast: Option<bool>, pub can_hover: Option<bool>,
}
/// An appearance of a block. `forms` has more than one item for a component that asks for its own width.
pub struct Made { pub comp: CompId, pub block: BlockId, pub key: Option<Const>, pub forms: Vec<(Range<f64>, Form)> }
/// The values that code gives to the views of the block, by their place in it, and the blocks in them.
pub struct Form { pub values: Vec<Shown>, pub inside: Vec<Vec<Made>> }
pub enum Shown {
    Is(Const),
    Line { base: f64, width: f64, height: f64, own: f64 },
    /// What it needs, and where that is asked.
    Unknown(Symbol, Span),
    /// With an empty storage.
    Guess(Box<Shown>),
}
```

**The interpreter with lines.** A `float` that isn't a number has 51 bits which nobody reads. In a run for a page, such a value is a line: the bits are its number in a table. All arithmetic on it gives a value that isn't a number either. So the fast ways stay as they are, and only a result that isn't a number is looked at once more: a sum of lines is a line, a comparison finds its border, and everything that isn't on this short list stops the piece of code as *unknown*. A piece of code is an argument, a condition or a `computed`, and stopping it is what a panic does already. Services that are unknown stop it too, with their name. What depends on the storage is found by the lists of what each piece reads, which the plan has (`Piece::deps`). About 20 instructions in `exec.rs` and the calls of library functions have to look. This wasn't tried.

**A new crate, `mosaic_site`**, with `mosaic_interp` and `mosaic_js` below it: goes through all places, runs each page until no border is left, puts the runs together, checks the links, and writes the map, feeds, heads and 404. One thread computes the constants, and gives copies to the others, which make the pages side by side. Pages are made anew in each build, and only files that have changed are written. There is no memory of single pages: it would be one more thing that can be wrong.

**`mosaic_js`** writes the HTML of a page from the runs, with the classes and elements that its plan has for each view (`code/view/plan.rs`), and says which components are live and which values they read. It writes the templates in the script with the same code, so both always fit.

**Places.** `mosaic_interp` turns the routes into a list, `Place { path, route, values }`, with `route.duplicate` and `route.address`. All targets take this list. `mosaic_abi::Address` gets the kind `Part` for `#part`, and one function for the form in the files, `Address::file(path, kind)`, which the generator and the check of links share.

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

and two functions: `int32_t mos_place_find(mos_str path)`, which gives the index in `places`, or -1, and `bool mos_zone_offset_in(mos_str zone, double at, double *offset)`. Routes with names are tried in generated code, as now. The number of the interface goes up by one. [typing.md](typing.md) and [cores.md](cores.md) raise it too, so whoever comes later takes the next one.

**Runtime for the web.** A new module `pages.js`: `resume(parts)` starts the live components of a page, `followPages(router, at)` exchanges pages, `leave(router)` lets the browser load them. Aim: 1,100 bytes with an exchange, 500 without, only in programs that need it.

**Library.** New modules `markdown`, `code`, `feed`, `facts`, `url` (`full`, `slug`, `join`, `parts`, besides `encode` from additions 19), and the component `Redirect`. `router` keeps a list of wishes and a `watch` that carries them out.

## 16 Proving

- A route gives its component constants, but a component is proved for all values of its types, as today. A spec that needs a limit for a title says so with a type, `title: string where count <= 80`, and `asset.content` checks the files against it.
- Sizes of windows are all sizes, as today. That a page has several forms changes nothing: the rules in the file show the same views as the program at each size.
- `page(…)` has no layout and no effect. Its arguments can't stop: the checks that every expression gets hold here too.
- The scroll of the page is a `Scroll` like any other, and a `pad` below 0 is like an `offset` that also makes wider.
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
| `route.language` | error | `/de/menu` is the page `/menu` in German, so no route can have this address | fix: `/menu` |
| `route.no_pages` | note, in the build | `/guide/*rest` has no pages in the site, because nobody has said which addresses it has | `for page in pages { route "/guide/${page.name}" => … }` |
| `asset.constant` | error | this path is only known when the program runs, and files are read when it is built | read all of them in a constant: `const photos: List<image> = asset.names("photos").map(name => asset("photos/$name"))` |
| `asset.type` | error | nothing says what this file is, because its ending isn't known here | fix: `let photo: image = asset("photos/$name")` |
| `asset.content` | error, in the file | `price` has to be a number, and this is a text | *label in the program:* read as a `List<Article>` here |
| `asset.content` | warning, in the file | `Post` has no field `pictur`, so nobody reads this | fix: `picture` |
| `asset.outside` | error | a package that others use can't read files outside of its folder | |
| `component.page` | error | a component can have only one `page(…)` | put them together |
| `window.set_title` | error | `window.set_title` is gone. A component says its title with `page(title: …)` | fix, if it stands alone in a `mount` or a `watch` |
| `storage.in_mount` | warning, with `site` | the file shows `lines` without what is in the storage, and it changes when the script is there | `state lines: List<Line> = storage.get("cart") ?? []`, and no `mount` |
| `page.no_title` | warning | the page `/menu` has no title, so its tab says "Zur Linde" like all others | `page(title: "…")` in `Menu` |
| `page.same_title` | warning | 12 pages have the title "Mugs", so nobody can tell them apart in a list. The first are `/a` and `/b` | |
| `page.no_description` | warning with `--strict` | the page `/menu` has no description, so a search engine picks some of its text | |
| `page.stops` | error | the page `/articles/mug-01` can't be made, because an index isn't in its list | |
| `page.cases` | warning | the page `/plan` has more than 64 forms for different windows. What asks for more of them is only there with the script | *label:* the last border is made here, for each item of `days` |
| `page.hidden` | warning | 34 kB of the page `/guide/state` are for windows of another size | *label at the `if`:* these views are in the page twice. Put them into one `Grid` whose `columns` change |
| `page.inner_scroll` | note, in the build | the text of `/docs` scrolls in a box inside of the window, because this `Column` has padding. Phones keep their address bar, and only one page can be printed | move the padding into the `Scroll`. *Or, by what is in the way:* `gap`: a `pad` of the bar does the same. `clip`, `transform`, `opacity`: put them on what is in the `Scroll` |
| `link.broken` | error | `/guide/efects` leads nowhere: the site has no such page. It is on 4 pages, the first is `/guide/state` | fix: `/guide/effects`. *For `effects.md`:* `markdown.files("guide", at: …)` makes addresses of such links |
| `link.part` | error | the page `/guide/state` has no part `#wach` | fix: `#watch` |
| `site.address` | error | `site` has to be a whole address, such as `"https://ana.example/"` | |
| `site.missing` | error | `url.full` needs to know where the site is | `site = "https://…/"` in `app` |
| `script.large` | warning | 214 kB of `articles` are in the script, because `Search` reads them while the program runs | write a file, `route "/articles.json" => json.encode(articles)`, and read it with `http.get("/articles.json")` when somebody needs it |
| `markdown.unknown` | warning, in the file | nothing shows the tag `forcast` | fix, if `show` has a similar one: `forecast` |
| `markdown.html` | warning, in the file | HTML in Markdown is shown as text | a tag, `::name{…}`, can be any component |

`route posts => …` without quotes says: "the address of a route is a text in quotes: `route "/${…}" => …`".

## 18 Tests

The ones that would find real mistakes, not all that are needed:

1. **The file says the same as the program.** Random programs with `window.width`, `self.width`, `dark` and themes in each other, in arguments, conditions, contexts and loops. For 20 sizes, light and dark: open the page in Chromium with scripts switched off, and compare boxes and texts with those of the interpreter at this size. All borders, and 1px on both sides of them, are among the sizes. This also finds every library function that takes a line for a number.
2. **Starting changes nothing.** The same programs with a script: no box moves when it starts, no node of a fixed component is touched (a `MutationObserver` sees all), and afterwards the same recording of clicks gives the same frames as in the interpreter. Once more with things in the storage: what was wrong in the file was never visible.
3. **Resizing over a border after the start**, with a live component in the `if`. Its state is gone after going there and back, as in the interpreter.
4. **Both ways to a page.** Each page loaded, and reached by exchange from three others, one of them the first page with its own rules: the same HTML, head, values and computed styles. Ten clicks within 100ms on a slow network end on the page of the last one. Back leads to the old place, also if a picture above it wasn't loaded yet. `router.can_go_back` is the same both ways. Something is put into the cart on one page, and after going back the number on the one before is right.
5. **Nothing twice, nothing for nothing.** The blog above has no script at all. For each other example, the files are searched for texts of fixed components: each stands in the HTML and not in a script.
6. **Who loads the page.** For each of the rules in section 9 a program that just fits it, and one that just doesn't. A state that is lost in one of the first is a mistake.
7. **The scroll of the page.** Random windows of bars, lists at the side and scrolls in `Row`s and `Column`s, scrolled to 5 places, against the boxes of the interpreter. On iOS, the address bar goes away.
8. **A component that its caller changes**, on one page only: it looks the same on every page and after every way there.
9. **Contents of strangers.** `</script>`, `"`, `&`, `]]>`, right-to-left marks and `javascript:` in titles, heads, tags, addresses and feeds. A page with `Content-Security-Policy: script-src 'self'` and the hashes of its own inline scripts runs.
10. **Markdown**: the 652 examples of CommonMark, those of GitHub for tables, and 1 MB of random bytes that must not stop it. Time grows with the length of the text: `[[[[…`, `****…` and nested quotes are the classic traps.
11. **Addresses**: random texts in holes. Either a message, or a file that a simple server finds under each link that leads to it, also below a folder, with spaces and `%` in it, and on a system that doesn't tell upper from lower case. Pages, files and routes with names that fit the same address.
12. **A site in English and Arabic** where files are missing on both sides, with links by hand from one language to the other.
13. **1,000 articles**: time of the first build and of one after changing one article, memory, and the size of the script of one page.
14. **Mosaic's own site**: all 648 old addresses exist or lead on, all links, axe, HTML checker, Lighthouse 100 in four categories, the sizes of section 8. These checks exist (`site/test`), and stay.

For people who write sites, contents are constants, so an ordinary test sees all of them: `test "every post has a picture" { for post in posts { expect post.head.picture != none } }`.

## 19 What takes the place of today's generator

| Today, in `site/` | Here |
| --- | --- |
| `lib/content.mjs`, `llms.txt`, `search.json`, pages for agents | `markdown.files`, and routes |
| `lib/markdown.mjs`, `lib/highlight.mjs` | `markdown`, `code` |
| `lib/layout.mjs`, `check.mjs`: head, map, 404, relative links, links between files | `page(…)`, `site`, `at:`, `link:` and the build |
| `script.js`: 203 lines for search, colors, copying, the current part | The program, and the compiler finds what needs a script |
| `lib/render.mjs`: two forms of pictures for light and dark | `Image(if dark { … } else { … })` |
| Data out of `mosaic docs`, `explain`, `help` | Three lines in the workflow write files first |
| `lib/specification.mjs`: chapters from Typst, 21 of them with formulas as MathML | **Not covered.** Mosaic can't show formulas inside of a sentence yet ([additions 19](additions.md#19-what-the-web-site-and-a-second-look-at-the-library-asked-for), later) |

So 627 of the 648 pages can come out of the program. The other 21 need formulas. Until then, what makes them today goes on making them, frame and all, and one line copies them into the site. A file `/spec/types/index.html` answers for the address `/spec/types` too, so links to it are checked:

```mosaic
app Website {
  for name in asset.names("chapters") { route "/spec/$name" => asset.bytes("chapters/$name") }
}
```

Old addresses like `/guide/state` lead on to `/guide/state/` by themselves on GitHub Pages.

## 20 What waits

- **Smaller copies of photos**, `srcset`, and newer formats. `mosaic_image` needs a good encoder first. A shop with 1,000 photos wants this soon, so it is the first of these.
- **Pages that a server makes for each request.** Nothing here has to change for them: a route with a name would be made by the same code that makes pages, with the values of its names, and `http`, `clock` and a cookie would be known instead of unknown. What is missing is a server, and an answer to who may read what. Until then these routes work in the browser, and `404.html` starts them. Search engines see the status 404 there, so nothing that should be found belongs behind a name.
- **Pictures of their own for each page**, painted while building: `picture: Card(post)`. It needs the painter in the build, and nothing else.
- **Code that is loaded when somebody needs it**, such as the search when it is opened. It comes first if the script of Mosaic's own site is above 16 kB.
- **Drawings that grow with their place** as `<svg>`: today only those of a known size are.
- **Feeds with sounds** for podcasts. A route with `feed.escape` can write them by hand.
- **Addresses in the language of a page**, `/de/karte`, and a name for the region of the visitor.
- **Transitions between loaded pages** in CSS, until Firefox has them, a change of the `storage` in another tab, and a search in the library.

**Left out on purpose**

- *Marks for islands* and settings such as `client:visible`: the compiler knows it.
- *Routes from names of files*: `app` shows them.
- *A layout for each folder of pages*: components do that.
- *HTML in Markdown*, and MDX.
- *A canonical address by hand*: two pages with the same content are one page and a `Redirect`.
- *Redirects by the language of the browser.*
- *A folder with a special name* for files that are copied.
- *A sign in the program that a page is being loaded*: the thin line is enough until a program needs more.

## 21 In which order

Each step leaves everything working. Small is under 500 lines with tests, medium up to 1,500, large more. Steps 1 to 4 and 7 are built, and a part of steps 5 and 8. The rest of step 5, and step 6, [wait](#what-waits-of-steps-5-and-6). Where [section 23](#23-what-is-built-and-what-is-different) says something else than the table, it counts.

| Step | What | Crates and folders | Size | Needs |
| --- | --- | --- | --- | --- |
| 1 | Built: **Contents**: `asset.text`, `names`, `bytes`, `value`, computed paths, `[assets]`, `image` as JSON, constants without a limit in the interpreter. **Measure**: 3 MB of Markdown through the parser of `glow` | `mosaic_check`, `mosaic_package`, `mosaic_interp`, `mosaic_ir` (`evaluate.rs`), `std/core` | medium | |
| 2 | Built: **Routes**: `for` around them, files, `Redirect`, `site`, places in all targets, `http.get("/…")` | `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_abi`, `mosaic_c`, `mosaic_rt`, `mosaic_js`, `mosaic_tools`, `std`, `editors` | medium | 1 |
| 3 | Built: **`page(…)`**, and `window.set_title` goes | `mosaic_syntax`, `mosaic_check`, `mosaic_ir`, `mosaic_interp`, `mosaic_js`, `mosaic_c`, six examples | small | |
| 4 | Built: **Wishes of the router** | `std/core/services.mos`, tests | small | |
| 5 | Built in part: **Scroll of the page**: which one it is, the places when going back, `#part`. The scroll of the document in CSS and the bars that stay with it wait | `mosaic_ir` (which one), `mosaic_js` (`css`), `mosaic_interp`, `mosaic_rt`, `docs/design/css-mapping.md`, `tests/css` | medium | |
| 6 | Waits: **The library without `layout`** in `Bar`, `Disclosure` and lists, `pad` below 0 | `mosaic_layout`, `mosaic_js` (`css`), `mosaic_solver`, `std/ui` | small | |
| 7 | Built: **`markdown`, `code`, `feed`, `facts`, `url`** | `std`, `mosaic_shell` and `mosaic_js` for zones | medium | 1, tables in texts |
| 8 | Built in part: **Pages**: a run with everything unknown that depends on the window, the HTML of it, head, 404, map, check of links. A page without anything live has no script, and any other has the whole one and starts anew, as today | `mosaic_site` (new), `mosaic_interp` (`Made`, unknown), `mosaic_js` (HTML of a page), `mosaic_cli`, `mosaic_tools` | large | 2, 3, 5 |
| 9 | **All forms of a page**: lines, borders, putting together, the switch for `dark`, container queries | `mosaic_interp` (`exec.rs`), `mosaic_site`, `mosaic_js` (`css`) | large | 8 |
| 10 | **Fixed and live**: values in the page, starting from them, what waits for the script, `<details>`, `draw` as `<svg>` | `mosaic_js` with its runtime, `mosaic_site` | large | 8 |
| 11 | **From page to page**: the question, speculation rules, `history` of the browser, exchange | `mosaic_js` with `pages.js`, `mosaic_site` | medium | 4, 10 |
| 12 | **Languages** by address, contents by language | `mosaic_interp`, `mosaic_locale`, `mosaic_site`, `mosaic_package` | medium | 8, `languages` |
| 13 | **The site of Mosaic** out of `site/src`, compared with today's, then `site/lib` goes. `mosaic new --template site` makes the blog above | `site`, `mosaic_tools`, `.github` | medium | all |

- **Side by side**: 1, 3, 4, 5 and 6 need nothing. After 1 come 2 and 7. After 8 come 9, 10 and 12. They meet in one place, where `mosaic_site` puts the runs together, so step 8 begins with the types of [section 15](#15-inside).
- **What works after it**: after 2, 3 and 7 every program above runs natively and with `mosaic run`. After 8 the blog is complete, without a script. After 9 every page is right at every size. After 10 and 11 the scripts are small, and after 12 there is the restaurant in two languages.
- **Markdown is fast enough**: the 3 MB take 3 seconds, and 10 were the limit ([section 3](#3-contents)). So `markdown.parse` and `code.parts` need no second body in Rust.
- **Before step 10**, the search is written by hand for the runtime of today, to know what 16 kB hold.
- 3, 4, 5 and 6 are worth it alone: they make programs better that aren't a site.

## 22 Decisions to look at

Each is decided as written above.

1. **`for` around `route`** ([1](#1-pages)). *Recommended*: everybody knows the word, and it can't disagree with the data. The other way would be a list in the pattern, `route "/blog/:post in posts"`, a second kind of loop.
2. **A route that gives a text is a file** ([2](#2-files-that-a-program-writes)). *Recommended*: one rule for feeds, indexes, agents and whatever a host wants. But a component and a text after `=>` do quite different things.
3. **The word `page(…)`, and `window.set_title` goes** ([4](#4-what-a-page-says-about-itself)). *Recommended* now, while six programs in the repository use the old one. `head(…)` is what the web says, but a window has no head.
4. **Addresses of pages end with `/`** in the files ([5](#5-where-the-site-is)). *Recommended*, because it works on every server. The addresses of Mosaic's own site change from `/guide/state` to `/guide/state/`.
5. **All forms of a page are in the file, made by several runs of the interpreter** ([6](#6-what-is-in-the-html)). *Recommended*: nobody writes breakpoints twice, and only one thing knows what a program means. It is the largest part of the work. What isn't certain is the time: 648 pages need some 4,000 runs.
6. **`locale` is the language of the page and not of the person**, in programs with `site` ([6](#what-isnt-known)). *Recommended.* Otherwise no date and no price could be in a file. An American who reads the English page of a British shop sees British dates.
7. **`router.push` is a wish**, carried out after the turn, on every target ([9](#9-from-page-to-page)). *Recommended.* It changes a function that exists. Otherwise `router.path` is ahead of what one sees, for as long as the network takes.
8. **The scroll of the page is found and not said** ([7](#7-the-scroll-of-the-page)). *Recommended*, because today's programs become right by it, those with `SidebarLayout` too. The price is a rule with conditions, and a note that says which one is missing. The other way is a word, `Scroll(page: true)`, that everybody would have to know.
9. **The browser loads pages where nothing gets lost** ([9](#9-from-page-to-page)), so a small site has no script at all. *Recommended.* Whoever adds a state around `Router` can change how the site moves. The build says which of the two it is, and why.
10. **`::name{…}` and `show:` for components in Markdown** ([11](#11-markdown)). *Recommended.* Read the handbook above aloud, and see whether `show` says it.
11. **`menu.de.toml` and `/de/menu`** ([13](#13-languages)). *Recommended*: the text of another language stands beside the first one, where somebody sees it who changes one of them. One rule for addresses is enough for the picker, for a link by hand and for native programs.
12. **A build runs no commands and asks no network** ([3](#3-contents)). *Recommended.* Shops with their articles behind an address need a line before the build.
13. **Formulas** ([19](#19-what-takes-the-place-of-todays-generator)). The goal "no other generator" isn't reached for 21 pages. *Recommended*: a design for formulas as the next one after this, and Typst for these pages until then.
14. **At most 16 kB of script** for Mosaic's own site ([8](#8-what-needs-a-script)). *Recommended* as the aim. If the count by hand says that it can't be held, code that is loaded when somebody needs it comes before step 13.

## 23 What is built, and what is different

**Folders of texts**, `markdown.files` of [section 3](#3-contents). What a head can have, and what becomes of links and pictures, stands in [the language](language.md). Decided on the way:

- **The checker reads the heads**, as it reads a file for `asset.value`: with the same rules for types, defaults and names, and with each mistake at its place. It makes a constant with the path, the name, the head and the text of each file. A function in `markdown.mos` makes titles, addresses and links out of that, so they are the same on every target.
- **Pictures** have the address that `image.url` shows on the target, without a part of a hash: `asset` has none yet either. A picture that isn't there is a warning and no error, because the text can be read without it.
- **What a folder has to have**: one without a file that ends with `.md` is an empty list and a warning, for a blog that has no post yet.
- **A name without a value**, `tags:`, is as good as no name, so the default counts. YAML would say `null`.
- **`title` can always be there**, also if `T` has no such field. If `T` has one, both get it.
- **`asset.value` with a computed path** works, too. What is in one file can say which other one is read.
- The empty lines at the start of `text` are left out.
- **A large folder costs little.** The checker cuts each text at places where Markdown can't hang together: a line that isn't indented, behind an empty one. `markdown.mos` reads only the parts that have a link or a picture whose address changes. Where the checker isn't sure, because an address has a name (`[a]: b.md`) or a program stands in a quote, the text is read as a whole. A test compares both ways with 600 random texts.
- **The list is data in the program** afterwards, on every target. Only a picture in a head is still a call. The limit of 50,000 parts doesn't count for what is no larger than the texts that it is made of. A title in a rare script, such as Georgian, is the exception: the case of its letters depends on the version of Unicode, so the program makes the list when it needs it for the first time.

Measured like the table in [section 3](#3-contents), for checker and optimizer together:

| 235 files with 3.0 MB | Seconds | Memory |
| --- | --- | --- |
| No links between them, 1,152 to the web | 0.5 | 82 MB |
| 1,092 links from one file to another | 3.7 | 84 MB |

The links take about 3 million of the 10 million steps. A folder with four times as many of them is computed when the program needs it for the first time. Without the parts, both took more than 9 seconds, and the work was thrown away: 10 million steps weren't enough.

Of the [five programs](#five-programs) at the top, the lists of files work as they are written there. `for` around `route` and `site` came after them, and `feed` and `facts` last, see below.

**Routes**, step 2. The names stand in [chapter 20 of the specification](../../spec/src/chapters/20-apps.typ). Decided on the way:

- **Nothing is evaluated twice.** The code of all `for`s and addresses is one piece of constant code. It gives lists: the values in the addresses, the items, and what is in the files. A page gets the number of its item, and takes the item out of the list. So there is one component for each written route, however many items there are, and not one for each page as [section 15](#15-inside) had it.
- **Signs in a value mean themselves.** `route "/$name"` with the name `:a` is the address `/:a`, and no pattern.
- **View or file** is decided by what is written: the call of a component is a view, and everything else is a file.
- **`http.get` looks for files of the program first**, also in tests. Only a build for the web leaves them out of the script, because the server has them.
- **`route.constant`, `route.duplicate`, `route.address`, `route.kind`, `route.file_name`, `route.circle`, `site.address` and `site.missing`** are the messages. A circle is only found between routes that are written out, and not in a `for`.

`route.language` waits for step 12. `router.push("/feed.xml")` shows what `Router` has for this place, and doesn't open the file: only a link in a browser does.

**Pages**, step 3 and a part of step 8. Decided on the way:

- **No crate `mosaic_site` and no run in the interpreter.** The pages come from the finished script, as the first screen did before ([web.md](web.md#the-first-screen)). `mosaic_js/src/site` writes what is around them. All forms of a page for all windows (step 9) would still need what sections 6 and 15 describe.
- **A fact that depends on the visitor isn't in the file.** So is one that needs the time. `description` and `listed` have a second chance: if they are written out in the component of the route, they count without running anything.
- **Structured data** gets `@context`, the title, the description, the picture and the address where the program doesn't say them itself. A list of several things stays as it is.
- **Open Graph** needs `site`, because its addresses are whole. Without it a page has its title, description, `listed`, `also` and `about`.
- **`404.html` with the view of `/*rest`** only if that shows the same at two places that nobody has, and if no route has a name. A server gives this file for `/books/17` too, so with `/books/:id` it is the program without a first screen. An app without `/*rest` has a page with "404" and its title as a link to `/`.
- **`/*rest` needs no script** any longer. Before, a site with a page for lost visitors had one on all pages.
- **The path in `site` is where the pages are**, unless `--base` says something else.
- **One code for links**, `link.broken`. `link.part` would say the same with another word. `mosaic check` warns about addresses that are written out, so that a program runs while some of its pages aren't there yet. The build looks at the pages, and there it is an error.
- **A program whose only route is `/*rest`** decides itself what is at each place, so its links aren't looked at.
- **`Redirect` is a page without a script** only if the route shows nothing else. A component that does something and then calls `router.replace` keeps the script. Its page says `noindex`, and has the address and the title of where it leads.

What waits: links in the Markdown files that routes write, links between places without the `/` at the end that their files have, sizes of pictures for Open Graph, the two messages about titles and descriptions, `--site` and a map and `404.html` in `mosaic run`.

**`feed`, `facts` and `url`**, step 7. Decided on the way:

- **`feed.write`** makes an Atom feed. Next to `title` and the entries it takes `about`, `author`, and the `address` of the page that the feed belongs to. An `Entry` has a `Date`, because that is what the head of a file has. Without `site`, `mosaic check` says `site.missing`, as for a picture.
- **A feed without entries** has a date in 1970. The time of the build would make another file each time.
- **`facts`** has `article`, `product`, `restaurant`, `shop`, `event` and `questions`. An `event` begins at an `Instant`, because its place says which clock counts.
- **`facts.is_open(hours, zone:)`** needs the clock of the place, and not that of the visitor. A browser has the zones, and the runtimes read them from the system. There is no list of zones in the program.
- **`zone.unknown` is a warning** and no error: new names are added to the list of zones from time to time. It only looks at names that are written out. With a zone that the system doesn't know, nothing is open.
- **`url.join(from, link)`** says where a link on a page leads. What the design called `url.parts` is `Url.parse`.

- **`markdown.unknown` is a warning of the checker**, and no error of a page. Whether a function shows a tag can't be asked, because views can't be compared. So the checker looks whether the name stands anywhere in the code. It finds a tag with a mistake in its name, and never complains about one that a table of components knows.
- **`markdown.html`** is said once for each file, and only for names that HTML has.

In the playground no zone is known.
- **Days and times are known while building**: `Date.iso`, `Date.parse` and the same of `Time` and `Instant`. Without them no feed could be a file.

### The places of the page

Built of [section 7](#7-the-scroll-of-the-page) is what holds on every target: a new page begins at its top or at the part that its address names, going back and forward lead to where the page was, and `#part` alone is an address in this page.

- **`router` knows the places.** `router.position` is a `ScrollPosition` ([additions 9](additions.md#9-scrolling-to-a-place)), and `router.scrolled(…)` remembers it. All of it is Mosaic in `std/core/services.mos`, so every target has it.
- **Which `Scroll` it is** is said by the code and not by the size: the one in whose block `Router()` is written. The checker takes `PageScroll` of the library for it. `SidebarLayout` has one. A component that gets the page as its `children` writes `PageScroll` itself.
- A `Scroll` with a `position`, `stick_to_end` or `axis` is left alone.
- **An old place waits** for what the page loads again, until somebody scrolls.
- **Another query in place of the last one** (`router.replace("?q=tea")`) leaves the page where it is, as a search needs it.
- **The first page of a build doesn't jump**: if the browser has already scrolled to the part, or somebody has, before the script runs, that stays.
- **`link.broken`** also looks at `#part` alone, on the pages of a build.
- Loading a page again in the browser begins at its top: the places are only in memory.

### What waits of steps 5 and 6

**The scroll of the document**, step 5. On the web, the page still scrolls in an element, so a phone doesn't hide its address bar and printing gives one page. This part is larger than the table says:

- The browser would scroll the document to an old place in a page that the script hasn't shown yet. So the script has to do it with `history.scrollRestoration = "manual"`, and pages without one leave it to the browser.
- The runtime for the web finds what scrolls by the classes `Sy` and `Sx`: for keys, for `on scroll`, `stick_to_end`, lazy columns, and to keep the place while developing. Each of them has to know the document too.
- A component has one set of classes, wherever it is used. A `SidebarLayout` that is the window in one place and a part of a page in another can't have the scroll of the page.

**`Bar` as a `Flow`**, step 6. It works for buttons, and not for what fills. Tried in a window of 600px, with the title "Tea" and `Spacer(); Text("middle"); Spacer(); Button("Save")` at the end:

| | "middle" begins at | A long title beside two buttons |
| --- | --- | --- |
| `Bar` today | 260px | 408px wide, then "…" |
| `Flow`, the words fill | 382px | 408px wide, then "…" |
| `Flow`, nothing fills | | the buttons go below |

A `Flow` breaks a line by the natural widths of its children, or by the least width of one that fills. The words of a `Bar` should get less than their natural width before the line breaks, so they have to fill. Then they share the room with the `Spacer`s or the field at the end, half and half. `PageHead` has nothing at its end that fills. The ways out are a `Bar` that never breaks its line, which is a `Row`, or one without a field and without a middle, or a view that fills only up to its natural width, which the language can't say yet.

**`pad` below 0**, step 6. It isn't small, because the sign alone can't decide: a `pad` that is computed and gets below 0 still has to count as 0, on every target. So the checker has to pass on that a `-` was written, for example with a property of its own for each side, and `pad_x: space.sm` in a `when` has to take that back again. This concerns the list of properties, the checker, the layout and its model in the specification, the proofs, the scene, the CSS, and the header for C. In CSS a negative margin on the children isn't enough, because children that fill have `width: 100%`. The view needs a second element, as a `Grid` with limits has one: the inner one holds the children and has the negative margin.
