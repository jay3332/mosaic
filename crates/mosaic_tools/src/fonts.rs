//! The fonts that come with a program: those in the folder `fonts` of its package, and those of the packages that it depends on.
//!
//! [`Fonts::of`] is asked by everything that shows a program or builds one. A program without fonts costs one question to the system for each package.

mod kept;
mod letters;

use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use mosaic_font::{FaceInfo, FontFile, Known, License, Opened, Problem};
use mosaic_text::{FontData, FontDb};

use crate::workspace::Workspace;
pub use kept::{ending, kept, kept_smaller};
pub use letters::{Shown, letters, usual};

/// The files that were read before in this process.
fn known() -> MutexGuard<'static, Known> {
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Reads one file with fonts, of any kind that people put into the folder. One that is as it was the last time isn't read again.
pub fn open(place: &Path) -> Opened {
    known().read(place)
}

/// A font that comes with a program.
#[derive(Clone)]
pub struct Font {
    /// How the program calls the file, as [`mosaic_check::Asset::name`]: `fonts/Inter.ttf`, or `cards/fonts/Inter.ttf` for that of a package.
    pub name: String,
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
        // There are no files in the browser, and what reads them would be a part of the playground.
        if cfg!(target_family = "wasm") {
            return Self::default();
        }
        let mut known = known();
        let mut fonts = Self::default();
        for (at, package) in workspace.loaded().packages.iter().enumerate() {
            // A single file has no `mosaic.toml` that a folder could be beside.
            if package.version.is_none() || package.folder.as_os_str().is_empty() {
                continue;
            }
            let (files, problems) = mosaic_font::read(&package.folder, &mut known);
            fonts
                .problems
                .extend(problems.into_iter().map(|mut problem| {
                    if at > 0 {
                        // Whoever reads it has no such file, and looks for the package.
                        problem.message += &format!(" (in the package `{}`)", package.name);
                    }
                    problem
                }));
            let before = fonts.all.len();
            for file in files {
                let mut name = format!("{}/{}", mosaic_font::FOLDER, file.name);
                if at > 0 {
                    name = format!("{}/{name}", package.name);
                }
                let file = Arc::new(file);
                for face in &file.faces {
                    let is_known = fonts.all[..before].iter().any(|font| {
                        let mut names = font.face.families.iter();
                        names.any(|name| face.families.iter().any(|own| is_same(own, name)))
                    });
                    if !is_known {
                        fonts.all.push(Font {
                            name: name.clone(),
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

    /// Adds them to those that a scene has. They are used before those of the system and of Mosaic.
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
pub fn is_same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use mosaic_text::TextStyle;

    use super::*;
    use crate::stage::OwnFonts;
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
        // What runs here has all that can be read, the program's own first.
        let own = OwnFonts::of(&workspace).read();
        let own: Vec<_> = own
            .iter()
            .map(|data| mosaic_text::faces(data).expect("a font")[0].italic)
            .collect();
        assert_eq!(own, [false, true, false]);
        // Both know the same files by the same names.
        folder.write(
            "app/fonts/from the web/static/Thin.ttf",
            font("assets/fonts/Inter.ttf"),
        );
        let mut names: Vec<_> = Fonts::of(&workspace)
            .all
            .iter()
            .map(|f| f.name.clone())
            .collect();
        names.extend(["cards/fonts/a.ttf", "fonts/broken.ttf"].map(str::to_owned));
        names.sort_unstable();
        let assets = workspace.project().fonts();
        let mut assets: Vec<_> = assets.into_iter().map(|asset| asset.name).collect();
        assets.sort_unstable();
        assert_eq!(names, assets);
        let licenses = fonts.licenses();
        assert_eq!(licenses.len(), 1);
        assert_eq!(licenses[0].1, ["JetBrains Mono", "STIX Two Math"]);
        assert_eq!(fonts.family("stix two MATH ").count(), 1);

        let mut db = FontDb::bundled();
        fonts.register(&mut db);
        let family = db.family("STIX Two Math");
        let style = TextStyle {
            family,
            ..TextStyle::default()
        };
        let id = db.find(&style);
        assert!(db.exists(family) && db.font(id).has('∀'));
    }
}
