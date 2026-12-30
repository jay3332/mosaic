//! Layers: content above everything else, next to the view it is written in or somewhere in the window.

use mosaic_abi::{Anchor, PropId};
use mosaic_layout::{Point as LayoutPoint, Rect, Size as LayoutSize, place_layer};
use mosaic_paint::Rect as PxRect;

use crate::geometry::When;
use crate::look::{case, yes};
use crate::node::{Content, Flags};
use crate::sheet::Group;
use crate::{Point, Scene, Size, access, edit, input, motion};

/// What a `Layer` node has.
#[derive(Debug)]
pub(crate) struct LayerNode {
    pub anchor: Anchor,
    pub modal: bool,
    pub hover_only: bool,
    /// Shown. Only layers with `hover_only` can exist without that.
    pub open: bool,
    /// Its top left corner in the window, in px.
    pub at: Point,
    /// On the other side of its anchor than it asked for.
    pub flipped: bool,
    pub limits: Limits,
    /// Where the pointer was when it appeared.
    pointer: Point,
}

impl LayerNode {
    /// Whether it is placed next to the view that it is attached to, and not somewhere in the window.
    pub fn is_beside_parent(&self) -> bool {
        use Anchor::*;
        matches!(
            self.anchor,
            Below | BelowEnd | BelowCenter | Above | AboveCenter | After | Before | Caret
        )
    }

    /// Whether its anchor is the window, and neither a view nor the pointer.
    pub fn is_in_window(&self) -> bool {
        !self.is_beside_parent() && self.anchor != Anchor::Pointer
    }
}

/// The sizes that a layer's own depend on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Limits {
    /// What percentages are of.
    pub anchor: Size,
    /// The largest size it may have.
    pub room: Size,
}

impl Limits {
    /// Before anything is known, which is different from everything that is found out.
    const NONE: Self = Self {
        anchor: Size {
            width: 0.0,
            height: 0.0,
        },
        room: Size {
            width: f32::INFINITY,
            height: f32::INFINITY,
        },
    };

    fn of(anchor: Anchor, window: Size, parent: Size, gap: f32) -> Self {
        // How many gaps to the edges of the window have to stay free.
        let (x, y) = match anchor {
            Anchor::Window => (2.0, 2.0),
            Anchor::WindowTop | Anchor::WindowBottom => (0.0, 1.0),
            Anchor::WindowStart | Anchor::WindowEnd => (1.0, 0.0),
            Anchor::WindowTopEnd
            | Anchor::WindowBottomEnd
            | Anchor::WindowTopStart
            | Anchor::WindowBottomStart => (1.0, 1.0),
            _ => (0.0, 0.0),
        };
        let gap = gap.max(0.0);
        let room = Size::new(
            (window.width - x * gap).max(0.0),
            (window.height - y * gap).max(0.0),
        );
        let in_window = x + y > 0.0 || anchor == Anchor::Pointer;
        Self {
            anchor: if in_window { room } else { parent },
            room,
        }
    }
}

impl Scene {
    pub(crate) fn update_layer_style(&mut self, ix: u32) {
        let (mut anchor, mut modal, mut hover_only) = (Anchor::Window, false, false);
        self.each_value(ix, Group::Content, |prop, value| match prop {
            PropId::Anchor => anchor = case(value, Anchor::from_u8, Anchor::Window),
            PropId::Modal => modal = yes(value),
            PropId::HoverOnly => hover_only = yes(value),
            _ => {}
        });
        // It can't be hit, so it can't block anything either.
        modal &= !hover_only;
        let pointer = self.input.pointer;
        let node = &mut self.nodes[ix];
        let has_scrim = !node.look.scrim.is_clear();
        match &mut node.content {
            Content::Layer(layer) => {
                let changed = layer.modal != modal;
                layer.anchor = anchor;
                layer.modal = modal;
                layer.hover_only = hover_only;
                if changed {
                    access::changed(self, ix);
                    // Other things may be under the pointer now, too.
                    self.mark_paint(ix, Flags::REPAINT);
                    if has_scrim {
                        self.damage.all();
                    }
                }
            }
            _ => {
                node.content = Content::Layer(Box::new(LayerNode {
                    anchor,
                    modal,
                    hover_only,
                    open: false,
                    at: Point::default(),
                    flipped: false,
                    limits: Limits::NONE,
                    pointer,
                }));
            }
        }
        self.layers_stale = true;
    }

