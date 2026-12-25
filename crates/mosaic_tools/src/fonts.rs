//! The fonts that come with a program: those in the folder `fonts` of its package, and those of the packages that it depends on.
//!
//! [`Fonts::of`] is asked by everything that shows a program or builds one. A program without fonts costs one question to the system for each package.

use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use mosaic_font::{FaceInfo, FontFile, Known, License, Problem};
use mosaic_text::{FontData, FontDb};

use crate::workspace::Workspace;

/// A font that comes with a program.
#[derive(Clone)]
pub struct Font {
    /// The name of the package that has it.
    pub package: String,
    /// The file that it is in, which can have others too.
    pub file: Arc<FontFile>,
    /// What it is called, and what it can do.
    pub face: FaceInfo,
}

impl Font {
    /// The name that a program knows it by. Its other names are in `face.families`.
    pub fn family(&self) -> &str {
        &self.face.families[0]
    }

    /// Its data as systems have it, with nothing of the other fonts in its file.
    ///
    /// # Errors
    /// When the file is damaged.
    pub fn plain(&self) -> Result<Vec<u8>, Problem> {
        self.file.plain(&self.face)
    }
}

/// All fonts that come with a program.
#[derive(Clone, Default)]
pub struct Fonts {
    /// The program's own come first. A family that several packages have is there once, from the first of them.
    pub all: Vec<Font>,
    /// Files that can't be used, each with what to do about it.
    pub problems: Vec<Problem>,
}

impl Fonts {
    /// Reads the fonts of a program. Files that are as they were the last time aren't read again.
    pub fn of(workspace: &Workspace) -> Self {
        static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
        // There are no files in the browser, and what reads them would be a part of the playground.
        if cfg!(target_family = "wasm") {
            return Self::default();
        }
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        let mut fonts = Self::default();
        for package in &workspace.loaded().packages {
            // A single file has no `mosaic.toml` that a folder could be beside.
            if package.version.is_none() || package.folder.as_os_str().is_empty() {
                continue;
            }
            let (files, problems) = mosaic_font::read(&package.folder, &mut known);
            fonts.problems.extend(problems);
            let before = fonts.all.len();
            for file in files {
                let file = Arc::new(file);
                for face in &file.faces {
                    let is_known = fonts.all[..before].iter().any(|font| {
                        let mut names = font.face.families.iter();
                        names.any(|name| face.families.iter().any(|own| is_same(own, name)))
                    });
                    if !is_known {
                        fonts.all.push(Font {
                            package: package.name.clone(),
                            file: file.clone(),
                            face: face.clone(),
                        });
                    }
                }
            }
        }
        fonts
    }

    /// Those of the program and those of Mosaic, for text that looks the same on every machine. A family that both have is the program's.
    pub fn bundled(&self) -> FontDb {
        let mut db = FontDb::new();
        // Of two that fit equally well, the first is taken.
        self.register(&mut db);
        db.add_bundled();
        db
    }

    /// Adds them to those that a scene has. They are used before those of the system. For the fonts of Mosaic, see [`bundled`](Self::bundled).
    pub fn register(&self, db: &mut FontDb) {
        let mut at = 0;
        while let Some(font) = self.all.get(at) {
            let of_file = self.all[at..].iter();
            let count = of_file.take_while(|other| Arc::ptr_eq(&other.file, &font.file));
            let count = count.count();
            if count == font.file.faces.len() {
                // They can share what they have in common. Nothing goes wrong, because the same was done when the file was read.
                _ = db.register(FontData::from_shared(font.file.data.clone()));
            } else {
                for font in &self.all[at..at + count] {
                    _ = font.plain().map(|data| db.register(data));
                }
            }
            at += count;
        }
    }

    /// The fonts of a family, in whatever way it is written.
    pub fn family<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Font> {
        let has = |font: &&Font| font.face.families.iter().any(|own| is_same(own, name));
        self.all.iter().filter(has)
    }

