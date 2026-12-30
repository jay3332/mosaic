//! A link with a whole program in it, which the playground opens. What is after the `#` of an address is never sent, so no server sees the program.

use std::fs;
use std::path::Path;

use mosaic_base::json::Json;
use mosaic_base::{base64, obj};
use mosaic_check::Project;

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

/// Makes a link of a file, if the playground can open it. Nothing is sent anywhere.
pub fn share(file: &Path) -> Result<Link, Failure> {
    let place = shown(file);
    if file.is_dir() {
        let message = format!("`{place}` is a folder, and a link has one file in it");
        return Err(Failure::usage(message).hint("Name the file: `mosaic share src/main.mos`"));
    }
    let text = fs::read_to_string(file)
        .map_err(|error| Failure::tool(format!("`{place}` can't be read: {}", describe(&error))))?;
    if let Some(module) = needed(&text) {
        let message = format!("`{place}` imports `{module}`, and a link holds one file");
        return Err(Failure::tool(message).hint("Put what it needs from there into the file"));
    }
    link(&text).ok_or_else(|| {
        let message = format!("`{place}` is too long for a link");
        Failure::tool(message)
            .hint("There is room for 300,000 characters, and for 64,000 when they are compressed")
    })
}

/// The first module that a program imports and that the library doesn't have. A wrong name behind `std` is a mistake like any other.
fn needed(text: &str) -> Option<String> {
    let project = Project::single("main.mos", text);
    let found = mosaic_check::check(&project).diagnostics.into_iter();
    let mut modules = found
        .filter(|problem| problem.code == "import.unknown_module")
        .map(|problem| project.sources().slice(problem.span).to_owned());
    modules.find(|module| module != "std" && !module.starts_with("std."))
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
    fn what_a_program_needs() {
        for (text, module) in [
            ("import cards\n", Some("cards")),
            (
                "import std.markdown.{Markdown}\nimport std.ui.{Row}\nimport cards.row.{Row as R}\n",
                Some("cards.row"),
            ),
            // Somebody wants to ask about the mistakes.
            ("import std.uii.{Row}\nconst a: int = \"b\"\n", None),
            ("component A { Text(\"import cards\" }\n", None),
        ] {
            assert_eq!(needed(text).as_deref(), module, "{text}");
        }
    }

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
