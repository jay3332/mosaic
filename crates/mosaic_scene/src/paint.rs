//! Paints nodes, back to front.
//!
//! For each node: a blur of what is behind it, shadows, background, shadows inside, border, content, children by `z`.
//! The focus ring comes after the siblings. Layers come after everything else, each with its scrim.

use mosaic_abi::{Blend, Fit, NodeKind, Overflow};
use mosaic_paint::{Affine, Border, Color, IRect, Layer, LineStyle, Painter, PlacedGlyph, RRect};
use mosaic_text::{FontDb, Paragraph};

use crate::canvas::Replay;
use crate::fill::{Filler, behind_border};
use crate::geometry::{Geometry, When, blur_reach, grown};
use crate::glyphs::{Drawn, Glyphs, paint_icon};
use crate::look::Look;
use crate::node::{Content, Flags, NIL, Node};
use crate::picture::{IconNode, ImageNode};
use crate::place::{Place, overlap, thickness, to_px};
use crate::present::RING;
use crate::text::{Block, Ink, TextNode, TextPainter};
use crate::{Picture, Scene, edit, input};

/// Something left to do. The last one is next.
enum Step {
    /// Paint the children in a range, all of which are placed from the same point.
    Children {
        parent: u32,
        from: u32,
        to: u32,
        inner: Place,
    },
    /// The same for some that were sorted by `z`, in `Walk::sorted`. `more` says that others after them are left there.
    Sorted {
        from: u32,
        to: u32,
        inner: Place,
        more: bool,
    },
    /// The focus ring of a node, which lies over its siblings.
    Ring {
        node: u32,
        edges: IRect,
        place: Place,
    },
    /// A node's children are done.
    End(End),
}

/// How to get back to how things were before a node.
struct End {
    node: u32,
    /// Its corner.
    place: Place,
    edges: IRect,
    clip: IRect,
    opacity: f32,
    turned: bool,
    /// Restore the painter this many times: once for a turn, once for a clip.
    turn: bool,
    clipped: bool,
    group: bool,
}

/// Paints something else in place of letters and icons. Only tools do that, and programs without them don't get their
/// code.
pub(crate) trait Instead {
    /// A paragraph whose lines start at `at`, as far as it can be seen. Each span has its own ink.
    fn words(
        &self,
        walk: &mut Walk<'_>,
        paragraph: &Paragraph,
        at: Place,
        limits: IRect,
        ink: &dyn Fn(usize) -> Ink,
    );
    /// An icon with a color.
    fn icon(&self, walk: &mut Walk<'_>, square: IRect, color: u32);
}

/// Paints the nodes of a scene.
pub(crate) struct Walk<'a> {
    pub painter: &'a mut dyn Painter,
    pub geometry: Geometry<'a>,
    pub fonts: &'a mut FontDb,
    pub glyphs: &'a mut Glyphs,
    pub filler: Filler<'a>,
    /// What can be seen, in the coordinates of the node that is being painted.
    pub clip: IRect,
    /// Something around the node is turned or scaled.
    pub turned: bool,
    instead: Option<&'a dyn Instead>,
    /// The view that is carried, if a picture of it stays in its old place, or [`NIL`].
    pictured: u32,
    work: Vec<Step>,
    sorted: Vec<u32>,
}

impl Scene {
    /// Paints a part of the window, given in device pixels. Call it for each part that [`Scene::frame`] asks for, after
    /// moving pixels as it says.
    ///
    /// Painting a part gives exactly the same pixels as painting everything, if it is a part that `frame` gave.
    pub fn paint(&mut self, painter: &mut dyn Painter, area: IRect) {
        self.paint_with(painter, area, None);
    }

