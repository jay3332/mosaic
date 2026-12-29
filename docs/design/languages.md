# Languages of the world

How a program speaks the language of the person who uses it: texts, plural, numbers, dates, sorting. **Chapters 5 and 6 are built, except for sorting and the service
`languages`. The rest is designed**, and [chapter 10](#10-how-it-is-built) says what comes when. Until then [`language.md`](language.md) and the specification say what holds.

Three things change in the language, and nothing else: the type name `Words`, the value `locale`, and `raw` in front of a text. All the rest is files, library and tools.

Contents: [1 An example](#1-an-example) · [2 Which texts are translated](#2-which-texts-are-translated) · [3 The files](#3-the-files) ·
[4 Plural, gender, styles](#4-plural-gender-styles) · [5 The locale](#5-the-locale) · [6 Numbers, dates, lists, sorting](#6-numbers-dates-lists-sorting) ·
[7 Why tables of our own](#7-why-tables-of-our-own) · [8 What the checker finds](#8-what-the-checker-finds) · [9 Tools and tests](#9-tools-and-tests) ·
[10 How it is built](#10-how-it-is-built) · [11 Decisions to look at](#11-decisions-to-look-at) · [12 Left out](#12-left-out)

## 1 An example

A program is written in one language, as always:

```mosaic
import std.ui.{Button}

component CartPage {
  consume cart
  computed total = cart.total.money("EUR")
  computed day = cart.arrives.text(.weekday_and_day)

  Column(gap: space.md) {
    PageHeader(title: "Your cart", subtitle: "${cart.items.count} things")
    for item in cart.items key item.id { CartRow(item: item) }
    Text("Together $total, delivered by $day")
    Button(on click => cart.order()) { "Order" }
  }
}
```

To make it speak German, somebody adds the file `languages/de.toml`. Nothing in the program changes:

```toml
"Your cart" = "Dein Warenkorb"
"${cart.items.count} things" = { one = "Ein Artikel", other = "${cart.items.count} Artikel" }
"Together $total, delivered by $day" = "Zusammen $total, Lieferung bis $day"
"Order" = "Bestellen"
```

Somebody with a German phone now sees `Dein Warenkorb` and `Zusammen 12,50 €, Lieferung bis Montag, 28. Dezember`. All others see what they saw before.

## 2 Which texts are translated

**`Words` is the same type as `string`, and says that people read it.** A string literal is translated if `Words` is expected where it stands. In every other respect the two are one type: no conversion, no cost, no other methods.

```mosaic
import std.http.{HttpError}
import std.locale.{Words}

component Card {
  property title: Words          // literals given to `title` are translated
  property id: string            // these aren't
  …
}

enum Step {
  case address
  case payment
  computed title: Words = match self {
    case address => "Address"
    case payment => "Payment"
  }
}

func problem(error: HttpError) -> Words = if error is .timeout { "That took too long" } else { "The server can't be reached" }
```

- The library declares `Words` wherever something is shown or read aloud: what stands in a view block, `Text`, `label:`, `title:`, `hint:`, `placeholder:`, `toasts.show(…)`, `app` and `window` titles, notifications. So most texts of a program need nothing.
- What is expected goes into `if`, `match`, `??`, lists, maps, optionals, tuples, structs, results of lambdas and holes, as types do today. `property steps: List<Words>` takes `["Address", "Payment"]`.
- A literal without a letter outside of its holes, such as `"$a / $b"`, isn't a text to translate.
- **`raw "GitHub"`** is the same in every language: names, code, trademarks. `raw` already means "I know that this is an exception".
- Constants, default values and enums work like everything else. Such a constant has a value for each language.
- A text becomes one of a language when it is evaluated. Views and `computed` follow when the language changes. What was put into a `state` stays as it was until it is set again.

**Why by type.** The programs in `examples/` have about 800 literals with letters in them. Little more than half are for people. The others are keys of storage, addresses, file names, shortcuts, names of functions in a spreadsheet, sample data. So "translate every literal" gives translators rubbish, and "mark every text" (`tr("…")`, `t"…"`) makes over 400 marks that are easily forgotten.
Of the texts for people, six in ten stand directly where the library shows them. The rest go through about 35 properties and functions, each of which gets `Words` once.
SwiftUI decides by type too, with a type of its own (`LocalizedStringKey`): there, a text that was a `String` for one step is silently not translated. Here it is the same type, and the checker finds the step (`language.plain`).

**Rejected.** Keys such as `t("cart.title")`: the program can't be read without a second file, and a coding agent has to open two for every change. A type that is translated when it is shown: then a `Words` isn't a text, can't be counted, stored or put into another one, and each program converts between the two.

## 3 The files

`languages/<tag>.toml` next to `mosaic.toml`, one for each language. The files that are there are the languages that the program speaks, together with its own. That one is English, unless `mosaic.toml` says `language = "de"`.

```toml
# languages/de.toml
"Save" = "Sichern"
"Open" = "Öffnen"

[DoorStatus]
"Open" = "Offen"
```

- **The key is the text as it is written in the program**, holes included. So the program can be read by itself, a text that occurs twice is translated once, and what isn't translated has something to show.
- **A name in brackets is a component, function, type, service or constant.** What stands under it counts only for texts in it. So two meanings of a word are kept apart in the one language where they differ, and the program and the other languages don't know of it.
- A hole is compared by its words, not by its spaces. What is long in the program is long here too, so a `let` or `computed` with a good name helps translators: `$total` says more than `${cart.total.money("EUR")}`. It is never run as code: a translation can only move the holes of its text, or leave one out where a form such as `one` doesn't need it. So files from strangers can do no harm.
- `languages/de-AT.toml` has only what differs from `de.toml`. What is looked for in `de-AT` and not found is taken from `de`, then from the program.
- An entry with `""` counts as missing.
- **A component and a text of one word can have the same name**, `Settings`, and TOML has only one key for both. `[Settings]` is the component then, and in it the key `""` stands for the text `Settings` itself, wherever it is. Tools write that by themselves.
- In languages without spaces, `$countファイル` would be a hole named `countファイル`. The checker knows that the text has `$count`, and the fix `${count}ファイル` is certain.
- **Packages bring their own files**, and so does the library: `Cancel`, `Previous month`, `Choose a year`. A program gets those of its languages, and may replace one: `[Dialog]` and `"Cancel" = "Doch nicht"`. With `language = "de"` and no other file, a program written in German gets the library's German texts and German dates.

**Why TOML.** `mosaic.toml` has it already, a text is one line, and nothing in it needs explaining. Translators' tools work with it: `translate-toolkit`, which Weblate uses, reads the files above and changes single entries without touching comments, order and inline tables (tried with 3.21.4, for both of its TOML formats).
For all others there is `mosaic languages --export de.po`, or `.xliff`, and `--import`, both without loss.

| Rejected | Because |
| --- | --- |
| PO as the form that is kept | Three to six lines for each text. Plural forms are numbered by a formula in the head of the file, which people and agents get wrong. Lines with places in the source change with every edit |
| `languages/de.mos`, translations as code | The most powerful, as in Fluent. But new syntax, code from strangers, and no translator's tool reads it |
| One file with all languages, as Apple's string catalogs | An agent that adds German reads twenty languages, and two translators change the same file |
| ICU's messages: `{count, plural, one {# file} other {# files}}` | A second language in strings, whose mistakes nobody sees |

## 4 Plural, gender, styles

**Plural.** A text with a whole number in a hole can have forms. The program just says `"$count files"`:

```toml
# languages/ru.toml
"$count files" = { one = "$count файл", few = "$count файла", many = "$count файлов" }

# languages/en.toml, the program's own language, has only texts with forms
"$count files" = { 0 = "No files", one = "$count file", other = "$count files" }
```

- Forms are `zero one two few many other` with the rules of the language, and exact numbers, which come first. Each language has the forms that it needs: Japanese one, English two, Arabic six. What only fractions need (`other` in Russian) can be left out for a whole number.
- With several numbers, the hole is named: `"$done of $count files" = { "$count" = { one = "…", other = "…" } }`. This can be nested.
- `${size.text(digits: 1)}` and `${n.compact()}` count too, as they are shown: "1.0 stars", not "1.0 star". So the forms that a text needs go by how its number is shown: `$views` in French needs `one` and
  `other`, and `${views.compact()}` also `many`, for "1,2 million".
- A program in one language needs none of this: `match count { case 1 => "1 file", case _ => "$count files" }`. If it is translated later, both texts are, and the second may have forms.

**Gender.** Many languages need to know who somebody is where English doesn't. `by` gives a text something to choose by, and does nothing else:

```mosaic
Text("$name added a photo".by(person.gender))
```

```toml
"$name added a photo" = { female = "$name dodała zdjęcie", male = "$name dodał zdjęcie", other = "$name dodaje zdjęcie" }
```

`by` takes an enum without values, or a `bool`. The forms are the names of its cases, or `true` and `false`. The program's own language can use them as well. When a text has both, plain forms belong to `by`, and the number is named.

**Styles.** A `Text` with `Span`s is one text, so that the parts can change places. Its key has numbered marks, which translators' tools know from HTML and check:

```mosaic
Text { "Read the " Span("terms", color: color.text_accent) " before you order" }
```

```toml
"Read the <1>terms</1> before you order" = "Vor dem Bestellen bitte die <1>Bedingungen</1> lesen"
```

## 5 The locale

`locale` is a value of the type `Locale` that can be read everywhere, without `consume`: in components, functions, `computed` and default values.

```mosaic
struct Locale {
  /// `de-AT`. With what the person has set on the computer: `en-US-u-hc-h23` for 24 hours.
  tag: string
  /// `de`
  computed language: string
  /// `AT`, or `none`.
  computed region: string?
  /// Its name in the language itself: `Deutsch (Österreich)`.
  computed name: string
  computed right_to_left: bool
  computed has_24_hours: bool
  computed first_weekday: Weekday
  func is_weekend(day: Weekday) -> bool
  static func of(tag: string) -> Locale
  /// Reads a number as people there write it: `1.234,5`.
  func number(text: string) -> float?
}
```

- It is a context of the library. `provide locale = Locale.of(customer.language) { Invoice(order: order) }` shows a part of the window in another language, if the program has it.
- **A function gets it from whoever calls it**, like an argument that needn't be written. A lambda has that of the place where it is written, and a service that of the program. So functions stay pure: the same arguments in the same language give the same result. The checker adds the argument, only to functions that need it, and no generator has to know about it.
- `direction` follows the locale of the program. A part in another language keeps the direction of the window, and its texts have their own.
- Texts are drawn with it: Chinese, Japanese and Korean forms of the same character, and where lines break.

**Which language a program begins with.** The person's languages, in their order, are compared with those that the program has:

1. What the person has chosen in the program, if they have.
2. The first of the person's languages that the program has, or has a close relative of, by CLDR's table: `de-CH` takes `de`, `nn` takes `nb`, `zh-TW` takes `zh-Hant` and never `zh-Hans`, `gsw` takes `de`.
3. The program's own language.

Texts and dates are always in the same language: "24 Dezember" in an English program looks broken. The region still counts: a person with `de-DE` in an English program gets `en-DE`, English words with 24 hours and weeks from Monday, which CLDR has. What is set on the computer (24 hours, first day of the week) wins over the region, where the system tells it. Browsers don't.

**Changing it while the program runs** is a service:

```mosaic
import std.locale.{Locale}

service languages {
  /// What the program has, its own first.
  computed all: List<Locale>
  /// What the person has chosen. `none` follows the system.
  state choice: Locale?
  func choose(choice: Locale?)
}
```

`LanguagePicker()` of the library is a `Select` over it. The choice is kept for the next start: in the system's own settings on iOS and Android, where people also find it outside of the program, and in `storage` elsewhere. When somebody changes the system's language, a program that follows it changes at once.

## 6 Numbers, dates, lists, sorting

**`text` is the one name for "as people write it there".** What stands in a hole without it is the plain form for machines, as today: `"$n"` is `1234.5`, `"$day"` is `2026-12-24`.

| Call | `en-US` | `de` | `ja` |
| --- | --- | --- | --- |
| `(1234.5).text()` | 1,234.5 | 1.234,5 | 1,234.5 |
| `(1234.5).text(digits: 2)` | 1,234.50 | 1.234,50 | 1,234.50 |
| `(1234567).compact()` | 1.2M | 1,2 Mio. | 123万 |
| `(45%).text()` | 45% | 45 % | 45% |
| `(12.5).money("EUR")` | €12.50 | 12,50 € | €12.50 |
| `(80.0).unit(.kilometer_per_hour)` | 80 km/h | 80 km/h | 80 km/h |
| `file.size.text()`, a `ByteSize` | 1.2 MB | 1,2 MB | 1.2 MB |
| `day.text()` | Dec 24, 2026 | 24.12.2026 | 2026/12/24 |
| `day.text(.long)` | December 24, 2026 | 24. Dezember 2026 | 2026年12月24日 |
| `day.text(.weekday_and_day)` | Thursday, December 24 | Donnerstag, 24. Dezember | 12月24日木曜日 |
| `time.text()` | 6:05 PM | 18:05 | 18:05 |
| `moment.text(.long)` | December 24, 2026 at 6:05 PM | 24. Dezember 2026 um 18:05 | 2026年12月24日 18:05 |
| `first.text_to(last)` | Dec 24 – 26, 2026 | 24.–26.12.2026 | 2026/12/24～2026/12/26 |
| `(2h + 5min).text()` | 2 hr, 5 min | 2 Std., 5 Min. | 2 時間 5 分 |
| `ago(moment, now)`, `day.ago(today)` | 3 days ago, yesterday, in 5 minutes | vor 3 Tagen, gestern, in 5 Minuten | 3 日前、昨日、5 分後 |
| `Weekday.monday.text(.short)` | Mon | Mo | 月 |
| `["A", "B", "C"].listed()` | A, B, and C | A, B und C | A、B、C |

- `day.text(…)` takes `.short .medium .long .full`, and the parts that programs need: `.day` (December 24), `.day_short`, `.weekday_and_day`, `.weekday_and_day_short`, `.month` (December 2026), `.month_short`. Patterns such as `"dd.MM.yyyy"` aren't there, because each one is wrong in most languages.
- `(1234.5).text()` has up to three digits after the comma and `text(digits:)` exactly as many. `money` has as many as the currency, and halves go away from zero, as in `fixed`.
- `listed(.or)` gives "A, B, or C". `unit` has 48 units, by name and not by text, so that the build takes only those that are used. It doesn't convert.
- **Sorting.** `people.sorted_by(p => p.name.sort_key())` sorts as a dictionary there does: `Ä` with `A` in German and after `Z` in Swedish. The key is a text that can be kept, so nothing new is needed for sorting itself. `sort_key(.letters)` leaves out accents and capitals, which is what a search wants: `title.sort_key(.letters).contains(query.sort_key(.letters))`.
- `NumberField` and a field for prices read with `locale.number`, and `DateField`, `Calendar` and charts use all of this by themselves.
- **What goes away**, since there is one way to write each thing: `Date.long`, `Date.short`, `month_name`, `Weekday.title`, `Time.text` and `text_12` as members, `int.grouped()`. The checker gives the new form as a certain fix. `iso`, `fixed` and `clock_text` stay: they aren't in a language.

## 7 Why tables of our own

The same program has to show the same text everywhere. There were three ways: what browsers and systems have (`Intl`, ICU), ICU in every program, or small tables of our own.

**What is there isn't the same.** One script asked for 29 texts (dates, numbers, prices, units, "3 days ago", lists) in each of the 420 languages and regions that CLDR calls complete, 12,180 in all:

| Compared | Texts that differ | Languages and regions with a difference |
| --- | ---: | ---: |
| ICU 70 (2021) and ICU 78 (2025) | 9.1 % | 230 of 420 |
| ICU 74 (Ubuntu 24.04) and ICU 78 | 6.0 % | 137 of 420 |
| ICU 78 in Node 22 and Chromium 159 | 14.1 % | 72 of 420 |

Not in rare corners: "4 December" on a Friday has a comma or not in British English, 1.234,5 is written `1234,5` in Italian since then, the time `5:05 PM` has another kind of space, and Arabic changed its digits. Systems have the ICU of the year in which they came out; Windows and Linux have one only sometimes.
**Chromium answers in English for 43 languages**, among them Icelandic, Albanian, Armenian, Georgian, Basque, Galician, Welsh, Irish and Nepali. So a program in one of these can't use it at all.

**Our own are small**, because a program has few languages, and the build knows which of them, and which functions it uses. Measured with everything of chapter 6 but sorting and with two units, and with all regions of the language:

| | Bytes | With brotli |
| --- | ---: | ---: |
| English, 115 regions | 10,154 | 2,406 |
| German | 2,258 | 875 |
| Russian | 4,458 | 1,166 |
| Arabic | 8,442 | 1,611 |
| Japanese | 1,707 | 584 |
| All 118, as in the `mosaic` command | 566,708 | 95,924 |

Regions are kept as what differs from the language: 115 regions write English in 79 ways, if all patterns are counted. Only plural, numbers, dates and times are 2,159 bytes in English and 614 in German. A program without any of it doesn't grow, because each part comes with the function that asks for it: only `money` brings prices. The functions for browsers are 10.3 kB with everything, 4.6 kB compressed, and 1.7 kB for numbers, dates and times.
ICU's own data is 31 MB in Ubuntu, and 11 MB in Chromium after what was cut out.

They are also faster to begin with: `new Intl.DateTimeFormat` takes 43 µs in Node, which is why everybody keeps them in a cache, one for each language and style. Ours reads its table once, in 24 µs, or 6 µs in a native program.

**And they stay the same.** A new CLDR comes with a new version of Mosaic, not with a new version of a browser. Tests and pictures don't change by themselves.

## 8 What the checker finds

Nothing of this appears in a program without a folder `languages` and without `language =`. As long as there is no file for a second language, `language.plain` and `language.pieces` say nothing, and `language.number` only in a program that isn't English: somebody who gives one text of an English program its forms in `en.toml` translates nothing yet.

| Code | | Finds |
| --- | --- | --- |
| `language.missing` | warning | Texts without a translation, as one message for each language: "3 of 214 texts aren't in German", with their places. While it is missing, the text of the program is shown. A translation with a mistake has its own message, and isn't among them |
| `language.unused` | warning | An entry whose text isn't in the program. If one is missing that is nearly the same, both are named together. If only the name of a hole changed, the fix is certain |
| `language.hole` | error | A hole that the text doesn't have. A warning if one was left out |
| `language.form` | error | A form that the language doesn't have (`few` in German), or a missing one (Russian without `many`). When a text has forms in one language, those that need them must have them too. Japanese doesn't, because there one text is right for all numbers. The message has the first numbers of a form, as the text shows them: "Russian needs the form `few`, for 2, 3, 4, …" |
| `language.plain` | warning | A literal that is shown, but goes through a `string` on its way: "Make `title` a `Words`", as a fix that somebody has to look at, because `raw` before the text can be meant as well |
| `language.pieces` | warning | A sentence made of parts, such as `"Delete " + kind`, or a literal in a hole. The order of words differs between languages |
| `language.number` | warning | A `float`, `Date`, `Time` or `Duration` in a hole of a text without `text()`, `money()`, … |
| `language.by` | error | A `by` that doesn't stand directly after a text in quotes, or whose value is neither a `bool` nor an enum without values |
| `language.mark` | error | A `<1>` that isn't closed or that the text doesn't have |
| `language.unknown` | error | A file for a language that CLDR doesn't know, with the nearest names |

**Texts that don't fit in German.** `mosaic check --strict` and `mosaic prove` prove every statement for all languages that the program has, and an example says which one it is in: "the language is `de`". `given locale.language == "en"` narrows it.
The prover knows what each language writes, so `fits` is refuted for the one long word in German and holds for the rest. How wide a word is depends on the font, as in [proving.md](proving.md).

## 9 Tools and tests

| Command | Does |
| --- | --- |
| `mosaic languages` | For each language: how many texts it has, what is missing and what is unused. With step 4 of chapter 10 also what it adds to the program |
| `mosaic languages de` | What is missing in German, with what a translator needs to know: the text, the component, the role ("a button in `SaveBar`"), its neighbors, the forms with the numbers they are for, and what was there before when a text changed. `--json` for agents |
| `mosaic languages --add de` | Makes the file, with all texts and empty translations. If there is one, only what it lacks is added, and everything else stays as somebody wrote it |
| `mosaic languages --tidy` | Takes out what isn't used. What is close to a text without a translation stays, because it was that text before somebody changed it, and its translation is nearly right |
| `mosaic languages --export de.po`, `--import de.po` | The same for `.xliff`, with places, roles and pictures for the translator |
| `--locale de` | For `run`, `render`, `tree`, `try` and `test`. `--locale all` puts all languages into one labeled picture |
| `--locale long` | Åll tèxts ŵith åccents, and a third longer: shows what isn't translated yet and where there is too little room, before a single translation exists |

An agent that translates a program runs `mosaic languages de --json`, writes the file, and looks at `mosaic render App --locale de`. It never needs more than the missing texts.

**Tests** run in the program's own language with the region that belongs to it, whatever computer they run on. `render App() with { locale: .of("de") }` runs one in German, and `for l in languages.all` in all.

**On the web**, a program in one language is what it is today. With several, each language is a file of its own with its texts and tables, `de.1f3a.js`, and only that one is loaded, together with the program and not after it. Two lines in the head of the page choose it, and set `lang` and `dir`. The first screen in HTML is in the program's own language; for others it is made in the browser, before anything is painted.
For sites, `languages = .paths` in `app` makes a page for each language, `/de/about`, with `hreflang`, so that search engines and people without JavaScript get them.

**Stores and systems** want to know the languages: `CFBundleLocalizations`, `localeConfig`, the MSIX manifest, and `title` in each language. `mosaic_bundle` writes them.

## 10 How it is built

Each step is useful without the next.

1. **`mosaic_locale`**: tables from CLDR, rules for plural, choosing a language, formatting. In Rust for the interpreter and native programs, and in JavaScript for the web, reading the same tables. Both are compared with each other and with ICU for all languages. *Done.*
2. **The library**: `Locale`, `text`, `money`, …, `ago`, `listed`, and the dates in `std/ui`. With it, every program has right dates and numbers, translated or not. *Done,* for the
   interpreter, scripts, native programs and the prover. Only the name `locale` isn't known to the checker yet: until then it is `Locale.current()`.
3. **Texts**. The files are read, compared and changed by `mosaic_locale::files`. `mosaic check`, `mosaic fix` and editors know them, and find every mistake for which the texts of the
   program aren't needed. `Words` and `raw "…"` are in the checker, with all messages of chapter 8 and `mosaic languages`. A text with translations becomes a `match` over the language in the IR, with the holes evaluated before it. So all generators can do it from the first day, and `mono` and `opt` see ordinary code. *Done.*
4. **Files for each language on the web**, and tables of texts in native programs: a node `Message` in the IR instead of the `match`. Only then a program with twenty languages is small.
5. **The library's own texts**: about 40, in as many languages as somebody can vouch for.
6. **Sorting**, `--export`, `--locale long`, proofs with several widths, bundles.

### How functions get the locale

`Locale.current()` is an intrinsic, and none of it is left after `mono`: [`mosaic_ir::locale`](../../crates/mosaic_ir/src/locale.rs) replaces it at the end. A function that needs the
locale, or calls one that does, gets it as one more parameter, the last one. A lambda captures it, and a constant that needs it becomes a function. A component reads the fact `locale` of
its surroundings from a cell, or the context if something in the program provides one. So all functions stay pure, everything that depends on the language is computed again when it changes,
and generators, prover and interpreter see ordinary code.

### How programs get the tables

`Program::languages` has the languages of a program, its own first. The build looks which functions of the table below are left in it, and which units they get
(`mosaic_ir::locale::words`), and takes only these parts of only these languages: `mosaic_locale::data::packed`. A program that calls none of them stays the same to the byte.

- **Scripts** get them as a constant, and the functions are in the runtime for browsers like all others: what nobody calls isn't there.
- **Native programs** get them as one text constant, which the program gives to the functions of `mosaic_rt` with each call. They are read once, at the first one.
- **The interpreter** and the prover have all of `mosaic_locale::data`. The prover knows the results for known arguments, and otherwise "any text": it can't refute that a date fits, but whatever it
  proves holds.

### How the checker and the files meet

`mosaic_check` gives the texts of each package as `mosaic_locale::files::Texts`: a list of `Used`, which is a text with its place, the component or function around it, which holes are whole
numbers, what `by` chooses from, and what it is for. Everything else needs only this list:

| Who | Calls | For |
| --- | --- | --- |
| The checker | `File::read`, `names`, `problems` | All messages of chapter 8 about files |
| The checker, for the IR | `translation(files, tag, used)` | What a place shows in a language: from its own file, then from the more general one (`es-MX`, `es-419`, `es`) |
| `mosaic languages` | `compare`, `set`, `remove`, `Texts::to_translate` | What is missing or unused, and changes that leave everything else in a file as somebody wrote it |

### What it adds to the contracts

| Where | What |
| --- | --- |
| `mosaic.toml` | `language`: the language that the program is written in, English without it |
| `mosaic_check` | `Package::language` and `Package::languages`, the files next to `mosaic.toml`. They set `Program::languages`: its own first, then those of the files. `Checked::texts` and `Checked::translations` for tools |
| `mosaic_ir` | `App::titles` and `Window::titles`: the title in each language where it differs, for the system and for stores. `Environment("locale")`: the tag of the locale that fits the person best, among those of the program. `Program::languages`. Later `ExprKind::Message { message, values, locale }` and `Program::messages` |
| Intrinsics about a locale | `locale.current`, `locale_tag`, `locale_name`, `locale_right_to_left`, `locale_has_24_hours`, `locale_first_weekday`, `locale_is_weekend` |
| Intrinsics that write, with a tag as their last argument | `number_text`, `percent_text`, `compact_text`, `money_text`, `unit_text`, `duration_text`, `list_text`, `date_text`, `dates_text`, `time_text`, `times_text`, `moment_text`, `weekday_text`, `month_text`, `ago_text`, `days_ago_text` |
| Others | `read_number`; `decimal` and `money_digits`, which are the same in every language. Later `plural_form` and `sort_key` |
| `mosaic.h` | A function for each of them. `mos_locale_here(tables)` gives the tag for `Environment("locale")` |
| Host | `system.language()` becomes `languages()`, all of them in order, and an event when they change. The shell has only the first today |

## 11 Decisions to look at

Each is decided as written above.

1. **`Words` as a second name for `string`** ([2](#2-which-texts-are-translated)). *Recommended.* It is the one new thing that everybody meets who writes a component. The name should be read aloud: `property title: Words`. The others were `Phrase`, `Message` (many programs have one), `Copy` and `Label` (is there already).
2. **`locale` is readable everywhere** ([5](#5-the-locale)). It is the only context without `consume`. With it, `day.text()` in a function needs nothing; without it, every function that makes a text would get an argument, and people would leave it out.
3. **`x.text()` in place of `Date.long` and others** ([6](#6-numbers-dates-lists-sorting)). *Recommended* now, before anything is released: the examples show English dates to everybody.
4. **A plain `"$n"` stays plain**, also in a text for people. SwiftUI writes numbers there as people do, and so the year 2026 becomes "2,026". The checker can only help with fractions and dates.
5. **`languages/` beside `src/`**, and TOML. *Recommended.*
6. **A missing translation is a warning**, and the build goes on. A team that wants otherwise uses `mosaic check --strict`, where it is an error.
7. **`/de/about` or one address for all languages** ([9](#9-tools-and-tests)): one address unless `app` says `.paths`. For a site the other is better, so `mosaic new --template site` should set it.

## 12 Left out

- **Other calendars.** Thai people write 2569, and Iran has its own months. Dates here are Gregorian everywhere, in the words of the language. The Buddhist year is a small table; the Persian and Islamic calendars are a task of their own.
- **Time zones by name** ("6 PM in Tokyo"): needs the history of all zones, 400 kB. `offset` stays.
- **Endings of names and nouns** ("Anas Foto", "in Berlinie"): no library does it well. Write whole sentences.
- **Ordinal numbers** ("3rd"): right only in a few languages without knowing the noun. The rules are in the crate, for forms such as `{ "ordinal one" = … }` if somebody needs them.
- **Upper case by language** (Turkish `İ`): `upper()` stays the same everywhere. A text that should be in capitals is written so in its translation.
- **Languages that are loaded later** from a server, or changed by a translator while the program runs: `mosaic run` does the second already, because the files are part of the program.
