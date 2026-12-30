# Translating a program

Texts stay in the program, in its own language. Each other language is a file next to `mosaic.toml`, and the text itself is the key. The program's language is English, unless `mosaic.toml` says `language = "de"`. `edition = "2027"` there is the version of Mosaic's rules. Leave it as `mosaic new` wrote it.

```toml
# languages/de.toml
"Save" = "Sichern"
"Open" = "Öffnen"
"$count files" = { one = "$count Datei", other = "$count Dateien" }
"I agree to the <1>terms</1>" = "Ich stimme den <1>Bedingungen</1> zu"

[DoorStatus]
"Open" = "Offen"
```

## How to work

1. `mosaic languages --add de` makes the file with all texts, still empty. If it is there, only what it lacks is added.
2. `mosaic languages de --json` lists what is missing: each text with its component, what it is for, what stands around it, the forms it needs, and what it was before somebody changed it. Read only this, not the whole program.
3. `mosaic check` finds holes, forms and marks that are wrong. `mosaic fix` puts right what is certain.
4. `mosaic render App --locale de` shows it. German and Finnish are long: look for texts that are cut off. `mosaic prove` tries all languages, and says in which one a `spec` doesn't hold.
5. `mosaic languages --tidy` takes out what the program doesn't have any more.

## In the program

```mosaic
import std.locale.{Words}
import std.ui.{Heading, Link}

struct Person { name: string, is_new: bool }

component Files {
  property title: Words
  property people: List<Person>
  property size: float
  Column {
    Heading(title)
    Text("${people.count} people")
    Text("${size.text(digits: 1)} GB")
    for person in people key person.name { Text("${person.name} was invited".by(person.is_new)) }
    Text {
      "I agree to the "
      Span("terms", color: color.text_accent)
    }
    Link(raw "GitHub", href: "https://github.com")
  }
}
```

- **A text that people read is a `Words`.** It is a `string`, and the type only says that it is translated. What the library shows is declared so already. Write `Words` for your own properties, constants and functions that give such a text. The warning `language.plain` names those that you forgot.
- **`raw "GitHub"`** is the same in every language: names, code, trademarks.
- **Whole sentences.** `"Delete " + kind` can't be translated, because the order of words differs. Write a text for each case, or a hole.
- **Numbers in a text** can have forms in every language. Don't write `if count == 1`: write `"$count files"`, and give it forms in `languages/en.toml` too, if that is the program's language.
- **`.by(value)`** lets a language choose by an enum or a `bool`, for example by gender. It changes nothing where nobody needs it.
- Holes are written as in the program: `${people.count}`, not `$count`. A `let` or `computed` with a good name helps the translator.

## In the files

- Forms are `zero one two few many other`, as the language needs them, and exact numbers: `0 = "No files"`. Japanese and Chinese need none. A form for only one number may leave the number out.
- With two numbers, name the one that chooses: `{ "$done" = { one = "…", other = "…" } }`. That can stand inside of another.
- `"$name joined" = { female = "…", other = "…" }` has the cases of what stands in `.by(…)`, or `true` and `false`.
- `<1>…</1>` is the first `Span` or `Link` in a `Text { … }`, `<2>` the second. They may change places.
- `[Name]` holds what counts only in that component, function, type, service or constant.
- `languages/de-AT.toml` has only what differs from `de.toml`.

Numbers, dates, prices and lists aren't translated by hand: `n.text()`, `day.text(.long)`, `price.money("EUR")` and `names.listed()` know the language. What people type is read by `Locale.current().number(text)`, and `AmountField` does that by itself; `float.parse` knows only `12.5`.

## In tests

```mosaic
import std.locale.{Locale}

component Greeting {
  property name: string
  Text("Hello, $name")
}

test "greets in every language" {
  for tag in ["en", "de", "ja"] {
    let view = render Greeting("Ana") with { locale: Locale.of(tag) }
    expect view.text.contains("Ana")
  }
}
```

Tests run in the program's own language, whatever computer they run on.

## Choosing a language in the program

A program begins with the language of the person's computer, if it has it. `provide` shows a part in another one, or everything:

```mosaic
import std.locale.{Locale}
import std.ui.{Select}

component Shown {
  Text("Hello")
}

component Main {
  state language = "en"
  Column(gap: space.md) {
    Select(
      label: "Language",
      options: ["en", "de"],
      value: language,
      name: tag => Locale.of(tag).name,
      on change(tag) { language = tag },
    )
    provide locale = Locale.of(language) { Shown() }
  }
}
```