    pub(crate) fn paint_with(
        &mut self,
        painter: &mut dyn Painter,
        area: IRect,
        instead: Option<&dyn Instead>,
    ) {
        let lifted = crate::input::lifted(self);
        let layers = self.layers_in_order().filter(|&ix| Some(ix) != lifted);
        let layers: Vec<u32> = layers.collect();
        let pictured = crate::input::pictured(self).unwrap_or(NIL);
        let clip = area
            .intersect(&painter.clip_bounds())
            .intersect(&self.window.pixels());
        self.glyphs.begin();
        if self.pictures.renumbered {
            self.pictures.renumbered = false;
            self.glyphs.forget_icons();
        }
        painter.save();
        painter.clip_rrect(&to_px(clip).into());
        if let Some(color) = self.backdrop {
            if color & 0xff != 0xff {
                // What was painted before must not shine through.
                let behind = if self.themes[0].dark {
                    0xff
                } else {
                    0xffff_ffff
                };
                painter.fill_rect(to_px(clip), Color::hex(behind));
            }
            painter.fill_rect(to_px(clip), Color::hex(color));
        }
        let geometry = Geometry {
            nodes: &self.nodes,
            old: &self.old,
            spaces: self.spaces.as_ref(),
            scale: self.window.scale,
            grid: self.grid,
            still: NIL,
        };
        let mut walk = Walk {
            painter,
            geometry,
            fonts: &mut self.fonts.borrow_mut(),
            glyphs: &mut self.glyphs,
            filler: Filler {
                pictures: &self.pictures,
                node: self.root,
                scale: self.window.scale,
                opacity: 1.0,
            },
            clip,
            turned: false,
            instead,
            pictured,
            work: Vec::new(),
            sorted: Vec::new(),
        };
        walk.tree(self.root);
        let window = self.window.pixels();
        for ix in layers {
            walk.layer(ix, window);
        }
        if let Some(ix) = lifted {
            walk.layer(ix, window);
        }
        edit::paint_handles(&self.edit, painter, clip);
        painter.restore();
    }
}

