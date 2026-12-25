//! What may be done with a font.

use std::fmt;

use read_fonts::types::NameId;
use read_fonts::{FontRef, TableProvider as _};

use crate::{FaceInfo, FontFile, bytes, sfnt};

/// What a font says about giving it away with a program. Free fonts allow all of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rights {
    /// It may go along with a program or a page.
    pub embed: bool,
    /// Letters may be left out.
    pub subset: bool,
}

impl Rights {
    pub(crate) fn of(font: &[u8]) -> Self {
        // `fsType` of `OS/2`. The lowest four bits are one after the other, and the most generous counts.
        let tables = sfnt::Tables::read(font, 0);
        let kind = tables.and_then(|tables| bytes::u16_at(tables.get(b"OS/2")?, 8));
        let kind = kind.unwrap_or(0);
        Self {
            embed: kind & 0xE != 2,
            subset: kind & 0x100 == 0,
        }
    }
}

/// Why a font has to go along as it is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Fixed {
    /// It says itself that no letters may be left out.
    ByItself,
    /// Its license keeps this name for the font as it is, and the name of its family has it.
    Reserved(String),
}

/// Goes on after "because".
impl fmt::Display for Fixed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ByItself => write!(f, "it says of itself that no letters may be left out"),
            Self::Reserved(name) => {
                write!(
                    f,
                    "its license allows the name {name:?} only for the font as it is"
                )
            }
        }
    }
}

impl FontFile {
    /// Why nothing may be left out of one of [`Self::faces`]. `None` if that is allowed, as with most free fonts.
    pub fn fixed(&self, face: &FaceInfo) -> Option<Fixed> {
        if !self.rights.subset {
            return Some(Fixed::ByItself);
        }
        let beside = self
            .license
            .iter()
            .flat_map(|license| reserved(&license.text));
        // Many who give a font away write it only into the font.
        let own = said(&self.data, face.index);
        let own = own.iter().flat_map(|text| reserved(text));
        let has = |name: &String| {
            let name = plain(name);
            let mut families = face.families.iter();
            !name.is_empty() && families.any(|family| plain(family).contains(&name))
        };
        beside.chain(own).find(has).map(Fixed::Reserved)
    }
}

/// For comparing names: small letters and digits.
fn plain(name: &str) -> String {
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

/// What a font says about who made it and what may be done with it.
fn said(font: &[u8], index: u32) -> Vec<String> {
    let Ok(font) = FontRef::from_index(font, index) else {
        return Vec::new();
    };
    let Ok(names) = font.name() else {
        return Vec::new();
    };
    let wanted = [NameId::COPYRIGHT_NOTICE, NameId::LICENSE_DESCRIPTION];
    let records = names.name_record().iter();
    let records =
        records.filter(|record| record.is_unicode() && wanted.contains(&record.name_id()));
    let texts = records.filter_map(|record| record.string(names.string_data()).ok());
    texts.map(|text| text.chars().collect()).collect()
}

/// The names that a license keeps for the font as it is: `with Reserved Font Names "Fira" and "Fira Mono"`.
fn reserved(license: &str) -> Vec<String> {
    const WORDS: &str = "reserved font name";
    // As long as the text itself.
    let small = license.to_ascii_lowercase();
    let mut names = Vec::new();
    for (at, _) in small.match_indices(WORDS) {
        // The SIL Open Font License explains the words, and then says what may not be done with "the Reserved Font Name(s)".
        let after = &license[at + WORDS.len()..];
        if after.starts_with(['"', '\u{201d}']) || after.starts_with("(s) unless") {
            continue;
        }
        let after = after.strip_prefix("(s)").unwrap_or(after);
        let after = after.trim_start_matches(['s', 'S']);
        let after = after.trim_start_matches(|c: char| c.is_whitespace() || c == ':');
        let after = after.split("\n\n").next().unwrap_or_default();
        names.extend(names_in(after));
    }
    names
}

/// The names at the start of a text, with quotes around them or without.
fn names_in(mut text: &str) -> Vec<String> {
    let is_quote = |c: char| "\"'`\u{201c}\u{201d}\u{2018}\u{2019}\u{ab}\u{bb}".contains(c);
    let mut names = Vec::new();
    while let Some(inside) = text.strip_prefix(is_quote) {
        let Some((name, after)) = inside.split_once(is_quote) else {
            break;
        };
        names.push(name.to_owned());
        text = after.trim_start_matches(|c: char| c.is_whitespace() || ",;&/".contains(c));
        for word in ["and ", "or "] {
            text = text.strip_prefix(word).unwrap_or(text).trim_start();
        }
    }
    if names.is_empty() {
        let line = text.split(['.', ';', '\n', '(']).next().unwrap_or_default();
        let parts = line.split([',', '&', '/']);
        let parts = parts.flat_map(|part| part.split(" and "));
        names.extend(parts.map(|part| part.trim().to_owned()));
    }
    names
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::License;

    #[test]
    fn names_that_a_license_reserves() {
        for (text, names) in [
            (
                "Copyright 2010, with Reserved Font Name \"TM Math\". STIX is a trademark.",
                &["TM Math"][..],
            ),
            ("with Reserved Font Name 'Source'.", &["Source"]),
            (
                "with Reserved Font Names \u{201c}Fira\u{201d} and \u{201c}Fira Mono\u{201d}.",
                &["Fira", "Fira Mono"],
            ),
            ("with Reserved Font Name Lobster.\nThis Font", &["Lobster"]),
            (
                "with Reserved Font Names: Gentium, Doulos and SIL\nThis",
                &["Gentium", "Doulos", "SIL"],
            ),
            (
                "with RESERVED FONT NAME\n\"Amiri\", \"Quran\"\n\nThis",
                &["Amiri", "Quran"],
            ),
            ("with Reserved Font Name(s) \"One\"", &["One"]),
            (
                "\"Reserved Font Name\" refers to any names specified as such",
                &[],
            ),
            (
                "may use the Reserved Font Name(s) unless explicit written permission",
                &[],
            ),
            ("with Reserved Font Name", &[""]),
            ("with Reserved Font Name \"open", &["\"open"]),
            ("Copyright 2020 The Inter Project Authors", &[]),
        ] {
            assert_eq!(reserved(text), names, "{text}");
        }
    }

    fn fixed(font: &[u8], license: &str) -> Option<Fixed> {
        let data = Arc::new(font.to_vec());
        let faces = mosaic_text::faces(&mosaic_text::FontData::from_shared(data.clone()));
        let mut file = FontFile::of_data("a.ttf", data, faces.expect("a font"));
        file.license = Some(Arc::new(License {
            place: "OFL.txt".into(),
            text: license.to_owned(),
        }));
        file.fixed(&file.faces[0])
    }

    #[test]
    fn only_names_of_the_family_count() {
        let font = mosaic_text::assets::JETBRAINS_MONO;
        let ofl = include_str!("../../../assets/fonts/JetBrainsMono-OFL.txt");
        assert_eq!(fixed(font, ofl), None);
        let with = |name: &str| {
            fixed(
                font,
                &format!("(c) A, with Reserved Font Name {name}.\n\n{ofl}"),
            )
        };
        assert_eq!(
            with("\"JetBrains\""),
            Some(Fixed::Reserved("JetBrains".into()))
        );
        assert_eq!(
            with("jetbrains  mono"),
            Some(Fixed::Reserved("jetbrains  mono".into()))
        );
        assert_eq!(with("\"Jet Set\""), None);
        assert_eq!(with(""), None);
    }
}
