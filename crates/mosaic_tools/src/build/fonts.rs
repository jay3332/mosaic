//! The fonts in the folder `fonts` of a package on pages.

use std::fs;
use std::path::Path;

use mosaic_check::{Asset, Checked};
use mosaic_text::FontFace;

use crate::answer::Failure;
use crate::files::{describe, shown};
use crate::workspace::Workspace;

/// What a page needs for its fonts.
#[derive(Default)]
pub(super) struct Fonts {
    pub css: String,
    pub files: Vec<(String, Vec<u8>)>,
    pub notes: Vec<String>,
}

/// What is before the ending of a name.
fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn is_for_pages(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".woff2")
}

fn read(from: &Path) -> Result<Vec<u8>, Failure> {
    fs::read(from).map_err(|error| {
        let place = shown(from);
        Failure::tool(format!("`{place}` can't be read: {}", describe(&error)))
    })
}

/// The fonts for a page. Of two files with one name, such as `lato.ttf` and `lato.woff2`, the page gets the second, and the first says what is
/// in it. One alone gets smaller here.
pub(super) fn for_page(workspace: &Workspace, checked: &Checked) -> Result<Fonts, Failure> {
    let mut out = Fonts::default();
    let all: Vec<&Asset> = checked.assets.iter().filter(|a| a.is_font()).collect();
    for asset in &all {
        let Some(from) = workspace.project().place_of_asset(asset) else {
            continue;
        };
        let partner = all.iter().find(|other| {
            stem(&other.name) == stem(&asset.name)
                && is_for_pages(&other.name) != is_for_pages(&asset.name)
        });
        let bytes = read(&from)?;
        if is_for_pages(&asset.name) {
            if partner.is_none() {
                // What is in it is packed, so its name has to say it.
                let name = stem(asset.name.rsplit('/').next().unwrap_or_default());
                let face = FontFace {
                    family: name.to_owned(),
                    weight: (1, 1000),
                    is_italic: false,
                };
                out.css += &rule(&face, &asset.name, "woff2");
                out.notes.push(format!(
                    "Pages know `{}` as the family {name:?}. With its `.ttf` or `.otf` beside it, they know its real name, and other programs can show it.",
                    asset.name
                ));
            }
            out.files.push((format!("assets/{}", asset.name), bytes));
            continue;
        }
        let faces = FontFace::all_in(&bytes);
        let [face] = &faces[..] else {
            out.notes.push(if faces.is_empty() {
                format!("`{}` isn't a font that can be read.", asset.name)
            } else {
                format!(
                    "Pages can't use `{}`, because there are several fonts in it.",
                    asset.name
                )
            });
            continue;
        };
        match partner {
            Some(partner) => out.css += &rule(face, &partner.name, "woff2"),
            None => {
                let name = format!("{}.woff", stem(&asset.name));
                out.css += &rule(face, &name, "woff");
                out.files.push((format!("assets/{name}"), packed(&bytes)));
            }
        }
    }
    Ok(out)
}

/// `@font-face`, with the text in another font until this one is there.
fn rule(face: &FontFace, file: &str, format: &str) -> String {
    let family = face.family.replace(['\\', '"', '<'], "");
    let (least, most) = face.weight;
    let weight = if least == most {
        least.to_string()
    } else {
        format!("{least} {most}")
    };
    let slant = if face.is_italic {
        "font-style:italic;"
    } else {
        ""
    };
    let mut address = String::new();
    for byte in file.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.".contains(&byte) {
            address.push(char::from(byte));
        } else {
            address += &format!("%{byte:02X}");
        }
    }
    format!(
        "@font-face{{font-family:\"{family}\";src:url(assets/{address}) format(\"{format}\");font-weight:{weight};{slant}font-display:swap}}"
    )
}

/// A font as WOFF, with each of its tables packed.
fn packed(font: &[u8]) -> Vec<u8> {
    let u16_at = |at: usize| usize::from(u16::from_be_bytes([font[at], font[at + 1]]));
    let u32_at =
        |at: usize| u32::from_be_bytes([font[at], font[at + 1], font[at + 2], font[at + 3]]);
    let count = u16_at(4);
    let (mut list, mut data) = (Vec::new(), Vec::new());
    let start = 44 + 20 * count;
    let mut whole = 12 + 16 * count;
    for record in (0..count).map(|i| 12 + 16 * i) {
        let (offset, len) = (u32_at(record + 8) as usize, u32_at(record + 12) as usize);
        let table = font.get(offset..offset + len).unwrap_or_default();
        let small = mosaic_bundle::zlib(table);
        let written = if small.len() < table.len() {
            &small[..]
        } else {
            table
        };
        list.extend(&font[record..record + 4]);
        for number in [start + data.len(), written.len(), table.len()] {
            list.extend((number as u32).to_be_bytes());
        }
        list.extend(&font[record + 4..record + 8]);
        data.extend(written);
        data.resize(data.len().next_multiple_of(4), 0);
        whole += table.len().next_multiple_of(4);
    }
    let mut out = b"wOFF".to_vec();
    out.extend(&font[..4]);
    out.extend(((start + data.len()) as u32).to_be_bytes());
    out.extend((count as u16).to_be_bytes());
    out.extend([0, 0]);
    out.extend((whole as u32).to_be_bytes());
    // The version of the font, and no description and no private part.
    out.extend([0, 1, 0, 0]);
    out.resize(44, 0);
    out.extend(list);
    out.extend(data);
    out
}

#[cfg(test)]
mod tests {
    use mosaic_check::check;

    use super::for_page;
    use crate::testing::TestFolder;
    use crate::workspace::Workspace;

    const FONT: &[u8] = mosaic_text::assets::JETBRAINS_MONO;

    #[test]
    fn a_page_gets_the_file_that_it_can_use() {
        let folder = TestFolder::package("component Main { Text(\"a\") }\n");
        folder.write("fonts/one font.ttf", FONT);
        folder.write("fonts/both.ttf", FONT);
        folder.write("fonts/both.woff2", "packed");
        folder.write("fonts/alone.woff2", "packed");
        folder.write("fonts/broken.otf", "nothing");
        folder.write("fonts/LICENSE", "not a font");
        let workspace = Workspace::open(folder.path()).unwrap();
        let checked = check(workspace.project());

        let page = for_page(&workspace, &checked).unwrap();
        let names: Vec<_> = page.files.iter().map(|(name, _)| name.as_str()).collect();
        let wanted = ["alone.woff2", "both.woff2", "one font.woff"];
        assert_eq!(names, wanted.map(|name| format!("assets/fonts/{name}")));
        let rules: Vec<_> = page.css.split_inclusive('}').collect();
        assert_eq!(
            rules,
            [
                "@font-face{font-family:\"alone\";src:url(assets/fonts/alone.woff2) format(\"woff2\");font-weight:1 1000;font-display:swap}",
                "@font-face{font-family:\"JetBrains Mono\";src:url(assets/fonts/both.woff2) format(\"woff2\");font-weight:100 800;font-display:swap}",
                "@font-face{font-family:\"JetBrains Mono\";src:url(assets/fonts/one%20font.woff) format(\"woff\");font-weight:100 800;font-display:swap}",
            ]
        );
        assert_eq!(page.notes.len(), 2, "{:?}", page.notes);
        let packed = &page.files[2].1;
        assert!(packed.starts_with(b"wOFF\0\x01\0\0") && packed.len() < FONT.len() * 4 / 5);
        assert_eq!(packed[8..12], (packed.len() as u32).to_be_bytes());
    }
}
