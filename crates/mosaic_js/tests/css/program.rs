//! Random programs of a few components, whose styles depend on everything that a condition can ask for.

use std::collections::HashMap;

use mosaic_abi::{
    Align, Axis, Blend, Cursor, Fit, Interaction, Justify, NodeKind, PropId, ValueKind,
};
use mosaic_base::{Span, Symbol};
use mosaic_ir::builder::{Builder, boolean, color, float, instance, int, make, px, string};
use mosaic_ir::{
    Attr, CellId, CellKind, Code, CompId, CompUse, Expr, ExprKind, Node, Program, Rule, StyleCond,
    Theme, ThemeId, Token, TokenId, Ty, TyId, TypeTable, View,
};

use super::trees::Rng;

/// What each text says.
pub const WORDS: &str = "Some words that can be on more than one line.";

/// What a cell can hold.
#[derive(Clone, Copy, Debug)]
pub enum Holds {
    Flag,
    /// A value for this property.
    Value(PropId),
    /// The same, or `none`.
    Maybe(PropId),
}

/// The types of the standard library that properties have.
#[derive(Debug)]
struct Types {
    extent: TyId,
    tracks: TyId,
    paint: TyId,
    stop: TyId,
    shadow: TyId,
    layer: TyId,
    font: TyId,
    motion: TyId,
    /// Enums whose cases hold nothing, by the number of cases.
    cases: HashMap<u32, TyId>,
}

/// A program, and what tests need to know about it.
pub struct Made {
    pub program: Program,
    /// The component that is the page.
    pub main: CompId,
    /// Every cell.
    pub cells: Vec<(CompId, CellId, Holds)>,
    /// Views that are in the theme `Night`, by [`number`].
    pub nights: Vec<u32>,
    types: Types,
}

/// Every view has a number, as the place in the source.
pub fn number(node: &Node) -> u32 {
    node.span.start
}

struct Maker<'r> {
    b: Builder,
    rng: &'r mut Rng,
    types: Types,
    cells: Vec<(CompId, CellId, Holds)>,
    tokens: Vec<(PropId, TokenId)>,
    /// Components that can be used, those before the current one.
    comps: Vec<CompId>,
    nights: Vec<u32>,
    views: u32,
    /// Views that may still be added.
    left: usize,
    /// Most views without children are pictures, whose size browsers find in ways of their own.
    is_gallery: bool,
}

const CONTAINERS: [NodeKind; 5] = [
    NodeKind::Row,
    NodeKind::Column,
    NodeKind::Box,
    NodeKind::Grid,
    NodeKind::Flow,
];

/// The threshold of widths, and widths of windows on both sides of them.
pub const WIDTHS: [f32; 3] = [500.0, 800.0, 1100.0];

