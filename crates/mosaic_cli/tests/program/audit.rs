//! `mosaic audit`.

use mosaic_base::json::Json;

use crate::common::Folder;

const MAIN: &str = "export component App { Text(\"Hello\") }\n";

#[test]
fn the_page_keeps_the_answers() {
    let folder = Folder::package(MAIN);
    let text = folder.run(&["audit"]).ended(0);
    assert!(
        text.contains("The questions with their places are in audit.md\n"),
        "{text}"
    );
    assert!(
        text.contains("wrote audit.md and audit.json into the package. Keep `audit.md` with"),
        "{text}"
    );
    let text = folder.run(&["audit"]).ended(0);
    assert!(
        !text.contains("wrote "),
        "nothing has changed, but it says:\n{text}"
    );
    let page = folder.read("audit.md");
    let (before, after) = page.split_once("### 2.4.2 ").expect("a question");
    let after = after.replacen("Answer:", "Answer: yes, Ada Lovelace, 2027-01-31", 1);
    folder.write("audit.md", format!("{before}### 2.4.2 {after}"));
    let json = folder.run(&["audit", "--json"]).json(0);
    let rows = json.at("criteria").and_then(Json::as_arr).unwrap();
    let is_title = |row: &&Json| row.at("number").and_then(Json::as_str) == Some("2.4.2");
    let title = rows.iter().find(is_title).unwrap();
    assert_eq!(title.at("outcome").and_then(Json::as_str), Some("passed"));
    assert!(
        folder
            .read("audit.md")
            .contains("Answer: yes, Ada Lovelace, 2027-01-31\n")
    );
    assert!(
        folder
            .read("audit.json")
            .contains("\"standard\": \"WCAG 2.2 AA\"")
    );
    folder.run(&["audit", "--complete"]).ended(1);
}

/// Otherwise both files change with the folder in which somebody runs the command.
#[test]
fn places_are_seen_from_the_package() {
    let folder = Folder::new(&[
        ("shop/mosaic.toml", "name = \"shop\"\nversion = \"0.1.0\"\n"),
        (
            "shop/src/main.mos",
            "export component App {\n  Column(pad: 16px) { Text(\"More\", href: \"https://ana.example\") }\n}\n",
        ),
    ]);
    folder.run(&["audit", "shop"]).ended(0);
    for name in ["shop/audit.md", "shop/audit.json"] {
        let text = folder.read(name);
        assert!(text.contains("src/main.mos:2:"), "{text}");
        assert!(!text.contains("shop/src"), "{text}");
    }
}

#[test]
fn a_page_of_somebody_else_stays() {
    let folder = Folder::package(MAIN);
    folder.write("audit.md", "# Our own notes\n");
    let text = folder.run(&["audit"]).ended(2);
    assert!(text.contains("hasn't written it"), "{text}");
    assert_eq!(folder.read("audit.md"), "# Our own notes\n");
}

#[test]
fn a_file_alone_gets_no_page() {
    let folder = Folder::new(&[("hello.mos", MAIN)]);
    let text = folder.run(&["audit", "hello.mos"]).ended(0);
    assert!(
        text.starts_with("WCAG 2.2 AA for hello: nothing failed\n"),
        "{text}"
    );
    assert!(text.contains("are in `mosaic audit --json`\n"), "{text}");
    assert!(!text.contains("wrote "), "{text}");
    assert!(!folder.path().join("audit.md").exists());
}
