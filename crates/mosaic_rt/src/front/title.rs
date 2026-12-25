//! The text of title bars that the desktop leaves to its programs.

use mosaic_abi::{Align, EventId, Extent, Justify, NodeKind, Overflow, PropId};
use mosaic_paint::{IRect, Renderer};
use mosaic_scene::{
    ArrangeCx, Canvas, EventData, Font, Heard, Host, Input, NodeId, Scene, Size, Str, StyleDef,
    StyleValue, Value,
};
use mosaic_shell::Target;

use super::desktop::pixels_of;

/// There is no program behind it.
struct Still;

impl Host for Still {
    fn event(&mut self, _: &mut Scene, _: NodeId, _: EventId, _: &EventData) -> bool {
        false
    }
    fn arrange(&mut self, _: &mut ArrangeCx<'_>, _: NodeId, limits: Size) -> Size {
        limits
    }
    fn draw(&mut self, _: NodeId, _: &mut Canvas<'_>, _: Size) {}
    fn resized(&mut self, _: &mut Scene, _: NodeId, _: Size, again: bool) -> Heard {
        Heard::once(again)
    }
    fn items(&mut self, _: &mut Scene, _: NodeId, _: &[std::ops::Range<u32>]) {}
    fn settle(&mut self, _: &mut Scene, _: f64) {}
    fn mounted(&mut self, _: &mut Scene, _: f64) {}
    fn wake_at(&self) -> Option<f64> {
        None
    }
}

/// px of the letters.
const SIZE: f32 = 13.0;

/// A scene of its own with one line, made when a desktop asks for it.
#[derive(Default)]
pub(super) struct Title(Option<(Scene, NodeId, Renderer)>);

/// Slots of the line.
const TEXT: u8 = 0;
const COLOR: u8 = 1;

fn make() -> (Scene, NodeId, Renderer) {
    let mut scene = super::new_scene();
    scene.remove_backdrop();
    let fixed = |prop, value| (prop, StyleValue::Const(value));
    let bar = scene.define_style(StyleDef {
        base: vec![
            fixed(PropId::Width, Value::Extent(Extent::Fill(1.0))),
            fixed(PropId::Height, Value::Extent(Extent::Fill(1.0))),
            fixed(PropId::Align, Value::Enum(Align::Center as u8)),
            fixed(PropId::Justify, Value::Enum(Justify::Center as u8)),
        ],
        ..StyleDef::default()
    });
    let line = scene.define_style(StyleDef {
        base: vec![
            (PropId::Text, StyleValue::Slot(TEXT)),
            (PropId::Color, StyleValue::Slot(COLOR)),
            fixed(PropId::Font, Value::Font(font().into())),
            fixed(PropId::MaxLines, Value::I32(1)),
            fixed(PropId::Overflow, Value::Enum(Overflow::Ellipsis as u8)),
        ],
        ..StyleDef::default()
    });
    let bar = scene.create(NodeKind::Column, bar);
    let line = scene.create(NodeKind::Text, line);
    scene.insert(bar, line, None);
    scene.insert(scene.root(), bar, None);
    (scene, line, Renderer::new())
}

fn font() -> Font {
    Font {
        size: SIZE,
        weight: 600,
        ..Font::default()
    }
}

impl Title {
    pub fn paint(&mut self, title: &str, dark: bool, mut target: Target<'_>) {
        let (scene, line, renderer) = self.0.get_or_insert_with(make);
        scene.set(*line, 0, TEXT, Value::Str(Str::new(title)));
        let color = if dark { 0xffff_ffff } else { 0x0000_00cc };
        scene.set(*line, 0, COLOR, Value::Color(color));
        let (width, height) = (target.width, target.height);
        let size = Size::new(width as f32 / target.scale, height as f32 / target.scale);
        let resize = Input::Resize {
            size,
            scale: target.scale,
            insets: [0.0; 4],
        };
        scene.input(resize, &mut Still);
        scene.frame(target.time, &mut Still);
        // Its background is transparent, so all of it is painted each time.
        target.pixels.fill(0);
        if let Some(pixels) = pixels_of(&mut target) {
            let all = IRect::new(0, 0, width as i32, height as i32);
            scene.paint(&mut renderer.paint(pixels, all), all);
        }
    }
}
