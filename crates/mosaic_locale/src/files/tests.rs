//! Files with what is wrong with them, and changes in them.

use mosaic_base::{Diagnostic, FileId, Span};

use super::*;
use crate::Form;

const DE: FileId = FileId(1);

/// A text of a program: `Files: $count files | $count` or `Feed: $name left | female male`, with the component in front of it. A number
/// can be shown with digits, `$stars.1`, or short, `$views.short`.
fn used(line: &str, at: u32) -> Used {
    let (scope, rest) = line.split_once(": ").expect("a component");
    let (text, more) = rest.split_once('|').unwrap_or((rest, ""));
    let mut numbers = Vec::new();
    let mut cases = Vec::new();
    for word in more.split_whitespace() {
        match word.strip_prefix('$') {
            Some(name) => {
                let (name, shown) = name.split_once('.').unwrap_or((name, ""));
                numbers.push(Number {
                    hole: Hole::new(name),
                    shown: match shown {
                        "" => Shown::Whole,
                        "short" => Shown::Short,
                        digits => Shown::Digits(digits.parse().expect("a number of digits")),
                    },
                });
            }
            None => cases.push(word.to_owned()),
        }
    }
    Used {
        text: Message::read(text.trim_end()).expect("no hole is open"),
        scope: Some(scope.to_owned()),
        at: Span::new(FileId(0), at, at + 1),
        numbers,
        cases,
        role: String::new(),
        is_own: true,
    }
}

fn program(lines: &[&str]) -> Texts {
    Texts::new((0..).zip(lines).map(|(i, line)| used(line, i)).collect())
}

/// A message in one line, with its notes and the text that its fix makes.
fn shown(problem: &Diagnostic, text: &str) -> String {
    let mut out = format!("{}[{}]", problem.severity.name(), problem.code);
    if problem.span.file == FileId(0) {
        out += &format!(" program {}", problem.span.start);
    } else {
        out += &format!(
            " {:?}",
            &text[problem.span.start as usize..problem.span.end as usize]
        );
    }
    out += &format!(": {}", problem.message);
    for label in &problem.labels {
        out += &format!(" | {} {}", label.span.start, label.message);
    }
    for note in &problem.notes {
        out += &format!(" ({note})");
    }
    for fix in &problem.fixes {
        let mut changed = text.to_owned();
        let mut edits = fix.edits.clone();
        edits.sort_by_key(|edit| edit.span.start);
        for edit in edits.iter().rev() {
            changed.replace_range(edit.span.start as usize..edit.span.end as usize, &edit.text);
        }
        out += &format!(
            " {}: {} => {}",
            fix.status.name(),
            fix.title,
            changed.trim()
        );
    }
    out
}

/// Reads one file for a program, and compares the messages.
#[track_caller]
fn check(tag: &str, texts: &[&str], text: &str, expected: &[&str]) -> File {
    let texts = program(texts);
    let (file, problems) = File::read(tag, DE, text, &texts);
    let found: Vec<String> = problems
        .iter()
        .map(|problem| shown(problem, text))
        .collect();
    assert_eq!(found, expected);
    file
}

#[test]
fn the_files_of_the_design_are_read() {
    let texts = ["SaveBar: Save", "Menu: Open", "DoorStatus: Open"];
    let text = "# languages/de.toml\n\"Save\" = \"Sichern\"\n\"Open\" = \"Öffnen\"\n\n[DoorStatus]\n\"Open\" = \"Offen\"\n";
    let files = [check("de", &texts, text, &[])];
    let program = program(&texts);
    let said = |i: usize| translation(&files, "de", &program.list()[i]).map(Said::to_string);
    assert_eq!(said(0).as_deref(), Some("\"Sichern\""));
    assert_eq!(said(1).as_deref(), Some("\"Öffnen\""));
    assert_eq!(said(2).as_deref(), Some("\"Offen\""));

    let count = ["Files: $count files | $count"];
    check(
        "ru",
        &count,
        "\"$count files\" = { one = \"$count файл\", few = \"$count файла\", many = \"$count файлов\" }",
        &[],
    );
    check(
        "en",
        &count,
        "\"$count files\" = { 0 = \"No files\", one = \"$count file\", other = \"$count files\" }",
        &[],
    );
    check(
        "de",
        &["Copy: $done of $count files | $done $count"],
        "\"$done of $count files\" = { \"$count\" = { one = \"$done von $count Datei\", other = \"$done von $count Dateien\" } }",
        &[],
    );
    check(
        "pl",
        &["Feed: $name added a photo | female male none"],
        "\"$name added a photo\" = { female = \"$name dodała zdjęcie\", male = \"$name dodał zdjęcie\", other = \"$name dodaje zdjęcie\" }",
        &[],
    );
    check(
        "de",
        &["Terms: Read the <1>terms</1> before you order"],
        "\"Read the <1>terms</1> before you order\" = \"Vor dem Bestellen bitte die <1>Bedingungen</1> lesen\"",
        &[],
    );
}