impl Walk<'_> {
    /// Paints a node that is placed from the corner of the window, and everything in it.
    fn tree(&mut self, ix: u32) {
        self.node(ix, Place::corner(self.geometry.grid));
        while let Some(step) = self.work.pop() {
            match step {
                Step::Children {
                    parent,
                    from,
                    to,
                    inner,
                } => {
                    let nodes = self.geometry.nodes;
                    let child = nodes.children(parent)[from as usize];
                    if from + 1 < to {
                        self.work.push(Step::Children {
                            parent,
                            from: from + 1,
                            to,
                            inner,
                        });
                    }
                    if !nodes[child].is_apart() || child == self.pictured {
                        self.child(child, inner);
                    }
                }
                Step::Sorted {
                    from,
                    to,
                    inner,
                    more,
                } => {
                    let child = self.sorted[from as usize];
                    if from + 1 < to {
                        self.work.push(Step::Sorted {
                            from: from + 1,
                            to,
                            inner,
                            more,
                        });
                    } else if !more {
                        self.sorted.truncate(from as usize);
                    }
                    self.child(child, inner);
                }
                Step::Ring { node, edges, place } => self.ring(node, edges, place),
                Step::End(end) => self.end(&end),
            }
        }
    }

    /// Paints a child where its parent has it, also one that is carried.
    fn child(&mut self, ix: u32, from: Place) {
        if ix == self.pictured {
            self.geometry.still = ix;
        }
        self.node(ix, from);
        self.geometry.still = NIL;
    }

    fn layer(&mut self, ix: u32, window: IRect) {
        if !self.geometry.is_shown(ix, When::Now) {
            return;
        }
        let nodes = self.geometry.nodes;
        let look = &nodes[ix].look;
        if !look.scrim.is_clear() && nodes[ix].layer().is_some_and(|l| l.modal) {
            let area = to_px(window);
            let own = nodes[ix].extra().map_or(1.0, |extra| extra.opacity);
            let before = self.filler.opacity;
            self.filler.node = ix;
            self.filler.opacity *= own.clamp(0.0, 1.0);
            self.filler
                .fill(self.painter, &look.scrim, &area.into(), &area);
            self.filler.opacity = before;
        }
        self.tree(ix);
    }

    /// Paints a node, except for its children, for which it leaves steps to do.
    fn node(&mut self, ix: u32, from: Place) {
        let geometry = self.geometry;
        let node = &geometry.nodes[ix];
        if !geometry.is_shown(ix, When::Now) || node.kind == NodeKind::Span {
            return;
        }
        self.filler.node = ix;
        let look: &Look = geometry.look(ix, When::Now);
        let pose = geometry.pose(ix, When::Now);
        let (place, edges) = geometry.step(from, node.rect(), pose.offset);
        let ink = grown(edges, node.over, geometry.scale);
        if !overlap(&ink, &self.clip) || pose.opacity <= 0.0 {
            return;
        }
        let mut end = End {
            node: ix,
            place,
            edges,
            clip: self.clip,
            opacity: self.filler.opacity,
            turned: self.turned,
            turn: false,
            clipped: false,
            group: false,
        };
        let mut bounds = to_px(ink);
        if let Some(turn) = geometry.turn(look, node.is_rtl(), &pose, edges) {
            let Some(back) = turn.invert() else { return };
            self.painter.save();
            self.painter.transform(&turn);
            self.clip = back.bounds(&to_px(self.clip)).outer().grow(1);
            // More than what it paints, but always the same, whatever part of the window is painted.
            bounds = back.bounds(&bounds);
            self.turned = true;
            end.turn = true;
        }
        let shape = geometry.shape(look, node.is_rtl(), edges);
        let folds = node.folds();
        if look.backdrop_blur > 0.0 {
            // While a view fades in, what is behind it gets blurred gradually too.
            let sigma = look.backdrop_blur * geometry.scale * pose.opacity;
            self.painter.backdrop_blur(&shape, sigma);
        }
        let blend = blend(look.blend);
        let alone = blend == mosaic_paint::Blend::Normal && look.blur <= 0.0;
        if alone && (pose.opacity == 1.0 || paints_once(node)) {
            self.filler.opacity *= pose.opacity;
        } else {
            self.painter.push_layer(&Layer {
                bounds,
                opacity: pose.opacity * self.filler.opacity,
                blend,
                blur: look.blur * geometry.scale,
            });
            // What is outside can be blurred into it.
            self.clip = self.clip.grow(blur_reach(look.blur * geometry.scale));
            self.filler.opacity = 1.0;
            end.group = true;
        }
        self.look(node, look, &shape, edges);
        let paints_outside = match &node.content {
            Content::Text(_) | Content::Canvas(_) => true,
            Content::Image(_) | Content::Icon(_) | Content::Input(_) => folds,
            _ => false,
        };
        if node.clips() && (paints_outside || !node.children.as_slice().is_empty()) {
            let [top, right, bottom, left] = geometry.borders(node);
            let inner = shape.inset(top, right, bottom, left);
            self.painter.save();
            self.painter.clip_rrect(&inner);
            let inside = geometry.inside(node, edges);
            self.clip = self.clip.intersect(&inside);
            end.clipped = true;
        }
        if node.room() != 1.0 {
            let (_, edges) = geometry.step(from, node.full_rect(), pose.offset);
            self.content(
                node,
                place,
                &geometry.shape(look, node.is_rtl(), edges),
                edges,
            );
        } else {
            self.content(node, place, &shape, edges);
        }
        self.children(ix, node, place, end);
    }

    /// Paints the box.
    fn look(&mut self, node: &Node, look: &Look, shape: &RRect, edges: IRect) {
        let filler = self.filler;
        if look.shadow.is_some() {
            filler.shadows(self.painter, look, shape, false);
        }
        // Next to an edge that is turned or scaled, a pixel of it would show something of what isn't inside.
        if !overlap(&edges, &self.clip) {
            return;
        }
        let widths = self.geometry.borders(node);
        if !look.background.is_clear() {
            let inner = behind_border(look, widths, shape, node.is_rtl());
            filler.fill(self.painter, &look.background, &inner, &to_px(edges));
        }
        if look.shadow.is_some() {
            let [top, right, bottom, left] = widths;
            let inner = shape.inset(top, right, bottom, left);
            filler.shadows(self.painter, look, &inner, true);
        }
        filler.border(self.painter, look, widths, shape, node.is_rtl());
    }

    /// Paints what only some kinds of nodes have.
    fn content(&mut self, node: &Node, place: Place, shape: &RRect, edges: IRect) {
        match &node.content {
            Content::Input(_) | Content::Image(_) | Content::Space(_)
                if !overlap(&edges, &self.clip) => {}
            Content::Text(text) => self.text(node, text, place),
            Content::Input(input) => edit::paint(self, node, input, place, edges),
            Content::Image(image) => self.image(node, *image, shape),
            Content::Icon(icon) => self.icon(node, icon, place),
            Content::Canvas(drawing) => {
                let (at, _) = self.content_box(node, place);
                let mut replay = Replay {
                    painter: &mut *self.painter,
                    db: self.fonts,
                    glyphs: self.glyphs,
                    filler: self.filler,
                    turned: self.turned,
                    letters: None,
                };
                replay.draw(drawing, at);
            }
            Content::Space(space) => {
                if let Some(picture) = space.picture() {
                    self.space(node, picture, shape);
                }
            }
            _ => {}
        }
    }

    /// Where the content of a node starts, and its box without padding and border.
    pub fn content_box(&self, node: &Node, place: Place) -> (Place, IRect) {
        let s = self.geometry.scale;
        let [top, right, bottom, mut left] = self.geometry.insets(node);
        let rect = node.full_rect();
        let (width, height) = (
            (rect.width - left - right).max(0.0),
            (rect.height - top - bottom).max(0.0),
        );
        left += rect.x - node.rect().x;
        (
            place.step(left * s, top * s),
            place.edges(left * s, top * s, (left + width) * s, (top + height) * s),
        )
    }

    fn text(&mut self, node: &Node, text: &TextNode, place: Place) {
        let nodes = self.geometry.nodes;
        let (at, inside) = self.content_box(node, place);
        let own = Ink {
            color: node.inherited.color,
            underline: text.underline,
            strikethrough: text.strikethrough,
        };
        let children = node.children.for_layout();
        let ink = |span: usize| {
            let mut spans =
                children
                    .iter()
                    .map(|&ix| &nodes[ix])
                    .filter_map(|n| match &n.content {
                        Content::Span(span) => Some((n, span)),
                        _ => None,
                    });
            match spans.nth(span) {
                Some((n, span)) => Ink {
                    color: n.inherited.color,
                    underline: own.underline || span.underline,
                    strikethrough: own.strikethrough || span.strikethrough,
                },
                None => own,
            }
        };
        let cut = (text.overflow == Overflow::Clip).then_some(inside);
        self.behind_spans(node, text, at, cut);
        if text.selected.0 < text.selected.1 {
            edit::paint_selected(self, node, text, at, cut);
        }
        self.block(&text.block, node, at, cut, ink);
    }

    /// Paints the backgrounds of spans, for each line by itself. They are as high as the letters of the font of the span, whatever the line is.
    fn behind_spans(&mut self, node: &Node, text: &TextNode, at: Place, cut: Option<IRect>) {
        let geometry = self.geometry;
        let look = |ix: &u32| geometry.look(*ix, When::Now);
        let spans = node.children.for_layout().iter();
        let spans = spans.filter(|&&ix| geometry.nodes[ix].kind == NodeKind::Span);
        let spans: Vec<u32> = spans.copied().collect();
        let is_plain = spans.iter().all(|ix| look(ix).background.is_clear());
        if is_plain {
            return;
        }
        let s = geometry.scale;
        let [_, right, _, left] = geometry.insets(node);
        let width = node.full_rect().width;
        text.block.settle(self.fonts, width - left - right);
        let limits = cut.unwrap_or_else(|| {
            let [left, top, right, bottom] = text.block.extent().map(|v| v * s);
            at.edges(left, top, right, bottom)
        });
        let paragraph = text.block.paragraph.borrow();
        for line in 0..paragraph.lines().len() {
            for (span, x, width, baseline) in paragraph.stretches(line) {
                let Some(ix) = spans.get(span) else {
                    continue;
                };
                let (inner, look) = (&geometry.nodes[*ix], look(ix));
                if look.background.is_clear() || width <= 0.0 {
                    continue;
                }
                let style = &inner.inherited.text;
                let font = self.fonts.find(style);
                let letters = self.fonts.font(font).metrics(style.size);
                let (top, bottom) = (baseline - letters.ascent, baseline + letters.descent);
                let edges = at.edges(x * s, top * s, (x + width) * s, bottom * s);
                let is_whole = edges.intersect(&limits) == edges;
                if !is_whole {
                    self.painter.save();
                    self.painter.clip_rrect(&to_px(limits).into());
                }
                let shape = geometry.shape(look, inner.is_rtl(), edges);
                let filler = self.filler;
                filler.fill(self.painter, &look.background, &shape, &to_px(edges));
                if !is_whole {
                    self.painter.restore();
                }
            }
        }
    }

    /// Paints a paragraph. `cut` is what cuts it, if something does.
    pub fn block(
        &mut self,
        block: &Block,
        node: &Node,
        at: Place,
        cut: Option<IRect>,
        ink: impl Fn(usize) -> Ink,
    ) {
        let s = self.geometry.scale;
        let [_, right, _, left] = self.geometry.insets(node);
        let width = node.full_rect().width;
        block.settle(self.fonts, width - left - right);
        let limits = cut.unwrap_or_else(|| {
            let [left, top, right, bottom] = block.extent().map(|v| v * s);
            at.edges(left, top, right, bottom)
        });
        let paragraph = block.paragraph.borrow();
        if let Some(instead) = self.instead {
            return instead.words(self, &paragraph, at, limits, &ink);
        }
        let mut text = TextPainter {
            painter: &mut *self.painter,
            db: self.fonts,
            glyphs: self.glyphs,
            scale: s,
            turned: self.turned,
            opacity: self.filler.opacity,
        };
        text.paragraph(&paragraph, at, limits, block.margin, |run| ink(run.span));
    }

    fn image(&mut self, node: &Node, image: ImageNode, shape: &RRect) {
        let pictures = self.filler.pictures;
        let Some((_, picture)) = pictures.shown(self.filler.node, image.source) else {
            return;
        };
        let [top, right, bottom, left] = self.geometry.insets(node);
        let s = self.geometry.scale;
        // Rounded corners cut the picture too.
        let inner = if [top, right, bottom, left] == [0.0; 4] {
            *shape
        } else {
            let [t, r, b, l] = [top, right, bottom, left].map(|v| (v * s).round());
            shape.inset(t, r, b, l)
        };
        if !inner.rect.is_empty() {
            let area = inner.rect;
            let at = node.picture_at();
            self.filler
                .picture(self.painter, picture, &inner, &area, image.fit, at);
        }
    }

    /// The picture of a scene in space covers the box inside of the border.
    fn space(&mut self, node: &Node, picture: &Picture, shape: &RRect) {
        let [top, right, bottom, left] = self.geometry.borders(node);
        let inner = shape.inset(top, right, bottom, left);
        let mut area = inner.rect;
        // Where a view begins at a part of a pixel, its box can have one more or one less than the picture. That stays
        // sharp then.
        let (width, height) = (
            area.left + picture.size.width,
            area.top + picture.size.height,
        );
        if (area.right - width).abs() <= 1.0 && (area.bottom - height).abs() <= 1.0 {
            (area.right, area.bottom) = (width, height);
        }
        self.filler
            .picture(self.painter, picture, &inner, &area, Fit::Fill, (0.5, 0.5));
    }

    fn icon(&mut self, node: &Node, icon: &IconNode, place: Place) {
        let (_, inside) = self.content_box(node, place);
        let side = inside.width().min(inside.height()) as u32;
        let own = icon.icon.size;
        let color = self.filler.color(node.inherited.color);
        if side == 0 || own <= 0.0 || color.a == 0 {
            return;
        }
        let scale = side as f32 / own;
        let lines = icon.lines * scale;
        let rule = icon.icon.fill_rule;
        let x = inside.left + (inside.width() as i32 - side as i32) / 2;
        let y = inside.top + (inside.height() as i32 - side as i32) / 2;
        if let Some(instead) = self.instead {
            let square = IRect::new(x, y, side as i32, side as i32);
            return instead.icon(self, square, node.inherited.color);
        }
        if self.turned || side > 256 {
            self.painter.save();
            self.painter
                .transform(&Affine::translate(x as f32, y as f32));
            paint_icon(self.painter, &icon.path, scale, lines, rule, color);
            self.painter.restore();
            return;
        }
        let number = self
            .glyphs
            .icon(icon.number, &icon.path, scale, side, lines, rule);
        if let Drawn::Mask(mask) = self.glyphs.get(number) {
            self.painter
                .glyphs(&[PlacedGlyph { mask, x, y }], &color.into());
        }
    }

    /// Leaves steps for the children and for what comes after them.
    fn children(&mut self, ix: u32, node: &Node, place: Place, end: End) {
        let list = node.children.as_slice();
        let is_scroll = node.kind == NodeKind::Scroll;
        let inside = !list.is_empty() && node.kind != NodeKind::Text;
        let busy = end.turn
            || end.clipped
            || end.group
            || end.opacity != self.filler.opacity
            || is_scroll
            || self.geometry.has_rings(node);
        if busy {
            self.work.push(Step::End(end));
        }
        if !inside || self.clip.is_empty() {
            return;
        }
        let inner = self.geometry.inner(ix, place, When::Now);
        if node.kind == NodeKind::SceneView {
            if let Some((thing, edges)) = crate::space::ring(node, place, self.geometry.scale) {
                self.ring_of_thing(thing, edges);
            }
            let from = self.sorted.len();
            self.sorted
                .extend(crate::space::flat_in(self.geometry.nodes, node));
            let to = self.sorted.len();
            if from < to {
                self.work.push(Step::Sorted {
                    from: from as u32,
                    to: to as u32,
                    inner,
                    more: false,
                });
            }
            return;
        }
        if node.has(Flags::HAS_Z) {
            let from = self.sorted.len();
            let (nodes, pictured) = (self.geometry.nodes, self.pictured);
            self.sorted
                .extend((list.iter()).filter(|&&ix| !nodes[ix].is_apart() || ix == pictured));
            nodes.sort_by_z(&mut self.sorted[from..]);
            let to = self.sorted.len();
            if from < to {
                self.work.push(Step::Sorted {
                    from: from as u32,
                    to: to as u32,
                    inner,
                    more: false,
                });
            }
            return;
        }
        let (from, to) = self.geometry.visible(node, inner, &self.clip);
        if from < to {
            self.work.push(Step::Children {
                parent: ix,
                from,
                to,
                inner,
            });
        }
    }

    /// What comes after the children of a node.
    fn end(&mut self, end: &End) {
        let node = &self.geometry.nodes[end.node];
        if node.kind == NodeKind::Scroll {
            input::paint_over(self, node, end.edges);
        }
        if end.clipped {
            self.painter.restore();
        }
        if end.group {
            self.painter.pop_layer();
        }
        if end.turn {
            self.painter.restore();
        }
        self.clip = end.clip;
        self.turned = end.turned;
        self.filler.opacity = end.opacity;
        if self.geometry.has_rings(node) {
            self.ring_after_siblings(end);
        }
    }

    /// Leaves a step for the focus ring of a node after those for its siblings, except for siblings with a higher `z`.
    fn ring_after_siblings(&mut self, end: &End) {
        let nodes = self.geometry.nodes;
        let &End {
            node, edges, place, ..
        } = end;
        let around = nodes.parent(node);
        let ring = Step::Ring { node, edges, place };
        match self.work.pop() {
            Some(step @ Step::Children { parent, .. }) if around == Some(parent) => {
                self.work.extend([ring, step]);
            }
            Some(Step::Sorted {
                from,
                to,
                inner,
                more,
            }) if around == nodes.parent(self.sorted[from as usize]) => {
                let z = nodes[node].look.z;
                let rest = &self.sorted[from as usize..to as usize];
                let above = from + rest.partition_point(|&ix| nodes[ix].look.z <= z) as u32;
                let mut push = |from: u32, to: u32, more: bool| {
                    if from < to {
                        self.work.push(Step::Sorted {
                            from,
                            to,
                            inner,
                            more,
                        });
                    }
                };
                push(above, to, more);
                push(from, above, more || above < to);
                let under = usize::from(from < above);
                self.work.insert(self.work.len() - under, ring);
            }
            // It is the last one.
            step => {
                self.work.extend(step);
                self.ring(node, edges, place);
            }
        }
    }

    /// Paints the ring around the picture of a thing in space.
    fn ring_of_thing(&mut self, thing: crate::NodeId, edges: IRect) {
        let Some(ix) = self.geometry.nodes.find(thing) else {
            return;
        };
        let s = self.geometry.scale;
        let (width, gap) = (thickness(RING.0 * s), (RING.1 * s).round());
        let border = Border {
            widths: [width; 4],
            style: LineStyle::Solid,
        };
        let color = self.geometry.nodes[ix].inherited.focus_ring;
        let color = self.filler.color(color);
        let shape = RRect::from(to_px(edges)).spread(width + gap);
        self.painter.border(&shape, &border, &color.into());
    }

    /// Paints the focus ring of a node, from around it, and those of the spans in it.
    fn ring(&mut self, ix: u32, edges: IRect, place: Place) {
        let node = &self.geometry.nodes[ix];
        let pose = self.geometry.pose(ix, When::Now);
        let turn = self.geometry.turn(&node.look, node.is_rtl(), &pose, edges);
        if let Some(turn) = &turn {
            self.painter.save();
            self.painter.transform(turn);
        }
        let s = self.geometry.scale;
        let (width, gap) = (thickness(RING.0 * s), (RING.1 * s).round());
        let border = Border {
            widths: [width; 4],
            style: LineStyle::Solid,
        };
        let opacity = self.filler.opacity;
        self.filler.opacity *= pose.opacity;
        if node.has_ring() {
            let shape = self.geometry.shape(&node.look, node.is_rtl(), edges);
            let color = self.filler.color(node.inherited.focus_ring);
            self.painter
                .border(&shape.spread(width + gap), &border, &color.into());
        }
        for span in self.geometry.ringed_spans(node) {
            let (at, _) = self.content_box(node, place);
            let color = self.geometry.nodes[span].inherited.focus_ring;
            let color = self.filler.color(color);
            for line in self.geometry.span_lines(span, at, self.fonts) {
                let shape = RRect::from(to_px(line));
                self.painter
                    .border(&shape.spread(width + gap), &border, &color.into());
            }
        }
        self.filler.opacity = opacity;
        if turn.is_some() {
            self.painter.restore();
        }
    }
}

