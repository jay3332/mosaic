//! A link with a whole program in it, which the playground opens. What is after the `#` of an address is never sent, so no server sees the program.

use std::fs;
use std::path::Path;

use mosaic_base::json::Json;
use mosaic_base::{base64, obj};

use crate::answer::{Answer, Failure};
use crate::files::{describe, shown};
use crate::style::Style;

const PLAYGROUND: &str = "https://jay3332.github.io/mosaic/play/";

/// As much as the playground opens, in characters as JavaScript counts them: `playground/page/address.js` has the same numbers.
const MOST_PACKED: usize = 64_000;
const MOST_TEXT: usize = 300_000;

/// A link that opens a program in the playground.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Link(pub String);

/// Makes a link of a file. Nothing is sent anywhere.
pub fn share(file: &Path) -> Result<Link, Failure> {
    let place = shown(file);
    if file.is_dir() {
        let message = format!("`{place}` is a folder, and a link has one file in it");
        return Err(Failure::usage(message).hint("Name the file: `mosaic share src/main.mos`"));
    }
    let text = fs::read_to_string(file)
        .map_err(|error| Failure::tool(format!("`{place}` can't be read: {}", describe(&error))))?;
    link(&text).ok_or_else(|| Failure::tool(format!("`{place}` is too long for a link")))
}

fn link(text: &str) -> Option<Link> {
    let packed = base64::encode(&mosaic_bundle::zlib(text.as_bytes()));
    let packed = packed.trim_end_matches('=').replace('+', "-");
    // The version of this form is in front.
    let packed = format!("1.{}", packed.replace('/', "_"));
    let fits = packed.len() <= MOST_PACKED && text.encode_utf16().count() <= MOST_TEXT;
    fits.then(|| Link(format!("{PLAYGROUND}#{packed}")))
}

impl Answer for Link {
    fn text(&self, _: Style) -> String {
        format!("{}\n", self.0)
    }

    fn json(&self) -> Json {
        obj! { "link" => &*self.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_fits_in_a_link() {
        let is_there = |text: &str| link(text).is_some();
        assert!(is_there("") && is_there(&"a".repeat(MOST_TEXT)));
        assert!(!is_there(&"a".repeat(MOST_TEXT + 1)));
        // Two units in JavaScript, and four bytes here.
        assert!(is_there(&"😀".repeat(MOST_TEXT / 2)));
        assert!(!is_there(&"😀".repeat(MOST_TEXT / 2 + 1)));
        // Letters without any order become little shorter.
        let mut seed = 3u32;
        let any = |_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            char::from(b'a' + (seed >> 16) as u8 % 26)
        };
        let text: String = (0..100_000).map(any).collect();
        assert!(!is_there(&text) && is_there(&text[..50_000]));
    }
}
