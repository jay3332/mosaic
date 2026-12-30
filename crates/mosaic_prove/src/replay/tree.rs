//! A tree for `mosaic_layout` whose texts have the widths that an example says.

use std::cell::OnceCell;
use std::rc::Rc;
use std::sync::Arc;

use mosaic_abi::{Anchor, Extent, NodeKind};
use mosaic_layout::{
    Children, Edges, Layout, LayoutStyle, Limit as Bound, Lines, NodeCache, Point, Rect, SLACK,
    Size, Tracks, Tree, Widths, place_layer, sticky_shift,
};
use mosaic_solver::{Formula, Rational, Term};

use crate::boxes::{
    self, Answer, Answers, Arrange, Cases, Child, Content, Ext, Limit, NodeId, TextBox, gaps_around,
};
use crate::exec::Machine;
use crate::math::{is_false, is_true};

/// Why an example can't be laid out.
pub(super) type Result<T> = std::result::Result<T, String>;

/// How often layers are placed until nothing changes.
const MOST_ROUNDS: usize = 16;

/// What a node shows.
#[derive(Debug, Default)]
enum Shown {
    #[default]
    Nothing,
    Text(Paragraph),
    Picture(Size),
}

/// A text, or a field for one.
#[derive(Debug)]
struct Paragraph {
    natural: f32,
    least: f32,
    line: f32,
    ascent: f32,
    lines: Breaks,
}

#[derive(Debug)]
enum Breaks {
    /// This many lines at any width.
    Fixed(f32),
    /// Lines break where they are too long.
    Wrap { most: Option<f32>, hard: f32 },
}

impl Paragraph {
    /// The number of lines. The longest line consists of pieces of the least width without spaces in between, and a last one that is shorter.
    fn count(&self, width: f32) -> f32 {
        let (most, hard) = match self.lines {
            Breaks::Fixed(count) => return count,
            Breaks::Wrap { most, hard } => (most, hard),
        };
        let room = width + SLACK;
        let wrapped = if self.natural <= room {
            1.0
        } else if self.least <= 0.0 {
            (self.natural / room.max(1.0)).ceil()
        } else {
            let pieces = (self.natural / self.least).floor();
            let last = self.natural - pieces * self.least;
            let in_line = (room / self.least).floor().max(1.0);
            let lines = (pieces / in_line).ceil();
            let used = (pieces - (lines - 1.0) * in_line) * self.least;
            if used + last > room {
                lines + 1.0
            } else {
                lines
            }
        };
        let count = hard - 1.0 + wrapped;
        most.map_or(count, |most| count.min(most))
    }
}

/// A node.
struct Item<'p> {
    /// The node of the view that it stands for.
    id: NodeId,
    kind: NodeKind,
    style: LayoutStyle,
    /// The style as the program gives it. That of a layer changes with its surroundings.
    own: LayoutStyle,
    anchor: Anchor,
    /// Moves the node after layout.
    offset: Point,
    /// The same as parts of its own size, which are added.
    offset_part: Point,
    /// What is in it runs against the direction of the component.
    turned: bool,
    parent: Option<u32>,
    children: Vec<u32>,
    cache: NodeCache,
    shown: Shown,
    /// The height of a line, if it is a field with several of them.
    one_line: Option<f32>,
    /// What it shows goes by its width.
    uses_width: bool,
    /// The same for its height.
    uses_height: bool,
    /// The code that places its children.
    layout: Option<Rc<dyn Arrange<'p> + 'p>>,
}

/// A view in an example, with everything that layout needs.
pub(super) struct Arena<'p> {
    items: Vec<Item<'p>>,
    /// Why the code of a `layout` couldn't run.
    problem: OnceCell<String>,
}

/// The box of a node, in px from the top left corner of the component.
#[derive(Clone, Copy, Debug)]
pub(super) struct Placed {
    pub rect: Rect,
    pub natural_width: f32,
    pub natural_height: f32,
    /// A `layout` didn't place it.
    pub is_hidden: bool,
}