#[test]
fn holes_are_those_of_the_text() {
    let cart = ["Cart: $total for $name", "Cart: Hello $name", "Cart: Bye"];
    check(
        "de",
        &cart,
        "\"Hello $name\" = \"Hallo $nmae\"",
        &[
            "error[language.hole] \"\\\"Hallo $nmae\\\"\": the text has no `$nmae` likely: use `$name` => \"Hello $name\" = \"Hallo $name\"",
        ],
    );
    check(
        "de",
        &cart,
        "\"$total for $name\" = \"$nane: ${ total }\"",
        &[
            "error[language.hole] \"\\\"$nane: ${ total }\\\"\": the text has no `$nane` likely: use `$name` => \"$total for $name\" = \"$name: $total\"",
        ],
    );
    check(
        "de",
        &cart,
        "\"$total for $name\" = \"$x\"",
        &[
            "error[language.hole] \"\\\"$x\\\"\": the text has no `$x` (it has `$total` and `$name`)",
        ],
    );
    check(
        "de",
        &cart,
        "\"Bye\" = \"Tschüs $name\"",
        &[
            "error[language.hole] \"\\\"Tschüs $name\\\"\": the text has no `$name` (it has no holes, so a translation can't have any)",
        ],
    );
    check(
        "ja",
        &cart,
        "\"Hello $name\" = \"$nameさん\"",
        &[
            "error[language.hole] \"\\\"$nameさん\\\"\": the text has no `$nameさん` certain: write `${name}さん` => \"Hello $name\" = \"${name}さん\"",
        ],
    );
    check(
        "de",
        &cart,
        "\"$total for $name\" = \"Alles\"",
        &[
            "warning[language.hole] \"\\\"Alles\\\"\": this translation leaves out `$total` and `$name`",
        ],
    );
    check(
        "de",
        &cart,
        "\"Bye\" = \"Tschüs ${name\"",
        &[
            "error[language.hole] \"\\\"Tschüs ${name\\\"\": a `${` needs a `}`. One that is only text is written `\\\\${`",
        ],
    );
    // As that message says.
    check("de", &cart, "\"Bye\" = \"Tschüs \\\\${name\"", &[]);
}

#[test]
fn languages_have_their_forms() {
    let count = ["Files: $count files | $count"];
    let of = |forms: &str| format!("\"$count files\" = {{ {forms} }}");
    check(
        "de",
        &count,
        &of("one = \"Eine Datei\", few = \"$count Dateien\", other = \"$count Dateien\""),
        &[
            "error[language.form] \"few\": German has no form `few` for numbers (it has `one` and `other`)",
        ],
    );
    check(
        "ja",
        &count,
        &of("one = \"$countファイル\""),
        &[
            "error[language.form] \"one\": Japanese has no form `one` for numbers (a text in Japanese is the same for all numbers, so it needs no forms)",
        ],
    );
    check(
        "ru",
        &count,
        &of("one = \"$count файл\", other = \"$count файла\""),
        &[
            "error[language.form] \"{ one = \\\"$count файл\\\", other = \\\"$count файла\\\" }\": Russian needs the form `few`, for 2, 3, 4, … (and `many`, for 0, 5, 6, …)",
        ],
    );
    // Somebody who knows English thinks of one file.
    check(
        "ru",
        &count,
        &of("one = \"Один файл\", few = \"$count файла\", many = \"$count файлов\""),
        &[
            "warning[language.hole] \"\\\"Один файл\\\"\": this translation leaves out `$count` (in Russian, `one` is for 1, 21, 31, …)",
        ],
    );
    check(
        "de",
        &count,
        &of("eins = \"Eine Datei\", other = \"$count Dateien\""),
        &[
            "error[language.form] \"eins\": a number has no form `eins` (in German, it has `one` and `other`, and exact numbers such as `0`)",
        ],
    );
    check(
        "de",
        &count,
        &of("ohter = \"$count Dateien\", 1 = \"Eine Datei\""),
        &[
            "error[language.form] \"ohter\": a number has no form `ohter` likely: write `other` => \"$count files\" = { other = \"$count Dateien\", 1 = \"Eine Datei\" }",
        ],
    );
    // Exact numbers do for a form that has no others.
    check(
        "de",
        &count,
        &of("1 = \"Eine Datei\", other = \"$count Dateien\""),
        &[],
    );
    check(
        "de",
        &count,
        &of("other = \"$count Dateien\""),
        &[
            "error[language.form] \"{ other = \\\"$count Dateien\\\" }\": German needs the form `one`, for 1",
        ],
    );
    check(
        "cy",
        &count,
        &of("0 = \"a\", 1 = \"b\", 2 = \"c\", 3 = \"d\", 6 = \"e\", other = \"$count f\""),
        &[],
    );
}