impl Types {
    fn new(b: &mut Builder) -> Self {
        let float = TypeTable::FLOAT;
        let extent = b.enumeration(
            "Extent",
            &[],
            &[
                ("auto", &[]),
                ("hug", &[]),
                ("weight", &[float]),
                ("length", &[float]),
                ("part", &[float]),
            ],
        );
        let extent = b.enum_ty(extent);
        let extents = b.list(extent);
        let tracks = b.enumeration(
            "Tracks",
            &[],
            &[
                ("count", &[TypeTable::INT]),
                ("fit", &[float, TypeTable::INT]),
                ("list", &[extents]),
                ("fill", &[float, TypeTable::INT]),
            ],
        );
        let tracks = b.enum_ty(tracks);
        let stop = b.strukt("Stop", &[], &[("color", TypeTable::COLOR), ("at", float)]);
        let stop = b.struct_ty(stop);
        let stops = b.list(stop);
        let paint = b.enumeration(
            "Paint",
            &[],
            &[
                ("solid", &[TypeTable::COLOR]),
                ("linear", &[float, stops]),
                ("radial", &[float, float, float, stops]),
                ("conic", &[float, float, float, stops]),
            ],
        );
        let paint = b.enum_ty(paint);
        let layer = [
            ("x", float),
            ("y", float),
            ("blur", float),
            ("spread", float),
            ("color", TypeTable::COLOR),
            ("inset", TypeTable::BOOL),
        ];
        let layer = b.strukt("ShadowLayer", &[], &layer);
        let layer = b.struct_ty(layer);
        let layers = b.list(layer);
        let shadow = b.strukt("Shadow", &[], &[("layers", layers)]);
        let shadow = b.struct_ty(shadow);
        let font = [
            ("family", TypeTable::STR),
            ("size", float),
            ("line", float),
            ("weight", TypeTable::INT),
            ("tracking", float),
            ("italic", TypeTable::BOOL),
            ("tabular", TypeTable::BOOL),
            ("ligatures", TypeTable::BOOL),
        ];
        let font = b.strukt("Font", &[], &font);
        let font = b.struct_ty(font);
        let motion = b.enumeration(
            "Motion",
            &[],
            &[
                ("instant", &[]),
                ("curve", &[float; 6]),
                ("spring", &[float; 4]),
            ],
        );
        let motion = b.enum_ty(motion);
        let mut cases = HashMap::new();
        for count in 2..20 {
            let names: Vec<String> = (0..count).map(|i| format!("c{i}")).collect();
            let list: Vec<(&str, &[TyId])> =
                names.iter().map(|name| (name.as_str(), &[][..])).collect();
            let id = b.enumeration(&format!("Of{count}"), &[], &list);
            cases.insert(count, b.enum_ty(id));
        }
        Self {
            extent,
            tracks,
            paint,
            stop,
            shadow,
            layer,
            font,
            motion,
            cases,
        }
    }

    fn list(&self, items: Vec<Expr>) -> Expr {
        // The type of a list only matters where it is looked at, which is nowhere.
        make(ExprKind::List(items), TypeTable::VOID)
    }

    fn colors(&self, rng: &mut Rng) -> Expr {
        color(rng.pick(&[
            0x3366ccff, 0xffffffff, 0x00000000, 0x11223380, 0xff0000ff, 0x808080ff,
        ]))
    }

    fn stops(&self, rng: &mut Rng) -> Expr {
        let stop = |rng: &mut Rng, at| {
            make(
                ExprKind::Struct(vec![self.colors(rng), float(at)]),
                self.stop,
            )
        };
        let (first, last) = rng.pick(&[(0.0, 1.0), (0.25, 0.75)]);
        self.list(vec![stop(rng, first), stop(rng, last)])
    }

    /// The sizes of so many columns or rows.
    fn sizes(&self, count: usize, rng: &mut Rng) -> Expr {
        let extent = |case, parts| make(ExprKind::Variant(case, parts), self.extent);
        let all = [
            extent(1, vec![]),
            extent(2, vec![float(1.0)]),
            extent(3, vec![px(60.0)]),
        ];
        let list = (0..count).map(|_| all[rng.below(3)].clone()).collect();
        make(ExprKind::Variant(2, vec![self.list(list)]), self.tracks)
    }