fn number(term: &Term, what: &str) -> Result<f32> {
    match term.as_constant() {
        Some(value) => Ok(value.to_f64() as f32),
        None => Err(format!("{what} isn't known")),
    }
}

fn limit(limit: &Limit, what: &str) -> Result<Bound> {
    if is_false(&limit.set) {
        Ok(Bound::NONE)
    } else if !is_true(&limit.set) {
        Err(format!("it isn't known whether there is {what}"))
    } else if is_true(&limit.hug) {
        Ok(Bound::HUG)
    } else if is_true(&limit.part) {
        Ok(Bound::part(number(&limit.value, what)?))
    } else if limit.is_length() {
        Ok(Bound::px(number(&limit.value, what)?))
    } else {
        Err(format!("{what} isn't known"))
    }
}

fn truth(holds: &Formula, what: &str) -> Result<bool> {
    if is_true(holds) {
        Ok(true)
    } else if is_false(holds) {
        Ok(false)
    } else {
        Err(format!("it isn't known whether {what}"))
    }
}

fn only<'a, T>(cases: &'a Cases<T>, what: &str) -> Result<&'a T> {
    cases.only().ok_or_else(|| format!("{what} isn't known"))
}

fn extent(cases: &Cases<Ext>) -> Result<Extent> {
    Ok(match only(cases, "a width or height")? {
        Ext::Auto => Extent::Auto,
        Ext::Hug => Extent::Hug,
        Ext::Fill(weight) => Extent::Fill(number(weight, "a weight")?),
        Ext::Px(size) => Extent::Px(number(size, "a width or height")?),
        Ext::Part(part) => Extent::Ratio(number(part, "a part of a size")?),
    })
}

fn edges(sides: &boxes::Sides) -> Result<Edges> {
    let side = |t| number(t, "a padding or border");
    Ok(Edges {
        top: side(&sides.top)?,
        end: side(&sides.end)?,
        bottom: side(&sides.bottom)?,
        start: side(&sides.start)?,
    })
}

fn layout_style(s: &boxes::Style) -> Result<LayoutStyle> {
    Ok(LayoutStyle {
        width: extent(&s.width)?,
        height: extent(&s.height)?,
        min_width: limit(&s.min_width, "a least width")?,
        max_width: limit(&s.max_width, "a greatest width")?,
        min_height: limit(&s.min_height, "a least height")?,
        max_height: limit(&s.max_height, "a greatest height")?,
        fill: number(&s.fill, "a weight")?,
        aspect: number(&s.aspect, "an aspect")?,
        pad: edges(&s.pad)?,
        loose: 0.0,
        border: edges(&s.border)?,
        gap: number(&s.gap, "a gap")?,
        line_gap: limit(&s.line_gap, "a gap between lines")?.length(),
        columns: match only(&s.columns, "the number of columns")? {
            boxes::Tracks::Count(count) => Tracks::Count(*count),
            boxes::Tracks::Fit { least, most, fills } => Tracks::Fit {
                least: number(least, "the width of a column")?,
                most: most.unwrap_or(Tracks::NO_LIMIT),
                fills: *fills,
            },
            boxes::Tracks::List(list) => {
                Tracks::List(list.iter().map(extent).collect::<Result<_>>()?)
            }
        },
        rows: match &only(&s.rows, "the rows of a grid")?[..] {
            [] => None,
            rows => Some(Arc::new(rows.iter().map(extent).collect::<Result<_>>()?)),
        },
        column_span: *only(&s.column_span, "a span")?,
        row_span: *only(&s.row_span, "a span")?,
        align: *only(&s.align, "an alignment")?,
        align_self: *only(&s.align_self, "an alignment")?,
        justify: *only(&s.justify, "an alignment")?,
        axis: *only(&s.axis, "the axis of a scroll")?,
        sticky: *only(&s.sticky, "an edge")?,
        clip: truth(&s.clip, "a view cuts what doesn't fit")?,
        beside: truth(&s.beside, "a layer belongs to a view")?,
    })
}

