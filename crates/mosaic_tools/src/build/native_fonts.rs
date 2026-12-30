//! The fonts in the folder `fonts` of a package, beside native programs.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use mosaic_bundle::File;
use mosaic_check::Checked;
use mosaic_font::{FaceInfo, Keep, Letters};
use mosaic_rt::notices::Notice;

use super::about::assets;
use crate::answer::Failure;
use crate::fonts::{Font, Fonts, ending, kept, kept_smaller};
use crate::workspace::Workspace;

/// The names of all fonts of a program, one in each line, the best one first. `new_scene` of `mosaic_rt` reads it.
pub(super) const LIST: &str = "fonts/all.txt";

/// What a native program takes along.
#[derive(Default)]
pub(super) struct Files {
    pub all: Vec<File>,
    /// The families in those that are fonts, by the names of the files.
    pub families: HashMap<String, String>,
    pub notes: Vec<String>,
    /// The licenses that are beside the fonts.
    pub notices: Vec<Notice>,
}

/// What is done with the fonts.
#[derive(Clone, Copy, Default)]
pub(super) struct How<'a> {
    /// A terminal has a font already.
    pub in_terminal: bool,
    /// For looking for mistakes: nothing is left out, which would take time.
    pub develop: bool,
    /// The letters that the program can show, if that is known.
    pub letters: Option<&'a Letters>,
}

/// The files for a native program, with the list of its fonts.
pub(super) fn native_files(
    workspace: &Workspace,
    checked: &Checked,
    how: How<'_>,
    cache: &Path,
) -> Result<Files, Failure> {
    let mut out = Files {
        all: assets(workspace, checked),
        ..Files::default()
    };
    let fonts = checked.assets.iter().filter(|asset| asset.is_font());
    let fonts: HashSet<&str> = fonts.map(|asset| asset.name.as_str()).collect();
    out.all.retain(|file| !fonts.contains(file.name.as_str()));
    if how.in_terminal {
        return Ok(out);
    }
    let mut fonts = Fonts::of(workspace);
    out.notes.extend(unreadable(&fonts));
    // Fonts that the program doesn't name stay: where a letter is missing in another one, they are asked first.
    out.notes.extend(leave_out(&mut fonts.all, how.letters));
    if fonts.all.is_empty() {
        return Ok(out);
    }
    let mut taken: HashSet<String> = HashSet::new();
    let mut names: Vec<String> = Vec::new();
    for of_file in fonts
        .all
        .chunk_by(|a, b| std::sync::Arc::ptr_eq(&a.file, &b.file))
    {
        let name = &of_file[0].name;
        out.notes.extend(warning(&of_file[0]));
        for (faces, path) in pieces(of_file, how, cache, &mut out.notes)? {
            let ending = path.extension().unwrap_or_default().to_string_lossy();
            let name = free_name(name, &ending.to_ascii_lowercase(), &mut taken);
            out.families.insert(name.clone(), families(&faces));
            out.all.push(File {
                name: name.clone(),
                path,
            });
            names.push(name);
        }
    }
    let list = names.join("\n").into_bytes();
    let path = kept(cache, &[&list], "txt", || Some(list.clone()))?;
    let name = LIST.to_owned();
    out.all.extend(path.map(|path| File { name, path }));
    for (license, families) in fonts.licenses() {
        let families = families.into_iter();
        out.notices
            .extend(families.map(|family| Notice::of_font(family, &license.text)));
    }
    Ok(out)
}

/// What to say about files that can't be used.
pub(super) fn unreadable(fonts: &Fonts) -> Vec<String> {
    let problems = fonts.problems.iter();
    let notes = problems.map(|problem| {
        let (what, hint) = (&problem.message, &problem.hint);
        format!("{what}, so it isn't in the program. {hint}")
    });
    notes.collect()
}

/// What to say about a font that doesn't want to be given away.
pub(super) fn warning(font: &Font) -> Option<String> {
    let name = &font.name;
    (!font.file.rights.embed).then(|| {
        format!("`{name}` is in the program, but says of itself that it may not be given away. Look whether its license allows it.")
    })
}