#[test]
fn numbers_with_forms_are_known() {
    let copy = [
        "Copy: $done of $count files in $name | $done $count",
        "Copy: Hello $name",
    ];
    check(
        "de",
        &copy,
        "\"$done of $count files in $name\" = { one = \"$done $count $name\", other = \"$done $count $name\" }",
        &[
            "error[language.form] \"{ one = \\\"$done $count $name\\\", other = \\\"$done $count $name\\\" }\": `$done` and `$count` are numbers, so one has to be named (`{ \"$done\" = { one = \"…\", other = \"…\" } }`)",
        ],
    );
    check(
        "de",
        &copy,
        "\"$done of $count files in $name\" = { \"$name\" = { one = \"$done $count $name\", other = \"$done $count $name\" } }",
        &[
            "error[language.form] \"\\\"$name\\\"\": `$name` isn't a whole number, so it has no forms",
        ],
    );
    check(
        "de",
        &copy,
        "\"Hello $name\" = { one = \"Hallo $name\", other = \"Hallo $name\" }",
        &[
            "error[language.form] \"{ one = \\\"Hallo $name\\\", other = \\\"Hallo $name\\\" }\": this text has no number that could have forms (forms can also belong to what the program gives with `.by(…)`)",
        ],
    );
    // A form for one number may leave it out, and only it.
    let nested = |inner: &str| {
        format!(
            "\"$done of $count files in $name\" = {{ \"$count\" = {{ one = \"$done in $name\", other = {inner} }} }}"
        )
    };
    check(
        "de",
        &copy,
        &nested(
            "{ \"$done\" = { 0 = \"Keine von $count in $name\", one = \"Eine\", other = \"$done $count $name\" } }",
        ),
        &[
            "warning[language.hole] \"\\\"Eine\\\"\": this translation leaves out `$count` and `$name`",
        ],
    );
    check(
        "de",
        &copy,
        &nested("{ one = \"Eine von $count in $name\", other = \"$done $count $name\" }"),
        &[],
    );
    check(
        "de",
        &copy,
        &nested("{ \"$count\" = { one = \"\", other = \"\" } }"),
        &["error[language.form] \"\\\"$count\\\"\": `$count` has forms further out already"],
    );
    check(
        "de",
        &copy,
        "\"$done of $count files in $name\" = { \"$count\" = { one = \"\", other = \"\" }, one = \"\" }",
        &[
            "error[language.form] \"\\\"$count\\\"\": `$count` with its forms stands alone. What else has forms goes into each of them",
        ],
    );
}

#[test]
fn cases_are_those_of_the_program() {
    let feed = [
        "Feed: $name added $n photos | female male $n",
        "Feed: $name left | true false",
    ];
    check(
        "de",
        &feed,
        "\"$name left\" = { true = \"$name ging\", false = \"$name blieb\" }",
        &[],
    );
    check(
        "de",
        &feed,
        "\"$name left\" = { true = \"$name ging\" }",
        &[
            "error[language.form] \"{ true = \\\"$name ging\\\" }\": there is no form for `false` (`other` is for all that aren't there)",
        ],
    );
    check(
        "de",
        &feed,
        "\"$name added $n photos\" = { femal = \"$name $n\", other = \"$name $n\" }",
        &[
            "error[language.form] \"femal\": the program gives no `femal` with `by` likely: write `female` => \"$name added $n photos\" = { female = \"$name $n\", other = \"$name $n\" }",
        ],
    );
    check(
        "de",
        &feed,
        "\"$name added $n photos\" = { one = \"$name $n\", other = \"$name $n\" }",
        &[
            "error[language.form] \"one\": the program gives no `one` with `by` (it gives `female` and `male`)",
        ],
    );
    // Both: the cases outside, the forms of the number inside, or the other way round with its name.
    check(
        "de",
        &feed,
        "\"$name added $n photos\" = { other = { one = \"$name: ein Bild\", other = \"$name: $n Bilder\" } }",
        &[],
    );
    check(
        "de",
        &feed,
        "\"$name added $n photos\" = { \"$n\" = { one = { other = \"$name: ein Bild\" }, other = { female = \"$name $n\", male = \"$name $n\" } } }",
        &[],
    );
}

#[test]
fn marks_are_closed() {
    let terms = ["Terms: Read <1>this</1> and <2>that</2>"];
    let of = |text: &str| format!("\"Read <1>this</1> and <2>that</2>\" = \"{text}\"");
    let say = |text: &str, what: &str| {
        check(
            "de",
            &terms,
            &of(text),
            &[&format!(
                "{}: {what}",
                format_args!("error[language.mark] {:?}", format!("\"{text}\""))
            )],
        );
    };
    check("de", &terms, &of("<2>Das</2> und <1>dies</1> lesen"), &[]);
    say(
        "<2>Das und <1>dies</1></2> lesen",
        "`<1>` stands inside of `<2>`, and a part has one style",
    );
    say("<1>Das</2>", "`<1>` has to be closed before `</2>`");
    say("<1>Das", "`<1>` isn't closed: `</1>` is missing");
    say("Das</1>", "`</1>` closes nothing");
    say("<3>Das</3>", "the text has no `<3>`");
    say("<1>a</1><1>b</1>", "`<1>` is there twice");
    check(
        "de",
        &terms,
        &of("Alles <1>lesen</1>"),
        &[
            "warning[language.mark] \"\\\"Alles <1>lesen</1>\\\"\": this translation leaves out `<2>`",
        ],
    );
}

#[test]
fn files_have_only_translations() {
    let texts = ["Door: Open", "Bar: Save", "Settings: Settings"];
    check(
        "de",
        &texts,
        "\"Save\" = 3\n\"Open\" = [\"Offen\"]",
        &[
            "error[package.file] \"3\": a translation is a string or a table of forms, and this is a number",
            "error[package.file] \"[\\\"Offen\\\"]\": a translation is a string or a table of forms, and this is a list",
        ],
    );
    check(
        "de",
        &texts,
        "[Door]\nOpen = \"Offen\"\n[Door.Inner]\nSave = \"\"",
        &[
            "error[package.file] \"Inner\": a header names one component, function, type, service or constant, and nothing in it",
        ],
    );
    check(
        "de",
        &["Files: ${ files.size() } files"],
        "\"${files.size()} files\" = \"\"\n\"${ files . size( ) } files\" = \"\"",
        &[
            "error[package.file] \"\\\"${ files . size( ) } files\\\"\": this text is there twice | 0 it is here too",
        ],
    );
    check(
        "de",
        &texts,
        "\"\" = \"Nichts\"",
        &["error[package.file] \"\\\"\\\"\": there is no text to translate here"],
    );
    // A component and a text with the same name.
    let file = check(
        "de",
        &texts,
        "[Settings]\n\"\" = \"Einstellungen\"\n\"Open\" = \"Auf\"",
        &[],
    );
    assert_eq!(file.entries()[0].scope, None);
    assert_eq!(file.entries()[0].text.to_string(), "Settings");
    assert_eq!(file.entries()[1].scope.as_deref(), Some("Settings"));
}

