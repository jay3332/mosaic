//! A garden in several languages.

use super::*;
use crate::testing::TestFolder;

const MANIFEST: &str = "name = \"garden\"\nversion = \"1.0.0\"\n";

const GARDEN: &str = r#"export enum Gender { case female, case male }

app Garden { title = "My garden"; window Main { Page(plants: 3, by: .female, name: raw "Ana") } }

component Page {
  property plants: int
  property by: Gender
  property name: string
  Column {
    Heading("Your garden", level: 1)
    Text("$plants plants need water")
    Text("$name planted a tree".by(by))
    Status(is_open: plants > 2)
    Text(raw "GitHub")
  }
}

component Status {
  property is_open: bool
  Column {
    Text(if is_open { "Open" } else { "Closed" })
    Text(if is_open { "Closed for guests" } else { "Come in" })
  }
}
import std.ui.{Heading}
"#;

const GERMAN: &str = r#""My garden" = "Mein Garten"
"Your garden" = "Dein Garten"
"$plants plants need water" = { one = "Eine Pflanze braucht Wasser", other = "$plants Pflanzen brauchen Wasser" }
"$name planted a tree" = "$name hat einen Baum gepflanzt"

[Status]
"Open" = "Offen"
"Closed" = "Zu"
"Closed for guests" = "Für Gäste geschlossen"
"Come in" = "Nur herein"
"#;

fn garden(files: &[(&str, &str)]) -> (TestFolder, Workspace) {
    let folder = TestFolder::new(&[("mosaic.toml", MANIFEST), ("src/main.mos", GARDEN)]);
    for (path, text) in files {
        folder.write(path, text);
    }
    let workspace = Workspace::open(folder.path()).unwrap();
    (folder, workspace)
}

/// Text for people, with the paths as they are in the folder of the package.
fn text(folder: &TestFolder, answer: &dyn Answer) -> String {
    let there = format!("{}/", shown(folder.path()));
    answer.text(Style::default()).replace(&there, "")
}

#[test]
fn a_program_gets_its_first_language() {
    let (folder, mut workspace) = garden(&[]);
    let all = languages(&workspace).unwrap();
    assert_eq!(
        text(&folder, &all),
        "en  English, in which the program is written\n\n\
         mosaic languages --add de adds a language, here German\n"
    );

    let added = add(&mut workspace, "ru").unwrap();
    assert_eq!(
        text(&folder, &added),
        "made languages/ru.toml for Russian, with 8 texts to be filled in\n\
         mosaic languages ru shows where they are and what they are for\n"
    );
    // Those of `raw` aren't there, and a number has the forms that Russian needs.
    assert_eq!(
        folder.read("languages/ru.toml"),
        r#""My garden" = ""
"Your garden" = ""
"$plants plants need water" = { one = "", few = "", many = "" }
"$name planted a tree" = ""
"Open" = ""
"Closed" = ""
"Closed for guests" = ""
"Come in" = ""
"#
    );
    let all = languages(&workspace).unwrap();
    assert_eq!(
        text(&folder, &all),
        "en  English, in which the program is written: 8 texts\n\
         ru  Russian: 8 of 8 texts missing\n\n\
         mosaic languages ru shows what is missing\n"
    );

    // Doing it again changes nothing, and new texts are added to those that are there.
    let added = add(&mut workspace, "ru").unwrap();
    assert_eq!(
        text(&folder, &added),
        "languages/ru.toml has all texts already\n"
    );
    folder.write("src/main.mos", GARDEN.replace("Come in", "Welcome"));
    workspace.refresh().unwrap();
    let added = add(&mut workspace, "ru").unwrap();
    assert_eq!(
        text(&folder, &added),
        "added 1 text to languages/ru.toml, to be filled in\n\
         mosaic languages ru shows where they are and what they are for\n"
    );
    let file = folder.read("languages/ru.toml");
    assert!(
        file.ends_with("\"Come in\" = \"\"\n\"Welcome\" = \"\"\n"),
        "{file}"
    );
}

