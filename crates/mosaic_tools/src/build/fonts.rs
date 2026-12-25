//! The fonts in the folder `fonts` of a package on pages.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use mosaic_font::{FaceInfo, Keep, Letters, to_woff2};
use mosaic_ir::Program;
use mosaic_rt::notices::{Notice, as_text};

use super::native_fonts::{is_packed, leave_out, stem, unreadable, warning};
use crate::answer::Failure;
use crate::files::{describe, shown};
use crate::fonts::{Font, Fonts, Shown, ending, is_same, kept, kept_smaller};
use crate::workspace::Workspace;

/// What a page needs for its fonts.
#[derive(Default)]
pub(super) struct OfPage {
    pub css: String,
    pub files: Vec<(String, Vec<u8>)>,
    pub notes: Vec<String>,
}

impl OfPage {
    /// Adds a rule for the next font. Of several that fit equally well, a browser takes the last one, and everything else the first.
    fn put(&mut self, rule: &str) {
        self.css.insert_str(0, rule);
    }
}

fn read(from: &Path) -> Result<Vec<u8>, Failure> {
    fs::read(from).map_err(|error| {
        let place = shown(from);
        Failure::tool(format!("`{place}` can't be read: {}", describe(&error)))
    })
}

/// The fonts for a page, packed and with only the letters that the program can show. It is one that was optimized.
///
/// Their names say what is in them, so a browser that has one never has to ask for it again.
pub(super) fn for_page(
    workspace: &Workspace,
    program: &Program,
    cache: &Path,
) -> Result<OfPage, Failure> {
    let mut out = OfPage::default();
    let mut fonts = Fonts::of(workspace);
    out.notes.extend(unreadable(&fonts));
    if fonts.all.is_empty() {
        return Ok(out);
    }
    let shown = Shown::of(program);
    let all = fonts.all.clone();
    fonts.all.retain(|font| {
        // Unlike other programs, a browser looks for missing letters only in fonts that are named.
        let is_used = shown.uses(font);
        if !is_used {
            let (name, family) = (&font.name, font.family());
            out.notes.push(format!(
                "`{name}` isn't on the page, because the program never asks for the family {family:?}."
            ));
        }
        is_used
    });
    out.notes.extend(leave_out(&mut fonts.all, shown.only()));
    if let Some(why) = shown.others.as_ref().filter(|_| !fonts.all.is_empty()) {
        out.notes.push(format!(
            "The fonts have all of their letters, because {why}."
        ));
    }
    for font in &fonts.all {
        out.notes
            .extend(warning(font).filter(|note| !out.notes.contains(note)));
        let (data, format) = made(font, &all, &shown, cache, &mut out.notes)?;
        let (ending, kind) = format;
        let name = format!("{}-{:08x}.{ending}", stem(&font.name), short_hash(&data));
        for family in names(&font.face, &shown) {
            out.put(&rule(&font.face, &family, &name, kind));
        }
        out.files.push((format!("assets/{name}"), data));
    }
    let notices: Vec<Notice> = fonts
        .licenses()
        .into_iter()
        .flat_map(|(license, families)| {
            let families = families.into_iter();
            families.map(move |family| Notice::of_font(family, &license.text))
        })
        .collect();
    if !notices.is_empty() {
        let text = as_text(&notices).into_bytes();
        out.files.push(("assets/fonts/licenses.txt".into(), text));
    }
    Ok(out)
}

/// The fonts for a page that somebody works on: as they are, because everything else takes seconds.
pub(super) fn as_they_are(workspace: &Workspace) -> Result<OfPage, Failure> {
    let mut out = OfPage::default();
    let mut fonts = Fonts::of(workspace);
    out.notes.extend(unreadable(&fonts));
    out.notes.extend(leave_out(&mut fonts.all, None));
    for font in &fonts.all {
        let is_alone = font.file.faces.len() == 1;
        let (name, data) = if is_alone {
            (font.name.clone(), read(&font.file.place)?)
        } else {
            // Browsers can't choose one of several in a file.
            let Ok(data) = font.plain() else {
                continue;
            };
            let (stem, index) = (stem(&font.name), font.face.index);
            (format!("{stem}-{index}.{}", ending(&data)), data)
        };
        let family = without_quotes(font.family());
        out.put(&rule(&font.face, &family, &name, kind(&data).1));
        out.files.push((format!("assets/{name}"), data));
    }
    Ok(out)
}