/// Takes out fonts that nothing would be seen of, and says which. `shown` are the letters that the program can show, if that is known.
pub(super) fn leave_out(fonts: &mut Vec<Font>, shown: Option<&Letters>) -> Vec<String> {
    let mut notes = Vec::new();
    let mut before: Vec<(Font, Letters)> = Vec::new();
    fonts.retain(|font| {
        let letters = font.plain().ok();
        let letters = letters.and_then(|data| Letters::of_font(&data));
        // What can't be asked stays.
        let Some(mut letters) = letters else {
            return true;
        };
        let name = &font.name;
        if let Some(shown) = shown {
            letters.keep_only(shown);
            if letters.is_empty() {
                notes.push(format!(
                    "`{name}` isn't in the program, because it has none of the letters that the program shows."
                ));
                return false;
            }
        }
        // A program takes the first of two that are the same, and never comes to the second one.
        let same = before.iter().find(|(other, others)| {
            let mut all = letters.clone();
            all.keep_only(others);
            is_same(&font.face, &other.face) && all == letters
        });
        if let Some((other, _)) = same {
            // Whoever has `lato.ttf` and `lato.woff2` meant the second one for pages.
            if stem(name) != stem(&other.name) {
                notes.push(format!(
                    "`{name}` isn't in the program, because `{}` has the same font with all of its letters.",
                    other.name
                ));
            }
            return false;
        }
        before.push((font.clone(), letters));
        true
    });
    notes
}

/// Whether a program would never tell two fonts apart.
fn is_same(a: &FaceInfo, b: &FaceInfo) -> bool {
    let look = |face: &FaceInfo| {
        let family = face.families[0].to_lowercase();
        let slants = (face.italic, face.can_slant);
        (
            family,
            face.weight,
            slants,
            face.width,
            face.optical,
            face.color,
        )
    };
    look(a) == look(b)
}

/// The files that the fonts of one file become.
fn pieces<'a>(
    of_file: &'a [Font],
    how: How<'_>,
    cache: &Path,
    notes: &mut Vec<String>,
) -> Result<Vec<(Vec<&'a FaceInfo>, PathBuf)>, Failure> {
    let (first, file) = (&of_file[0], &of_file[0].file);
    if !how.develop {
        let fixed = of_file.iter().find_map(|font| file.fixed(&font.face));
        if let Some(why) = fixed {
            notes.push(format!(
                "`{}` is in the program with all of its letters, because {why}.",
                first.name
            ));
        } else {
            let keep = Keep {
                letters: how.letters,
                // Mosaic never follows them.
                hints: false,
            };
            let mut all = Vec::new();
            let mut size = 0;
            for font in of_file {
                // It was read before, so this doesn't happen.
                let Ok(plain) = font.plain() else {
                    continue;
                };
                let path = match kept_smaller(cache, &plain, keep)? {
                    Some(path) => path,
                    None => write(cache, &plain)?,
                };
                size += fs::metadata(&path).map_or(plain.len() as u64, |data| data.len());
                all.push((vec![&font.face], path));
            }
            // Fonts in one file can have much in common, which each of them would have for itself.
            if all.len() == of_file.len() && size < file.data.len() as u64 {
                return Ok(all);
            }
        }
    }
    let path = if is_packed(&file.place) {
        write(cache, &file.data)?
    } else {
        file.place.clone()
    };
    let faces = of_file.iter().map(|font| &font.face).collect();
    Ok(vec![(faces, path)])
}

fn write(cache: &Path, font: &[u8]) -> Result<PathBuf, Failure> {
    let path = kept(cache, &[font], ending(font), || Some(font.to_vec()))?;
    Ok(path.expect("a font isn't empty"))
}

/// Whether a file is WOFF2, whatever it is called. `mosaic_rt` can't read that.
pub(super) fn is_packed(place: &Path) -> bool {
    let mut start = [0; 4];
    let read = fs::File::open(place).and_then(|mut file| file.read_exact(&mut start));
    read.is_ok() && start == *b"wOF2"
}

/// The name of a file in the program that no other one has, also where upper and lower case are the same.
fn free_name(name: &str, ending: &str, taken: &mut HashSet<String>) -> String {
    // Some systems don't allow these, and in the list a line ends.
    let is_bad = |c: char| c.is_control() || "\\:*?\"<>|".contains(c);
    let stem = stem(name).replace(is_bad, "-");
    let names = (1..).map(|number| match number {
        1 => format!("{stem}.{ending}"),
        _ => format!("{stem}-{number}.{ending}"),
    });
    let mut free = names.filter(|name| taken.insert(name.to_lowercase()));
    free.next().expect("one of them is free")
}

/// What is before the ending of a name.
pub(super) fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// `Inter`, `Inter and Lora`, `Noto Sans CJK JP and 4 others`
fn families(faces: &[&FaceInfo]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for face in faces {
        if !names.contains(&&*face.families[0]) {
            names.push(&face.families[0]);
        }
    }
    match names[..] {
        [one] => one.to_owned(),
        [one, two] => format!("{one} and {two}"),
        _ => format!("{} and {} others", names[0], names.len() - 1),
    }
}

#[cfg(test)]
mod tests {
    use mosaic_check::check;
    use mosaic_text::FontData;

    use super::*;
    use crate::testing::TestFolder;

    const MONO: &[u8] = mosaic_text::assets::JETBRAINS_MONO;