#[test]
fn translators_see_what_a_text_is_for() {
    let german = GERMAN
        .replace("\"Your garden\" = \"Dein Garten\"\n", "")
        .replace("\"Closed for guests\"", "\"Closed for all guests\"");
    let german = german.replace("\"$plants plants need", "\"$plants plants wanted")
        + "\"Bye\" = \"Tschüs\"\n";
    let (folder, workspace) = garden(&[("languages/de.toml", &german)]);
    let mut lacking = missing(&workspace, "de").unwrap();
    // Lines are broken by the length of what is in them.
    for text in &mut lacking.missing {
        for place in &mut text.places {
            assert_eq!(place.file, shown(&folder.join("src/main.mos")));
            place.file = "src/main.mos".into();
        }
    }
    assert_eq!(
        text(&folder, &lacking),
        r#"3 of 8 texts aren't in German: languages/de.toml

"Your garden"
  src/main.mos:10:13  text of Heading in Page, before "$plants plants need water"

"$plants plants need water"
  src/main.mos:11:10  text in Page, between "Your garden" and "$name planted a tree"
  $plants             one for 1; other for 0, 2, 3, …
  before              "$plants plants wanted water" = { one = "Eine Pflanze braucht Wasser", other =
                      "$plants Pflanzen brauchen Wasser" }

"Closed for guests"
  src/main.mos:22:23  text in Status, between "Closed" and "Come in"
  before              "Closed for all guests" = "Für Gäste geschlossen"

1 translation isn't used: "Bye" in Status. mosaic languages de --tidy takes this out

mosaic languages --add de writes what is missing into the file, to be filled in
"#
    );
    let json = lacking.json();
    let first = |json: &Json, key: &str| match json.at(key) {
        Some(Json::Arr(list)) => list[0].clone(),
        other => panic!("{key} is {other:?}"),
    };
    assert_eq!(
        first(&json, "missing").to_string(),
        r#"{"text":"Your garden","places":[{"file":"src/main.mos","line":10,"column":13,"scope":"Page","role":"text of Heading","previous":null,"next":"$plants plants need water"}],"numbers":[],"by":[],"before":null,"in_file":false}"#
    );
    assert_eq!(
        first(&json, "unused").to_string(),
        r#"{"text":"$plants plants wanted water","scope":null,"translation":{"one":"Eine Pflanze braucht Wasser","other":"$plants Pflanzen brauchen Wasser"}}"#
    );

    let (folder, workspace) = garden(&[("languages/de.toml", GERMAN)]);
    // However somebody writes it.
    for tag in ["de", "DE"] {
        let lacking = missing(&workspace, tag).unwrap();
        assert_eq!(
            text(&folder, &lacking),
            "all 8 texts are in German: languages/de.toml\n"
        );
    }
}

/// A translation with forms for a gender that only one place gives is of no use at the other.
#[test]
fn a_place_that_needs_its_own_translation_gets_it() {
    let main = GARDEN.replace("    Text(raw \"GitHub\")", "    News(name: name)")
        + "\ncomponent News {\n  property name: string\n  Text(\"$name planted a tree\")\n}\n";
    let german = GERMAN.replace(
        "\"$name hat einen Baum gepflanzt\"",
        "{ female = \"Sie, $name\", male = \"Er, $name\" }",
    );
    let (folder, mut workspace) =
        garden(&[("languages/de.toml", &german), ("src/main.mos", &main)]);
    let lacking = missing(&workspace, "de").unwrap();
    assert_eq!(lacking.missing.len(), 1);
    assert_eq!(lacking.missing[0].places[0].scope.as_deref(), Some("News"));
    let added = add(&mut workspace, "de").unwrap();
    assert_eq!(added.added, ["$name planted a tree"]);
    let file = folder.read("languages/de.toml");
    assert_eq!(
        file,
        format!("{german}\n[News]\n\"$name planted a tree\" = \"\"\n")
    );
    assert!(add(&mut workspace, "de").unwrap().added.is_empty());
}

#[test]
fn regions_have_only_what_is_different() {
    let (folder, mut workspace) = garden(&[("languages/de.toml", GERMAN)]);
    let added = add(&mut workspace, "de-AT").unwrap();
    assert_eq!(
        text(&folder, &added),
        "made languages/de-AT.toml for Austrian German. It is empty: write into it only what is different from languages/de.toml\n"
    );
    assert_eq!(folder.read("languages/de-AT.toml"), "");
    let added = add(&mut workspace, "en-GB").unwrap();
    assert_eq!(added.rest, Rest::Program);
    folder.write("languages/en-GB.toml", "\"Tree\" = \"Bush\"\n");
    folder.write("languages/en.toml", "\"$plants plants need water\" = { one = \"One plant needs water\", other = \"$plants plants need water\" }\n");
    // What is missing in `de` isn't also missing in `de-AT`.
    folder.write(
        "languages/de.toml",
        GERMAN.replace("\"Dein Garten\"", "\"\""),
    );
    workspace.refresh().unwrap();
    let mut all = languages(&workspace).unwrap();
    for file in &mut all.files {
        if let Rest::File(above) = &mut file.rest {
            // Lines are broken by the length of what is in them.
            *above = above.replace(&format!("{}/", shown(folder.path())), "");
        }
    }
    assert_eq!(
        text(&folder, &all),
        "en     English, in which the program is written: 8 texts\n\
         de     German: 1 of 8 texts missing\n\
         de-AT  Austrian German: takes the rest from languages/de.toml\n\
         en-GB  British English: takes the rest from languages/en.toml, 1 not used\n\n\
         mosaic languages de shows what is missing\n"
    );
    let austria = missing(&workspace, "de-AT").unwrap();
    assert!(austria.missing.is_empty());
}

