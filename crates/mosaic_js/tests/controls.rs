//! What people get from controls of the library in a real browser: tooltips on a page whose script has only what they need.

mod common;

use common::app::{browser, build};
use mosaic_js::Entry;

#[test]
fn a_picture_says_what_it_does() {
    for is_dev in [true, false] {
        let app = build(
            "crates/mosaic_js/tests/programs/tips.mos",
            &Entry::App,
            is_dev,
        );
        if is_dev {
            // This page is about what is left when all of these are out.
            let script = std::fs::read_to_string(app.folder.join("app.js")).expect("a script");
            for name in ["orderLayers", "frontLayer", "dismissTop", "openModal"] {
                assert!(!script.contains(&format!("const {name} = ")), "{name}");
            }
        }
        if !common::has_browser() {
            continue;
        }
        let folder = app.folder.to_str().expect("a path that is text");
        let found = browser("tips.mjs", &[folder]);
        let found: Vec<String> = found.iter().map(ToString::to_string).collect();
        let wanted = [r#"["usual",[]]"#, r#"["text at 200 %",[]]"#];
        assert_eq!(found, wanted, "dev: {is_dev}");
    }
}
