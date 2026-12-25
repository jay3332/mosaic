//! `languages`.

use mosaic_base::json::Json;

use crate::common::{Folder, MANIFEST};

const MAIN: &str = "app Small { title = \"Notes\"  window Main { Page(count: 3) } }\n\n\
    component Page {\n  property count: int\n  Text(\"$count notes\")\n}\n";

/// From nothing to a program in two languages, as an agent does it.
#[test]
fn a_program_is_translated() {
    let folder = Folder::package(MAIN);
    let text = folder.run(&["languages"]).ended(0);
    assert!(
        text.contains("mosaic languages --add de adds a language"),
        "{text}"
    );
    let text = folder.run(&["languages", "--add", "de"]).ended(0);
    assert_eq!(
        text,
        "made languages/de.toml for German, with 2 texts to be filled in\n\
         mosaic languages de shows where they are and what they are for\n"
    );
    let file = "\"Notes\" = \"\"\n\"$count notes\" = { one = \"\", other = \"\" }\n";
    assert_eq!(folder.read("languages/de.toml"), file);

    let json = folder.run(&["languages", "de", "--json"]).json(0);
    let Some(Json::Arr(missing)) = json.at("missing") else {
        panic!("{json}");
    };
    assert_eq!(
        missing[1].to_string(),
        r#"{"text":"$count notes","places":[{"file":"src/main.mos","line":5,"column":8,"scope":"Page","role":"text","previous":null,"next":null}],"numbers":[{"hole":"$count","forms":[{"form":"one","numbers":["1"]},{"form":"other","numbers":["0","2","3"]}]}],"by":[],"before":null,"in_file":true}"#
    );
    let german = "\"Notes\" = \"Notizen\"\n\
        \"$count notes\" = { one = \"Eine Notiz\", other = \"$count Notizen\" }\n";
    folder.write("languages/de.toml", format!("{german}\"Old\" = \"Alt\"\n"));
    let text = folder.run(&["languages"]).ended(0);
    assert_eq!(
        text,
        "en  English, in which the program is written: 2 texts\n\
         de  German: has all 2 texts, 1 not used\n\n\
         mosaic languages --tidy takes out what isn't used\n"
    );
    let text = folder.run(&["languages", "--tidy"]).ended(0);
    assert_eq!(text, "removed \"Old\" from languages/de.toml\n");
    assert_eq!(folder.read("languages/de.toml"), german);
    folder.run(&["check"]).ended(0);
}

#[test]
fn other_folders_and_wrong_uses() {
    let folder = Folder::new(&[("a/mosaic.toml", MANIFEST), ("a/src/main.mos", MAIN)]);
    let text = folder
        .run(&["languages", "--in", "a", "--add", "fr"])
        .ended(0);
    assert!(text.starts_with("made a/languages/fr.toml"), "{text}");
    for (words, expected) in [
        (
            &["languages", "de", "--add", "fr"][..],
            "Run `mosaic languages --add fr` alone.",
        ),
        (
            &["languages", "--tidy", "--add", "fr"],
            "Run `mosaic languages --add fr` alone.",
        ),
        (
            &["languages", "--in", "a", "de"],
            "`mosaic languages --add de` adds it.",
        ),
        (&["languages", "--in", "a", "french"], "French is `fr`."),
        (&["translations"], "Is it `mosaic languages`?"),
    ] {
        let text = folder.run(words).ended(2);
        assert!(text.contains(expected), "{words:?}: {text}");
    }
    folder.write("a/src/main.mos", MAIN.replace("Page(", "Pag("));
    let ran = folder.run(&["languages", "--in", "a", "--tidy"]);
    assert_eq!(ran.code, Some(1));
    assert!(ran.err.contains("`mosaic check` shows them."), "{ran:?}");
}