/// All problems of files in several languages, without those that each has by itself.
#[track_caller]
fn check_all(own: &str, texts: &[&str], files: &[(&str, &str)], expected: &[&str]) {
    let texts = program(texts);
    let files: Vec<(File, &str)> = (1..)
        .zip(files)
        .map(|(i, (tag, text))| {
            let (file, problems) = File::read(tag, FileId(i), text, &texts);
            assert_eq!(problems, [], "{tag}");
            (file, *text)
        })
        .collect();
    let read: Vec<File> = files.iter().map(|(file, _)| file.clone()).collect();
    let mut found = names(&read);
    found.extend(problems(&texts, &read, own));
    let found = found.iter().map(|problem| {
        let text = problem
            .span
            .file
            .0
            .checked_sub(1)
            .map_or("", |i| files[i as usize].1);
        shown(problem, text)
    });
    assert_eq!(found.collect::<Vec<_>>(), expected);
}

#[test]
fn texts_without_a_translation_are_counted() {
    let texts = [
        "Bar: Save",
        "Bar: $a / $b",
        "Door: Open",
        "Menu: Open",
        "Menu: Close",
        "Menu: Save",
    ];
    check_all(
        "en",
        &texts,
        &[(
            "de",
            "\"Save\" = \"Sichern\"\n\"Close\" = \"\"\n[Door]\n\"Open\" = \"Offen\"",
        )],
        &[
            "warning[language.missing] program 3: 2 of 3 texts aren't in German | 4 this one too (`mosaic languages de` shows them all, for translating them)",
        ],
    );
    check_all(
        "en",
        &["Bar: Save"],
        &[("pt-PT", "")],
        &[
            "warning[language.missing] program 0: 1 of 1 text isn't in European Portuguese (`mosaic languages pt-PT` shows them all, for translating them)",
        ],
    );
    // The program's own language needs nothing, and a region takes what it lacks from its language.
    let all = "\"Save\" = \"Sichern\"\n\"Close\" = \"Zu\"\n\"Open\" = \"Auf\"";
    check_all(
        "en-US",
        &texts,
        &[
            ("en", ""),
            ("en-GB", ""),
            ("de", all),
            ("de-AT", "\"Save\" = \"Speichern\""),
        ],
        &[],
    );
    let program = program(&texts);
    let file = |tag: &str, text| File::read(tag, DE, text, &program).0;
    let files = [
        file("es", "\"Save\" = \"a\"\n\"Open\" = \"a\""),
        file("es-MX", "\"Save\" = \"c\""),
        file("es-419", "\"Save\" = \"b\"\n\"Close\" = \"b\""),
    ];
    let said = |tag, i: usize| translation(&files, tag, &program.list()[i]).map(Said::to_string);
    assert_eq!(
        [0, 2, 4].map(|i| said("es-MX", i).unwrap_or_default()),
        ["\"c\"", "\"a\"", "\"b\""]
    );
    assert_eq!(
        [0, 2, 4].map(|i| said("es", i).unwrap_or_default()),
        ["\"a\"", "\"a\"", ""]
    );
    assert_eq!(compare(&program, &files[1], &files).missing.len(), 0);
}

/// Two messages about one text would send its reader to two places.
#[test]
fn a_translation_with_a_mistake_is_not_missing() {
    let texts = ["Bar: Hello $name", "Menu: Hello $name", "Menu: Close"];
    let program = program(&texts);
    let count = |text| {
        let (file, problems) = File::read("de", DE, text, &program);
        assert_eq!(problems.len(), 1);
        let files = [file];
        let missing = compare(&program, &files[0], &files).missing;
        missing.iter().map(Vec::len).collect::<Vec<_>>()
    };
    assert_eq!(count("\"Hello $name\" = \"Hallo $nmae\""), [1]);
    // The one for `Bar` says nothing about the other place.
    assert_eq!(count("[Bar]\n\"Hello $name\" = \"Hallo $nmae\""), [1, 1]);
}