    fn font(path: &str) -> Vec<u8> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        fs::read(root.join(path)).expect("a font")
    }

    fn of(folder: &TestFolder, how: How<'_>) -> Files {
        let workspace = Workspace::open(folder.path()).expect("a package");
        let checked = check(workspace.project());
        native_files(&workspace, &checked, how, &folder.join("cache")).expect("files")
    }

    fn names(files: &Files) -> Vec<&str> {
        files.all.iter().map(|file| file.name.as_str()).collect()
    }

    /// The fonts as a program reads them, by the list.
    fn as_read(files: &Files) -> Vec<(Vec<u8>, FaceInfo)> {
        let read = |name: &str| {
            let file = files.all.iter().find(|file| file.name == name);
            fs::read(&file.expect("a file").path).expect("a font")
        };
        let list = String::from_utf8(read(LIST)).expect("a text");
        let fonts = list.lines().map(|name| {
            let data = read(name);
            let faces = mosaic_text::faces(&FontData::from(data.clone())).expect("a font");
            assert_ne!(data[..4], *b"wOF2");
            (data, faces[0].clone())
        });
        fonts.collect()
    }

    #[test]
    fn programs_without_fonts_take_nothing_along() {
        let folder = TestFolder::package("component Main { Text(\"a\") }\n");
        let files = of(&folder, How::default());
        assert!(files.all.is_empty() && files.notes.is_empty() && files.notices.is_empty());
        assert!(!folder.join("cache").exists());
    }

    /// Windows allows no name that has to be changed, and one of these is.
    #[test]
    #[cfg(not(windows))]
    fn every_kind_of_file_becomes_one_that_a_program_reads() {
        let folder = TestFolder::package("component Main { Text(\"a\") }\n");
        folder.write("fonts/both.ttf", MONO);
        folder.write("fonts/both.woff2", font("assets/fonts/JetBrainsMono.woff2"));
        folder.write(
            "fonts/alone.WOFF2",
            font("assets/fonts/JetBrainsMono-Italic.woff2"),
        );
        folder.write("fonts/math: 1.woff2", font("site/fonts/math.woff2"));
        folder.write("fonts/math- 1.woff2", font("site/fonts/familjen.woff2"));
        folder.write("fonts/twice.ttf", MONO);
        folder.write("fonts/broken.otf", "nothing");
        folder.write("fonts/old.woff", "nothing");
        folder.write("fonts/both-OFL.txt", "SIL Open Font License, for one");
        folder.write("fonts/LICENSE", "for the others");
        for develop in [false, true] {
            let how = How {
                develop,
                ..How::default()
            };
            let files = of(&folder, how);
            assert_eq!(
                names(&files),
                [
                    "fonts/alone.ttf",
                    "fonts/both.ttf",
                    "fonts/math- 1.ttf",
                    "fonts/math- 1-2.ttf",
                    LIST
                ]
            );
            let fonts = as_read(&files);
            let families: Vec<_> = fonts.iter().map(|(_, face)| &*face.families[0]).collect();
            let wanted = [
                "JetBrains Mono",
                "JetBrains Mono",
                "Familjen Grotesk",
                "STIX Two Math",
            ];
            assert_eq!(families, wanted);
            assert_eq!(files.families["fonts/math- 1-2.ttf"], "STIX Two Math");
            assert_eq!(fonts[1].0.len() == MONO.len(), develop);
            assert_eq!(files.notes.len(), 3, "{:#?}", files.notes);
            assert_eq!(
                files.notes[0],
                "`fonts/broken.otf` is no font that Mosaic can read, so it isn't in the program. Fonts are files that end with `.ttf`, `.otf`, `.ttc` or `.woff2`. Whoever made the font has it as one of them."
            );
            assert!(files.notes[1].contains("fonts/old.woff"));
            assert_eq!(
                files.notes[2],
                "`fonts/twice.ttf` isn't in the program, because `fonts/both.ttf` has the same font with all of its letters."
            );
            let notices: Vec<_> = files
                .notices
                .iter()
                .map(|n| (&*n.name, n.license))
                .collect();
            assert_eq!(
                notices,
                [
                    ("JetBrains Mono", ""),
                    ("Familjen Grotesk", ""),
                    ("STIX Two Math", ""),
                    ("JetBrains Mono", "OFL-1.1"),
                ]
            );
        }
        let files = of(
            &folder,
            How {
                in_terminal: true,
                ..How::default()
            },
        );
        assert!(files.all.is_empty() && files.notes.is_empty() && files.notices.is_empty());
    }

    #[test]
    fn only_the_letters_that_a_program_shows() {
        let folder = TestFolder::package("component Main { Text(\"a\") }\n");
        folder.write("fonts/mono.ttf", MONO);
        folder.write(
            "fonts/mono-again.woff2",
            font("assets/fonts/JetBrainsMono.woff2"),
        );
        folder.write("fonts/math.woff2", font("site/fonts/math.woff2"));
        let letters: Letters = "Text фон".chars().collect();
        let how = How {
            letters: Some(&letters),
            ..How::default()
        };
        let files = of(&folder, how);
        assert_eq!(
            names(&files),
            ["fonts/math.ttf", "fonts/mono-again.ttf", LIST]
        );
        for (data, _) in as_read(&files) {
            assert!(data.len() < 30_000, "{}", data.len());
            let has = Letters::of_font(&data).expect("a font");
            assert!(has.has('T') && !has.has('Q'));
        }
        let none: Letters = "漢".chars().collect();
        let how = How {
            letters: Some(&none),
            ..How::default()
        };
        let files = of(&folder, how);
        assert!(files.all.is_empty());
        assert_eq!(files.notes.len(), 3, "{:?}", files.notes);
    }

    #[test]
    fn a_font_that_may_not_be_changed_stays_whole() {
        let folder = TestFolder::package("component Main { Text(\"a\") }\n");
        folder.write("fonts/mono.ttf", MONO);
        folder.write(
            "fonts/OFL.txt",
            "Copyright 2020 A, with Reserved Font Name \"JetBrains\".",
        );
        let letters: Letters = "Text".chars().collect();
        let how = How {
            letters: Some(&letters),
            ..How::default()
        };
        let files = of(&folder, how);
        assert_eq!(as_read(&files)[0].0, MONO);
        assert_eq!(
            files.notes,
            [
                "`fonts/mono.ttf` is in the program with all of its letters, because its license allows the name \"JetBrains\" only for the font as it is."
            ]
        );
        // `fsType` of `OS/2`: neither to be given away nor to be changed.
        let mut font = MONO.to_vec();
        let record = font[12..]
            .chunks(16)
            .find(|record| record.starts_with(b"OS/2"));
        let at = u32::from_be_bytes(record.expect("a table")[8..12].try_into().unwrap()) as usize;
        font[at + 8..at + 10].copy_from_slice(&[1, 2]);
        folder.write("fonts/mono.ttf", &font);
        folder.write("fonts/OFL.txt", "");
        let files = of(&folder, how);
        assert_eq!(as_read(&files)[0].0, font);
        assert_eq!(files.notes.len(), 2, "{:?}", files.notes);
        assert!(files.notes[0].contains("may not be given away"));
        assert!(files.notes[1].contains("no letters may be left out"));
    }

    #[test]
    fn a_file_with_several_fonts() {
        // One after the other, with the tables where they are.
        let fonts = [MONO, mosaic_text::assets::JETBRAINS_MONO_ITALIC];
        let mut file = b"ttcf\0\x01\0\0\0\0\0\x02".to_vec();
        file.resize(20, 0);
        for (n, font) in fonts.iter().enumerate() {
            let start = file.len() as u32;
            file[12 + 4 * n..16 + 4 * n].copy_from_slice(&start.to_be_bytes());
            let mut font = font.to_vec();
            let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
            for record in font[12..].as_chunks_mut::<16>().0.iter_mut().take(count) {
                let at = u32::from_be_bytes(record[8..12].try_into().unwrap()) + start;
                record[8..12].copy_from_slice(&at.to_be_bytes());
            }
            file.extend(font);
            file.resize(file.len().next_multiple_of(4), 0);
        }
        let folder = TestFolder::package("component Main { Text(\"a\") }\n");
        folder.write("fonts/mono.ttc", &file);
        let files = of(
            &folder,
            How {
                develop: true,
                ..How::default()
            },
        );
        assert_eq!(names(&files), ["fonts/mono.ttc", LIST]);
        assert_eq!(as_read(&files)[0].0, file);
        let letters: Letters = "Text".chars().collect();
        let files = of(
            &folder,
            How {
                letters: Some(&letters),
                ..How::default()
            },
        );
        assert_eq!(names(&files), ["fonts/mono.ttf", "fonts/mono-2.ttf", LIST]);
        let slants: Vec<_> = as_read(&files)
            .iter()
            .map(|(_, face)| face.italic)
            .collect();
        assert_eq!(slants, [false, true]);
    }

    #[test]
    fn names_of_families() {
        let face = |name: &str| FaceInfo {
            families: vec![name.into()],
            ..mosaic_text::faces(&FontData::from(MONO)).expect("a font")[0].clone()
        };
        let all = ["A", "B", "A", "C"].map(face);
        let all: Vec<&FaceInfo> = all.iter().collect();
        assert_eq!(families(&all[..1]), "A");
        assert_eq!(families(&all[..3]), "A and B");
        assert_eq!(families(&all), "A and 2 others");
    }
}