    /// The licenses beside the fonts, each once, with the families that it is for.
    pub fn licenses(&self) -> Vec<(Arc<License>, Vec<&str>)> {
        let mut all: Vec<(Arc<License>, Vec<&str>)> = Vec::new();
        for font in &self.all {
            let Some(license) = &font.file.license else {
                continue;
            };
            let at = all.iter().position(|(known, _)| known.text == license.text);
            let at = at.unwrap_or_else(|| {
                all.push((license.clone(), Vec::new()));
                all.len() - 1
            });
            if !all[at].1.contains(&font.family()) {
                all[at].1.push(font.family());
            }
        }
        all
    }
}

/// As [`FontDb::family`] compares names.
fn is_same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use mosaic_text::TextStyle;

    use super::*;
    use crate::testing::TestFolder;

    const MAIN: &str = "export func one() -> int = 1\n";

    fn font(path: &str) -> Vec<u8> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        std::fs::read(root.join(path)).expect("a font")
    }

    fn names(fonts: &Fonts) -> Vec<(&str, &str, &str)> {
        let all = fonts.all.iter();
        all.map(|font| (font.family(), &*font.package, &*font.file.name))
            .collect()
    }

    #[test]
    fn a_program_without_fonts() {
        let folder = TestFolder::package(MAIN);
        let workspace = Workspace::open(folder.path()).expect("a package");
        let fonts = Fonts::of(&workspace);
        assert!(fonts.all.is_empty() && fonts.problems.is_empty());
        let memory = Workspace::in_memory("a");
        assert!(Fonts::of(&memory).all.is_empty());
    }

    #[test]
    fn the_programs_own_come_first() {
        let manifest =
            "name = \"app\"\nversion = \"1.0.0\"\ndependencies.cards = { path = \"../cards\" }\n";
        let folder = TestFolder::new(&[
            ("app/mosaic.toml", manifest),
            ("app/src/main.mos", MAIN),
            (
                "cards/mosaic.toml",
                "name = \"cards\"\nversion = \"1.0.0\"\n",
            ),
            ("cards/src/main.mos", MAIN),
            ("app/fonts/OFL.txt", "SIL"),
            ("app/fonts/broken.ttf", "no"),
            ("cards/fonts/LICENSE", "SIL"),
        ]);
        folder.write(
            "app/fonts/mono.woff2",
            font("assets/fonts/JetBrainsMono.woff2"),
        );
        folder.write(
            "cards/fonts/a.ttf",
            font("assets/fonts/JetBrainsMono-Italic.ttf"),
        );
        folder.write("cards/fonts/math.woff2", font("site/fonts/math.woff2"));
        let workspace = Workspace::open(&folder.join("app")).expect("a package");
        let fonts = Fonts::of(&workspace);
        assert_eq!(
            names(&fonts),
            [
                ("JetBrains Mono", "app", "mono.woff2"),
                ("STIX Two Math", "cards", "math.woff2"),
            ]
        );
        assert_eq!(fonts.problems.len(), 1);
        let licenses = fonts.licenses();
        assert_eq!(licenses.len(), 1);
        assert_eq!(licenses[0].1, ["JetBrains Mono", "STIX Two Math"]);
        assert_eq!(fonts.family("stix two MATH ").count(), 1);

        let mut db = fonts.bundled();
        let family = db.family("STIX Two Math");
        let style = TextStyle {
            family,
            ..TextStyle::default()
        };
        let id = db.find(&style);
        assert!(db.exists(family) && db.font(id).has('∀'));
    }

    #[test]
    fn a_family_that_mosaic_has_too() {
        let letters = "Mosaic".chars().collect();
        let keep = mosaic_font::Keep {
            letters: Some(&letters),
            hints: false,
        };
        let own = mosaic_font::smaller(&font("assets/fonts/Inter.ttf"), keep).expect("a font");
        let folder = TestFolder::package(MAIN);
        folder.write("fonts/Inter.ttf", own);
        let workspace = Workspace::open(folder.path()).expect("a package");
        let mut db = Fonts::of(&workspace).bundled();
        for (name, is_whole) in [("Inter", false), ("JetBrains Mono", true)] {
            let family = db.family(name);
            let id = db.find(&TextStyle {
                family,
                ..TextStyle::default()
            });
            assert!(db.font(id).has('M'));
            assert_eq!(db.font(id).has('Q'), is_whole, "{name}");
        }
    }
}