fn paragraph(text: &TextBox) -> Result<Paragraph> {
    use boxes::Lines;
    let count = |t| number(t, "the number of lines of a text");
    Ok(Paragraph {
        natural: number(&text.natural, "the width of a text")?,
        least: number(&text.least, "the least width of a text")?,
        line: number(&text.line, "the height of a line")?,
        ascent: number(&text.ascent, "the baseline of a text")?,
        lines: match &text.lines {
            Lines::One => Breaks::Fixed(1.0),
            Lines::Hard(lines) | Lines::Fixed(lines) => Breaks::Fixed(count(lines)?),
            Lines::Wrap { most, hard } => Breaks::Wrap {
                most: most.as_ref().map(count).transpose()?,
                hard: count(hard)?,
            },
        },
    })
}

impl<'p> Arena<'p> {
    /// The view of a machine that runs an example.
    pub fn new(m: &Machine<'p>) -> Result<Self> {
        let mut arena = Self {
            items: Vec::new(),
            problem: OnceCell::new(),
        };
        for index in 0..m.g.nodes.len() as u32 {
            let node = m.g.node(NodeId(index));
            if node.parent.is_none() {
                arena.add(m, NodeId(index), None)?;
            }
        }
        if arena.items.iter().filter(|i| i.parent.is_none()).count() > 1 {
            return Err("there is more than one root view".into());
        }
        Ok(arena)
    }

    fn add(&mut self, m: &Machine<'p>, id: NodeId, parent: Option<u32>) -> Result<()> {
        let node = m.g.node(id);
        if is_false(&node.when) {
            return Ok(());
        }
        if !is_true(&node.when) {
            return Err("it isn't known whether a view is there".into());
        }
        let shown = match &node.content {
            // Layout knows by its kind how large a scene is.
            Content::Nothing | Content::Scene => Shown::Nothing,
            Content::Text(text) | Content::Field(text, _) => Shown::Text(paragraph(text)?),
            Content::Image {
                loaded,
                width,
                height,
            } => {
                if is_true(loaded) {
                    let side = |t| number(t, "the size of a picture");
                    Shown::Picture(Size::new(side(width)?, side(height)?))
                } else if is_false(loaded) {
                    Shown::Picture(Size::default())
                } else {
                    return Err("it isn't known whether a picture is there".into());
                }
            }
            Content::Icon(size) => {
                let size = number(size, "the size of an icon")?;
                Shown::Picture(Size::new(size, size))
            }
            Content::Unknown => {
                return Err("there is a view of which only the box is modelled".into());
            }
        };
        let layout = (node.kind == NodeKind::Custom).then(|| m.g.layout(id));
        if let Some(None) = layout {
            return Err("there is a `layout`".into());
        }
        let one_line = match &node.content {
            Content::Field(text, several) if truth(several, "a field has several lines")? => {
                Some(number(&text.line, "the height of a line")?)
            }
            _ => None,
        };
        let style = layout_style(&node.style)?;
        let at = self.items.len() as u32;
        let offset = |t| number(t, "an offset");
        self.items.push(Item {
            id,
            kind: node.kind,
            own: style.clone(),
            style,
            anchor: *only(&node.style.anchor, "the anchor of a layer")?,
            offset: Point::new(offset(&node.style.offset_x)?, offset(&node.style.offset_y)?),
            offset_part: Point::new(
                offset(&node.style.offset_x_part)?,
                offset(&node.style.offset_y_part)?,
            ),
            turned: truth(&m.g.turned(id), "a view has another direction")?,
            parent,
            children: Vec::new(),
            cache: NodeCache::default(),
            shown,
            one_line,
            uses_width: node.uses_width,
            uses_height: node.uses_height,
            layout: layout.flatten(),
        });
        if let Some(parent) = parent {
            self.items[parent as usize].children.push(at);
        }
        for child in &node.children {
            match child {
                Child::One(child) => self.add(m, *child, Some(at))?,
                Child::Rest(_) => return Err("the length of a list isn't known".into()),
            }
        }
        Ok(())
    }

