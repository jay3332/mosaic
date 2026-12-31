# What would change the meaning of programs after 0.1.0

Status: built, waits for a run
Updated: 2026-12-31 00:46 UTC
Paths: crates/mosaic_package, crates/mosaic_check, crates/mosaic_tools, crates/mosaic_js, crates/mosaic_rt, spec, docs

Designed or decided, not built, and later it would break or silently change a program that is right in 0.1.0. Left out: `on key` around a field (`field-first`) and themes that lie on each other (`theme-piles`).

Read on `batch-2` (3889d4cea), and compared with its code. The programs were tried with an earlier command (17b856c1d, in the interpreter): all of them are accepted there. Sizes are estimates from the code, and nothing was built. *Small*: up to a day. *Middle*: several crates. *Large*: every target and the examples.

| | What changes | Silent | Decided for 0.1.0 |
| --- | --- | --- | --- |
| [1](#1-a-package-without-edition) | A package without `edition` gets the rules of the newest one | yes | **Built:** it has `2027`, for good |
| [2](#2-a-press-on-an-empty-part) | A press on the empty part of a `Column` goes to what lies below | yes | notes |
| [3](#3-c-in-a-package-has-to-be-allowed) | A dependency with foreign code needs `foreign = true` | no | **Built** as a warning, and notes |
| [4](#4-mosaic-build-proves) | `mosaic build` proves, and fails | no | notes |
| [5](#5-dates-on-a-site) | With `site`, dates are those of the page and not of the visitor | yes | **Built** for programs in one language |
| [6](#6-blur-of-a-field-that-goes-away) | A field that is removed hears `blur` | yes | dropped, and chapter 13 says so |
| [7](#7-save_as-takes-a-body) | `files.save_as(name, data: Bytes)` takes `body: Body` | no | dropped: the new function is `save_copy` |
| [8](#8-one-name-for-two-shared-views) | Of two views with one `shared` name, the older one can't be seen or used | yes | chapter 9 says that it isn't settled |
| [9](#9-dark_theme-goes) | `dark_theme` and `terminal_dark_theme` go | no | with `theme-piles` |
| [10](#10-repeats-and-with_parent-go) | `repeats` and `with_parent` of a `Transition` go | no | notes |
| [11](#11-enums-of-the-library-get-cases) | Enums of the library get cases | no | notes |
| [12](#12-types-of-the-library-get-members) | Types of the library get members | no | notes |
| [13](#13-storage-on-pages) | The keys of `storage` on pages get a prefix | loses data | **Built:** they belong to the `id` of the app |

## For the notes of 0.1.0

What a later version may change:

- **Presses on empty parts.** Today, a view keeps a press from what lies below it, also where it paints nothing. Later, a press on an empty part of a `Column` may go to the view below. Don't use an empty view as a shield: give it a background or a handler.
- **C in packages.** If a package that you depend on calls C or another language, `mosaic check` and `mosaic build` warn (`package.foreign`), until its line in `mosaic.toml` has `foreign = true`. Later, this will be an error. Look into the package before you write it.
- **Proofs.** `mosaic build` doesn't prove the `spec`s of a program. Run `mosaic prove` yourself, also before a release. A later `mosaic build` may prove them, and fail where one is wrong or can't be decided.
- **Motions that repeat.** `repeats` and `with_parent` of a `Transition` may get other names. There will be a message that says what to write.
- **New cases in the library.** Enums of the library, such as the answers to a message, can get more cases. A `match` that lists all of them then asks for the new one. In a package for others, end it with `case _`.
- **New functions in the library.** `string`, `List` and other types get more functions. If your `extend` has one with the same name, it becomes an error, and yours needs another name.
- **Dates of a site in several languages.** In a program with `site` and one language, everybody sees the dates of that language. With several, dates still follow the region of the visitor. Later, they may be those of the page there, too.

## 1 A package without edition

```toml
name = "charts"
version = "1.0.0"
```

"A package without it has the newest ones" (`language.md`, *Package file*; chapter 7, table of `mosaic.toml`; `Manifest::default` in `mosaic_package/src/manifest.rs`). With a second edition, each package that says nothing changes its rules when Mosaic is updated, also one of somebody else that nobody touches. That is what the key is there to prevent. `mosaic check` says nothing about it today.

**Built:** without the key it is `"2027"`, for good. `mosaic new` writes the key, and `mosaic check` says nothing if it isn't there. A later year is the error "edition `2028` needs a newer `mosaic`", with the version of this one and what it knows. Anything else is "there is no edition …", as before.

## 2 A press on an empty part

```mosaic
Box(width: 200px, height: 200px) {
  Box(width: .fill, height: .fill, role: .button, label: "map", on click => n += 1) { }
  Column(width: .fill, height: .fill) { Spacer(); Text("panel $n") }
}
```

A press at 20px, 20px does nothing today, and would add 1. `additions.md` 20 (146) and decision 10 there: what paints nothing and hears nothing isn't hit. Chapter 13 says the opposite: "It doesn't matter whether it has a handler or paints anything". The other way round is worse: a program that relies on an empty view to keep presses away would let them through, without a word.

**To build it, middle:** `hit_from` in `mosaic_scene/src/input/hit.rs` for windows and terminals, `pointer-events` in the styles of pages, chapter 13. `hit: .children` and `hit: .all` only add, and can come later.

## 3 C in a package has to be allowed

```toml
[dependencies]
clib = { path = "../clib" }
```

`clib` has `extern c "unistd.h" { … }`, and `mosaic check` of the program that uses it says "no problems". `low-level.md` 5 and 9 (point 9: "Asking for it later breaks every package that has C") and `proposal.md`, decision 4, approved: `clib = { …, foreign = true }`. Today `foreign` is an unknown key, so nobody can write it beforehand either.

**Built, the least of it:** the key is read, and `package.foreign` warns at a dependency of the program that has an `extern` block or a `platform` view, or needs a package with one, and isn't allowed. The fix that adds the key is a guess and not certain, so plain `mosaic fix` leaves it: a person decides this. `mosaic add` asks nothing today, so it adds the package without the key, and the warning does the rest. `mosaic build` shows no warnings when it succeeds, so it has a line of its own for this one, and `warnings` in its JSON. When `mosaic add` puts another package under the same name, the permission goes. The error is for a later version.

## 4 `mosaic build` proves

```mosaic
app S { window Main { App() } }
component App { spec { assert self.width > 9000px } Text("a") }
```

`mosaic prove` refutes this, and `mosaic build` makes the page without a word. `language.md`, *Specs*, and the first table of `proving.md` say that `unknown` fails the build. `attack-18-20.md`, question 2, proposes: `mosaic build` proves unless it is `--develop`, and each command that leaves the proofs out says so. A `budget` is the same: only its form is checked, and `mosaic prove` doesn't mention it.

**To say so, small:** one line of `mosaic build` for a program with a `spec` ("not proved here: `mosaic prove`"), and the same in the notes. To prove in each build now would hold up programs whose statements are `unknown`.

## 5 Dates on a site

```mosaic
app Shop { site = "https://shop.example"; window Main { Text(Date(2026, 11, 2).text()) } }
```

Each visitor sees the order of their own region, by `navigator.languages` (`localeHere` in `mosaic_js/runtime/src/locale.js`). `websites.md` 6 and decision 6: in a program with `site`, `locale` is the language of the page with its region, the same for everybody.

**Built** for programs with `site` and one language: `locale` on a page is this language. The generator writes it as a constant where `locale` is read, so a page that doesn't read it can't change. The date is in the HTML for everybody. With several languages it needs addresses by language, step 12 there, which is large.

## 6 `blur` of a field that goes away

```mosaic
if editing {
  TextField(label: "Name", value: bind name, on blur => saved = name,
    on key(k) if k.is(.escape) => editing = false)
}
```

Escape leaves without saving today, and would save: `additions.md` 20 (169) wants `blur` before a view with the focus is removed. Chapter 13 has decided the rest of that question since (`focus.is_typing`).

**Dropped.** Today's rule is the safer one here. Chapter 13 says "a view that is removed gets no `blur`", and `additions.md` says why.

## 7 `save_as` takes a `Body`

```mosaic
Button(on click => { await files.save_as(name: "a.csv", data: "a;b".to_bytes()) }) { "Save" }
```

`cores.md` 9 has `save_as(name, body: Body)`, and step 8 of its table lists it as left. Every call breaks, and so does each `service … for files` that has the function.

**Dropped:** `save_as` stays as it is. What saves a copy of a large file is `save_copy` in `cores.md`, not built. It only adds.

## 8 One name for two `shared` views

```mosaic
Column {
  Box(width: 100px, height: 40px, shared: "card") { Button(on click => n += 1) { "$n" } }
  if open { Layer { Box(width: 300px, height: 300px, shared: "card") { Text("page") } } }
}
```

Both can be seen today, and the button can be used from code and by keyboard. `motion.md` 7, rule 2, and decision 5: while the newer one is there, the older one isn't painted and is `inert`. Chapter 9 only says what happens when one goes in the frame in which the other comes.

**Left.** Chapter 9 says that it isn't settled what is painted of the older one, and whether it can be used. Nothing in the code changes.

## 9 `dark_theme` goes

```mosaic
app A { theme = Day; dark_theme = Night; window Main { App() } }
```

`themes.md` 4 and decision 2: an app has one theme, with `when dark { … }` in it, and `terminal_dark_theme` goes too. `when` in a theme is a syntax error today, so there is nothing else to write yet.

**Leave, and say so.** It is step 3 of `themes.md`, the same step as the piles, with `when` in step 4a. If `theme-piles` gets into 0.1.0, it should keep both settings. Later they can go on working with a warning and a fix.

## 10 `repeats` and `with_parent` go

```mosaic
Box(width: 8px, height: 8px, background: color.accent,
  enter: Transition(opacity: 15%, repeats: .back_and_forth, with_parent: true))
```

`motion.md` 2 and 3, steps 3a and 4: `loop: Loop(…)` and `runs: .with_parent` take their places, and `repeats` becomes the error `motion.repeats`. They stand 14 times in the examples and the library.

**Leave, and say so.** Without `loop`, a program can't be without `repeats`. The fix can be made by `mosaic fix`. A warning in place of the error would be kinder to packages.

## 11 Enums of the library get cases

```mosaic
match await notifications.ask("Tea?", buttons: ["Yes"]) {
  case button(_) => "yes", case opened => "seen", case closed | refused => "no"
}
```

`asks-the-system.md` plans `MessageAnswer.reply(text)` and says that such a `match` then needs the case. `cores.md` 10 plans `Body.file(path)`. `DropItem.picture` was the last one that did this. A program gets a clear error with a fix. A package of somebody else doesn't build until its author acts.

**Leave, and say so:** "Enums of the library can get cases. In a package, write `case _`." An edition can't help here, because the library is the same for all packages.

## 12 Types of the library get members

```mosaic
extend string { func sort_key() -> string = lower() }
```

`languages.md` 6 plans `sort_key()` for texts. From then on this is `extend.clash`, as `trim` is today. The same happens with every function that `List` or `string` gets.

**Leave, and say so.** The other way is that an extension wins in its own package, with a warning. It is middle, and not designed.

## 13 Storage on pages

Nobody had designed this one. A browser has one storage for all pages of a site, and `storage` used the plain keys. Two programs at one address, such as two projects under one `github.io` name, shared `"items"`.

**Built:** what a program keeps belongs to the `id` of its app, the same one that names the folder of a native program. Without an `id` it is `app.` and the name of the package, and for a single file the name of the file. A part for other pages without an `app` takes the name of its package.

| In the browser | Before | Now |
| --- | --- | --- |
| `localStorage`, on pages and with WebAssembly | `items` | `app.shelf:items` |
| Private files | at the root | in the folder `app.shelf` |
| `BroadcastChannel` and the lock for files | `files`, `new files` | `app.shelf:files`, `app.shelf:new files` |
| `sessionStorage`, for what opened an installed page | `mosaic launch` | `app.shelf:launch` |
| `sessionStorage` of `mosaic run`, for one page load | `mosaic.state` | the same: a development server has one program |

There is no `IndexedDB` and no `caches` in the runtime. Nothing is carried over from the old names. Chapter 20, the guide and `language.md` say that another `id` is another storage.

## Looked at, and not in the list

- **Built since, though some text still says otherwise:** `int / int` as an error, `load` and `save`, the order of `& ^ |`, signs instead of `plus` and `minus`, the names of the prelude, `page(…)`, wishes of the router, files without their data, contexts without a default, tasks of a service, a name that is like a case, extensions that the library doesn't see, `null` for an optional that was cleared, the words of a password. Rows 3 and 4 of `for-jay.md` are done.
- **`timeout` of `http.send`** stays the whole time: `cores.md` 10 says so, and its decision 7 is older.
- **A new property of the language can't break a component** that has one with this name: its own counts.
- **`mosaic.lock` with `format = 2`** and `charts = "2.1"` only add. An older Mosaic refuses both with a clear message.
- **`docs/work/unfinished`** has nothing that changes what is there.

## Not confirmed

- Nothing of what is built has been compiled or run. New tests: `foreign_code_has_to_be_allowed`, `foreign_code_stays_allowed`, `editions_of_the_language`, `a_page_has_only_what_it_asks_for`, `dates_of_a_site_are_in_the_page`, and "files and values that other pages change" in `platform.page.js`.
- WebAssembly in a page has no test for the name of the key.
- Whether native programs and pages do the same as the interpreter in 2, 6 and 8. Pages and windows were only read.
- About 400 reports were searched for their questions and notes for others, by words and by reading the questions. The long notes for others weren't read line by line.
