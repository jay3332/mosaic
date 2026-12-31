# What would change the meaning of programs after 0.1.0

Status: ready
Updated: 2026-12-31 00:24 UTC
Paths: none

Designed or decided, not built, and later it would break or silently change a program that is right in 0.1.0. Left out: `on key` around a field (`field-first`) and themes that lie on each other (`theme-piles`).

Read on `batch-2` (3889d4cea), and compared with its code. The programs were tried with an earlier command (17b856c1d, in the interpreter): all of them are accepted there. Sizes are estimates from the code, and nothing was built. *Small*: up to a day. *Middle*: several crates. *Large*: every target and the examples.

| | What changes | Silent | Size | Advice |
| --- | --- | --- | --- | --- |
| [1](#1-a-package-without-edition) | A package without `edition` gets the rules of the newest one | yes | small | **build now** |
| [2](#2-a-press-on-an-empty-part) | A press on the empty part of a `Column` goes to what lies below | yes | middle | **build now** |
| [3](#3-c-in-a-package-has-to-be-allowed) | A dependency with foreign code needs `foreign = true` | no | small to middle | **build now** |
| [4](#4-mosaic-build-proves) | `mosaic build` proves, and fails | no | one line now, middle later | say so now |
| [5](#5-dates-on-a-site) | With `site`, dates are those of the page and not of the visitor | yes | small | build now if there is time |
| [6](#6-blur-of-a-field-that-goes-away) | A field that is removed hears `blur` | yes | middle | drop the design |
| [7](#7-save_as-takes-a-body) | `files.save_as(name, data: Bytes)` takes `body: Body` | no | small | drop the design |
| [8](#8-one-name-for-two-shared-views) | Of two views with one `shared` name, the older one can't be seen or used | yes | middle | one sentence in chapter 9 |
| [9](#9-dark_theme-goes) | `dark_theme` and `terminal_dark_theme` go | no | large | notes |
| [10](#10-repeats-and-with_parent-go) | `repeats` and `with_parent` of a `Transition` go | no | large | notes |
| [11](#11-enums-of-the-library-get-cases) | Enums of the library get cases | no | none | notes |
| [12](#12-types-of-the-library-get-members) | Types of the library get members | no | none | notes |

## 1 A package without edition

```toml
name = "charts"
version = "1.0.0"
```

"A package without it has the newest ones" (`language.md`, *Package file*; chapter 7, table of `mosaic.toml`; `Manifest::default` in `mosaic_package/src/manifest.rs`). With a second edition, each package that says nothing changes its rules when Mosaic is updated, also one of somebody else that nobody touches. That is what the key is there to prevent. `mosaic check` says nothing about it today.

**Build now, small:** without the key it is `"2027"`, for good. That is one line in the code, one in chapter 7, and one in the design. A single file has no `mosaic.toml` and can stay with the newest.

## 2 A press on an empty part

```mosaic
Box(width: 200px, height: 200px) {
  Box(width: .fill, height: .fill, role: .button, label: "map", on click => n += 1) { }
  Column(width: .fill, height: .fill) { Spacer(); Text("panel $n") }
}
```

A press at 20px, 20px does nothing today, and would add 1. `additions.md` 20 (146) and decision 10 there: what paints nothing and hears nothing isn't hit. Chapter 13 says the opposite: "It doesn't matter whether it has a handler or paints anything". The other way round is worse: a program that relies on an empty view to keep presses away would let them through, without a word.

**Build now, middle:** `hit_from` in `mosaic_scene/src/input/hit.rs` for windows and terminals, `pointer-events` in the styles of pages, chapter 13. `hit: .children` and `hit: .all` only add, and can come later. If it doesn't fit in, it goes into the notes.

## 3 C in a package has to be allowed

```toml
[dependencies]
clib = { path = "../clib" }
```

`clib` has `extern c "unistd.h" { … }`, and `mosaic check` of the program that uses it says "no problems". `low-level.md` 5 and 9 (point 9: "Asking for it later breaks every package that has C") and `proposal.md`, decision 4, approved: `clib = { …, foreign = true }`. Today `foreign` is an unknown key, so nobody can write it beforehand either.

**Build now, small to middle:** the key in `manifest.rs`, and an error in the checker at a dependency that has an `extern` block and isn't allowed, with the fix. `mosaic add` should write the key and say so. The least that keeps the way open: 0.1.0 reads the key and warns if it is missing.

## 4 `mosaic build` proves

```mosaic
app S { window Main { App() } }
component App { spec { assert self.width > 9000px } Text("a") }
```

`mosaic prove` refutes this, and `mosaic build` makes the page without a word. `language.md`, *Specs*, and the first table of `proving.md` say that `unknown` fails the build. `attack-18-20.md`, question 2, proposes: `mosaic build` proves unless it is `--develop`, and each command that leaves the proofs out says so. A `budget` is the same: only its form is checked, and `mosaic prove` doesn't mention it.

**Say so now, small:** one line of `mosaic build` for a program with a `spec` ("not proved here: `mosaic prove`"), and the same in the notes. To prove in each build now would hold up programs whose statements are `unknown`.

## 5 Dates on a site

```mosaic
app Shop { site = "https://shop.example"; window Main { Text(Date(2026, 11, 2).text()) } }
```

Each visitor sees the order of their own region, by `navigator.languages` (`localeHere` in `mosaic_js/runtime/src/locale.js`). `websites.md` 6 and decision 6: in a program with `site`, `locale` is the language of the page with its region, the same for everybody.

**Build now if there is time, small:** `localeHere` takes the language of the package when there is a `site` and only one language. With several languages it needs addresses by language, step 12 there, which is large. Otherwise the notes.

## 6 `blur` of a field that goes away

```mosaic
if editing {
  TextField(label: "Name", value: bind name, on blur => saved = name,
    on key(k) if k.is(.escape) => editing = false)
}
```

Escape leaves without saving today, and would save: `additions.md` 20 (169) wants `blur` before a view with the focus is removed. Chapter 13 has decided the rest of that question since (`focus.is_typing`).

**Drop the design.** Today's rule is the safer one here. A sentence in chapter 13, "a view that is removed gets no `blur`", makes it a promise. `additions.md` still lists the rule as missing.

## 7 `save_as` takes a `Body`

```mosaic
Button(on click => { await files.save_as(name: "a.csv", data: "a;b".to_bytes()) }) { "Save" }
```

`cores.md` 9 has `save_as(name, body: Body)`, and step 8 of its table lists it as left. Every call breaks, and so does each `service … for files` that has the function.

**Drop the design:** `save_as` stays as it is, and what saves a copy of a large file gets a name of its own when it is built. Then it only adds.

## 8 One name for two `shared` views

```mosaic
Column {
  Box(width: 100px, height: 40px, shared: "card") { Button(on click => n += 1) { "$n" } }
  if open { Layer { Box(width: 300px, height: 300px, shared: "card") { Text("page") } } }
}
```

Both can be seen today, and the button can be used from code and by keyboard. `motion.md` 7, rule 2, and decision 5: while the newer one is there, the older one isn't painted and is `inert`. Chapter 9 only says what happens when one goes in the frame in which the other comes.

**Leave, and say so in chapter 9 now:** "While two views with one name are there, what is painted of the older one isn't settled yet." Nothing in the code changes.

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

## Looked at, and not in the list

- **Built since, though some text still says otherwise:** `int / int` as an error, `load` and `save`, the order of `& ^ |`, signs instead of `plus` and `minus`, the names of the prelude, `page(…)`, wishes of the router, files without their data, contexts without a default, tasks of a service, a name that is like a case, extensions that the library doesn't see, `null` for an optional that was cleared, the words of a password. Rows 3 and 4 of `for-jay.md` are done.
- **`timeout` of `http.send`** stays the whole time: `cores.md` 10 says so, and its decision 7 is older.
- **A new property of the language can't break a component** that has one with this name: its own counts.
- **`mosaic.lock` with `format = 2`** and `charts = "2.1"` only add. An older Mosaic refuses both with a clear message.
- **`docs/work/unfinished`** has nothing that changes what is there.

Not designed anywhere, but it belongs to the question: **on pages, `storage` uses the plain keys in `localStorage`** (`mosaic_js/runtime/src/service.js`). Two programs at one address, such as two projects under one `github.io` name, share `"items"`. A prefix added later would lose what people have stored.

## Not confirmed

- Whether native programs and pages do the same as the interpreter in 2, 6 and 8. Pages and windows were only read.
- The sizes. Nobody has begun any of these.
- About 400 reports were searched for their questions and notes for others, by words and by reading the questions. The long notes for others weren't read line by line.
