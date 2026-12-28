//! The notices of everything that ends up in a program: their licenses want them to be with it.
//!
//! For the tools: they use this crate without its other features, and write the notices next to a program or into it. A program itself has
//! none of this inside.

mod crates;

use std::borrow::Cow;

use crates::CRATES;

/// Something that is in a program, and its license.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// What it is called.
    pub name: Cow<'static, str>,
    /// Empty for what has none.
    pub version: &'static str,
    /// The identifier of the license in the list of SPDX. Empty for one that nobody knows here.
    pub license: &'static str,
    /// Who made it, and the conditions.
    pub text: Cow<'static, str>,
}

impl Notice {
    /// For a font that a package brings, with the text that is beside it.
    pub fn of_font(family: &str, text: &str) -> Self {
        let has = |words: &str| text.to_ascii_lowercase().contains(words);
        let license = match () {
            () if has("sil open font license") => "OFL-1.1",
            () if has("apache license") && has("version 2.0") => "Apache-2.0",
            () => "",
        };
        Self {
            name: family.to_owned().into(),
            version: "",
            license,
            text: text.to_owned().into(),
        }
    }
}

/// Bits for the systems, as `tools/notices.py` writes them.
type Systems = u8;
const LINUX: Systems = 1;
const WINDOWS: Systems = 2;
const MACOS: Systems = 4;
const IOS: Systems = 8;
const ANDROID: Systems = 16;
const WEB: Systems = 32;

struct Crate {
    name: &'static str,
    version: &'static str,
    license: &'static str,
    /// The place in `licenses.txt`.
    text: usize,
    /// It is there on these systems if a program has all of these features.
    uses: &'static [(Systems, &'static [&'static str])],
}

const MIT: &str = include_str!("../../../../LICENSE");
const RUST: &str = include_str!("rust.txt");
const UNICODE: &str = include_str!("../../../mosaic_text/src/unicode/LICENSE-UNICODE");
const LUCIDE: &str = include_str!("../../../../std/icons/LICENSE");
const INTER: &str = include_str!("../../../../assets/fonts/Inter-OFL.txt");
const JETBRAINS_MONO: &str = include_str!("../../../../assets/fonts/JetBrainsMono-OFL.txt");
/// Texts of crates, with a form feed between them.
const LICENSES: &str = include_str!("licenses.txt");

/// The system that a target triple of Rust, or a name such as `linux`, is about.
fn system_of(target: &str) -> Systems {
    let has = |part: &str| target.contains(part);
    if has("android") {
        ANDROID
    } else if has("wasm") || target == "web" {
        WEB
    } else if has("windows") {
        WINDOWS
    } else if has("ios") {
        IOS
    } else if has("darwin") || has("macos") {
        MACOS
    } else {
        // Linux, and the BSDs, where the same is used.
        LINUX
    }
}

/// The features that these stand for, with those that they switch on.
fn all_features<'a>(features: &[&'a str]) -> Vec<&'a str> {
    let mut all = features.to_vec();
    if features.contains(&"images") {
        all.extend(["png", "jpeg", "webp", "gif", "svg"]);
    }
    // It takes the same crates along.
    if features.contains(&"command-line") {
        all.push("terminal");
    }
    all
}

/// Everything in a program that is linked with this library, built with these features for this target.
///
/// `has_icons` says whether it uses pictures of `std/icons`. The program's own packages aren't part of this.
pub fn notices(target: &str, features: &[&str], has_icons: bool) -> Vec<Notice> {
    let system = system_of(target);
    let features = all_features(features);
    let texts: Vec<&'static str> = LICENSES.split("\n\u{c}\n").map(str::trim_end).collect();
    let own = |name: &'static str, license, text: &'static str| Notice {
        name: name.into(),
        version: "",
        license,
        text: text.into(),
    };
    let mut all = vec![
        own("Mosaic", "MIT", MIT),
        own("The standard library of Rust", "MIT", RUST),
        own("Unicode data", "Unicode-3.0", UNICODE),
    ];
    if has_icons {
        all.push(own("Lucide icons", "ISC", LUCIDE));
    }
    if features.contains(&"bundled-fonts") {
        all.push(own("Inter", "OFL-1.1", INTER));
        all.push(own("JetBrains Mono", "OFL-1.1", JETBRAINS_MONO));
    }
    let is_there = |made: &&Crate| {
        made.uses.iter().any(|(systems, wanted)| {
            systems & system != 0 && wanted.iter().all(|feature| features.contains(feature))
        })
    };
    all.extend(CRATES.iter().filter(is_there).map(|made| Notice {
        name: made.name.into(),
        version: made.version,
        license: made.license,
        text: texts[made.text].into(),
    }));
    all
}