    /// Lays everything out and returns where it is.
    pub fn place(&mut self, given: Size, window: Size) -> Result<Vec<(NodeId, Placed)>> {
        let layers: Vec<u32> = (0..self.items.len() as u32)
            .filter(|i| self.items[*i as usize].kind == NodeKind::Layer)
            .collect();
        let mut places = Vec::new();
        for _ in 0..MOST_ROUNDS {
            for item in &mut self.items {
                item.cache = NodeCache::default();
            }
            if !self.items.is_empty() {
                Layout::new().update(self, &[0], given, false);
            }
            if !layers.is_empty() {
                Layout::new().update(self, &layers, window, false);
            }
            if let Some(problem) = self.problem.get() {
                return Err(problem.clone());
            }
            places = self.positions(window);
            if !self.limit_layers(&places, window) {
                return Ok(self.placed(&places));
            }
        }
        drop(places);
        Err("the layers don't come to rest".into())
    }

    fn placed(&self, places: &[Rect]) -> Vec<(NodeId, Placed)> {
        let all = self.items.iter().zip(places);
        all.map(|(item, rect)| {
            let placed = Placed {
                rect: *rect,
                natural_width: item.cache.natural_width(),
                natural_height: item.cache.natural_height(),
                is_hidden: item.cache.is_hidden(),
            };
            (item.id, placed)
        })
        .collect()
    }

    /// Boxes relative to the component. Parents come before their children.
    fn positions(&self, window: Size) -> Vec<Rect> {
        let mut places: Vec<Rect> = Vec::with_capacity(self.items.len());
        for (index, item) in self.items.iter().enumerate() {
            let own = item.cache.rect();
            let around = item.parent.map(|p| places[p as usize]);
            let (length, part) = (item.offset, item.offset_part);
            let x = length.x + part.x * own.width;
            let y = length.y + part.y * own.height;
            let offset = Point::new(if item.turned { -x } else { x }, y);
            let at = match (item.kind, around) {
                (NodeKind::Layer, around) => {
                    let placed = place_layer(
                        item.anchor,
                        own.size(),
                        around.unwrap_or_default(),
                        Point::default(),
                        window,
                        item.style.gap,
                        item.parent.is_some_and(|p| self.items[p as usize].turned),
                    );
                    Point::new(placed.at.x + offset.x, placed.at.y + offset.y)
                }
                (_, None) => Point::default(),
                (_, Some(around)) => {
                    let stuck = sticky_shift(self, index as u32, Point::default(), false);
                    Point::new(
                        around.x + own.x + offset.x + stuck.x,
                        around.y + own.y + offset.y + stuck.y,
                    )
                }
            };
            places.push(Rect {
                x: at.x,
                y: at.y,
                ..own
            });
        }
        places
    }

    /// Gives layers the limits of their scene. True if that changed something.
    fn limit_layers(&mut self, places: &[Rect], window: Size) -> bool {
        let mut changed = false;
        for item in &mut self.items {
            if item.kind != NodeKind::Layer {
                continue;
            }
            let (x, y) = gaps_around(item.anchor);
            let gap = item.own.gap.max(0.0);
            let room = Size::new(
                (window.width - x as f32 * gap).max(0.0),
                (window.height - y as f32 * gap).max(0.0),
            );
            let whole = match item.parent {
                Some(parent) if (x, y) == (0, 0) && item.anchor != Anchor::Pointer => {
                    places[parent as usize].size()
                }
                _ => room,
            };
            let part = |own: Extent, whole: f32| match own {
                Extent::Ratio(part) => Extent::Px(part * whole),
                own => own,
            };
            let least =
                |own: Bound, whole: f32| own.as_part().map_or(own, |part| Bound::px(part * whole));
            let most = |own: Bound, whole: f32, room: f32| match least(own, whole) {
                own if own.is_hug() => own,
                own => Bound::px(own.length().min(room)),
            };
            let style = LayoutStyle {
                width: part(item.own.width, whole.width),
                height: part(item.own.height, whole.height),
                // The smaller one, or the only one.
                max_width: most(item.own.max_width, whole.width, room.width),
                max_height: most(item.own.max_height, whole.height, room.height),
                min_width: least(item.own.min_width, whole.width),
                min_height: least(item.own.min_height, whole.height),
                ..item.own.clone()
            };
            // Unset lengths aren't equal to themselves.
            if format!("{style:?}") != format!("{:?}", item.style) {
                item.style = style;
                changed = true;
            }
        }
        changed
    }
}