    /// The type of a property, and a random value.
    pub fn value(&self, prop: PropId, rng: &mut Rng) -> Expr {
        use PropId as P;
        let length = |rng: &mut Rng, least, most| px(rng.from(least, most).into());
        let of = |case, parts, ty| make(ExprKind::Variant(case, parts), ty);
        let one_of = |rng: &mut Rng, count: usize| {
            of(rng.below(count) as u32, vec![], self.cases[&(count as u32)])
        };
        match prop {
            P::Width | P::Height => {
                let most = if prop == P::Width { 300 } else { 160 };
                match rng.below(6) {
                    0 | 1 => of(0, vec![], self.extent),
                    2 => of(1, vec![], self.extent),
                    3 => of(2, vec![float(rng.pick(&[1.0, 1.0, 2.0]))], self.extent),
                    4 => of(3, vec![length(rng, 20, most)], self.extent),
                    _ => of(4, vec![float(rng.pick(&[0.25, 0.5, 1.0]))], self.extent),
                }
            }
            P::MinWidth | P::MinHeight => length(rng, 0, 80),
            P::MaxWidth | P::MaxHeight => length(rng, 40, 300),
            P::Fill => float(rng.pick(&[0.0, 1.0, 1.0, 2.0])),
            P::Aspect => float(rng.pick(&[0.0, 1.0, 1.5])),
            P::Align | P::AlignSelf | P::TransformOrigin => one_of(rng, Align::ALL.len()),
            P::Justify => one_of(rng, Justify::ALL.len()),
            P::Cursor => one_of(rng, Cursor::ALL.len()),
            P::Blend => one_of(rng, Blend::ALL.len()),
            P::TextAlign => one_of(rng, 4),
            P::Fit => one_of(rng, Fit::ALL.len()),
            P::StrokeWidth => float(rng.pick(&[1.0, 1.5, 3.0])),
            P::BorderTopStyle | P::BorderEndStyle | P::BorderBottomStyle | P::BorderStartStyle => {
                one_of(rng, 3)
            }
            P::Overflow | P::Axis => one_of(rng, 3),
            P::ColumnSpan => int(rng.pick(&[1, 2, 3, i32::MAX])),
            P::RowSpan => int(1 + rng.below(3) as i32),
            P::MaxLines => int(rng.below(3) as i32),
            P::Z => int(rng.below(4) as i32 - 1),
            P::Columns => match rng.below(5) {
                0 => of(0, vec![int(1 + rng.below(4) as i32)], self.tracks),
                1 | 2 => {
                    let most = int(rng.pick(&[0, 0, 1, 2, 3]));
                    let case = rng.pick(&[1, 3]);
                    of(case, vec![length(rng, 40, 160), most], self.tracks)
                }
                _ => {
                    let count = 1 + rng.below(3);
                    self.sizes(count, rng)
                }
            },
            P::Rows => {
                let count = rng.below(4);
                self.sizes(count, rng)
            }
            P::BorderTop | P::BorderEnd | P::BorderBottom | P::BorderStart => length(rng, 0, 4),
            P::OffsetX | P::OffsetY => length(rng, -6, 6),
            P::OffsetXPart | P::OffsetYPart => float(rng.pick(&[0.0, 0.5, -1.0])),
            P::Opacity => float(rng.pick(&[0.0, 0.25, 0.5, 1.0])),
            P::Blur | P::BackdropBlur => px(rng.pick(&[0.0, 0.0, 2.0])),
            P::Scale => float(rng.pick(&[1.0, 0.9, 1.1])),
            P::Rotate => float(rng.pick(&[0.0, 10.0, -45.0])),
            P::BorderTopColor | P::BorderEndColor | P::BorderBottomColor | P::BorderStartColor => {
                self.colors(rng)
            }
            P::Color | P::FocusRing => self.colors(rng),
            P::Clip | P::Underline | P::Strikethrough => boolean(rng.chance(50)),
            P::Background => match rng.below(6) {
                0..3 => of(0, vec![self.colors(rng)], self.paint),
                3 => of(
                    1,
                    vec![float(rng.pick(&[180.0, 90.0, 45.0])), self.stops(rng)],
                    self.paint,
                ),
                4 => {
                    let mut parts: Vec<Expr> = [0.5, 0.25, 0.5].map(float).into();
                    parts.push(self.stops(rng));
                    of(2, parts, self.paint)
                }
                _ => {
                    let mut parts: Vec<Expr> = [0.5, 0.5, 30.0].map(float).into();
                    parts.push(self.stops(rng));
                    of(3, parts, self.paint)
                }
            },
            P::Shadow => {
                let layer = |rng: &mut Rng| {
                    let mut parts: Vec<Expr> = (0..4).map(|_| length(rng, 0, 4)).collect();
                    parts.extend([self.colors(rng), boolean(rng.chance(30))]);
                    make(ExprKind::Struct(parts), self.layer)
                };
                let layers = (0..rng.below(3)).map(|_| layer(rng)).collect();
                make(ExprKind::Struct(vec![self.list(layers)]), self.shadow)
            }
            P::Font => {
                let size = rng.pick(&[12.0, 16.0, 20.0]);
                let family = rng.pick(&["system", "system_mono", "Some Font"]);
                let parts = vec![
                    string(family),
                    px(size),
                    px(size * 1.5),
                    int(rng.pick(&[400, 400, 700])),
                    px(rng.pick(&[0.0, 0.0, 1.0])),
                    boolean(rng.chance(20)),
                    boolean(rng.chance(20)),
                    boolean(rng.chance(80)),
                ];
                make(ExprKind::Struct(parts), self.font)
            }
            P::Animate => match rng.below(3) {
                0 => of(0, vec![], self.motion),
                1 => {
                    let parts = [120.0, 0.16, 1.0, 0.3, 1.0, 0.0].map(float).into();
                    of(1, parts, self.motion)
                }
                _ => of(2, [420.0, 38.0, 1.0, 0.0].map(float).into(), self.motion),
            },
            _ => length(rng, 0, 16),
        }
    }
}

