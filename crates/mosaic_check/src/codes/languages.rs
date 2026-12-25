//! `language`.

use super::{Entry, error};

pub const ENTRIES: &[Entry] = &[
    error(
        "language.form",
        "A translation has other forms than its language",
        "Each language has its own forms for numbers: English `one` and `other`, Japanese only `other`, Russian `one`, `few` and `many`. A text needs all forms of its language, and has no others. An exact number such as `0` can always be there, and comes first. A text that the program chooses with `by` has the names of its cases instead.",
        r#"
# file: main.mos
export func shown(count: int) -> string = "$count files"
# file: languages/ru.toml
"$count files" = { one = "$count файл", other = "$count файлов" }
"#,
        r#"
# file: main.mos
export func shown(count: int) -> string = "$count files"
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
export func greeting(name: string) -> string = "Hello $name"
# file: languages/de.toml
"Hello $name" = "Hallo $nmae"
"#,
        r#"
# file: main.mos
export func greeting(name: string) -> string = "Hello $name"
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
export func terms() -> string = "Read the terms"
# file: languages/de.toml
"Read the <1>terms</1>" = "<1>Bedingungen lesen"
"#,
        r#"
# file: main.mos
export func terms() -> string = "Read the terms"
# file: languages/de.toml
"Read the <1>terms</1>" = "<1>Bedingungen</1> lesen"
"#,
    ),
    error(
        "language.unknown",
        "There is no such language",
        "Files with translations are named after their language, as in `languages/de.toml`, and `language` in `mosaic.toml` has the one of the program. It is a tag with two or three letters, and a region or a script if they matter: `de`, `pt-BR`, `zh-Hant`.",
        r#"
# file: main.mos
export func shown() -> string = "Save"
# file: languages/german.toml
"Save" = "Sichern"
"#,
        r#"
# file: main.mos
export func shown() -> string = "Save"
# file: languages/de.toml
"Save" = "Sichern"
"#,
    ),
];
