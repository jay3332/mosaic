//! What the program makes: views with everything they are made of, and what they draw.

use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind, PropId, TextAlign};

use super::super::stairs;
use super::values::{COLORS, pick};
use crate::test_util::Random;
use crate::{
    ArrangeCx, Canvas, Host, ImageRef, NodeId, Paint, Picture, PixelFunction, Pixels, Point, Scene,
    Size, StyleDef, StyleRule, StyleValue, ThemeId, Value,
};
use mosaic_paint::{Backdrop, Color};

/// A view as the program knows it, with all that is needed to make the same one again.
#[derive(Clone, Default)]
pub(super) struct Made {
    pub kind: Option<NodeKind>,
    /// Of every property, in the order of [`PropId::ALL`]. They are slots of the first style.
    pub values: Vec<Value>,
    /// Numbers of the styles on top of that.
    pub styles: Vec<usize>,
    pub events: Vec<EventId>,
    /// Those that watch its size: whether they use the width, the height, and what they heard last.
    pub watchers: Vec<(bool, bool, Option<Size>)>,
    pub theme: Option<usize>,
    /// What its `arrange` or `draw` does.
    pub variant: u32,
    /// It is in a lazy container, which decides about it.
    pub item: Option<(NodeId, u32)>,
    /// Names of the items of a lazy container.
    pub items: Option<Vec<u32>>,
}

pub(super) fn kind(random: &mut Random) -> NodeKind {
    use NodeKind as K;
    pick(
        random,
        &[
            K::Box,
            K::Box,
            K::Row,
            K::Row,
            K::Column,
            K::Column,
            K::Column,
            K::Flow,
            K::Grid,
            K::Text,
            K::Text,
            K::Text,
            K::Image,
            K::Icon,
            K::Scroll,
            K::Scroll,
            K::Scroll,
            K::Layer,
            K::Layer,
            K::Custom,
            K::Canvas,
            K::TextInput,
            K::TextInput,
        ],
    )
}

/// Whether other views than spans can be in it.
pub(super) fn takes(kind: NodeKind) -> bool {
    use NodeKind as K;
    matches!(
        kind,
        K::Box | K::Row | K::Column | K::Flow | K::Grid | K::Scroll | K::Layer | K::Custom
    )
}

pub(super) fn picture(size: f32) -> Picture {
    let pixels = (0..64u32).map(|n| 0xff30_60ff ^ (n * 0x0001_0305));
    let pixmap = mosaic_paint::Pixmap::from_pixels(8, 8, pixels.collect()).expect("a picture");
    Picture {
        image: Rc::new(mosaic_paint::Image::new(pixmap)),
        size: Size::new(size, size),
        numbers: None,
    }
}

/// The style of every view: a slot for each property.
pub(super) fn slots() -> StyleDef {
    let slot = |(n, &prop): (usize, &PropId)| (prop, StyleValue::Slot(n as u8));
    let mut base: Vec<_> = PropId::ALL.iter().enumerate().map(slot).collect();
    base.sort_by_key(|(prop, _)| *prop);
    StyleDef {
        base,
        rules: Vec::new(),
    }
}

/// The values of the window itself.
pub(super) fn window_style() -> StyleDef {
    StyleDef {
        base: vec![
            (PropId::Color, StyleValue::Token(3)),
            (PropId::Font, StyleValue::Token(5)),
        ],
        rules: vec![StyleRule {
            cond: crate::Cond::Dark,
            values: vec![(PropId::FocusRing, StyleValue::Token(1))],
        }],
    }
}

pub(super) fn slot_of(prop: PropId) -> usize {
    PropId::ALL.iter().position(|&p| p == prop).expect("known")
}

pub(super) fn tokens(random: &mut Random) -> Vec<Value> {
    let mut all: Vec<Value> = (0..5)
        .map(|_| Value::Color(pick(random, &COLORS)))
        .collect();
    all.push(match random.below(3) {
        0 => Value::Unset,
        n => Value::Font(Rc::new(crate::Font {
            size: 10.0 + n as f32 * 3.0,
            line: 20.0,
            ..crate::Font::default()
        })),
    });
    all
}