#[test]
fn what_is_not_used_is_found() {
    let old = "\"$n files in $folder\" = { \"$n\" = { one = \"Datei in $folder\", other = \"$n Dateien in $folder\" } }";
    let texts = ["Files: $count files in $folder | $count"];
    check_all(
        "de",
        &texts,
        &[("de", old)],
        &[
            "warning[language.unused] \"\\\"$n files in $folder\\\"\": this text isn't in the program | 0 here it is `$count files in $folder` \
         certain: call `$n` `$count` => \"$count files in $folder\" = { \"$count\" = { one = \"Datei in $folder\", other = \"$count Dateien in $folder\" } }",
        ],
    );
    check_all(
        "de",
        &["Bar: Save the file", "Bar: Quit"],
        &[(
            "de",
            "\"Save file\" = \"Sichern\"\n\"Paste\" = \"Einsetzen\"",
        )],
        &[
            "warning[language.unused] \"\\\"Save file\\\"\": this text isn't in the program | 0 this one is nearly the same, and has no translation",
            "warning[language.unused] \"\\\"Paste\\\"\": this text isn't in the program",
        ],
    );
    // The component has another name, or the text went into another one.
    check_all(
        "de",
        &["DoorState: Open"],
        &[("de", "[DoorStatus]\n\"Open\" = \"Offen\"")],
        &[
            "warning[language.unused] \"\\\"Open\\\"\": `DoorStatus` doesn't have this text | 0 it is here, in `DoorState`",
        ],
    );
    check_all(
        "de",
        &["DoorState: Open"],
        &[(
            "de",
            "\"Open\" = \"Auf\"\n[DoorStatus]\n\"Open\" = \"Offen\"",
        )],
        &[
            "warning[language.unused] \"\\\"Open\\\"\": `DoorStatus` doesn't have this text | 0 it is here",
        ],
    );
    // Two holes that are one now are more than a new name.
    check_all(
        "de",
        &["A: $a of $a"],
        &[("de", "\"$b of $c\" = \"$b von $c\"")],
        &["warning[language.unused] \"\\\"$b of $c\\\"\": this text isn't in the program"],
    );
}

#[test]
fn a_number_needs_its_forms_in_all_languages() {
    let texts = ["Files: $count files | $count"];
    let en = "\"$count files\" = { one = \"$count file\", other = \"$count files\" }";
    let de = "\"$count files\" = \"$count Dateien\"";
    let ja = "\"$count files\" = \"${count}ファイル\"";
    let ru = "\"$count files\" = { one = \"$count файл\", few = \"$count файла\", many = \"$count файлов\" }";
    check_all(
        "en",
        &texts,
        &[("de", de), ("en", en), ("ja", ja), ("ru", ru)],
        &[
            "error[language.form] \"\\\"$count Dateien\\\"\": in English, `$count` has forms here, and German needs them too: `one` and `other`",
        ],
    );
    check_all("en", &texts, &[("de", de), ("ru", ru)], &[]);
}

/// "1 star" and "1.0 stars".
#[test]
fn forms_go_by_what_is_shown() {
    let stars = ["Shop: $stars stars | $stars.1"];
    let of = |forms: &str| format!("\"$stars stars\" = {{ {forms} }}");
    check("en", &stars, &of("other = \"$stars stars\""), &[]);
    check(
        "en",
        &stars,
        &of("0 = \"No stars\", one = \"$stars star\", other = \"$stars stars\""),
        &[],
    );
    check(
        "fr",
        &stars,
        &of("other = \"$stars étoiles\""),
        &[
            "error[language.form] \"{ other = \\\"$stars étoiles\\\" }\": French needs the form `one`, for 0.0, 0.1, 0.2, …",
        ],
    );
    check(
        "ru",
        &stars,
        &of("one = \"$stars звезда\", few = \"$stars звезды\", many = \"$stars звёзд\""),
        &[
            "error[language.form] \"{ one = \\\"$stars звезда\\\", few = \\\"$stars звезды\\\", many = \\\"$stars звёзд\\\" }\": Russian needs the form `other`, for 0.0, 0.1, 0.2, …",
        ],
    );
    check(
        "fr",
        &["Page: $views views | $views.short"],
        "\"$views views\" = { one = \"$views vue\", other = \"$views vues\" }",
        &[
            "error[language.form] \"{ one = \\\"$views vue\\\", other = \\\"$views vues\\\" }\": French needs the form `many`, for 1M, 1.1M, 1.2M, …",
        ],
    );
    let en = of("0 = \"No stars\", other = \"$stars stars\"");
    let plain = |text: &str| format!("\"$stars stars\" = \"{text}\"");
    check_all(
        "en",
        &stars,
        &[
            ("de", &plain("$stars Sterne")),
            ("en", &en),
            ("fr", &plain("$stars étoiles")),
        ],
        &[
            "error[language.form] \"\\\"$stars étoiles\\\"\": in English, `$stars` has forms here, and French needs them too: `one` and `other`",
        ],
    );
}

