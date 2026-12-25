//! Views made by hand, as the standard library makes them with `TerminalTheme`: for the examples and tests, which have no compiler.
#![allow(dead_code)]

pub mod window;

use std::collections::HashMap;
use std::rc::Rc;

use mosaic_abi::{
    Align, Anchor, EventId, Extent, Interaction, Justify, NodeKind, Overflow, PropId, Role,
    Tristate,
};
use mosaic_scene::{
    Cond, Font, Icon, NodeId, Paint, Scene, Stop, Str, StyleDef, StyleRule, StyleValue, Value,
};

/// Colors of a theme.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub surface: u32,
    pub raised: u32,
    pub sunken: u32,
    pub text: u32,
    pub muted: u32,
    pub line: u32,
    pub strong: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub soft: u32,
    pub on_soft: u32,
    pub danger: u32,
    pub success: u32,
    pub warning: u32,
    pub focus: u32,
    pub selection: u32,
    pub hover: u32,
    pub press: u32,
    pub scrim: u32,
}

/// What `TerminalTheme` computes.
pub const DARK: Look = Look {
    surface: 0x1212_12ff,
    raised: 0x1b1b_1bff,
    sunken: 0x0b0b_0bff,
    text: 0xeeee_eeff,
    muted: 0xa9a9_a9ff,
    line: 0x4848_48ff,
    strong: 0x7474_74ff,
    accent: 0x1f6c_e0ff,
    on_accent: 0xffff_ffff,
    soft: 0x152d_4fff,
    on_soft: 0xabd1_ffff,
    danger: 0xcd28_2eff,
    success: 0x1b80_3fff,
    warning: 0xf1b1_2eff,
    focus: 0x5ea8_ffff,
    selection: 0x1f6c_e073,
    hover: 0xeeee_ee14,
    press: 0xeeee_ee21,
    scrim: 0x0606_06a6,
};

/// The same with `look.dark` off.
pub const LIGHT: Look = Look {
    surface: 0xfdfd_fdff,
    raised: 0xffff_ffff,
    sunken: 0xf5f5_f5ff,
    text: 0x1a1a_1aff,
    muted: 0x6060_60ff,
    line: 0xbebe_beff,
    strong: 0x8a8a_8aff,
    accent: 0x0f66_e0ff,
    on_accent: 0xffff_ffff,
    soft: 0xddee_ffff,
    on_soft: 0x0b49_8bff,
    danger: 0xcd28_2eff,
    success: 0x1b80_3fff,
    warning: 0xf1b1_2eff,
    focus: 0x1a74_edff,
    selection: 0x0f66_e040,
    hover: 0x1a1a_1a0d,
    press: 0x1a1a_1a1a,
    scrim: 0x0606_0666,
};

pub const CHECK: &str = "M20 6 9 17l-5-5";

/// A view and what is in it.
#[derive(Clone, Debug)]
pub struct View {
    pub kind: NodeKind,
    pub style: StyleDef,
    pub children: Vec<View>,
    pub events: Vec<EventId>,
    pub sets: Vec<(u8, Value)>,
    pub name: Option<Str>,
}

pub fn view(kind: NodeKind) -> View {
    View {
        kind,
        style: StyleDef::default(),
        children: Vec::new(),
        events: Vec::new(),
        sets: Vec::new(),
        name: None,
    }
}

pub fn column() -> View {
    view(NodeKind::Column)
}

pub fn row() -> View {
    view(NodeKind::Row)
}

pub fn boxed() -> View {
    view(NodeKind::Box)
}

pub fn text(text: &str) -> View {
    view(NodeKind::Text).set(PropId::Text, 0, string(text))
}

pub fn string(text: &str) -> Value {
    Value::Str(text.into())
}

pub fn px(v: f32) -> Value {
    Value::Extent(Extent::Px(v))
}

pub fn icon(name: &str, side: f32) -> View {
    let icon = Icon {
        name: name.into(),
        size: 24.0,
        path: CHECK.into(),
        stroke: 2.0,
        fill_rule: mosaic_scene::FillRule::NonZero,
        mirrored: false,
    };
    view(NodeKind::Icon)
        .size(side, side)
        .p(PropId::Data, Value::Icon(Rc::new(icon)))
}

pub fn gradient(angle: f32, colors: &[u32]) -> Value {
    let last = colors.len().max(2) as f32 - 1.0;
    let stops = colors.iter().enumerate();
    let stops = stops
        .map(|(n, color)| Stop {
            at: n as f32 / last,
            color: *color,
        })
        .collect();
    Value::Paint(Rc::new(Paint::Linear { angle, stops }))
}