impl Made {
    /// A random program.
    pub fn new(rng: &mut Rng) -> Self {
        let mut b = Builder::new();
        let types = Types::new(&mut b);
        for name in ["Base", "BaseDark", "Night"] {
            b.program.themes.push(Theme {
                name: Symbol::new(name),
                values: Default::default(),
                spans: Default::default(),
                span: Span::default(),
            });
        }
        b.program.usual.dark = ThemeId(1);
        let is_gallery = rng.chance(30);
        let mut maker = Maker {
            b,
            rng,
            types,
            cells: Vec::new(),
            tokens: Vec::new(),
            comps: Vec::new(),
            nights: Vec::new(),
            views: 0,
            left: 0,
            is_gallery,
        };
        maker.token(
            "look.dark",
            TypeTable::BOOL,
            [false, true, true].map(boolean),
        );
        let count = maker.rng.below(3);
        for i in 0..=count {
            let is_main = i == count;
            let comp = maker.b.component(&format!("Comp{i}"));
            for flag in 0..2 {
                maker.cell(comp, &format!("flag{flag}"), TypeTable::BOOL, Holds::Flag);
            }
            maker.left = if is_main { 10 } else { 4 };
            let mut view = maker.view(comp, 0, None);
            if let View::Node(node) = &mut view {
                node.is_root = true;
            }
            maker.b.view(comp, mosaic_ir::BlockId(0), view);
            maker.comps.push(comp);
        }
        let main = maker.comps[count];
        let Maker {
            b,
            cells,
            nights,
            types,
            ..
        } = maker;
        Self {
            program: written_down(b),
            main,
            cells,
            nights,
            types,
        }
    }

    /// A random value for what a cell can hold.
    pub fn content(&self, holds: Holds, rng: &mut Rng) -> Expr {
        match holds {
            Holds::Flag => boolean(rng.chance(50)),
            Holds::Maybe(_) if rng.chance(40) => make(ExprKind::None, TypeTable::VOID),
            Holds::Value(prop) | Holds::Maybe(prop) => self.types.value(prop, rng),
        }
    }
}