/// What `mosaic languages --add` writes.
#[test]
fn translators_start_with_the_forms_of_their_language() {
    for (tag, text, expected) in [
        (
            "de",
            "A: $count files | $count",
            r#"{ one = "", other = "" }"#,
        ),
        (
            "ru",
            "A: $count files | $count",
            r#"{ one = "", few = "", many = "" }"#,
        ),
        // "1,0 Sterne" is like all others.
        ("de", "A: $stars stars | $stars.1", r#""""#),
        ("ja", "A: $count files | $count", r#""""#),
        (
            "ru",
            "A: ${count}個のファイル | $count",
            r#"{ one = "", few = "", many = "" }"#,
        ),
        // Nothing is counted.
        ("de", "A: Page $page | $page", r#""""#),
        ("de", "A: $size (large) | $size", r#""""#),
        // Somebody has to decide which one it goes by.
        ("de", "A: $done of $count files | $done $count", r#""""#),
        ("de", "A: $count photos | $count female male", r#""""#),
        ("de", "A: $name left", r#""""#),
        ("xx", "A: $count files | $count", r#""""#),
    ] {
        assert_eq!(
            used(text, 0).to_fill(tag).to_string(),
            expected,
            "{tag} {text}"
        );
    }
}

#[test]
fn files_are_named_after_languages() {
    let check = |tag: &str, expected: &str| {
        let problem = tag_problem(tag).map(|problem| problem.diagnostic(Span::new(DE, 0, 0)));
        let shown = problem.map(|problem| shown(&problem, ""));
        let shown = shown
            .as_deref()
            .map(|s| s.trim_start_matches("error[language.unknown] \"\": "));
        assert_eq!(shown, Some(expected).filter(|e| !e.is_empty()), "{tag}");
    };
    for tag in [
        "de",
        "de-AT",
        "pt-BR",
        "zh-Hans",
        "zh-Hant-HK",
        "es-419",
        "en-001",
        "fil",
        "sr-Latn",
    ] {
        check(tag, "");
    }
    check("german", "`german` isn't a language (German is `de`)");
    check("Deutsch", "`Deutsch` isn't a language (German is `de`)");
    check("germn", "`germn` isn't a language (German is `de`)");
    check("gr", "`gr` isn't a language (Greek is `el`)");
    check("jp", "`jp` isn't a language (Japanese is `ja`)");
    check("xx", "`xx` isn't a language");
    check(
        "de_AT",
        "the tag of this language isn't written `de_AT` (Austrian German is `de-AT`)",
    );
    check(
        "ZH-hant-tw",
        "the tag of this language isn't written `ZH-hant-tw` (Traditional Chinese is `zh-Hant-TW`)",
    );
    check("en-UK", "`UK` isn't a region (British English is `en-GB`)");
    check("de-XX", "`XX` isn't a region");
    check_all(
        "en",
        &["A: b"],
        &[("de", "\"b\" = \"c\""), ("de-DE", "")],
        &["error[package.file] \"\": `de` and `de-DE` are the same language"],
    );
}

// Changes.

fn new(scope: Option<&str>, text: &str, said: &str) -> New {
    let texts = Texts::default();
    let line = format!("{} = {said}", mosaic_package::toml::quote(text));
    let (file, problems) = File::read("de", DE, &line, &texts);
    assert_eq!(problems, []);
    New {
        scope: scope.map(str::to_owned),
        text: Message::read(text).expect("no hole is open"),
        said: file.entries()[0].said.clone(),
    }
}

/// Sets translations, with both kinds of line breaks.
#[track_caller]
fn assert_set(before: &str, new: &[New], after: &str) {
    assert_eq!(set(before, new).as_deref(), Some(after));
    let windows = |text: &str| text.replace('\n', "\r\n");
    // A file without any line has none to show how it wants them.
    if before.contains('\n') {
        assert_eq!(set(&windows(before), new), Some(windows(after)));
    }
}

#[track_caller]
fn assert_removed(before: &str, old: &[(Option<&str>, &str)], after: &str) {
    let texts: Vec<Message> = old
        .iter()
        .map(|(_, text)| Message::read(text).expect("no hole is open"))
        .collect();
    let old: Vec<(Option<&str>, &Message)> =
        old.iter().map(|(scope, _)| *scope).zip(&texts).collect();
    assert_eq!(remove(before, &old).as_deref(), Some(after));
    let windows = |text: &str| text.replace('\n', "\r\n");
    assert_eq!(remove(&windows(before), &old), Some(windows(after)));
}

#[test]
fn translations_are_added() {
    let save = new(None, "Save", "\"Sichern\"");
    let open = new(Some("Door"), "Open", "\"Offen\"");
    let files = new(
        None,
        "$n files",
        "{ one = \"$n Datei\", other = \"$n Dateien\" }",
    );
    assert_set(
        "",
        &[save.clone(), open.clone(), files],
        "\"Save\" = \"Sichern\"\n\"$n files\" = { one = \"$n Datei\", other = \"$n Dateien\" }\n\n[Door]\n\"Open\" = \"Offen\"\n",
    );
    // Those without a component stand before the first header, and a comment stays with it.
    assert_set(
        "# German\n\n# Doors\n[Door]\n\"Close\" = \"Zu\" # !\n\n[Bar]\nx = \"y\"\n",
        &[save.clone(), open.clone()],
        "# German\n\n\"Save\" = \"Sichern\"\n\n# Doors\n[Door]\n\"Close\" = \"Zu\" # !\n\"Open\" = \"Offen\"\n\n[Bar]\nx = \"y\"\n",
    );
    assert_set(
        "# German\n[Door]\n",
        &[save.clone(), open.clone()],
        "# German\n\"Save\" = \"Sichern\"\n\n[Door]\n\"Open\" = \"Offen\"\n",
    );
    assert_set(
        "\"Quit\" = \"Beenden\"",
        std::slice::from_ref(&save),
        "\"Quit\" = \"Beenden\"\n\"Save\" = \"Sichern\"\n",
    );
    // In the way of the others.
    assert_set(
        "Door.\"Close\" = \"Zu\"\n\"Quit\" = \"\"\n",
        std::slice::from_ref(&open),
        "Door.\"Close\" = \"Zu\"\nDoor.\"Open\" = \"Offen\"\n\"Quit\" = \"\"\n",
    );
    assert_set(
        "[Door.\"$n doors\"]\none = \"\"\nother = \"\"\n",
        std::slice::from_ref(&open),
        "[Door.\"$n doors\"]\none = \"\"\nother = \"\"\n\n[Door]\n\"Open\" = \"Offen\"\n",
    );
    assert_set(
        "",
        &[new(Some("Größe"), "a \"b\"", "\"\"")],
        "[\"Größe\"]\n\"a \\\"b\\\"\" = \"\"\n",
    );
}

#[test]
fn translations_are_changed() {
    let save = new(None, "Save", "\"Sichern\"");
    assert_set(
        "# Buttons\nSave   =   'Speichern' # for now\n\"Quit\" = \"\"\n",
        std::slice::from_ref(&save),
        "# Buttons\nSave   =   \"Sichern\" # for now\n\"Quit\" = \"\"\n",
    );
    let files = new(
        None,
        "${ n } files",
        "{ \"$n\" = { one = \"Eine\", other = \"$n Dateien\" } }",
    );
    assert_set(
        "\"$n files\" = \"\"\n",
        std::slice::from_ref(&files),
        "\"$n files\" = { \"$n\" = { one = \"Eine\", other = \"$n Dateien\" } }\n",
    );
    // With a header of its own, it comes back as one line.
    assert_set(
        "\"Quit\" = \"\"\n\n[\"$n files\"]\none = \"\"\nother = \"\"\n",
        &[files],
        "\"Quit\" = \"\"\n\"$n files\" = { \"$n\" = { one = \"Eine\", other = \"$n Dateien\" } }\n",
    );
    // The last one counts.
    assert_set(
        "",
        &[new(None, "Save", "\"a\""), save],
        "\"Save\" = \"Sichern\"\n",
    );
    assert_eq!(set("\"Save\" = ", &[]), None);
}

/// TOML has one place for `[Settings]` and `"Settings" = …`.
#[test]
fn components_and_texts_can_have_the_same_name() {
    let text = new(None, "Settings", "\"Einstellungen\"");
    let inside = new(Some("Settings"), "Open", "\"Auf\"");
    let both = "[Settings]\n\"\" = \"Einstellungen\"\n\"Open\" = \"Auf\"\n";
    assert_set(
        "",
        &[text.clone(), inside.clone()],
        "[Settings]\n\"Open\" = \"Auf\"\n\"\" = \"Einstellungen\"\n",
    );
    assert_set(
        "\"Settings\" = \"Einstellungen\"\n",
        std::slice::from_ref(&inside),
        both,
    );
    assert_set(
        "[Settings]\n\"\" = \"\"\n\"Open\" = \"Auf\"\n",
        std::slice::from_ref(&text),
        both,
    );
    assert_removed(
        both,
        &[(None, "Settings")],
        "[Settings]\n\"Open\" = \"Auf\"\n",
    );
    assert_removed(
        both,
        &[(Some("Settings"), "Open")],
        "[Settings]\n\"\" = \"Einstellungen\"\n",
    );
    assert_removed(both, &[(Some("Settings"), "Open"), (None, "Settings")], "");
}

#[test]
fn translations_are_taken_out() {
    let text = "# German\n\n# Buttons\n\"Save\" = \"Sichern\"\n\"Quit\" = \"Beenden\"\n\n# Only one\n\"Copy\" = \"Kopieren\"\n\n# Doors\n[Door]\n\"Open\" = \"Offen\"\n\n[Bar]\nx = \"y\"\n";
    // The comment is about both, until one is left.
    assert_removed(
        text,
        &[(None, "Save")],
        &text.replace("\"Save\" = \"Sichern\"\n", ""),
    );
    assert_removed(
        text,
        &[(None, "Copy")],
        &text.replace("# Only one\n\"Copy\" = \"Kopieren\"\n\n", ""),
    );
    assert_removed(
        text,
        &[(None, "Quit"), (None, "Save")],
        &text.replace(
            "# Buttons\n\"Save\" = \"Sichern\"\n\"Quit\" = \"Beenden\"\n\n",
            "",
        ),
    );
    // A header with nothing under it goes too.
    assert_removed(
        text,
        &[(Some("Door"), "Open")],
        &text.replace("# Doors\n[Door]\n\"Open\" = \"Offen\"\n\n", ""),
    );
    assert_removed(
        text,
        &[(Some("Bar"), "x")],
        &text.replace("\n[Bar]\nx = \"y\"\n", ""),
    );
    assert_removed(
        "[\"$n files\"]\none = \"a\"\n# b\nother = \"c\"\n\n[Bar]\nx = \"y\"\n",
        &[(None, "$n files")],
        "[Bar]\nx = \"y\"\n",
    );
    assert_eq!(
        remove(text, &[(None, &Message::read("Open").expect("no hole"))]),
        None
    );
}

/// Whatever a file looks like, translations can be added, changed and taken out, and everything else stays.
#[test]
fn all_ways_to_write_a_file_can_be_changed() {
    let mut state = 1_u64;
    let mut random = |count: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(state >> 33).expect("31 bits") % count
    };
    let texts = ["Open", "Save", "Door", "$n files", "a \"b\"", "c.d", "x"];
    let scopes = [None, Some("Door"), Some("Bar"), Some("Größe")];
    let y = || Said::Text(Message::read("y").expect("no hole"));
    for round in 0..20_000 {
        // The entries under each header, in one of the ways to write them.
        let mut text = String::new();
        let mut known: Vec<(Option<&str>, &str)> = Vec::new();
        for (i, scope) in scopes.iter().enumerate() {
            let way = random(4);
            if i > 0 && way == 0 {
                continue;
            }
            let mut inside = String::new();
            let mut tables = String::new();
            for name in &texts {
                let has_scope = i == 0 && scopes.contains(&Some(name));
                if random(3) > 0 || has_scope {
                    continue;
                }
                known.push((*scope, name));
                let key = match random(2) {
                    0 if !name.contains([' ', '.', '$']) => (*name).to_owned(),
                    _ => mosaic_package::toml::quote(name),
                };
                let before = scope.filter(|_| way == 1).map(|s| format!("\"{s}\"."));
                let before = before.unwrap_or_default();
                match random(6) {
                    0 => inside += "# about it\n",
                    1 => inside += "\n",
                    _ => {}
                }
                // A single word with a table is a component.
                let is_name = i == 0 && name.chars().all(char::is_alphabetic);
                match random(5) {
                    0 | 1 if is_name => inside += &format!("{key} = ''\n"),
                    0 if i == 0 => {
                        tables += &format!(
                            "\n[{}]\none = \"a\"\nother = 'b' # c\n",
                            mosaic_package::toml::quote(name)
                        )
                    }
                    0 if way > 1 => {
                        let scope = scope.expect("the first is without");
                        tables += &format!(
                            "[\"{scope}\".{}]\none = \"a\"\nother = \"b\"\n",
                            mosaic_package::toml::quote(name)
                        );
                    }
                    1 => {
                        inside +=
                            &format!("{before}{key}.one = \"a\"\n{before}{key}.other = \"b\"\n")
                    }
                    2 => inside += &format!("{before}{key} = {{one=\"a\",other='b'}} # d\n"),
                    _ => inside += &format!("{before}{key}  =  'a'\n"),
                }
            }
            match scope {
                // Dots belong to the lines without a header, so they have to stand before the first one.
                Some(_) if way == 1 => text = inside + &text,
                Some(scope) => text += &format!("\n# {scope}\n[\"{scope}\"]\n{inside}{tables}"),
                None => text += &(inside + &tables),
            }
        }
        if mosaic_package::toml::read(DE, &text)
            .1
            .iter()
            .any(Diagnostic::is_error)
        {
            continue;
        }
        if random(2) == 0 {
            text = text.replace('\n', "\r\n");
        }
        let changes: Vec<New> = (0..1 + random(3))
            .map(|_| New {
                scope: scopes[random(4)].map(str::to_owned),
                text: Message::read(texts[random(7)]).expect("no hole is open"),
                said: match random(3) {
                    0 => Said::Nothing,
                    1 => y(),
                    _ => Said::Forms(Forms {
                        by: None,
                        cases: vec![(Case::Form(Form::One), y()), (Case::Form(Form::Other), y())],
                    }),
                },
            })
            .collect();
        let changed = set(&text, &changes);
        assert!(changed.is_some(), "{round}: {changes:?} in\n{text}");
        let old: Vec<(Option<&str>, Message)> = known
            .iter()
            .filter(|_| random(2) == 0)
            .map(|(scope, text)| (*scope, Message::read(text).expect("no hole is open")))
            .collect();
        let old: Vec<(Option<&str>, &Message)> =
            old.iter().map(|(scope, text)| (*scope, text)).collect();
        let changed = remove(&text, &old);
        assert!(changed.is_some(), "{round}: {old:?} in\n{text}");
        let changed = changed.unwrap_or_default();
        if text.contains('\r') {
            assert_eq!(
                changed.matches('\n').count(),
                changed.matches("\r\n").count()
            );
        }
    }
}

#[test]
#[ignore = "measures"]
fn large_files() {
    let texts: Vec<Used> = (0..5000)
        .map(|i| {
            used(
                &format!(
                    "C{}: Text number {i} with $count things of ${{the.place(\"{i}\")}} | $count",
                    i % 200
                ),
                i,
            )
        })
        .collect();
    let list: Vec<New> = texts
        .iter()
        .map(|used| New {
            scope: used.scope.clone().filter(|_| used.at.start % 5 == 0),
            text: used.text.clone(),
            said: Said::Text(used.text.clone()),
        })
        .collect();
    let texts = Texts::new(texts);
    let time = |what: &str, start: std::time::Instant| println!("{what} {:?}", start.elapsed());
    let start = std::time::Instant::now();
    let text = set("", &list).expect("it is empty");
    time("add", start);
    println!("{} bytes", text.len());
    let start = std::time::Instant::now();
    let same = set(&text, &list).expect("there are no mistakes");
    time("set", start);
    assert_eq!(same, text);
    let start = std::time::Instant::now();
    let (file, found) = File::read("de", DE, &text, &texts);
    time("read", start);
    assert_eq!(found, []);
    let files = [file];
    let start = std::time::Instant::now();
    assert_eq!(problems(&texts, &files, "en").len(), 0);
    time("problems", start);
    let start = std::time::Instant::now();
    let half: Vec<(Option<&str>, &Message)> = list
        .iter()
        .step_by(2)
        .map(|new| (new.scope.as_deref(), &new.text))
        .collect();
    let text = remove(&text, &half).expect("all are there");
    time("remove", start);
    let (file, _) = File::read("de", DE, &text, &texts);
    let start = std::time::Instant::now();
    let lacking = problems(&texts, &[file], "en");
    time("problems", start);
    assert_eq!(lacking[0].message, "2500 of 5000 texts aren't in German");
    // All texts are others now.
    let old: Vec<Used> = texts
        .list()
        .iter()
        .map(|used| Used {
            text: Message::read(&used.text.to_string().replace("number", "No. ")).expect("closed"),
            ..used.clone()
        })
        .collect();
    let old = Texts::new(old);
    let start = std::time::Instant::now();
    assert_eq!(problems(&old, &files, "en").len(), 5001);
    time("all are unused", start);
}