impl View {
    fn put(&mut self, prop: PropId, value: StyleValue) {
        let base = &mut self.style.base;
        match base.binary_search_by_key(&prop, |(p, _)| *p) {
            Ok(at) => base[at].1 = value,
            Err(at) => base.insert(at, (prop, value)),
        }
    }

    pub fn p(mut self, prop: PropId, value: Value) -> Self {
        self.put(prop, StyleValue::Const(value));
        self
    }

    pub fn f(self, prop: PropId, value: f32) -> Self {
        self.p(prop, Value::F32(value))
    }

    pub fn yes(self, prop: PropId) -> Self {
        self.p(prop, Value::Bool(true))
    }

    /// A value that can be changed later, with `Scene::set(node, 0, slot, …)`.
    pub fn set(mut self, prop: PropId, slot: u8, value: Value) -> Self {
        self.put(prop, StyleValue::Slot(slot));
        self.sets.retain(|(s, _)| *s != slot);
        self.sets.push((slot, value));
        self
    }

    pub fn when(mut self, cond: Interaction, values: &[(PropId, Value)]) -> Self {
        let constant = |(p, v): &(PropId, Value)| (*p, StyleValue::Const(v.clone()));
        let mut values: Vec<_> = values.iter().map(constant).collect();
        values.sort_by_key(|(p, _)| *p);
        self.style.rules.push(StyleRule {
            cond: Cond::Interaction(cond),
            values,
        });
        self
    }

    pub fn on(mut self, event: EventId) -> Self {
        self.events.push(event);
        self
    }

    pub fn with(mut self, children: impl IntoIterator<Item = Self>) -> Self {
        self.children.extend(children);
        self
    }

    /// Finds it later, in what `build` returns.
    pub fn named(mut self, name: &str) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn width(self, width: f32) -> Self {
        self.p(PropId::Width, px(width))
    }

    pub fn height(self, height: f32) -> Self {
        self.p(PropId::Height, px(height))
    }

    pub fn size(self, width: f32, height: f32) -> Self {
        self.width(width).height(height)
    }

    /// Takes the room that is left along its parent.
    pub fn grow(self) -> Self {
        self.f(PropId::Fill, 1.0)
    }

    pub fn full_width(self) -> Self {
        self.p(PropId::Width, Value::Extent(Extent::Fill(1.0)))
    }

    pub fn full_height(self) -> Self {
        self.p(PropId::Height, Value::Extent(Extent::Fill(1.0)))
    }

    pub fn pad(self, x: f32, y: f32) -> Self {
        self.f(PropId::PadStart, x)
            .f(PropId::PadEnd, x)
            .f(PropId::PadTop, y)
            .f(PropId::PadBottom, y)
    }

    pub fn gap(self, by: f32) -> Self {
        self.f(PropId::Gap, by)
    }

    pub fn radius(self, by: f32) -> Self {
        let all = [
            PropId::RadiusTopStart,
            PropId::RadiusTopEnd,
            PropId::RadiusBottomEnd,
            PropId::RadiusBottomStart,
        ];
        all.into_iter().fold(self, |s, p| s.f(p, by))
    }

    pub fn border(self, width: f32, color: u32) -> Self {
        let all = [
            PropId::BorderTop,
            PropId::BorderEnd,
            PropId::BorderBottom,
            PropId::BorderStart,
        ];
        all.into_iter()
            .fold(self, |s, p| s.f(p, width))
            .lines(color)
    }

    /// The color of the border at every edge.
    pub fn lines(self, color: u32) -> Self {
        let edges = PropId::BORDER_COLORS.into_iter();
        edges.fold(self, |s, p| s.p(p, Value::Color(color)))
    }

    pub fn fill(self, color: u32) -> Self {
        self.p(PropId::Background, Value::Color(color))
    }

    pub fn color(self, color: u32) -> Self {
        self.p(PropId::Color, Value::Color(color))
    }

    pub fn font(self, weight: u16) -> Self {
        self.sized(14.0, 20.0, weight)
    }

    pub fn sized(self, size: f32, line: f32, weight: u16) -> Self {
        let font = Font {
            size,
            line,
            weight,
            ..Font::default()
        };
        self.p(PropId::Font, Value::Font(Rc::new(font)))
    }

