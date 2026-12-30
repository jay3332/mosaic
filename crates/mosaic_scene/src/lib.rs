//! The retained tree behind every Mosaic interface that isn't a web page.
//!
//! A program creates nodes with styles, sets values and listens to events. The scene does everything that needs no
//! program code: styles, layout, text, painting, transitions, hover and press, focus, scrolling, editing and
//! selecting text, and the accessibility tree. `docs/design/runtime.md` says exactly how, and `README.md` how the
//! parts of this crate work together.
//!
//! ```
//! use mosaic_scene::{ArrangeCx, Canvas, EventData, Host, Input, NodeId, Scene, Size, StyleDef, StyleValue, Value};
//! use mosaic_abi::{EventId, NodeKind, PropId};
//!
//! /// A program that never changes anything.
//! struct Still;
//! impl Host for Still {
//!     fn event(&mut self, _: &mut Scene, _: NodeId, _: EventId, _: &EventData) -> bool { false }
//!     fn arrange(&mut self, _: &mut ArrangeCx<'_>, _: NodeId, limits: Size) -> Size { limits }
//!     fn draw(&mut self, _: NodeId, _: &mut Canvas<'_>, _: Size) {}
//!     fn resized(&mut self, _: &mut Scene, _: NodeId, _: usize, _: Size) {}
//!     fn items(&mut self, _: &mut Scene, _: NodeId, _: &[std::ops::Range<u32>]) {}
//!     fn settle(&mut self, _: &mut Scene, _: f64) {}
//!     fn mounted(&mut self, _: &mut Scene, _: f64) {}
//!     fn wake_at(&self) -> Option<f64> { None }
//! }
//!
//! let mut scene = Scene::new(mosaic_text::FontDb::bundled());
//! let red = scene.define_style(StyleDef {
//!     base: vec![(PropId::Background, StyleValue::Const(Value::Color(0xff0000ff)))],
//!     rules: vec![],
//! });
//! let node = scene.create(NodeKind::Box, red);
//! scene.insert(scene.root(), node, None);
//!
//! let size = Size::new(100.0, 50.0);
//! scene.input(Input::Resize { size, scale: 1.0, insets: [0.0; 4] }, &mut Still);
//! let frame = scene.frame(0.0, &mut Still);
//! let mut window = mosaic_paint::Pixmap::new(100, 50);
//! let mut renderer = mosaic_paint::Renderer::new();
//! for step in &frame.moves {
//!     step.apply(&mut window);
//! }
//! for area in frame.damage {
//!     scene.paint(&mut renderer.paint(&mut window, area), area);
//! }
//! assert_eq!(frame.next, None);
//! ```

mod access;
mod canvas;
mod cells;
mod damage;
mod dump;
mod edit;
mod emoji;
mod event;
mod fill;
mod frame;
mod geometry;
mod glyphs;
mod hold;
mod host;
mod input;
mod layer;
mod lazy;
mod locator;
mod look;
mod look_up;
mod motion;
mod node;
mod paint;
mod picture;
mod pixels;
mod place;
mod present;
mod restyle;
mod ruler;
mod scene;
mod scroll;
mod sheet;
mod sort;
mod space;
mod sprites;
mod str;
mod style;
#[cfg(test)]
mod test_util;
#[cfg(test)]
mod tests;
mod text;
mod theme;
mod tree;
mod value;
mod wish;

pub use access::{
    AccessActions, AccessField, AccessNode, AccessRange, AccessRun, AccessText, AccessTree,
    AccessUpdate,
};
pub use canvas::{Canvas, Rect, Stroke};
pub use cells::{
    CellPainter, CellsBar, CellsBox, CellsDrawing, CellsIcon, CellsLetter, CellsLines,
    CellsPicture, CellsText, CellsTint, Underline,
};
pub use dump::{Called, Checks, Line, Place, Problem, ProblemKind, Scrolled};
pub use event::*;
pub use host::{ArrangeCx, Frame, Host, Move};
pub use input::FocusPast;
pub use locator::Locator;
pub use mosaic_layout::UNLIMITED;
pub use mosaic_paint::{Cap, FillRule, Join, Path};
pub use motion::{InMotion, Shown};
pub use node::NodeId;
pub use picture::Picture;
pub use pixels::{PixelFunction, Pixels, ShaderTexts};
pub use ruler::{Room, Ruler, TextSize};
pub use scene::Scene;
pub use sheet::StyleId;
pub use sprites::Sprite;
pub use str::{MARKED, STATIC, Str, StrHeader, StrMemory, keep, left};
pub use style::*;
pub use theme::ThemeId;
pub use value::*;

pub(crate) use look::Fill;
