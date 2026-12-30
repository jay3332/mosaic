//! `language`.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    error(
        "language.by",
        "A text can't choose by this",
        "`by` gives the translations of a text something to choose by, for languages that need to know more than English does: `\"$name added a photo\".by(person.gender)`. It takes an enum whose cases have no values, or a `bool`, and the translations have a form for each case. Numbers need no `by`, because each number in a text has forms. And since translations belong to the text as it is written, `by` stands directly after the quotes.",
        r#"
import std.locale.{Words}

export struct Person { name: string, age: int }
export func news(person: Person) -> Words = "${person.name} added a photo".by(person.age)
"#,
        r#"
import std.locale.{Words}

export enum Gender { case female, case male, case other }
export struct Person { name: string, gender: Gender }
export func news(person: Person) -> Words = "${person.name} added a photo".by(person.gender)
"#,
    ),
    error(
        "language.form",
        "A translation has other forms than its language",
        "Each language has its own forms for numbers: English `one` and `other`, Japanese only `other`, Russian `one`, `few` and `many`. They go by what is shown: it is \"1 star\" and \"1.0 stars\", so a number with a digit after the point needs no `one` in English. A text needs all forms of its language, and has no others. An exact number such as `0` can always be there, and comes first. A text that the program chooses with `by` has the names of its cases instead.",
        r#"
# file: main.mos
import std.locale.{Words}

export func shown(count: int) -> Words = "$count files"
# file: languages/ru.toml
"$count files" = { one = "$count файл", other = "$count файлов" }
"#,
        r#"
# file: main.mos
import std.locale.{Words}

export func shown(count: int) -> Words = "$count files"
# file: languages/ru.toml
"$count files" = { one = "$count файл", few = "$count файла", many = "$count файлов" }
"#,
    ),
    error(
        "language.hole",
        "A translation has a hole that its text doesn't have",
        "A translation can only move the holes of its text, and never has code of its own. So a hole has to be written as it is in the text, only its spaces don't matter. In languages without spaces between words, a name in the middle needs braces: `${name}さん`. It is a warning if a hole is left out.",
        r#"
# file: main.mos
import std.locale.{Words}

export func greeting(name: string) -> Words = "Hello $name"
# file: languages/de.toml
"Hello $name" = "Hallo $nmae"
"#,
        r#"
# file: main.mos
import std.locale.{Words}

export func greeting(name: string) -> Words = "Hello $name"
# file: languages/de.toml
"Hello $name" = "Hallo $name"
"#,
    ),
    error(
        "language.mark",
        "A translation has other marks than its text",
        "`<1>` and `</1>` stand around a part of a text that has a style of its own, so that a translation can put it somewhere else. Each mark of the text is there once, is closed, and has no other number. It is a warning if one is left out.",
        r#"
# file: main.mos
import std.ui.{Base}

export component Terms {
  Text { "Read the " Span("terms", color: color.text_accent) }
}
# file: languages/de.toml
"Read the <1>terms</1>" = "<1>Bedingungen lesen"
"#,
        r#"
# file: main.mos
import std.ui.{Base}

export component Terms {
  Text { "Read the " Span("terms", color: color.text_accent) }
}
# file: languages/de.toml
"Read the <1>terms</1>" = "<1>Bedingungen</1> lesen"
"#,
    ),
    warning(
        "language.missing",
        "A text has no translation",
        "The program has a file for a language, and some of its texts aren't in it. Until they are, the program shows its own text there. There is one message for each language, with the first places. `mosaic languages de` shows all of them, with where they are and what they are for.",
        r#"
# file: main.mos
import std.locale.{Words}

export func buttons() -> List<Words> = ["Save", "Cancel"]
# file: languages/de.toml
"Save" = "Sichern"
"#,
        r#"
# file: main.mos
import std.locale.{Words}

export func buttons() -> List<Words> = ["Save", "Cancel"]
# file: languages/de.toml
"Save" = "Sichern"
"Cancel" = "Abbrechen"
"#,
    ),
    warning(
        "language.number",
        "A number in a translated text looks the same in every language",
        "`\"$price kg\"` writes `1.5` everywhere, but in German it is `1,5`. Dates, times and durations are for machines in the same way: `2026-05-01`. `text()` writes them as people do, in their language, and `money(\"EUR\")`, `percent()`, `compact()` and others are for special cases. Whole numbers are fine as they are.",
        r#"
# file: main.mos
import std.locale.{Words}

export func weight(kilos: float) -> Words = "$kilos kg"
# file: languages/de.toml
"$kilos kg" = "$kilos kg"
"#,
        r#"
# file: main.mos
import std.locale.{Words}

export func weight(kilos: float) -> Words = "${kilos.text()} kg"
# file: languages/de.toml
"${kilos.text()} kg" = "${kilos.text()} kg"
"#,
    ),
    warning(
        "language.pieces",
        "A text is made of pieces",
        "Other languages put words in another order, and words change with those around them: \"Delete file\" is \"Datei löschen\" in German. Pieces can only be translated one by one, so a sentence has to be one text with holes. Where the pieces are chosen by an `if` or `match`, choose between whole sentences. For numbers, no choice is needed at all, because translations have a form for each: `\"$count files\"`.",
        r#"
# file: main.mos
import std.locale.{Words}

export func question(name: string) -> Words = "Delete " + name + "?"
# file: languages/de.toml
"Delete " = "Lösche "
"#,
        r#"
# file: main.mos
import std.locale.{Words}

export func question(name: string) -> Words = "Delete $name?"
# file: languages/de.toml
"Delete $name?" = "$name löschen?"
"#,
    ),
    warning(
        "language.plain",
        "A text is shown, but isn't translated",
        "Texts are translated where a `Words` is expected, as in `Text(\"Save\")`. This one becomes a `string` on its way to the screen, and nobody would notice that it stays as it is. The message names the property, field, variable or function that it goes through, and that one should be a `Words`. A `Words` is a text like every other and can be used wherever a `string` can. If the text is right in every language, like a name or a trademark, say so with `raw \"Mosaic\"`. Nothing is said while the program has only one language, also if its own has a file for forms such as `$count files`.",
        r#"
# file: main.mos
import std.ui.{Heading}

component Card {
  property title: string
  Heading(title)
}
export component Page { Card(title: "Photos") }
# file: languages/de.toml
"#,
        r#"
# file: main.mos
import std.locale.{Words}
import std.ui.{Heading}

component Card {
  property title: Words
  Heading(title)
}
export component Page { Card(title: "Photos") }
# file: languages/de.toml
"Photos" = "Fotos"
"#,
    ),
    error(
        "language.unknown",
        "There is no such language",
        "Files with translations are named after their language, as in `languages/de.toml`, and `language` in `mosaic.toml` has the one of the program. It is a tag with two or three letters, and a region or a script if they matter: `de`, `pt-BR`, `zh-Hant`.",
        r#"
# file: main.mos
import std.locale.{Words}

export func shown() -> Words = "Save"
# file: languages/german.toml
"Save" = "Sichern"
"#,
        r#"
# file: main.mos
import std.locale.{Words}

export func shown() -> Words = "Save"
# file: languages/de.toml
"Save" = "Sichern"
"#,
    ),
    warning(
        "language.unused",
        "A translation belongs to no text",
        "Translations are found by the text of the program as it is written there. If somebody changes that text, its translations have to follow. When one text without a translation is nearly the same, the message names both. When only the name of a hole changed, the fix is certain. `mosaic languages --tidy` removes all that aren't used.",
        r#"
# file: main.mos
import std.locale.{Words}

export func buttons() -> List<Words> = ["Save", "Cancel"]
# file: languages/de.toml
"Save" = "Sichern"
"Cancel" = "Abbrechen"
"Delete everything" = "Alles löschen"
"#,
        r#"
# file: main.mos
import std.locale.{Words}

export func buttons() -> List<Words> = ["Save", "Cancel"]
# file: languages/de.toml
"Save" = "Sichern"
"Cancel" = "Abbrechen"
"#,
    ),
];
