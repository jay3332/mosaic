//! The tree as layout sees it.

use std::cell::RefCell;

use mosaic_abi::NodeKind;
use mosaic_layout::{Children, LayoutStyle, Lines, NodeCache, Size as LayoutSize, Tree, Widths};
use mosaic_text::FontDb;

use crate::host::{Arrange, ArrangeCx};
use crate::node::{Content, Flags, Nodes};
use crate::picture::Pictures;
use crate::{Host, Point, Size};

/// Lets layout read nodes, measure text and run the program's layouts.
pub(crate) struct View<'a> {
    pub nodes: &'a Nodes,
    pub fonts: &'a RefCell<FontDb>,
    pub pictures: &'a Pictures,
    /// Not there when only finished boxes are looked at.
    pub host: Option<RefCell<&'a mut dyn Host>>,
    /// The nodes whose layouts were run.
    pub ran: Option<&'a RefCell<Vec<u32>>>,
}

impl Tree for View<'_> {
    type Id = u32;

    fn kind(&self, id: u32) -> NodeKind {
        self.nodes[id].kind
    }

    fn style(&self, id: u32) -> &LayoutStyle {
        &self.nodes[id].layout
    }

    fn parent(&self, id: u32) -> Option<u32> {
        self.nodes.parent(id)
    }

    fn children(&self, id: u32) -> &[u32] {
        self.nodes[id].children.for_layout()
    }

    fn cache(&self, id: u32) -> &NodeCache {
        &self.nodes[id].cache
    }

    fn is_rtl(&self, id: u32, _window: bool) -> bool {
        self.nodes[id].is_rtl()
    }

    fn room(&self, id: u32) -> f32 {
        self.nodes[id].extra().map_or(1.0, |extra| extra.room)
    }

    fn apart(&self, id: u32) -> Option<f32> {
        self.nodes[id].apart()
    }

    fn one_line(&self, id: u32) -> Option<f32> {
        match &self.nodes[id].content {
            Content::Input(input) if input.multiline => {
                Some(input.block.line_height(&self.fonts.borrow()))
            }
            _ => None,
        }
    }

    fn uses_width(&self, id: u32) -> bool {
        self.nodes[id].is_watched(|watcher| watcher.width)
    }

    fn uses_height(&self, id: u32) -> bool {
        self.nodes[id].is_watched(|watcher| watcher.height)
    }

    fn content_widths(&self, id: u32) -> Widths {
        match &self.nodes[id].content {
            Content::Text(text) => text.block.widths(&mut self.fonts.borrow_mut()),
            _ => Widths::default(),
        }
    }

    fn content_lines(&self, id: u32, width: f32) -> Lines {
        let block = match &self.nodes[id].content {
            Content::Text(text) => &text.block,
            Content::Input(input) => &input.block,
            _ => {
                return Lines {
                    height: 0.0,
                    baseline: None,
                };
            }
        };
        block.lines(&mut self.fonts.borrow_mut(), width)
    }

    fn picture_size(&self, id: u32) -> LayoutSize {
        match &self.nodes[id].content {
            Content::Image(image) => self.pictures.shown_size(id, image.source).into(),
            // As high as a line of the text around it, and as wide.
            Content::Icon(_) => {
                let line = self.nodes[id].inherited.text.line;
                let side = self.fonts.borrow().as_cells().map_or(line, |c| c.height);
                let side = if side.is_finite() { side } else { 0.0 };
                LayoutSize::new(side.clamp(0.0, 1e6), side.clamp(0.0, 1e6))
            }
            _ => LayoutSize::default(),
        }
    }

    fn arrange(
        &self,
        id: u32,
        children: &mut Children<'_, Self>,
        limits: LayoutSize,
    ) -> LayoutSize {
        if self.nodes[id].has(Flags::LEAVING) {
            return self.stay(id, children);
        }
        // It can't be in use: a layout inside this one gets the host from the program, in a view of its own.
        let Some(mut host) = self.host.as_ref().and_then(|h| h.try_borrow_mut().ok()) else {
            return LayoutSize::default();
        };
        if let Some(ran) = self.ran {
            ran.borrow_mut().push(id);
        }
        let mut arrange = Arranged {
            view: self,
            children,
        };
        let mut cx = ArrangeCx {
            children: &mut arrange,
        };
        host.arrange(&mut cx, self.nodes.id(id), limits.into())
            .into()
    }
}

impl View<'_> {
    /// Places the children of a `layout` that the program has removed already, and so can't run anymore: where they were
    /// in the last frame.
    fn stay(&self, id: u32, children: &mut Children<'_, Self>) -> LayoutSize {
        let node = &self.nodes[id];
        let (border, pad) = (&node.layout.border, &node.layout.pad);
        let [top, bottom, start, end] = [
            (border.top, pad.top),
            (border.bottom, pad.bottom),
            (border.start, pad.start),
            (border.end, pad.end),
        ]
        .map(|(border, pad)| border.max(0.0) + pad.max(0.0));
        let placed = node.children.for_layout().iter();
        let placed = placed.filter(|&&child| !self.nodes[child].is_layer());
        for (at, &child) in placed.enumerate() {
            let was = self.nodes[child].shown;
            if self.nodes[child].has(Flags::FRESH) || !self.nodes[child].was_placed() {
                continue;
            }
            let x = match node.is_rtl() {
                true => node.shown.width - was.x - was.width,
                false => was.x,
            };
            let natural = children.measure(at, Some(was.width)).height;
            let height = (natural != was.height).then_some(was.height);
            children.place(at, x - start, was.y - top, Some(was.width), height);
        }
        let size = node.cache.full_size();
        LayoutSize::new(size.width - start - end, size.height - top - bottom)
    }
}

/// The children of a `Custom` node while the program places them.
struct Arranged<'a, 'c, 'v> {
    view: &'a View<'v>,
    children: &'a mut Children<'c, View<'v>>,
}

impl Arranged<'_, '_, '_> {
    /// Runs `f` with the children, so that layouts inside them can call the program through `host`.
    fn with<R>(
        &mut self,
        host: &mut dyn Host,
        f: impl FnOnce(&mut Children<'_, View<'_>>) -> R,
    ) -> R {
        let view = View {
            nodes: self.view.nodes,
            fonts: self.view.fonts,
            pictures: self.view.pictures,
            host: Some(RefCell::new(host)),
            ran: self.view.ran,
        };
        f(&mut self.children.through(&view))
    }
}

impl Arrange for Arranged<'_, '_, '_> {
    fn len(&self) -> usize {
        self.children.len()
    }

    fn natural_width(&self, child: usize) -> f32 {
        self.children.natural_width(child)
    }

    fn measure(&mut self, host: &mut dyn Host, child: usize, width: Option<f32>) -> Size {
        self.with(host, |children| children.measure(child, width).into())
    }

    fn place(
        &mut self,
        host: &mut dyn Host,
        child: usize,
        at: Point,
        width: Option<f32>,
        height: Option<f32>,
    ) -> Size {
        self.with(host, |children| {
            children.place(child, at.x, at.y, width, height).into()
        })
    }
}