impl Arena<'_> {
    /// Runs the code of a `layout`. It stops where it needs a size that isn't known yet, and begins again with that.
    fn follow(
        &self,
        layout: &dyn Arrange<'_>,
        children: &mut Children<'_, Self>,
        limits: Size,
    ) -> Result<Size> {
        let naturals = (0..children.len()).map(|at| rational(children.natural_width(at)));
        let naturals: Vec<_> = naturals.collect();
        let limits = [rational(limits.width), rational(limits.height)];
        let mut answers = Answers::new();
        for _ in 0..MOST_SIZES {
            match layout.answer(&naturals, &limits, &answers)? {
                Answer::Asks(at, width) => {
                    let asked = width.as_ref().map(|width| width.to_f64() as f32);
                    let size = children.measure(at, asked);
                    let size = [rational(size.width), rational(size.height)];
                    answers.insert((at, width), size);
                }
                Answer::Done(placed, size) => {
                    for (at, [x, y], [width, height]) in placed {
                        let [x, y] = [x, y].map(|side| side.to_f64() as f32);
                        let [width, height] =
                            [width, height].map(|side| side.map(|side| side.to_f64() as f32));
                        children.place(at, x, y, width, height);
                    }
                    let [width, height] = size.map(|side| side.to_f64() as f32);
                    return Ok(Size { width, height });
                }
            }
        }
        Err("a `layout` asks for too many sizes".into())
    }
}

/// How many sizes of its children a `layout` may ask for in an example.
const MOST_SIZES: usize = 256;

fn rational(value: f32) -> Rational {
    Rational::from_f64(f64::from(value)).unwrap_or_default()
}

impl Tree for Arena<'_> {
    type Id = u32;
    fn kind(&self, id: u32) -> NodeKind {
        self.items[id as usize].kind
    }
    fn style(&self, id: u32) -> &LayoutStyle {
        &self.items[id as usize].style
    }
    fn is_rtl(&self, id: u32, _: bool) -> bool {
        self.items[id as usize].turned
    }
    fn parent(&self, id: u32) -> Option<u32> {
        self.items[id as usize].parent
    }
    fn children(&self, id: u32) -> &[u32] {
        &self.items[id as usize].children
    }
    fn cache(&self, id: u32) -> &NodeCache {
        &self.items[id as usize].cache
    }
    fn content_widths(&self, id: u32) -> Widths {
        match &self.items[id as usize].shown {
            Shown::Text(text) => Widths {
                natural: text.natural,
                least: text.least,
            },
            _ => Widths::default(),
        }
    }
    fn content_lines(&self, id: u32, width: f32) -> Lines {
        match &self.items[id as usize].shown {
            Shown::Text(text) => Lines {
                height: text.count(width) * text.line,
                baseline: Some(text.ascent),
            },
            _ => Lines {
                height: 0.0,
                baseline: None,
            },
        }
    }
    fn picture_size(&self, id: u32) -> Size {
        match self.items[id as usize].shown {
            Shown::Picture(size) => size,
            _ => Size::default(),
        }
    }
    fn one_line(&self, id: u32) -> Option<f32> {
        self.items[id as usize].one_line
    }
    fn uses_width(&self, id: u32) -> bool {
        self.items[id as usize].uses_width
    }
    fn uses_height(&self, id: u32) -> bool {
        self.items[id as usize].uses_height
    }
    fn arrange(&self, id: u32, children: &mut Children<'_, Self>, limits: Size) -> Size {
        let Some(layout) = &self.items[id as usize].layout else {
            return limits;
        };
        self.follow(&**layout, children, limits)
            .unwrap_or_else(|problem| {
                self.problem.set(problem).ok();
                Size::default()
            })
    }
}

/// The exact value of a number of the engine.
pub(super) fn exact(value: f32) -> Term {
    Rational::from_f64(f64::from(value))
        .unwrap_or_default()
        .into()
}
