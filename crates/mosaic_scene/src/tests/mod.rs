//! Tests of the whole scene with a program that only pretends to be one.
//!
//! [`World`] is a window with its pixels, brought up to date the way real windows are: moved and painted only where a
//! frame says so. [`Spec`] describes views.

mod access;
mod cells;
mod effects;
mod frames;
mod hooks;
mod images;
mod input;
mod interfaces;
#[cfg(feature = "accesskit")]
mod kit;
mod layers;
mod lists;
mod looks;
mod motion;
mod pictures;
mod problems;
mod random;
mod ruler;
mod scrolling;
mod seams;
#[cfg(feature = "space")]
mod space;
mod sprites;
mod styles;
mod torture;
mod trees;

use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use mosaic_abi::{EventId, Extent, NodeKind, PropId};
use mosaic_paint::{IRect, Pixmap, Renderer};
use mosaic_text::FontDb;

use crate::{
    ArrangeCx, Canvas, Cond, EventData, Frame, Host, ImageRef, Input, Items, NodeId, Picture,
    Point, Scene, Size, StyleDef, StyleRule, StyleValue, Takes, Value,
};

/// What a program was asked, for comparing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Call {
    Event(NodeId, EventId, EventData),
    Draw(NodeId, Size),
    /// With the number of the one that watches it.
    Resized(NodeId, usize, Size),
    Items(NodeId, Vec<Range<u32>>),
    Settle,
    Mounted,
    Image(ImageRef),
    Larger(ImageRef, u32, u32),
}