    pub fn align(self, align: Align) -> Self {
        self.p(PropId::Align, Value::Enum(align as u8))
    }

    pub fn justify(self, justify: Justify) -> Self {
        self.p(PropId::Justify, Value::Enum(justify as u8))
    }

    pub fn is(self, role: Role) -> Self {
        self.p(PropId::Role, Value::Enum(role as u8))
    }

    pub fn label(self, label: &str) -> Self {
        self.p(PropId::Label, string(label))
    }

    /// Ends with "…" where there is no more space.
    pub fn short(self) -> Self {
        self.p(PropId::Overflow, Value::Enum(Overflow::Ellipsis as u8))
    }

    pub fn off(self, disabled: bool) -> Self {
        self.set(PropId::Disabled, 7, Value::Bool(disabled))
    }

    /// Makes the nodes, which are in no tree yet. Returns the first one, and those with names.
    pub fn build(&self, scene: &mut Scene) -> (NodeId, Names) {
        /// Words are not a part of the style, so that all rows of a list have the same one, as in a compiled program.
        const WORDS: u8 = 15;
        let mut names = Names::default();
        let mut first = None;
        let mut styles = HashMap::new();
        let mut work = vec![(self, None)];
        while let Some((view, parent)) = work.pop() {
            let mut style = view.style.clone();
            let mut words = None;
            for (prop, value) in &mut style.base {
                if let (PropId::Text, StyleValue::Const(text)) = (&*prop, &*value) {
                    words = Some(text.clone());
                    *value = StyleValue::Slot(WORDS);
                }
            }
            let style = *styles
                .entry(format!("{style:?}"))
                .or_insert_with(|| scene.define_style(style));
            let node = scene.create(view.kind, style);
            if let Some(words) = words {
                scene.set(node, 0, WORDS, words);
            }
            for (slot, value) in &view.sets {
                scene.set(node, 0, *slot, value.clone());
            }
            for event in &view.events {
                scene.listen(node, *event);
            }
            if let Some(parent) = parent {
                scene.insert(parent, node, None);
            }
            if let Some(name) = &view.name {
                names.0.insert(name.clone(), node);
            }
            first = first.or(Some(node));
            work.extend(view.children.iter().rev().map(|child| (child, Some(node))));
        }
        (first.unwrap_or_else(|| scene.root()), names)
    }

    /// Makes the nodes and adds them to the end of another one.
    pub fn add_to(&self, scene: &mut Scene, parent: NodeId) -> (NodeId, Names) {
        let (node, names) = self.build(scene);
        scene.insert(parent, node, None);
        (node, names)
    }
}

/// Views by their names.
#[derive(Clone, Debug, Default)]
pub struct Names(pub HashMap<Str, NodeId>);

impl std::ops::Index<&str> for Names {
    type Output = NodeId;

    fn index(&self, name: &str) -> &NodeId {
        let found = self.0.iter().find(|(n, _)| &***n == name);
        found
            .map(|(_, node)| node)
            .unwrap_or_else(|| panic!("no view is called {name:?}"))
    }
}

fn checked(on: bool) -> Value {
    Value::Enum(if on { Tristate::On } else { Tristate::Off } as u8)
}

/// Views of the standard library, with its paddings and sizes in terminals.
impl Look {
    /// What everything is in.
    pub fn window(&self) -> View {
        column()
            .full_width()
            .full_height()
            .fill(self.surface)
            .color(self.text)
            .font(400)
            .p(PropId::FocusRing, Value::Color(self.focus))
    }

    pub fn button(&self, label: &str) -> View {
        let label = text(label).font(500).p(PropId::MaxLines, Value::I32(1));
        row()
            .height(16.0)
            .pad(16.0, 0.0)
            .gap(8.0)
            .justify(Justify::Center)
            .fill(self.raised)
            .border(1.0, self.line)
            .radius(8.0)
            .is(Role::Button)
            .on(EventId::Click)
            .off(false)
            .when(
                Interaction::Hovered,
                &[(PropId::Background, Value::Color(self.line))],
            )
            .when(
                Interaction::Pressed,
                &[(PropId::Background, Value::Color(self.sunken))],
            )
            .when(Interaction::Disabled, &[(PropId::Opacity, Value::F32(0.5))])
            .with([label])
    }

    pub fn main_button(&self, label: &str) -> View {
        self.colored(self.button(label), self.accent)
    }

    pub fn danger_button(&self, label: &str) -> View {
        self.colored(self.button(label), self.danger)
    }