impl Maker<'_> {
    fn token(&mut self, name: &str, ty: TyId, values: [Expr; 3]) -> TokenId {
        let id = self.b.program.tokens.push(Token {
            name: Symbol::new(name),
            ty,
            derived: None,
        });
        for (theme, value) in self.b.program.themes.iter_mut().zip(values) {
            theme.values.push(value);
            theme.spans.push(Span::default());
        }
        id
    }

    fn cell(&mut self, comp: CompId, name: &str, ty: TyId, holds: Holds) -> CellId {
        let id = self.b.cell(comp, name, ty, CellKind::Prop);
        self.cells.push((comp, id, holds));
        id
    }

    fn flag(&mut self) -> Expr {
        mosaic_ir::builder::cell(CellId(self.rng.below(2) as u32), TypeTable::BOOL)
    }

    /// A view with everything in it. `around` is the kind of the one that it is in, and the axis if that is a scroll.
    fn view(
        &mut self,
        comp: CompId,
        depth: usize,
        around: Option<(NodeKind, Option<Axis>)>,
    ) -> View {
        let is_wide = around == Some((NodeKind::Scroll, Some(Axis::Both)));
        if !self.comps.is_empty() && self.rng.chance(25) {
            let used = self.rng.pick(&self.comps.clone());
            return self.call(comp, used);
        }
        self.left = self.left.saturating_sub(1);
        self.views += 1;
        let number = self.views;
        let holds_more = depth == 0
            || depth < 4 && self.left > 0 && self.rng.chance(if is_wide { 25 } else { 60 });
        let kind = if holds_more {
            match self.rng.below(12) {
                0 => NodeKind::Scroll,
                1 if depth > 0 => NodeKind::Layer,
                2..5 if self.is_gallery => NodeKind::Grid,
                5..8 if self.is_gallery => NodeKind::Scroll,
                _ => self.rng.pick(&CONTAINERS),
            }
        } else if self.is_gallery {
            let pictures = [NodeKind::Image, NodeKind::Icon, NodeKind::Canvas];
            self.rng.pick(&pictures)
        } else {
            let leaves = [
                NodeKind::Text,
                NodeKind::Text,
                NodeKind::Text,
                NodeKind::Box,
                NodeKind::Image,
                NodeKind::Icon,
                NodeKind::Canvas,
                NodeKind::TextInput,
            ];
            self.rng.pick(&leaves)
        };
        let mut attrs = self.attrs(comp, kind, 45);
        if kind == NodeKind::Text {
            // An element for a text that could be empty has a character in front, which takes a line of its own where not one letter fits.
            attrs.push(attr(PropId::Text, string(WORDS)));
        }
        let is_in_grid = around.is_some_and(|(kind, _)| kind == NodeKind::Grid);
        if is_in_grid && self.is_gallery && self.rng.chance(50) {
            // What its cell says about the height.
            attrs.retain(|attr| !matches!(attr.prop, PropId::Height | PropId::MaxHeight));
            let extent = |case, part| {
                make(
                    ExprKind::Variant(case, vec![float(part)]),
                    self.types.extent,
                )
            };
            let height = self.rng.pick(&[(2, 1.0), (4, 0.5)]);
            attrs.push(attr(PropId::Height, extent(height.0, height.1)));
            if self.rng.chance(60) {
                attrs.push(attr(PropId::MaxHeight, px(self.rng.from(20, 80).into())));
            }
        }
        let axis = (kind == NodeKind::Scroll).then(|| match self.rng.below(5) {
            0 | 1 => Axis::Vertical,
            2 => Axis::Horizontal,
            _ => Axis::Both,
        });
        if let Some(axis) = axis.filter(|axis| *axis != Axis::Vertical) {
            let ty = self.types.cases[&(Axis::ALL.len() as u32)];
            let axis = make(ExprKind::Variant(axis as u32, Vec::new()), ty);
            attrs.push(attr(PropId::Axis, axis));
        }
        // These are what conditions ask for. The scripts of the test set them.
        for (prop, percent) in [
            (PropId::Disabled, 12),
            (PropId::Selected, 12),
            (PropId::Checked, 12),
        ] {
            if self.rng.chance(percent) {
                let value = self.flag();
                attrs.push(attr(prop, value));
            }
        }
        if self.rng.chance(30) {
            attrs.push(attr(PropId::Focusable, boolean(true)));
        }
        let rules = self.rules(comp, kind, 45);
        if self.rng.chance(5) {
            self.nights.push(number);
        }
        let mut children = Vec::new();
        if holds_more {
            for _ in 0..1 + self.rng.below(3) {
                let child = self.view(comp, depth + 1, Some((kind, axis)));
                let used = match &child {
                    View::Comp(usage) => Some(usage.comp),
                    _ => None,
                };
                children.push(child);
                // Two of the same component can be in one view, and each call says something else.
                if let Some(used) = used.filter(|_| self.rng.chance(40)) {
                    children.push(self.call(comp, used));
                }
            }
        }
        View::Node(Box::new(Node {
            kind,
            comp: None,
            attrs,
            rules,
            handlers: Vec::new(),
            gestures: Vec::new(),
            is_root: false,
            children,
            span: Span {
                start: number,
                ..Span::default()
            },
        }))
    }

    fn call(&mut self, comp: CompId, used: CompId) -> View {
        let mut usage: CompUse = instance(used, Vec::new());
        usage.outer = self.attrs(comp, NodeKind::Canvas, 30);
        usage.outer_rules = self.rules(comp, NodeKind::Canvas, 50);
        View::Comp(Box::new(usage))
    }

    /// A property that a kind of view has.
    fn prop(&mut self, kind: NodeKind) -> PropId {
        use PropId as P;
        const LAYOUT: &[PropId] = &[
            P::Width,
            P::Width,
            P::Height,
            P::Height,
            P::MinWidth,
            P::MaxWidth,
            P::MinHeight,
            P::MaxHeight,
            P::Fill,
            P::Aspect,
            P::AlignSelf,
            P::ColumnSpan,
            P::RowSpan,
            P::PadTop,
            P::PadEnd,
            P::PadBottom,
            P::PadStart,
            P::BorderTop,
            P::BorderEnd,
            P::BorderBottom,
            P::BorderStart,
        ];
        const LOOK: &[PropId] = &[
            P::Background,
            P::Background,
            P::Background,
            P::BorderTopColor,
            P::BorderEndColor,
            P::BorderBottomColor,
            P::BorderStartColor,
            P::BorderTopStyle,
            P::BorderEndStyle,
            P::BorderBottomStyle,
            P::BorderStartStyle,
            P::RadiusTopStart,
            P::RadiusTopEnd,
            P::RadiusBottomEnd,
            P::RadiusBottomStart,
            P::Shadow,
            P::Opacity,
            P::Blur,
            P::BackdropBlur,
            P::Clip,
            P::Cursor,
            P::Blend,
            P::Scale,
            P::Rotate,
            P::TransformOrigin,
            P::OffsetX,
            P::OffsetY,
            P::OffsetXPart,
            P::OffsetYPart,
            P::Z,
            P::Color,
            P::Color,
            P::Font,
            P::TextAlign,
            P::Animate,
            P::FocusRing,
        ];
        let own: &[PropId] = match kind {
            NodeKind::Row | NodeKind::Column | NodeKind::Box => &[P::Gap, P::Align, P::Justify],
            NodeKind::Grid => &[P::Gap, P::LineGap, P::Align, P::Columns, P::Rows],
            NodeKind::Flow => &[P::Gap, P::LineGap, P::Align, P::Justify],
            NodeKind::Text => &[P::Underline, P::Strikethrough, P::MaxLines, P::Overflow],
            NodeKind::Layer => &[P::Align],
            NodeKind::Image => &[P::Fit, P::Align],
            NodeKind::Icon => &[P::StrokeWidth],
            _ => &[],
        };
        let list = match self.rng.below(10) {
            0..5 => LAYOUT,
            5..8 => LOOK,
            _ if own.is_empty() => LOOK,
            _ => own,
        };
        self.rng.pick(list)
    }

    fn attrs(&mut self, comp: CompId, kind: NodeKind, percent: usize) -> Vec<Attr> {
        let mut out: Vec<Attr> = Vec::new();
        if kind == NodeKind::Grid {
            out.push(attr(
                PropId::Columns,
                self.types.value(PropId::Columns, self.rng),
            ));
        }
        while self.rng.chance(percent) && out.len() < 6 {
            let prop = self.prop(kind);
            if !out.iter().any(|attr| attr.prop == prop) {
                let value = self.expr(comp, prop);
                out.push(attr(prop, value));
            }
        }
        out
    }

    fn rules(&mut self, comp: CompId, kind: NodeKind, percent: usize) -> Vec<Rule> {
        let mut out = Vec::new();
        while self.rng.chance(percent) && out.len() < 3 {
            let cond = self.cond(0);
            let mut attrs = Vec::new();
            for _ in 0..1 + self.rng.below(3) {
                let prop = self.prop(kind);
                if !attrs.iter().any(|attr: &Attr| attr.prop == prop) {
                    let value = self.expr(comp, prop);
                    attrs.push(attr(prop, value));
                }
            }
            out.push(Rule { cond, attrs });
        }
        out
    }

    fn cond(&mut self, depth: usize) -> StyleCond {
        let inner = if depth < 2 { 24 } else { 19 };
        match self.rng.below(inner) {
            0..3 => StyleCond::Interaction(Interaction::Hovered),
            3 => StyleCond::Interaction(Interaction::Targeted),
            4 | 5 => StyleCond::Interaction(Interaction::Pressed),
            6 => StyleCond::Interaction(Interaction::Focused),
            7 => StyleCond::Interaction(Interaction::FocusVisible),
            8 => StyleCond::Interaction(Interaction::Disabled),
            9 => StyleCond::Interaction(Interaction::Selected),
            10 => StyleCond::Interaction(Interaction::Checked),
            11 => StyleCond::Dark,
            12 => match self.rng.below(2) {
                0 => StyleCond::ReducedMotion,
                _ => StyleCond::CanHover,
            },
            13 | 14 => {
                let width = f64::from(self.rng.pick(&WIDTHS));
                match self.rng.below(2) {
                    0 => StyleCond::WindowWidth(Some(width), None),
                    _ => StyleCond::WindowWidth(None, Some(width)),
                }
            }
            15 | 16 => {
                let width = self.rng.pick(&[200.0, 400.0, 700.0]);
                match self.rng.below(2) {
                    0 => StyleCond::SelfWidth(Some(width), None),
                    _ => StyleCond::SelfWidth(None, Some(width)),
                }
            }
            17 | 18 => StyleCond::Code(Code::constant(self.flag())),
            19 | 20 => StyleCond::Not(Box::new(self.cond(depth + 1))),
            21 | 22 => StyleCond::All(vec![self.cond(depth + 1), self.cond(depth + 1)]),
            _ => StyleCond::Any(vec![self.cond(depth + 1), self.cond(depth + 1)]),
        }
    }

    /// A value for a property: a constant, a token, or something that the program computes.
    fn expr(&mut self, comp: CompId, prop: PropId) -> Expr {
        let constant = self.types.value(prop, self.rng);
        match self.rng.below(20) {
            0..11 => constant,
            11..14 => self.token_for(prop, &constant),
            14 | 15 => {
                let (flag, other) = (self.flag(), self.types.value(prop, self.rng));
                let other = if self.rng.chance(25) {
                    self.token_for(prop, &other)
                } else {
                    other
                };
                mosaic_ir::builder::if_else(flag, constant, other)
            }
            16 => {
                let ty = self.b.optional(constant.ty);
                let some = make(ExprKind::Some(Box::new(constant)), ty);
                let none = make(ExprKind::None, ty);
                mosaic_ir::builder::if_else(self.flag(), some, none)
            }
            17 | 18 => {
                let id = self.cell(comp, prop.name(), constant.ty, Holds::Value(prop));
                mosaic_ir::builder::cell(id, constant.ty)
            }
            _ => {
                let ty = self.b.ty(Ty::Optional(constant.ty));
                let id = self.cell(comp, prop.name(), ty, Holds::Maybe(prop));
                mosaic_ir::builder::cell(id, ty)
            }
        }
    }

    fn token_for(&mut self, prop: PropId, constant: &Expr) -> Expr {
        let is_known = |(known, _): &&(PropId, TokenId)| {
            *known == prop || prop.kind() == ValueKind::Color && known.kind() == ValueKind::Color
        };
        let known = self.tokens.iter().find(is_known).map(|(_, id)| *id);
        let id = known.filter(|_| self.rng.chance(60)).unwrap_or_else(|| {
            // Some have the same value in all themes.
            let values = if self.rng.chance(20) {
                std::array::from_fn(|_| constant.clone())
            } else {
                std::array::from_fn(|_| self.types.value(prop, self.rng))
            };
            let name = format!("{}.{}", prop.name(), self.tokens.len());
            let id = self.token(&name, constant.ty, values);
            self.tokens.push((prop, id));
            id
        });
        make(ExprKind::Token(id), constant.ty)
    }
}

fn attr(prop: PropId, value: Expr) -> Attr {
    Attr {
        prop,
        value: Code::constant(value),
    }
}

/// A program that doesn't go through `mono`, with what its text says about sizes.
fn written_down(b: Builder) -> Program {
    let mut program = b.finish();
    mosaic_ir::text::record(&mut program);
    program
}