type OnEvent = Box<dyn FnMut(&mut Scene, NodeId, EventId, &EventData)>;
type OnItems = Box<dyn FnMut(&mut Scene, NodeId, &[Range<u32>])>;
type OnSettle = Box<dyn FnMut(&mut Scene)>;
type OnDraw = Box<dyn FnMut(NodeId, &mut Canvas<'_>, Size)>;
type OnArrange = Box<dyn FnMut(&mut dyn Host, &mut ArrangeCx<'_>, NodeId, Size) -> Size>;

/// A program made of closures.
#[derive(Default)]
pub(crate) struct Fake {
    pub calls: Vec<Call>,
    pub arranged: usize,
    pub event: Option<OnEvent>,
    pub items: Option<OnItems>,
    pub settle: Option<OnSettle>,
    pub draw: Option<OnDraw>,
    pub arrange: Option<OnArrange>,
    pub images: HashMap<u32, Picture>,
    pub wake: Option<f64>,
    /// Views whose handlers use every key.
    pub uses: Vec<NodeId>,
    /// Views whose handlers let the wheel go on.
    pub passes: Vec<NodeId>,
    /// How often a finger has picked something up by resting on it.
    pub loose: usize,
    /// Targets whose conditions don't hold.
    pub refuses: Vec<NodeId>,
    /// What shows something that was let go.
    pub shows: Rc<Cell<Option<NodeId>>>,
}

impl Fake {
    pub fn take(&mut self) -> Vec<Call> {
        std::mem::take(&mut self.calls)
    }
}

impl Host for Fake {
    fn event(&mut self, scene: &mut Scene, node: NodeId, event: EventId, data: &EventData) -> bool {
        self.calls.push(Call::Event(node, event, data.clone()));
        if let Some(mut f) = self.event.take() {
            f(scene, node, event, data);
            self.event = Some(f);
        }
        match event {
            EventId::Wheel => !self.passes.contains(&node),
            _ => event.is_answered() && self.uses.contains(&node),
        }
    }

    fn came_loose(&mut self) {
        self.loose += 1;
    }

    fn may_drop(&mut self, _: &mut Scene, target: NodeId, _: usize, _: Option<NodeId>) -> bool {
        !self.refuses.contains(&target)
    }

    /// Each target is the list itself.
    fn drop_items(&mut self, scene: &mut Scene, list: NodeId, _: usize) -> Option<Items> {
        let children: Vec<NodeId> = scene.children(list).collect();
        let carries = |node: &NodeId| scene.carries(*node) != 0;
        let end = children.iter().rposition(carries).map_or(0, |at| at + 1);
        let items = children.iter().copied().filter(carries);
        Some(Items {
            list,
            items: items.map(|node| (node, node)).collect(),
            next: children.get(end).copied(),
        })
    }

    fn dropped(&mut self, _: &mut Scene, _: NodeId, _: usize) -> Option<NodeId> {
        self.shows.take()
    }

    fn arrange(&mut self, cx: &mut ArrangeCx<'_>, node: NodeId, limits: Size) -> Size {
        self.arranged += 1;
        match self.arrange.take() {
            Some(mut f) => {
                let size = f(self, cx, node, limits);
                self.arrange = Some(f);
                size
            }
            // Side by side, each a little lower than the last.
            None => stairs(self, cx, limits),
        }
    }

    fn draw(&mut self, node: NodeId, canvas: &mut Canvas<'_>, size: Size) {
        self.calls.push(Call::Draw(node, size));
        if let Some(f) = &mut self.draw {
            f(node, canvas, size);
        }
    }

    fn resized(&mut self, _: &mut Scene, node: NodeId, watcher: usize, size: Size) {
        self.calls.push(Call::Resized(node, watcher, size));
    }

    fn items(&mut self, scene: &mut Scene, node: NodeId, ranges: &[Range<u32>]) {
        self.calls.push(Call::Items(node, ranges.to_vec()));
        if let Some(mut f) = self.items.take() {
            f(scene, node, ranges);
            self.items = Some(f);
        }
    }

    fn settle(&mut self, scene: &mut Scene, _: f64) {
        self.calls.push(Call::Settle);
        if let Some(mut f) = self.settle.take() {
            f(scene);
            self.settle = Some(f);
        }
    }

    fn mounted(&mut self, _: &mut Scene, _: f64) {
        self.calls.push(Call::Mounted);
    }

    fn wake_at(&self) -> Option<f64> {
        self.wake
    }

    fn image_wanted(&mut self, scene: &mut Scene, image: ImageRef) {
        self.calls.push(Call::Image(image));
        if let Some(picture) = self.images.get(&image.0) {
            scene.set_image(image, Some(picture.clone()));
        }
    }

    fn larger_image_wanted(&mut self, _: &mut Scene, image: ImageRef, width: u32, height: u32) {
        self.calls.push(Call::Larger(image, width, height));
    }
}

/// An `arrange` that puts children side by side, each 5 px lower than the last. It works inside itself, too.
pub(crate) fn stairs(host: &mut dyn Host, cx: &mut ArrangeCx<'_>, limits: Size) -> Size {
    let mut size = Size::default();
    for child in 0..cx.len() {
        let left = (limits.width - size.width).max(0.0);
        let width = cx.natural_width(child).min(left);
        let y = child as f32 * 5.0;
        let own = cx.measure(host, child, Some(width));
        cx.place(host, child, size.width, y, Some(own.width), None);
        size.width += own.width;
        size.height = size.height.max(y + own.height);
    }
    size
}

/// A window.
pub(crate) struct World {
    pub scene: Scene,
    pub host: Fake,
    pub pixels: Pixmap,
    renderer: Renderer,
    pub now: f64,
    /// How much colors may differ from painting everything. Only more than 0 for pixels of turned or scaled views that
    /// moved: their edges are rounded in other ways elsewhere.
    pub allowed: u8,
}

/// Fonts are slow to load, so tests share the pieces of one database.
pub(crate) fn fonts() -> FontDb {
    FontDb::bundled()
}

impl World {
    pub fn new(width: f32, height: f32) -> Self {
        Self::with(fonts(), width, height)
    }

    pub fn with(fonts: FontDb, width: f32, height: f32) -> Self {
        let mut world = Self {
            scene: Scene::new(fonts),
            host: Fake::default(),
            pixels: Pixmap::new(1, 1),
            renderer: Renderer::new(),
            now: 0.0,
            allowed: 0,
        };
        world.resize(width, height, 1.0);
        world
    }

    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        self.input(Input::Resize {
            size: Size::new(width, height),
            scale,
            insets: [0.0; 4],
        });
    }

    pub fn input(&mut self, input: Input) {
        self.scene.input(input, &mut self.host);
    }

    pub fn point_at(&mut self, x: f32, y: f32) {
        self.input(Input::Pointer {
            time: self.now,
            action: crate::PointerAction::Move,
            position: Point::new(x, y),
            kind: crate::PointerKind::Mouse,
            id: 0,
            button: crate::Button::Primary,
            pressure: 0.0,
            modifiers: Default::default(),
        });
    }

    /// Brings the window up to date the way a real one is.
    pub fn frame(&mut self) -> Frame {
        self.now += 16.0;
        let frame = self.scene.frame(self.now, &mut self.host);
        let window = self.scene.window.pixels();
        let (width, height) = (window.width() as u32, window.height() as u32);
        if (self.pixels.width(), self.pixels.height()) != (width, height) {
            // Pixels of a new surface can be anything.
            self.pixels = Pixmap::new(width, height);
            self.pixels.pixels_mut().fill(0xffff_00ff);
        }
        for step in &frame.moves {
            step.apply(&mut self.pixels);
        }
        for &area in &frame.damage {
            self.paint(area);
        }
        frame
    }

    /// Paints a part of the window again.
    pub fn paint(&mut self, area: IRect) {
        let mut painter = self.renderer.paint(&mut self.pixels, area);
        self.scene.paint(&mut painter, area);
    }

    /// Paints everything at once.
    pub fn whole(&mut self) -> Pixmap {
        let window = self.scene.window.pixels();
        let mut pixels = Pixmap::new(window.width() as u32, window.height() as u32);
        let mut painter = self.renderer.paint(&mut pixels, window);
        self.scene.paint(&mut painter, window);
        drop(painter);
        pixels
    }

    /// A frame after which the window has to look exactly as if everything had been painted.
    pub fn check(&mut self) -> Frame {
        let frame = self.frame();
        let whole = self.whole();
        if let Some(what) = difference_beyond(&self.pixels, &whole, self.allowed) {
            save("wrong", &self.pixels);
            save("right", &whole);
            panic!(
                "{what} after {frame:?}\n{}",
                self.scene.dump(self.scene.root())
            );
        }
        frame
    }

    /// Adds views to the end of the window.
    pub fn add(&mut self, spec: Spec) -> NodeId {
        self.add_to(self.scene.root(), spec)
    }

    pub fn add_to(&mut self, parent: NodeId, spec: Spec) -> NodeId {
        let node = spec.build(&mut self.scene);
        self.scene.insert(parent, node, None);
        node
    }

    /// Box in the window: x, y, width, height.
    pub fn at(&self, node: NodeId) -> [f32; 4] {
        let (at, size) = self.scene.rect(node).expect("not shown");
        [at.x, at.y, size.width, size.height]
    }

    /// Sets a value that was made with [`Spec::slot`].
    pub fn set(&mut self, node: NodeId, slot: u8, value: Value) {
        self.scene.set(node, 0, slot, value);
    }

    pub fn child(&self, node: NodeId, at: usize) -> NodeId {
        self.scene.children(node).nth(at).expect("no such child")
    }

    pub fn save(&self, name: &str) {
        save(name, &self.pixels);
    }
}

/// Where two pictures differ.
pub(crate) fn difference(a: &Pixmap, b: &Pixmap) -> Option<String> {
    difference_beyond(a, b, 0)
}

/// The same if colors may differ by a little.
fn difference_beyond(a: &Pixmap, b: &Pixmap, allowed: u8) -> Option<String> {
    if a.bounds() != b.bounds() {
        return Some(format!("sizes {:?} and {:?}", a.bounds(), b.bounds()));
    }
    let width = a.width().max(1) as usize;
    let mut area = IRect::EMPTY;
    let mut count = 0;
    let mut most = 0;
    for (n, (p, q)) in a.pixels().iter().zip(b.pixels()).enumerate() {
        if p != q {
            count += 1;
            area = area.union(&IRect::new((n % width) as i32, (n / width) as i32, 1, 1));
            let parts = p.to_ne_bytes().into_iter().zip(q.to_ne_bytes());
            most = most.max(parts.map(|(p, q)| p.abs_diff(q)).max().unwrap_or(0));
        }
    }
    (most > allowed).then(|| format!("{count} pixels differ by up to {most} in {area:?}"))
}

/// Writes a picture to look at, if `MOSAIC_PICTURES` names a folder.
pub(crate) fn save(name: &str, pixels: &Pixmap) {
    if let Some(folder) = std::env::var_os("MOSAIC_PICTURES") {
        let file = std::path::Path::new(&folder).join(format!("{name}.png"));
        std::fs::write(file, mosaic_paint::png::encode(pixels)).expect("can't write");
    }
}

/// A view and what is in it.
#[derive(Clone, Debug)]
pub(crate) struct Spec {
    pub kind: NodeKind,
    pub style: StyleDef,
    pub children: Vec<Spec>,
    pub events: Vec<EventId>,
    /// Those that watch its size: whether they use the width, and the height.
    pub watchers: Vec<(bool, bool)>,
    /// The type of what it carries.
    pub carry: i32,
    pub drops: Vec<Takes>,
}

pub(crate) fn view(kind: NodeKind) -> Spec {
    Spec {
        kind,
        style: StyleDef::default(),
        children: Vec::new(),
        events: Vec::new(),
        watchers: Vec::new(),
        carry: 0,
        drops: Vec::new(),
    }
}

pub(crate) fn column() -> Spec {
    view(NodeKind::Column)
}

pub(crate) fn row() -> Spec {
    view(NodeKind::Row)
}

/// A rectangle of a color.
pub(crate) fn block(width: f32, height: f32, color: u32) -> Spec {
    view(NodeKind::Box).size(width, height).fill(color)
}

pub(crate) fn text(text: &str) -> Spec {
    view(NodeKind::Text).p(PropId::Text, string(text))
}

pub(crate) fn string(text: &str) -> Value {
    Value::Str(text.into())
}

pub(crate) fn px(v: f32) -> Value {
    Value::Extent(Extent::Px(v))
}

impl Spec {
    pub fn p(mut self, prop: PropId, value: Value) -> Self {
        self.put(prop, StyleValue::Const(value));
        self
    }

    fn put(&mut self, prop: PropId, value: StyleValue) {
        let base = &mut self.style.base;
        match base.binary_search_by_key(&prop, |(p, _)| *p) {
            Ok(at) => base[at].1 = value,
            Err(at) => base.insert(at, (prop, value)),
        }
    }

    /// A value that [`World::set`] can change.
    pub fn slot(mut self, prop: PropId, slot: u8) -> Self {
        self.put(prop, StyleValue::Slot(slot));
        self
    }

    pub fn token(mut self, prop: PropId, token: u32) -> Self {
        self.put(prop, StyleValue::Token(token));
        self
    }

    pub fn when(mut self, cond: Cond, values: &[(PropId, Value)]) -> Self {
        let mut values: Vec<_> = values
            .iter()
            .map(|(p, v)| (*p, StyleValue::Const(v.clone())))
            .collect();
        values.sort_by_key(|(p, _)| *p);
        self.style.rules.push(StyleRule { cond, values });
        self
    }

    pub fn size(self, width: f32, height: f32) -> Self {
        self.p(PropId::Width, px(width))
            .p(PropId::Height, px(height))
    }

    pub fn fill(self, color: u32) -> Self {
        self.p(PropId::Background, Value::Color(color))
    }

    pub fn f(self, prop: PropId, value: f32) -> Self {
        self.p(prop, Value::F32(value))
    }

    /// Takes the room that is left.
    pub fn grow(self) -> Self {
        self.f(PropId::Fill, 1.0)
    }

    pub fn wide(self) -> Self {
        self.p(PropId::Width, Value::Extent(Extent::Fill(1.0)))
    }

    pub fn pad(self, by: f32) -> Self {
        [
            PropId::PadTop,
            PropId::PadEnd,
            PropId::PadBottom,
            PropId::PadStart,
        ]
        .into_iter()
        .fold(self, |s, p| s.f(p, by))
    }

    pub fn radius(self, by: f32) -> Self {
        [
            PropId::RadiusTopStart,
            PropId::RadiusTopEnd,
            PropId::RadiusBottomEnd,
            PropId::RadiusBottomStart,
        ]
        .into_iter()
        .fold(self, |s, p| s.f(p, by))
    }

    pub fn border(self, width: f32, color: u32) -> Self {
        [
            PropId::BorderTop,
            PropId::BorderEnd,
            PropId::BorderBottom,
            PropId::BorderStart,
        ]
        .into_iter()
        .fold(self, |s, p| s.f(p, width))
        .lines(color)
    }

    /// The color of the border at every edge.
    pub fn lines(self, color: u32) -> Self {
        let edges = PropId::BORDER_COLORS.into_iter();
        edges.fold(self, |s, p| s.p(p, Value::Color(color)))
    }

    pub fn font(self, size: f32, line: f32, weight: u16) -> Self {
        self.p(
            PropId::Font,
            Value::Font(Rc::new(crate::Font {
                size,
                line,
                weight,
                ..crate::Font::default()
            })),
        )
    }

    pub fn color(self, color: u32) -> Self {
        self.p(PropId::Color, Value::Color(color))
    }

    pub fn with(mut self, children: impl IntoIterator<Item = Self>) -> Self {
        self.children.extend(children);
        self
    }

    pub fn on(mut self, event: EventId) -> Self {
        self.events.push(event);
        self
    }

    pub fn carry(mut self, number: i32) -> Self {
        self.carry = number;
        self
    }

    /// `on drop` with a condition. `before` is 0 for one without places.
    pub fn takes(mut self, what: i32, before: i32) -> Self {
        self.drops.push(Takes {
            what,
            before,
            is_asked: true,
        });
        self
    }

    pub fn watch(self) -> Self {
        self.watch_sides(true, true)
    }

    pub fn watch_sides(mut self, width: bool, height: bool) -> Self {
        self.watchers.push((width, height));
        self
    }

    /// Makes the nodes. They are in no tree yet.
    pub fn build(&self, scene: &mut Scene) -> NodeId {
        let mut made = Vec::new();
        let mut work = vec![(self, None)];
        while let Some((spec, parent)) = work.pop() {
            let style = scene.define_style(spec.style.clone());
            let node = scene.create(spec.kind, style);
            for &event in &spec.events {
                scene.listen(node, event);
            }
            for &(width, height) in &spec.watchers {
                scene.watch_size(node, width, height);
            }
            if spec.carry != 0 {
                scene.set_carry(node, spec.carry);
            }
            if !spec.drops.is_empty() {
                scene.set_drops(node, spec.drops.clone());
            }
            if let Some(parent) = parent {
                scene.insert(parent, node, None);
            }
            made.push(node);
            work.extend(spec.children.iter().rev().map(|child| (child, Some(node))));
        }
        made[0]
    }
}