#[test]
fn what_is_not_used_is_taken_out() {
    let german = GERMAN.replace("[Status]", "[Fence]\n\"Open\" = \"Auf\"\n\n[Status]")
        + "\"Bye\" = \"Tschüs\"\n";
    let french = "\"Come inn\" = \"Entrez\"\n\"Go\" = \"\"\n";
    let (folder, mut workspace) = garden(&[
        ("languages/de.toml", &german),
        ("languages/fr.toml", french),
        ("languages/it.toml", "\"Bye\" = \"Ciao\"\n"),
    ]);
    let tidied = tidy(&mut workspace, Some("de")).unwrap();
    assert_eq!(
        text(&folder, &tidied),
        "removed \"Open\" in Fence from languages/de.toml\n\
         removed \"Bye\" in Status from languages/de.toml\n"
    );
    assert_eq!(folder.read("languages/de.toml"), GERMAN);
    let tidied = tidy(&mut workspace, None).unwrap();
    assert_eq!(
        text(&folder, &tidied),
        "removed \"Go\" from languages/fr.toml\n\
         kept \"Come inn\" in languages/fr.toml, for whoever translates \"Come in\"\n\
         removed \"Bye\" from languages/it.toml\n"
    );
    assert_eq!(
        folder.read("languages/fr.toml"),
        "\"Come inn\" = \"Entrez\"\n"
    );
    assert_eq!(folder.read("languages/it.toml"), "");
    // When the text has its translation, nobody needs the old one.
    folder.write(
        "languages/fr.toml",
        format!("{french}\"Come in\" = \"Entrez\"\n"),
    );
    workspace.refresh().unwrap();
    tidy(&mut workspace, None).unwrap();
    assert_eq!(
        folder.read("languages/fr.toml"),
        "\"Come in\" = \"Entrez\"\n"
    );
    assert_eq!(
        text(&folder, &tidy(&mut workspace, None).unwrap()),
        "all translations are used\n"
    );
}

#[test]
fn wrong_uses_are_explained() {
    let (folder, mut workspace) = garden(&[("languages/de.toml", GERMAN)]);
    let mut said = |tag: &str| {
        let failure = add(&mut workspace, tag).unwrap_err();
        assert_eq!(failure.exit, Exit::Usage);
        format!("{}. {}", failure.message, failure.hints.join(" "))
    };
    assert_eq!(said("german"), "`german` isn't a language. German is `de`.");
    assert_eq!(
        said("de_AT"),
        "the tag of this language isn't written `de_AT`. Austrian German is `de-AT`."
    );
    assert_eq!(
        said("qx"),
        "`qx` isn't a language. Write a tag such as `de`, `pt-BR` or `zh-Hant`."
    );
    assert!(said("en").starts_with("`garden` is written in English. "));
    let failure = missing(&workspace, "fr").unwrap_err();
    assert_eq!(failure.message, "`garden` has no French");
    assert_eq!(failure.hints, ["`mosaic languages --add fr` adds it."]);

    // Nothing is taken out while it isn't known what the program has.
    let broken = GARDEN.replace("Status(is_open", "Statu(is_open");
    folder.write("src/main.mos", broken);
    workspace.refresh().unwrap();
    for failure in [
        languages(&workspace).unwrap_err(),
        add(&mut workspace, "de").unwrap_err(),
        add(&mut workspace, "fr").unwrap_err(),
        tidy(&mut workspace, None).unwrap_err(),
    ] {
        assert_eq!(
            failure.message,
            "nobody knows the texts of `garden` while it has mistakes"
        );
        assert_eq!(failure.exit, Exit::Problem);
    }
    assert_eq!(folder.read("languages/de.toml"), GERMAN);
    assert!(!folder.join("languages/fr.toml").exists());

    // A file with mistakes is left alone, and all others can be changed.
    folder.write("src/main.mos", GARDEN);
    let file = format!("{GERMAN}\"Bye\" = \"Tschüs\"\n\"Open = \"\n");
    folder.write("languages/de.toml", &file);
    workspace.refresh().unwrap();
    let failure = tidy(&mut workspace, None).unwrap_err();
    assert!(
        failure
            .message
            .ends_with("has mistakes, so it was left alone"),
        "{failure:?}"
    );
    assert_eq!(folder.read("languages/de.toml"), file);
    assert!(add(&mut workspace, "fr").is_ok());

    let alone = TestFolder::new(&[("a.mos", "export component A { Text(\"Hello\") }\n")]);
    let mut workspace = Workspace::open(&alone.join("a.mos")).unwrap();
    let failure = add(&mut workspace, "de").unwrap_err();
    assert_eq!(
        failure.message,
        "a file by itself can't have other languages"
    );
}

#[test]
fn names_of_languages_for_completion() {
    let (_folder, workspace) =
        garden(&[("languages/de.toml", GERMAN), ("languages/pt-PT.toml", "")]);
    let known: Vec<String> = known(&workspace).into_iter().map(|l| l.name).collect();
    assert_eq!(known, ["German", "European Portuguese"]);
    let all = all();
    assert!(all.len() > 100 && all.iter().any(|language| language.tag == "de"));
}
