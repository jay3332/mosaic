//! On a Mac, text has to look as Core Text shows it. The fonts for that are only there, so elsewhere nothing is tested.
//!
//! The example `core_text` prints what differs.
#![cfg(target_os = "macos")]

#[allow(dead_code)]
#[path = "core_text/compare.rs"]
mod compare;
#[allow(dead_code)]
#[path = "core_text/reference.rs"]
mod reference;

use compare::Fonts;

#[test]
fn first_fonts() {
    reference::set_language("en");
    let mut fonts = Fonts::new("en");
    for look in compare::looks() {
        let style = compare::style(&mut fonts.db, &look);
        let id = fonts.db.find(&style);
        let name = fonts.name(id);
        let theirs = reference::font(&look);
        assert!(
            compare::same(&name, &theirs),
            "{look:?}: {} is {}",
            name.shown,
            reference::name(&theirs)
        );
    }
}