/// The data of a font for a page, and what kind of file it is.
fn made(
    font: &Font,
    all: &[Font],
    shown: &Shown,
    cache: &Path,
    notes: &mut Vec<String>,
) -> Result<(Vec<u8>, (&'static str, &'static str)), Failure> {
    // It was read before, so this always works.
    let plain = font.plain().unwrap_or_default();
    let keep = Keep {
        letters: shown.only(),
        // Windows moves the lines of letters by them.
        hints: true,
    };
    let fixed = font.file.fixed(&font.face);
    if let Some(why) = &fixed {
        notes.push(format!(
            "`{}` is on the page with all of its letters, because {why}.",
            font.name
        ));
    }
    let smaller = match fixed {
        Some(_) => None,
        None => kept_smaller(cache, &plain, keep)?,
    };
    if smaller.is_none() {
        // Somebody has packed it already.
        let letters = Letters::of_font(&plain);
        let mut same = all.iter().filter(|other| {
            let is_same = stem(&other.name) == stem(&font.name)
                && other.face == font.face
                && other.file.faces.len() == 1;
            is_same
                && other
                    .plain()
                    .is_ok_and(|data| Letters::of_font(&data) == letters)
        });
        if let Some(packed) = same.find(|other| is_packed(&other.file.place)) {
            let data = read(&packed.file.place)?;
            let kind = kind(&data);
            return Ok((data, kind));
        }
    }
    let data = match smaller {
        Some(path) => read(&path)?,
        None => plain,
    };
    let packed = kept(cache, &[&data], "woff2", || to_woff2(&data))?;
    let data = match packed {
        Some(path) => read(&path)?,
        None => data,
    };
    let kind = kind(&data);
    Ok((data, kind))
}

/// The ending of the name of a file with this font, and what CSS calls it.
fn kind(font: &[u8]) -> (&'static str, &'static str) {
    match font.get(..4) {
        Some(b"wOF2") => ("woff2", "woff2"),
        Some(b"OTTO") => ("otf", "opentype"),
        _ => ("ttf", "truetype"),
    }
}

/// FNV-1a. Two versions of one font have the same name once in four billion times.
fn short_hash(data: &[u8]) -> u32 {
    data.iter().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193)
    })
}

/// The names of a font that the program asks for, or its usual one if that isn't known. A browser knows only those that a page tells it.
fn names(face: &FaceInfo, shown: &Shown) -> Vec<String> {
    let usual = without_quotes(&face.families[0]);
    let Some(asked) = shown.asked() else {
        return vec![usual];
    };
    let mut names: Vec<String> = Vec::new();
    for name in asked {
        let known = face.families.iter().find(|own| is_same(own, name));
        let known = known.map(|name| without_quotes(name));
        // It can have the same one in several languages.
        names.extend(known.filter(|name| !names.contains(name)));
    }
    names
}

/// A name between quotes in CSS inside of a page.
fn without_quotes(name: &str) -> String {
    name.trim().replace(['\\', '"', '<', '\n'], "")
}

/// `@font-face`, with the text in another font until this one is there.
fn rule(face: &FaceInfo, family: &str, file: &str, format: &str) -> String {
    let (least, most) = face.weight;
    let weight = if least == most {
        least.to_string()
    } else {
        format!("{least} {most}")
    };
    let slant = if face.italic {
        "font-style:italic;"
    } else {
        ""
    };
    let mut address = String::new();
    for byte in file.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.".contains(&byte) {
            address.push(char::from(byte));
        } else {
            _ = write!(address, "%{byte:02X}");
        }
    }
    format!(
        "@font-face{{font-family:\"{family}\";src:url(assets/{address}) format(\"{format}\");font-weight:{weight};{slant}font-display:swap}}"
    )
}

#[cfg(test)]
mod tests {
    use mosaic_ir::Optimize;
    use mosaic_ir::mono::{MonoOptions, mono_with};
    use mosaic_ir::opt::{OptOptions, opt};

    use super::*;
    use crate::testing::TestFolder;

    const MONO: &[u8] = mosaic_text::assets::JETBRAINS_MONO;

