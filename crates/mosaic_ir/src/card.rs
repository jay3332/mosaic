//! What in a program is so much work for a processor that the renderer for graphics cards is worth its place.
//!
//! Texts, boxes and pictures aren't: a program that shows nothing else is painted fast enough without a card, and stays small.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::Span;

use crate::visit::read::{self, Visitor};
use crate::{Attr, BlockId, Const, ExprKind, Node, Program, first_scene};

/// Something that a card is worth having for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CardUse {
    /// A drawing with `pixel`, which computes each of its colors.
    Pixel,
    /// `backdrop_blur`, which paints what is behind a view and blurs it.
    BackdropBlur,
    /// `Scene3D`.
    Scene,
}

impl CardUse {
    /// The first of them in a program, and where it is. After [`crate::mono`], which leaves only what the program can reach on its target.
    pub fn find(program: &Program) -> Option<(Self, Span)> {
        let mut drawings = program.comps.iter().filter(|comp| comp.pixel.is_some());
        if let Some(drawing) = drawings.next() {
            return Some((Self::Pixel, drawing.span));
        }
        let mut shown = Shown::default();
        read::walk_program(&mut shown, program);
        let blur = shown.blur.map(|span| (Self::BackdropBlur, span));
        blur.or_else(|| {
            // Where the program calls it, if there is still such a place.
            let scene = shown.scene?;
            Some((Self::Scene, first_scene(program).unwrap_or(scene)))
        })
    }

    /// As it is written in a program.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pixel => "pixel",
            Self::BackdropBlur => "backdrop_blur",
            Self::Scene => "Scene3D",
        }
    }
}

#[derive(Default)]
struct Shown {
    blur: Option<Span>,
    scene: Option<Span>,
}

impl Visitor for Shown {
    fn node(&mut self, block: BlockId, node: &Node) {
        if node.kind == NodeKind::SceneView {
            self.scene.get_or_insert(node.span);
        }
        read::walk_node(self, block, node);
    }

    fn attr(&mut self, attr: &Attr) {
        let value = &attr.value.expr;
        let is_none = matches!(value.kind, ExprKind::Const(Const::Float(size)) if size <= 0.0);
        if attr.prop == PropId::BackdropBlur && !is_none {
            self.blur.get_or_insert(value.span);
        }
        // Views can stand in values, such as the content of a dialog.
        self.code(&attr.value);
    }
}
