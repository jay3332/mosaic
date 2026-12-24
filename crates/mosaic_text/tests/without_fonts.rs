//! Without the feature `fonts`, no font file is read, and text for terminals is laid out all the same.
#![cfg(not(feature = "fonts"))]

use mosaic_text::{Cells, FontDb, Paragraph, TextStyle, assets};

#[test]
fn only_cells() {
    let mut db = FontDb::new();
    assert!(db.register(assets::INTER).is_err());
    let cells = Cells {
        width: 8.0,
        height: 16.0,
        joins: true,
    };
    let mut db = FontDb::cells(cells);
    let mut text = Paragraph::plain("a漢 word", TextStyle::default());
    assert_eq!(text.natural_width(&mut db), 64.0);
    assert_eq!(text.layout(&mut db, 40.0).height, 32.0);
}