    fn colored(&self, button: View, color: u32) -> View {
        let lighter = color.saturating_add(0x1818_1800);
        let mut button = button.fill(color).color(self.on_accent).border(0.0, 0);
        for rule in &mut button.style.rules[..2] {
            rule.values = vec![(PropId::Background, StyleValue::Const(Value::Color(lighter)))];
        }
        button
    }

    /// The name of a field, and the field. The input has the name that is given.
    pub fn field(&self, name: &str, label: &str, value: &str, placeholder: &str) -> View {
        let input = view(NodeKind::TextInput)
            .grow()
            .label(label)
            .named(name)
            .set(PropId::Value, 0, string(value))
            .p(PropId::Placeholder, string(placeholder))
            .p(PropId::PlaceholderColor, Value::Color(self.muted))
            .p(PropId::CaretColor, Value::Color(self.accent))
            .p(PropId::SelectionColor, Value::Color(self.selection))
            // The frame shows it.
            .p(PropId::FocusRing, Value::Color(0))
            .on(EventId::Change)
            .on(EventId::Submit);
        let frame = row()
            .height(16.0)
            .pad(8.0, 0.0)
            .gap(8.0)
            .fill(self.raised)
            .border(1.0, self.strong)
            .radius(8.0)
            .when(
                Interaction::Focused,
                &PropId::BORDER_COLORS.map(|p| (p, Value::Color(self.focus))),
            )
            .when(
                Interaction::Disabled,
                &[(PropId::Opacity, Value::F32(0.55))],
            )
            .with([input]);
        let label = (!label.is_empty()).then(|| text(label).font(500).yes(PropId::Hidden));
        column().gap(6.0).with(label).with([frame])
    }

    pub fn checkbox(&self, label: &str, on: bool) -> View {
        let mark = boxed()
            .size(24.0, 18.0)
            .align(Align::Center)
            .radius(4.0)
            .f(PropId::OffsetY, 1.0)
            .color(self.on_accent)
            .fill(if on { self.accent } else { self.raised })
            .border(1.0, if on { self.accent } else { self.strong })
            .with(on.then(|| icon("check", 14.0)));
        self.choice(Role::Checkbox, on)
            .align(Align::Start)
            .with([mark, text(label).grow()])
    }

    pub fn radio(&self, label: &str, on: bool) -> View {
        let mark = boxed()
            .size(18.0, 18.0)
            .radius(999.0)
            .fill(self.raised)
            .border(
                if on { 5.0 } else { 1.0 },
                if on { self.accent } else { self.strong },
            );
        self.choice(Role::Radio, on).with([mark, text(label)])
    }

    pub fn switch(&self, label: &str, on: bool) -> View {
        let thumb = boxed()
            .size(18.0, 18.0)
            .radius(999.0)
            .fill(0xffff_ffff)
            .f(PropId::OffsetX, if on { 16.0 } else { 0.0 });
        let track = boxed()
            .size(32.0, 16.0)
            .pad(3.0, 3.0)
            .radius(999.0)
            .fill(if on { self.accent } else { self.strong })
            .with([thumb]);
        self.choice(Role::Switch, on)
            .gap(16.0)
            .with([text(label).grow(), track])
    }

    fn choice(&self, role: Role, on: bool) -> View {
        row()
            .is(role)
            .gap(8.0)
            .radius(4.0)
            .p(PropId::Checked, checked(on))
            .when(Interaction::Disabled, &[(PropId::Opacity, Value::F32(0.5))])
            .on(EventId::Click)
    }

    pub fn slider(&self, part: f32) -> View {
        self.slider_with(8.0, part)
    }

    /// With a thumb of some size in px.
    pub fn slider_with(&self, size: f32, part: f32) -> View {
        let track = |fill, color| {
            boxed()
                .f(PropId::Fill, fill)
                .height(4.0)
                .radius(999.0)
                .fill(color)
        };
        let thumb = boxed()
            .size(size, size)
            .radius(999.0)
            .fill(0xffff_ffff)
            .border(2.0, self.accent);
        row()
            .is(Role::Slider)
            .height(16.0)
            .radius(6.0)
            .yes(PropId::Focusable)
            .with([
                track(part, self.accent),
                thumb,
                track(1.0 - part, self.strong & 0xffff_ff00 | 0x73),
            ])
    }

    pub fn divider(&self) -> View {
        boxed().height(1.0).fill(self.line).is(Role::Separator)
    }

