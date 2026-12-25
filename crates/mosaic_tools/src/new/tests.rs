use super::*;
use crate::answer::Exit;
use crate::format::format_text;
use crate::testing::TestFolder;
use crate::workspace::Workspace;

#[test]
fn every_template_is_right() {
    for name in NAMES {
        let folder = TestFolder::new(&[]);
        // Files of version control don't matter.
        folder.write("My garden/.git/config", "");
        let place = folder.join("My garden");
        let created = new(&place, name).unwrap();
        assert_eq!(created.name, "my_garden");
        let workspace = Workspace::open(&place).unwrap();
        let problems: Vec<_> = workspace.diagnostics().collect();
        assert!(problems.is_empty(), "{name}: {problems:#?}");
        assert_eq!(workspace.name(), "my_garden");
        for file in workspace.files() {
            let source = workspace.sources().file(file);
            assert_eq!(
                format_text(&source.text).unwrap(),
                *source.text,
                "{}",
                source.path
            );
            assert!(!source.text.contains("__"), "{}", source.path);
            assert!(source.text.starts_with("//!"), "{}", source.path);
            let inside = workspace
                .place(file)
                .unwrap()
                .strip_prefix(&created.folder)
                .unwrap();
            let inside = inside.to_string_lossy().replace('\\', "/");
            assert!(!purpose(&inside).is_empty(), "{inside}");
        }
        assert_eq!(workspace.files().count() + 1, created.files.len());
        let text = created.text(Style::default());
        assert!(text.contains("My garden\"\n  mosaic check"), "{text}");
    }
}

/// Two things in a module can't have the same name, and `app` is what a folder without letters gives.
#[test]
fn the_program_may_have_any_name() {
    let folder = TestFolder::new(&[]);
    for (template, names) in [
        (
            "app",
            &["app", "2048", "glass", "page", "button", "main"][..],
        ),
        ("site", &["site", "start", "lost", "link", "articles"][..]),
        ("terminal", &["app", "task"][..]),
        ("library", &["money", "price_tag"][..]),
    ] {
        for name in names {
            let place = folder.join(&format!("{template}/{name}"));
            new(&place, template).unwrap();
            let workspace = Workspace::open(&place).unwrap();
            let problems: Vec<_> = workspace.diagnostics().collect();
            assert!(problems.is_empty(), "{template} {name}: {problems:#?}");
        }
    }
    assert!(
        folder
            .read("app/app/src/main.mos")
            .contains("app MyApp {\n  title = \"App\"")
    );
    assert!(
        folder
            .read("app/main/src/main.mos")
            .contains("app MyMain {\n  title = \"Main\"")
    );
}

#[test]
fn names_of_packages() {
    for (folder, name) in [
        ("garden", "garden"),
        ("My-Garden 2", "my_garden_2"),
        ("Mina's garden!", "minas_garden"),
        ("2048", "app"),
        ("3d_view", "d_view"),
        ("Gärten", "g_rten"),
        ("庭", "app"),
        ("", "app"),
        ("import", "import_app"),
    ] {
        assert_eq!(name_of(folder), name, "{folder:?}");
    }
    assert_eq!(in_capitals("my_garden_2", ""), "MyGarden2");
    assert_eq!(in_capitals("my_garden_2", " "), "My garden 2");
}

#[test]
fn nothing_is_written_over() {
    let folder = TestFolder::new(&[("full/note.txt", "mine"), ("file", "")]);
    for path in ["full", "file"] {
        let failure = new(&folder.join(path), "app").unwrap_err();
        assert_eq!(failure.exit, Exit::Usage);
        assert!(!failure.hints.is_empty());
    }
    assert_eq!(folder.read("full/note.txt"), "mine");
    assert!(!folder.join("full/mosaic.toml").exists());
    let failure = new(&folder.join("x"), "game").unwrap_err();
    assert_eq!(
        failure.hints,
        ["There are `app`, `site`, `terminal`, `library`."]
    );
    assert!(!folder.join("x").exists());
}