/// All notices as one text, for a file next to a program. Those with the same license are together.
pub fn as_text(notices: &[Notice]) -> String {
    let mut out = String::from("This program contains the following software.\n");
    let mut is_written = vec![false; notices.len()];
    for at in 0..notices.len() {
        if is_written[at] {
            continue;
        }
        let text = &notices[at].text;
        out.push_str("\n----------------------------------------\n\n");
        for (notice, is_written) in notices.iter().zip(&mut is_written).skip(at) {
            if notice.text == *text {
                *is_written = true;
                let line = format!("{} {}", notice.name, notice.version);
                out.push_str(line.trim_end());
                if !notice.license.is_empty() {
                    out.push_str(&format!(" ({})", notice.license));
                }
                out.push('\n');
            }
        }
        out.push('\n');
        out.push_str(text.trim());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(target: &str, features: &[&str]) -> Vec<Cow<'static, str>> {
        let all = notices(target, features, false);
        all.into_iter().map(|notice| notice.name).collect()
    }

    #[test]
    fn only_what_is_used() {
        let small = names("x86_64-unknown-linux-gnu", &["desktop", "x11"]);
        assert!(small.contains(&"raw-window-handle".into()), "{small:?}");
        assert!(!small.contains(&"harfrust".into()), "{small:?}");
        assert!(!small.contains(&"accesskit".into()), "{small:?}");
        let shaped = names("linux", &["desktop", "x11", "shaping", "accessibility"]);
        assert!(shaped.contains(&"harfrust".into()) && shaped.contains(&"accesskit".into()));
        assert!(!shaped.contains(&"windows-sys".into()));
        assert!(names("x86_64-pc-windows-msvc", &["desktop"]).contains(&"windows-sys".into()));
    }

    /// Without `mosaic_tui`, nothing would need this one.
    #[test]
    fn programs_for_the_command_line_have_all_of_theirs() {
        for target in ["linux", "windows", "macos"] {
            let line = names(target, &["command-line"]);
            assert_eq!(line, names(target, &["terminal", "command-line"]));
            assert!(line.contains(&"unicode-bidi".into()), "{line:?}");
        }
    }

    #[test]
    fn versions_are_those_in_use() {
        let lock = include_str!("../../../../Cargo.lock").replace("\r\n", "\n");
        for made in CRATES {
            let entry = format!("name = \"{}\"\nversion = \"{}\"\n", made.name, made.version);
            assert!(
                lock.contains(&entry),
                "{} {} isn't used any more: run tools/notices.py",
                made.name,
                made.version
            );
        }
    }

    #[test]
    fn every_notice_has_its_text() {
        let features = ["images", "bundled-fonts", "desktop", "accessibility", "gpu"];
        for target in ["linux", "windows", "macos", "ios", "android", "web"] {
            let all = notices(target, &features, true);
            assert!(all.iter().all(|notice| notice.text.len() > 200));
            let text = as_text(&all);
            assert!(all.iter().all(|notice| text.contains(&*notice.name)));
            assert!(text.contains("SIL OPEN FONT LICENSE"));
        }
    }

    #[test]
    fn fonts_of_a_package() {
        let fonts = [
            Notice::of_font("One", INTER),
            Notice::of_font("Two", INTER),
            Notice::of_font("Three", "Only for us."),
        ];
        let text = as_text(&fonts);
        assert!(text.contains("\n\nOne (OFL-1.1)\nTwo (OFL-1.1)\n\nCopyright"));
        assert!(text.ends_with("\n\nThree\n\nOnly for us.\n"));
        assert_eq!(text.matches("PREAMBLE").count(), 1);
    }
}
