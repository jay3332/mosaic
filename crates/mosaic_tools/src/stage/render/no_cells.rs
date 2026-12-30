//! In place of `cells.rs` where there is no terminal: what is asked for there is shown as in a window.

use mosaic_interp::Options;
use mosaic_interp::tools::Session;
use mosaic_paint::Pixmap;
use mosaic_text::FontDb;

pub(in crate::stage) fn fonts() -> FontDb {
    (Options::default().fonts)()
}

pub(in crate::stage) fn in_cells(session: &mut Session, height: f32, scale: f32) -> Pixmap {
    session.rescale(scale);
    session.picture_down_to(height)
}