    pub fn upright_divider(&self) -> View {
        boxed()
            .width(1.0)
            .p(PropId::AlignSelf, Value::Enum(Align::Stretch as u8))
            .fill(self.line)
            .is(Role::Separator)
    }

    /// The part that is done can be changed at slot 0 of the view with the name.
    pub fn progress(&self, name: &str, part: f32) -> View {
        let done = boxed()
            .named(name)
            .set(PropId::Width, 0, Value::Extent(Extent::Ratio(part)))
            .height(6.0)
            .radius(999.0)
            .fill(self.accent);
        column()
            .height(6.0)
            .radius(999.0)
            .fill(self.line)
            .yes(PropId::Clip)
            .align(Align::Start)
            .is(Role::Progress)
            .with([done])
    }

    pub fn card(&self) -> View {
        column()
            .pad(16.0, 16.0)
            .gap(8.0)
            .fill(self.raised)
            .border(1.0, self.line)
            .radius(12.0)
    }

    pub fn badge(&self, words: &str) -> View {
        row()
            .pad(8.0, 0.0)
            .height(22.0)
            .radius(999.0)
            .fill(self.soft)
            .color(self.on_soft)
            .with([text(words).font(500).short()])
    }

    pub fn keys(&self, words: &str) -> View {
        text(words)
            .color(self.muted)
            .fill(self.sunken)
            .border(1.0, self.line)
            .radius(4.0)
            .pad(5.0, 1.0)
    }

    /// A row that can be chosen. Slot 1 has the background and slot 2 whether it is chosen.
    pub fn option(&self, chosen: bool) -> View {
        row()
            .is(Role::Option)
            .pad(8.0, 0.0)
            .gap(8.0)
            .set(
                PropId::Background,
                1,
                Value::Color(if chosen { self.soft } else { 0 }),
            )
            .set(PropId::Selected, 2, Value::Bool(chosen))
            .yes(PropId::Focusable)
            .when(
                Interaction::Hovered,
                &[(PropId::Background, Value::Color(self.line))],
            )
            .on(EventId::Click)
    }

    pub fn dialog(&self, title: &str, body: View, buttons: Vec<View>) -> View {
        let title = text(title)
            .font(600)
            .is(Role::Heading)
            .pad(16.0, 0.0)
            .f(PropId::PadTop, 16.0);
        let body = view(NodeKind::Scroll)
            .pad(16.0, 16.0)
            .with([body.color(self.muted)]);
        let row = view(NodeKind::Flow)
            .pad(16.0, 0.0)
            .f(PropId::PadBottom, 16.0)
            .gap(8.0)
            .justify(Justify::End)
            .with(buttons);
        view(NodeKind::Layer)
            .is(Role::Dialog)
            .p(PropId::Anchor, Value::Enum(Anchor::Window as u8))
            .yes(PropId::Modal)
            .p(PropId::Scrim, Value::Color(self.scrim))
            .gap(16.0)
            .width(440.0)
            .color(self.text)
            .p(PropId::FocusRing, Value::Color(self.focus))
            .on(EventId::Dismiss)
            .with([column()
                .fill(self.raised)
                .border(1.0, self.line)
                .radius(18.0)
                .yes(PropId::Clip)
                .with([title, body, row])])
    }

    pub fn menu(&self, items: Vec<View>) -> View {
        view(NodeKind::Layer)
            .p(PropId::Anchor, Value::Enum(Anchor::Below as u8))
            .color(self.text)
            .p(PropId::FocusRing, Value::Color(self.focus))
            .on(EventId::Dismiss)
            .with([view(NodeKind::Scroll)
                .p(PropId::MaxHeight, px(420.0))
                .fill(self.raised)
                .border(1.0, self.line)
                .radius(8.0)
                .with([column()
                    .is(Role::Menu)
                    .f(PropId::MinWidth, 200.0)
                    .with(items)])])
    }

    pub fn menu_item(&self, mark: &str, words: &str, keys: &str) -> View {
        row()
            .is(Role::MenuItem)
            .height(16.0)
            .pad(8.0, 0.0)
            .gap(8.0)
            .radius(6.0)
            .when(
                Interaction::Hovered,
                &[(PropId::Background, Value::Color(self.hover))],
            )
            .when(
                Interaction::Focused,
                &[(PropId::Background, Value::Color(self.hover))],
            )
            .on(EventId::Click)
            .with([
                icon(mark, 16.0),
                text(words).grow().short(),
                text(keys).color(self.muted),
            ])
    }
}