    fn font(path: &str) -> Vec<u8> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        fs::read(root.join(path)).expect("a font")
    }

    /// The page of a package, which is built once in the folder for built parts.
    fn page(folder: &TestFolder) -> OfPage {
        let workspace = Workspace::open(folder.path()).expect("a package");
        let mut checked = mosaic_check::check(workspace.project());
        let wrong = checked.diagnostics.iter().find(|found| found.is_error());
        assert!(wrong.is_none(), "{wrong:?}");
        mosaic_check::start(workspace.project(), &mut checked).expect("a program");
        let only = MonoOptions {
            target: Some("web".into()),
            ..MonoOptions::app()
        };
        let program = mono_with(checked.program, &only).expect("a program");
        let program = opt(program, &OptOptions::release(Optimize::Balanced));
        for_page(&workspace, &program, &folder.join("cache")).expect("fonts")
    }

    fn letters(data: &[u8]) -> Letters {
        let place = Path::new("a.woff2");
        let (data, _) = mosaic_font::read_data(place, data.to_vec()).expect("a font");
        Letters::of_font(&data).expect("a font")
    }

    const NAMED: &str = "app Small { window Main { Home() } }\ncomponent Home { Text(\"Wörter\", font: raw Font(family: \"JetBrains Mono\")) }\n";

    #[test]
    fn a_page_gets_only_the_letters_that_it_shows() {
        let folder = TestFolder::package(NAMED);
        folder.write("fonts/one font.ttf", MONO);
        folder.write(
            "fonts/one font.woff2",
            font("assets/fonts/JetBrainsMono.woff2"),
        );
        folder.write("fonts/math.woff2", font("site/fonts/math.woff2"));
        folder.write("fonts/broken.otf", "nothing");
        folder.write("fonts/LICENSE", "SIL Open Font License, for one");
        let made = page(&folder);
        let names: Vec<_> = made.files.iter().map(|(name, _)| &**name).collect();
        let [name, "assets/fonts/licenses.txt"] = names[..] else {
            panic!("{names:?}");
        };
        let hash = name.strip_prefix("assets/fonts/one font-");
        let hash = hash
            .and_then(|rest| rest.strip_suffix(".woff2"))
            .expect("a hash");
        assert_eq!(
            made.css,
            format!(
                "@font-face{{font-family:\"JetBrains Mono\";src:url(assets/fonts/one%20font-{hash}.woff2) format(\"woff2\");font-weight:100 800;font-display:swap}}"
            )
        );
        let data = &made.files[0].1;
        assert!(data.len() < 10_000, "{}", data.len());
        let letters = letters(data);
        assert!("Wörter …".chars().all(|c| letters.has(c)) && !letters.has('Q'));
        assert_eq!(made.notes.len(), 2, "{:#?}", made.notes);
        assert!(made.notes[0].contains("broken.otf"));
        assert_eq!(
            made.notes[1],
            "`fonts/math.woff2` isn't on the page, because the program never asks for the family \"STIX Two Math\"."
        );
        // Another text has another name, and the same one the same.
        assert_eq!(page(&folder).files, made.files);
        folder.write("src/main.mos", NAMED.replace("Wörter", "Quark"));
        assert_ne!(page(&folder).files[0].0, made.files[0].0);
    }

    #[test]
    fn a_font_whose_letters_are_not_known_has_all() {
        let folder = TestFolder::package(
            "app Small { window Main { Home() } }\ncomponent Home {\n  state text = \"\"\n  Column {\n    TextInput(label: \"Name\", value: bind text)\n    Text(text, font: raw Font(family: \"JetBrains Mono\"))\n  }\n}\n",
        );
        folder.write("fonts/mono.ttf", MONO);
        let made = page(&folder);
        assert_eq!(
            made.notes,
            ["The fonts have all of their letters, because people can type text."]
        );
        let data = &made.files[0].1;
        assert_eq!(Some(letters(data)), Letters::of_font(MONO));
        assert!(data.len() < MONO.len() / 2, "{}", data.len());
    }

    #[test]
    fn a_font_that_may_not_be_changed_is_only_packed() {
        let folder = TestFolder::package(NAMED);
        let packed = font("assets/fonts/JetBrainsMono.woff2");
        folder.write("fonts/mono.ttf", MONO);
        folder.write("fonts/OFL.txt", "with Reserved Font Name \"JetBrains\".");
        let made = page(&folder);
        assert!(made.notes[0].contains("is on the page with all of its letters"));
        assert_eq!(Some(letters(&made.files[0].1)), Letters::of_font(MONO));
        // One that is packed already goes along as it is.
        fs::remove_file(folder.join("fonts/mono.ttf")).expect("a file");
        folder.write("fonts/mono.woff2", &packed);
        assert_eq!(page(&folder).files[0].1, packed);
    }

    #[test]
    fn whoever_works_on_a_page_gets_fonts_as_they_are() {
        let folder = TestFolder::package(NAMED);
        folder.write("fonts/mono.ttf", MONO);
        folder.write("fonts/math.woff2", font("site/fonts/math.woff2"));
        let workspace = Workspace::open(folder.path()).expect("a package");
        let made = as_they_are(&workspace).expect("fonts");
        let names: Vec<_> = made.files.iter().map(|(name, _)| &**name).collect();
        assert_eq!(names, ["assets/fonts/math.woff2", "assets/fonts/mono.ttf"]);
        assert_eq!(made.files[1].1, MONO);
        assert!(
            made.css
                .contains("url(assets/fonts/mono.ttf) format(\"truetype\")")
        );
    }
}
