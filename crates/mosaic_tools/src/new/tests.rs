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
        assert_eq!(workspace.files().count() + 2, created.files.len());
        for file in &created.files {
            assert!(!purpose(file).is_empty(), "{file}");
        }
        let text = created.text(Style::default());
        let next = match *name {
            "library" => "mosaic check --watch",
            "tool" => "mosaic run -- --help",
            _ => "mosaic run",
        };
        assert!(
            text.ends_with(&format!("My garden\"\n  {next}\n")),
            "{text}"
        );
    }
}

/// Whatever a folder is called, what comes out of it is a program without mistakes.
#[test]
fn a_name_is_never_in_the_way() {
    let folder = TestFolder::new(&[]);
    let names = [
        "app",
        "glass",
        "page",
        "button",
        "row",
        "text",
        "main",
        "article",
        "home",
        "3d view",
        "my app",
        "庭",
        "it's \"$100\" {now} \\",
        "import",
        "none",
        "list",
        "color",
    ];
    for template in NAMES {
        for name in names {
            // Windows has no such names.
            if cfg!(windows) && name.contains('"') {
                continue;
            }
            let place = folder.join(&format!("{template}/{name}"));
            new(&place, template).unwrap();
            let workspace = Workspace::open(&place).unwrap();
            let problems: Vec<_> = workspace.diagnostics().collect();
            assert!(problems.is_empty(), "{template} {name:?}: {problems:#?}");
        }
    }
}

#[test]
fn a_folder_that_leads_back_is_not_made() {
    let folder = TestFolder::new(&[("here/a.txt", "")]);
    let created = new(&folder.join("here/up/../garden"), "app").unwrap();
    assert_eq!(created.name, "garden");
    assert!(folder.join("here/garden/mosaic.toml").is_file());
    assert!(!folder.join("here/up").exists());
}

#[test]
fn names_of_packages() {
    for (folder, name) in [
        ("garden", "garden"),
        ("My-Garden 2", "my_garden_2"),
        ("Mina's garden!", "minas_garden"),
        ("2048", "app_2048"),
        ("3d_view", "app_3d_view"),
        ("Gärten", "garten"),
        ("Ga\u{308}rten", "garten"),
        ("ÜNÏ", "uni"),
        ("Straße", "strasse"),
        ("庭", "app"),
        ("_", "app"),
        ("", "app"),
        ("import", "import_app"),
    ] {
        assert_eq!(name_of(folder), name, "{folder:?}");
    }
    let template = template("app").unwrap();
    for (name, app) in [
        ("my_garden_2", "MyGarden2"),
        ("app", "MyApp"),
        ("glass", "GlassApp"),
        ("button", "ButtonApp"),
        ("dialog", "Dialog"),
    ] {
        assert_eq!(app_of(name, &template), app, "{name}");
    }
    for (folder, title) in [
        ("my_garden", "My garden"),
        ("My-Garden 2", "My Garden 2"),
        ("Mina's garden!", "Mina's garden!"),
        ("gärten", "Gärten"),
        ("庭", "庭"),
        ("3d-view", "3d view"),
        ("a \"$b\" {c}\\", "A b c"),
        ("--", "App"),
    ] {
        assert_eq!(title_of(folder, &name_of(folder)), title, "{folder:?}");
    }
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
    let failure = new(&folder.join("x"), "shop").unwrap_err();
    assert_eq!(
        failure.hints,
        [
            "There are `app`, `bare`, `phone`, `dashboard`, `site`, `terminal`, `tool`, `game`, `library`."
        ]
    );
    assert!(!folder.join("x").exists());
}
