//! Fonts that were made smaller, or packed, stay for the next time: both take seconds for a large one.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

use mosaic_font::{Keep, smaller};

use crate::answer::Failure;
use crate::files::{describe, shown};

/// The file in the folder for built parts that is made from this, and that `make` makes if it isn't there. `None` if `make` can't.
///
/// Another version of this tool makes its own.
pub fn kept(
    cache: &Path,
    from: &[&[u8]],
    ending: &str,
    make: impl FnOnce() -> Option<Vec<u8>>,
) -> Result<Option<PathBuf>, Failure> {
    let path = cache.join(format!("font_{:032x}.{ending}", hash(from)));
    let size = |path: &Path| fs::metadata(path).ok().map(|data| data.len());
    if let Some(size) = size(&path) {
        // What nobody used for a long time is removed.
        if let Ok(file) = fs::File::options().append(true).open(&path) {
            _ = file.set_modified(SystemTime::now());
        }
        return Ok((size > 0).then_some(path));
    }
    // An empty file says that it can't be made.
    let made = make().unwrap_or_default();
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let part = cache.join(format!("new_{}_{next}.{ending}", std::process::id()));
    let written = fs::create_dir_all(cache).and_then(|()| fs::write(&part, &made));
    // Nobody ever sees a part of one.
    let written = written.and_then(|()| fs::rename(&part, &path));
    written.map_err(|error| {
        let place = shown(&path);
        Failure::tool(format!("`{place}` can't be written: {}", describe(&error)))
    })?;
    Ok((!made.is_empty()).then_some(path))
}

/// [`smaller`], of which the result is kept.
pub fn kept_smaller(cache: &Path, font: &[u8], keep: Keep<'_>) -> Result<Option<PathBuf>, Failure> {
    let ranges = keep
        .letters
        .into_iter()
        .flat_map(|letters| letters.ranges());
    let ranges = ranges.flat_map(|range| [*range.start(), *range.end()]);
    let letters: Vec<u8> = ranges.flat_map(u32::to_be_bytes).collect();
    let how = [keep.letters.is_some().into(), keep.hints.into()];
    kept(cache, &[font, &letters, &how], ending(font), || {
        smaller(font, keep)
    })
}

/// What the name of a file with this font ends with.
pub fn ending(font: &[u8]) -> &'static str {
    match font.get(..4) {
        Some(b"OTTO") => "otf",
        Some(b"ttcf") => "ttc",
        _ => "ttf",
    }
}

/// FNV-1a with 128 bits, over the parts, where they end, and the program that asks.
fn hash(parts: &[&[u8]]) -> u128 {
    const PRIME: u128 = 0x0100_0000_0000_0000_0000_013b;
    let program = std::env::current_exe().and_then(fs::metadata);
    let program = program.ok().map(|data| (data.len(), data.modified().ok()));
    let program = format!("{program:?}");
    let parts = parts.iter().copied().chain([program.as_bytes()]);
    parts.fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d, |hash, part| {
        let end = (part.len() as u64).to_le_bytes();
        let bytes = part.iter().chain(&end);
        bytes.fold(hash, |hash: u128, byte| {
            (hash ^ u128::from(*byte)).wrapping_mul(PRIME)
        })
    })
}

#[cfg(test)]
mod tests {
    use mosaic_font::Letters;

    use super::*;
    use crate::testing::TestFolder;

    #[test]
    fn what_was_made_stays() {
        let folder = TestFolder::new(&[]);
        let cache = folder.join("cache");
        let get = |from: &[&[u8]], make: Option<&str>| {
            let make = || make.map(|text| text.as_bytes().to_vec());
            let place = kept(&cache, from, "ttf", make).expect("a file");
            place.map(|place| fs::read_to_string(place).expect("a text"))
        };
        assert_eq!(get(&[b"a", b"b"], Some("one")).as_deref(), Some("one"));
        assert_eq!(get(&[b"a", b"b"], Some("two")).as_deref(), Some("one"));
        assert_eq!(get(&[b"ab", b""], Some("three")).as_deref(), Some("three"));
        assert_eq!(get(&[b"c"], None), None);
        assert_eq!(get(&[b"c"], Some("late")), None);
        assert_eq!(fs::read_dir(&cache).expect("a folder").count(), 3);
    }

    #[test]
    fn other_letters_are_another_file() {
        let folder = TestFolder::new(&[]);
        let font = mosaic_text::assets::JETBRAINS_MONO;
        let get = |letters: Option<&str>| {
            let letters = letters.map(|text| text.chars().collect::<Letters>());
            let keep = Keep {
                letters: letters.as_ref(),
                hints: false,
            };
            let place = kept_smaller(folder.path(), font, keep).expect("a file");
            fs::metadata(place.expect("a smaller font"))
                .expect("a file")
                .len()
        };
        let (few, more, all) = (get(Some("ab")), get(Some("abcdefg")), get(None));
        assert!(few < more && more < all && all < font.len() as u64);
        assert_eq!(get(Some("ba")), few);
    }
}
