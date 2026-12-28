//! The folder `fonts` of a package.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::root;
use mosaic_font::{Keep, Known, families, files, read, smaller};
use mosaic_text::{FontData, FontDb, TextStyle, assets};

struct Package(PathBuf);

impl Package {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("mosaic-font-{name}-{}", std::process::id()));
        _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn write(&self, path: &str, data: impl AsRef<[u8]>) {
        let place = self.0.join(path);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, data).unwrap();
    }

    fn copy(&self, from: &str, to: &str) {
        self.write(to, fs::read(root().join(from)).unwrap());
    }
}

impl Drop for Package {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn without_the_folder() {
    let package = Package::new("nothing");
    assert!(files(&package.0).is_empty());
    let (fonts, problems) = read(&package.0, &mut Known::default());
    assert!(fonts.is_empty() && problems.is_empty());
}

#[test]
fn fonts_with_their_licenses() {
    let package = Package::new("licenses");
    let font = "crates/mosaic_text/tests/fonts/ligatures.ttf";
    for (to, text) in [
        ("fonts/OFL.txt", "for all"),
        ("fonts/inter-OFL.txt", "for Inter"),
        ("fonts/reddit/LICENSE", "for Reddit"),
        ("fonts/other/Bold.ttf.license", "for Bold"),
        ("fonts/readme.md", "no license"),
    ] {
        package.write(to, text);
    }
    for to in [
        "Inter-Italic.ttf",
        "amiri.TTF",
        "other/Bold.ttf",
        "other/Thin.ttf",
        "reddit/a/Mono.ttf",
        ".hidden.ttf",
    ] {
        package.copy(font, &format!("fonts/{to}"));
    }
    package.copy("site/fonts/math.woff2", "fonts/math.woff2");
    let (fonts, problems) = read(&package.0, &mut Known::default());
    assert_eq!(problems, []);
    let found: Vec<_> = fonts
        .iter()
        .map(|font| (&*font.name, &*font.license.as_ref().unwrap().text))
        .collect();
    assert_eq!(
        found,
        [
            ("Inter-Italic.ttf", "for Inter"),
            ("amiri.TTF", "for all"),
            ("math.woff2", "for all"),
            ("other/Bold.ttf", "for Bold"),
            ("other/Thin.ttf", "for all"),
            ("reddit/a/Mono.ttf", "for Reddit"),
        ]
    );
    assert_eq!(files(&package.0).len(), 6);
    assert_eq!(&*fonts[2].faces[0].families[0], "STIX Two Math");
    assert!(fonts[2].rights.embed && fonts[2].rights.subset);
    assert_eq!(
        families(&package.0.join("fonts/math.woff2")).unwrap(),
        ["STIX Two Math"]
    );
}

#[test]
fn the_fonts_of_the_site() {
    let (fonts, problems) = read(&root().join("site"), &mut Known::default());
    assert_eq!(problems, []);
    let found: Vec<_> = fonts
        .iter()
        .map(|font| {
            let license = font.license.as_ref().unwrap();
            let license = license.place.file_name().unwrap().to_str().unwrap();
            (&*font.faces[0].families[0], font.faces[0].weight, license)
        })
        .collect();
    assert_eq!(
        found,
        [
            ("Familjen Grotesk", (400, 700), "familjen-OFL.txt"),
            ("STIX Two Math", (400, 400), "math-OFL.txt"),
            ("Reddit Mono", (400, 700), "redditmono-OFL.txt"),
        ]
    );
}

#[test]
fn what_is_no_font_is_told() {
    let package = Package::new("wrong");
    package.write("fonts/empty.ttf", "");
    package.write("fonts/page.woff2", "<!DOCTYPE html><title>404</title>");
    package.write("fonts/old.woff", "wOFF and more");
    package.write("fonts/sub/cut.ttf", &mosaic_text::assets::INTER[..5000]);
    let site = fs::read(root().join("site/fonts/math.woff2")).unwrap();
    package.write("fonts/cut.woff2", &site[..9000]);
    let (fonts, problems) = read(&package.0, &mut Known::default());
    assert!(fonts.is_empty());
    let messages: Vec<_> = problems.iter().map(|problem| &*problem.message).collect();
    assert_eq!(
        messages,
        [
            "`fonts/cut.woff2` is damaged",
            "`fonts/empty.ttf` is empty",
            "`fonts/old.woff` is no font that Mosaic can read",
            "`fonts/page.woff2` is no font that Mosaic can read",
            "`fonts/sub/cut.ttf` is damaged",
        ]
    );
    assert!(problems.iter().all(|problem| problem.hint.ends_with('.')));
    let missing = families(Path::new("fonts/missing.ttf")).unwrap_err();
    assert_eq!(
        missing.message,
        "`fonts/missing.ttf` can't be read: entity not found"
    );
}

#[test]
fn only_what_is_different_is_read_again() {
    let package = Package::new("again");
    let folder = "crates/mosaic_text/tests/fonts";
    package.copy(&format!("{folder}/ligatures.ttf"), "fonts/a.ttf");
    package.copy(&format!("{folder}/hebrew.ttf"), "fonts/b.ttf");
    let mut known = Known::default();
    let (before, _) = read(&package.0, &mut known);
    package.copy(&format!("{folder}/arabic.ttf"), "fonts/b.ttf");
    let (after, _) = read(&package.0, &mut known);
    assert!(std::sync::Arc::ptr_eq(&before[0].data, &after[0].data));
    assert_ne!(before[1].faces, after[1].faces);
    fs::remove_file(package.0.join("fonts/a.ttf")).unwrap();
    assert_eq!(read(&package.0, &mut known).0.len(), 1);
}

#[test]
fn a_family_that_mosaic_has_too() {
    let with = |letters: &str| {
        let keep = Keep {
            letters: Some(&letters.chars().collect()),
            hints: false,
        };
        FontData::from(smaller(assets::INTER, keep).unwrap())
    };
    let mut db = FontDb::bundled();
    db.register(with("Mos")).unwrap();
    db.register(with("Mosaic")).unwrap();
    for (name, letters) in [("Inter", "Mos"), ("JetBrains Mono", "Mosaic")] {
        let family = db.family(name);
        let id = db.find(&TextStyle {
            family,
            ..TextStyle::default()
        });
        let has: String = "Mosaic".chars().filter(|c| db.font(id).has(*c)).collect();
        assert_eq!(has, letters, "{name}");
    }
}