/// Whether a node paints at most one thing that doesn't overlap itself, so that its opacity can be that of the paint.
fn paints_once(node: &Node) -> bool {
    let look = &node.look;
    let b = &node.layout.border;
    let border = look.has_border([b.top, b.end, b.bottom, b.start]);
    let content = match &node.content {
        Content::None | Content::Span(_) | Content::Lazy(_) => 0,
        Content::Image(_) | Content::Icon(_) | Content::Space(_) => 1,
        Content::Canvas(drawing) if drawing.is_only_pixels() => 1,
        Content::Text(text)
            if text.underline || text.strikethrough || text.selected.0 < text.selected.1 =>
        {
            2
        }
        Content::Text(_) if node.children.as_slice().is_empty() => 1,
        _ => 2,
    };
    // Those of texts are parts of the text, and those of scenes in space are in the picture.
    let children = match node.kind {
        NodeKind::SceneView => node.has_more_than_picture(),
        NodeKind::Text => false,
        _ => !node.children.as_slice().is_empty(),
    };
    let background = match &look.background {
        crate::Fill::Color(c) => u32::from(c & 0xff != 0),
        crate::Fill::Paint(paint) => match &**paint {
            crate::Paint::Layers(_) => 2,
            _ => 1,
        },
    };
    let ring = node.has_ring();
    let shadow = look.shadow.as_ref().map_or(0, |layers| layers.len() as u32);
    !children && content + background + u32::from(border) + u32::from(ring) + shadow <= 1
}

fn blend(blend: Blend) -> mosaic_paint::Blend {
    mosaic_paint::Blend::ALL
        .get(blend as usize)
        .copied()
        .unwrap_or_default()
}