/// What makes a view what it is.
pub(super) fn about(made: &Made) -> String {
    let mut out = format!("{:?}", made.kind.expect("a kind"));
    for (prop, value) in PropId::ALL.iter().zip(&made.values) {
        if !matches!(value, Value::Unset) {
            out += &format!(" {prop:?}={value:?}");
        }
    }
    out += &format!(" styles {:?} on {:?}", made.styles, made.events);
    for (width, height, _) in &made.watchers {
        out += &format!(" watched {width} {height}");
    }
    if let Some(theme) = made.theme {
        out += &format!(" theme {theme}");
    }
    out
}

/// Makes a node for a view.
pub(super) fn put(
    scene: &mut Scene,
    made: &Made,
    styles: &[StyleDef],
    themes: &[(ThemeId, Vec<Value>, bool)],
) -> NodeId {
    let own = scene.define_style(slots());
    let node = scene.create(made.kind.expect("a kind"), own);
    for &style in &made.styles {
        let style = scene.define_style(styles[style].clone());
        scene.add_layer(node, style);
    }
    for (slot, value) in made.values.iter().enumerate() {
        if !matches!(value, Value::Unset) {
            scene.set(node, 0, slot as u8, value.clone());
        }
    }
    for &event in &made.events {
        scene.listen(node, event);
    }
    for &(width, height, _) in &made.watchers {
        scene.watch_size(node, width, height);
    }
    if let Some(theme) = made.theme {
        scene.use_theme(node, Some(themes[theme].0));
    }
    node
}

/// Draws something that depends on the size and a number.
pub(super) fn draw(variant: u32, canvas: &mut Canvas<'_>, size: Size) {
    let color = COLORS[variant as usize % COLORS.len()];
    let area = crate::Rect::new(2.0, 2.0, size.width - 4.0, size.height / 2.0);
    if variant == 3 || variant == 6 {
        return canvas.pixels(pixels(variant, size));
    }
    if !variant.is_multiple_of(3) {
        canvas.fill_rect(area, &Paint::Solid(color), 4.0);
    }
    if variant.is_multiple_of(2) {
        let font = Rc::new(crate::Font::default());
        let at = Point::new(3.0, 20.0);
        canvas.text(&"Drawn".into(), at, &font, 0x0000_00ff, TextAlign::Start);
    }
    if variant == 5 {
        canvas.image(ImageRef(2), area);
    }
    if variant == 7 {
        canvas.pixels(pixels(variant, size));
    }
}

/// A picture of its own, or an effect that bends what is behind it.
fn pixels(variant: u32, size: Size) -> Pixels {
    let reference = move |at: mosaic_paint::Point, behind: &Backdrop| {
        if variant == 3 {
            let part = |v: f32, size: f32| (v / size * 255.0) as u8;
            return Color::rgba(part(at.x, size.width), part(at.y, size.height), 90, 200);
        }
        let by = (at.y * 0.3).sin() * 5.0 + size.width / 4.0;
        let color = behind.at(mosaic_paint::Point::new(at.x + by, at.y - 3.0));
        Color {
            r: color.r / 2 + 100,
            ..color
        }
    };
    Pixels {
        key: variant.into(),
        values: Rc::new([size.width]),
        shader: None,
        pictures: Rc::default(),
        reference: PixelFunction::Own(Rc::new(reference)),
        is_effect: variant != 3,
    }
}

/// Places children in a way that depends on a number, and sometimes leaves one out.
pub(super) fn arrange(
    variant: u32,
    host: &mut dyn Host,
    cx: &mut ArrangeCx<'_>,
    limits: Size,
) -> Size {
    if !variant.is_multiple_of(4) {
        return stairs(host, cx, limits);
    }
    let mut height = 0.0f32;
    for child in 0..cx.len() {
        if child as u32 % 3 == variant / 4 {
            // Not placed, so it isn't shown.
            continue;
        }
        let size = cx.place(host, child, 2.0, height, None, None);
        height += size.height;
    }
    Size::new(50.0, height)
}