    /// Puts layers where they belong. Everything else is where it belongs already, unless their sizes depend on where
    /// that is: then those have to be computed again.
    pub(crate) fn place_layers(&mut self) {
        self.layers_stale = false;
        for at in 0..self.layers.len() {
            let ix = self.layers[at];
            let node = &self.nodes[ix];
            if !node.has(Flags::ATTACHED) {
                continue;
            }
            let parent = self.nodes.parent(ix).unwrap_or(self.root);
            // Layers around this one come before it, so they are open or not already.
            let open =
                input::layer_is_open(self, ix) && self.geometry().is_there(parent, When::Now);
            let open = motion::layer_stays_open(self, ix, open);
            let node = &self.nodes[ix];
            let Some(layer) = node.layer() else { continue };
            if !open && !layer.open {
                continue;
            }
            let Some((to, flipped, limits)) = self.layer_place(ix) else {
                continue;
            };
            if to != layer.at || open != layer.open || flipped != layer.flipped {
                self.remember(ix);
                if let Some(layer) = self.nodes[ix].layer_mut() {
                    layer.at = to;
                    layer.open = open;
                    layer.flipped = flipped;
                }
                self.mark_paint(ix, Flags::MOVED);
            }
            let beside = self.nodes[ix].layout.beside;
            if let Some(layer) = self.nodes[ix].layer_mut()
                && (layer.limits != limits || layer.is_in_window() == beside)
            {
                layer.limits = limits;
                self.adjust_layout(ix);
            }
        }
    }

    /// Where a layer belongs as everything else is placed now, whether that is on the other side of its anchor, and what
    /// its size depends on.
    pub(crate) fn layer_place(&self, ix: u32) -> Option<(Point, bool, Limits)> {
        let window = self.window;
        let [top, right, bottom, left] = window.insets;
        let safe = Size::new(
            (window.size.width - left - right).max(0.0),
            (window.size.height - top - bottom).max(0.0),
        );
        let parent = self.nodes.parent(ix).unwrap_or(self.root);
        let node = &self.nodes[ix];
        let layer = node.layer()?;
        let around = self.geometry().window_rect(parent, When::Now);
        let limits = Limits::of(layer.anchor, safe, around.size().into(), node.layout.gap);
        let around = self.caret_for(ix).map_or(around, |line| Rect {
            x: line.left,
            y: line.top,
            width: line.width(),
            height: line.height(),
        });
        let placed = place_layer(
            layer.anchor,
            node.rect().size(),
            Rect {
                x: around.x - left,
                y: around.y - top,
                ..around
            },
            LayoutPoint::new(layer.pointer.x - left, layer.pointer.y - top),
            LayoutSize::new(safe.width, safe.height),
            node.layout.gap,
            self.nodes[parent].is_rtl(),
        );
        let to = Point::new(placed.at.x + left, placed.at.y + top);
        Some((to, placed.flipped, limits))
    }

    /// The text field with the focus in the view that a layer is written in, if the layer stands at its caret.
    pub(crate) fn field_of_layer(&self, ix: u32) -> Option<u32> {
        let layer = self.nodes[ix].layer()?;
        let parent = self.nodes.parent(ix)?;
        let field = self.text_input()?;
        (layer.anchor == Anchor::Caret && self.contains(parent, field)).then_some(field)
    }

    /// The line of the caret that a layer stands at, in the window.
    fn caret_for(&self, ix: u32) -> Option<PxRect> {
        let field = self.field_of_layer(ix)?;
        let line = edit::caret_line(self, field)?;
        let line = PxRect::new(line.x, line.y, line.width, line.height);
        Some(self.geometry().window_of(field, When::Now).bounds(&line))
    }

    /// Whether a layer may have to move with the caret.
    pub(crate) fn has_layer_at_caret(&self) -> bool {
        let mut layers = self.layers.iter();
        layers.any(|&ix| {
            let layer = self.nodes[ix].layer();
            layer.is_some_and(|layer| layer.anchor == Anchor::Caret)
        })
    }

    /// Layers in the order they are painted in: by `z`, and equal ones in the order in which they came into the tree. One
    /// that is inside another always comes after that.
    pub(crate) fn layers_in_order(&self) -> impl DoubleEndedIterator<Item = u32> + '_ {
        let there = |ix: &u32| self.nodes[*ix].has(Flags::ATTACHED);
        self.layers.iter().copied().filter(there)
    }

    /// The nearest layer around a node, or the node itself.
    pub(crate) fn layer_of(&self, ix: u32) -> Option<u32> {
        let mut at = ix;
        while !self.nodes[at].is_layer() {
            at = self.nodes.parent(at)?;
        }
        Some(at)
    }
}
