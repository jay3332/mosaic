//! Controls that are called something else than what is written on them. Who speaks to the computer says what they read, and nothing happens.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{
    Attr, BlockId, CellId, CellKind, Code, CompUse, Component, Const, Expr, ExprKind, Node,
    Pattern, Program, View,
};

use super::silent::{given, takes_texts};
use super::{Look, has_any};
use crate::comps::rules::walk::blocks_of;

/// More characters than this in a control are what it shows, such as all of a card, and not what people call it.
const LONGEST: usize = 60;

/// So many components and values are followed into each other, and so many views looked at.
pub(super) const DEEPEST: u32 = 16;
const MOST: u32 = 500;

/// A text that is always the same, and where it is written.
type Written = (String, Span);

/// A component, with what a call gives it.
#[derive(Clone, Copy)]
pub(super) struct Scope<'s> {
    pub comp: &'s Component,
    pub call: Option<(&'s CompUse, &'s Scope<'s>)>,
    pub depth: u32,
}

/// Collects the texts that can be read in a control. `None` stands for one that only the running program knows.
struct Read<'p> {
    program: &'p Program,
    texts: Vec<Written>,
    /// The next view is the control itself. Others in it have names of their own.
    is_outermost: bool,
    left: u32,
}

impl Look<'_> {
    pub(super) fn other_name(&mut self, node: &Node) {
        if node.kind == NodeKind::TextInput
            || !takes_texts(node)
            || self
                .facts
                .is_given(self.of, node, &[PropId::Label, PropId::Role])
        {
            return;
        }
        if has_any(&[], &node.rules, &[PropId::Label, PropId::Role]) {
            return;
        }
        let Some(label) = given(&node.attrs, PropId::Label) else {
            return;
        };
        let mut read = self.read();
        read.is_outermost = false;
        let scope = self.scope();
        if read.node(&scope, node).is_some() {
            let texts = read.texts;
            self.compare(label, &texts);
        }
    }

    pub(super) fn other_name_of(&mut self, usage: &CompUse) {
        if has_any(&[], &usage.outer_rules, &[PropId::Label, PropId::Role])
            || usage.outer.iter().any(|attr| attr.prop == PropId::Role)
            || !is_called_by_texts(self.program, usage)
        {
            return;
        }
        let Some(label) = given(&usage.outer, PropId::Label) else {
            return;
        };
        let mut read = self.read();
        let scope = self.scope();
        if read.call(&scope, usage).is_some() {
            let texts = read.texts;
            self.compare(label, &texts);
        }
    }

    fn read(&self) -> Read<'_> {
        Read {
            program: self.program,
            texts: Vec::new(),
            is_outermost: true,
            left: MOST,
        }
    }

    fn scope(&self) -> Scope<'_> {
        Scope {
            comp: &self.program.comps[self.of],
            call: None,
            depth: 0,
        }
    }

    /// Says that none of the texts is in the label.
    fn compare(&mut self, label: &Attr, texts: &[Written]) {
        let scope = self.scope();
        let Some(names) = self.read().values(&scope, &label.value.expr) else {
            return;
        };
        let has_words = |text: &str| text.chars().filter(|c| c.is_alphabetic()).count() >= 2;
        let read: Vec<&Written> = texts.iter().filter(|(text, _)| has_words(text)).collect();
        let length: usize = read.iter().map(|(text, _)| text.chars().count()).sum();
        let is_other = |(name, _): &Written| {
            let name = plain(name);
            !name.is_empty() && !read.iter().any(|(text, _)| name.contains(&plain(text)))
        };
        let (Some((name, _)), Some((text, at))) = (names.first(), read.first()) else {
            return;
        };
        if length > LONGEST || !names.iter().all(is_other) {
            return;
        }
        let message = format!(
            "this is called “{name}”, and “{text}” is written on it: who says what they read to the computer can't use it"
        );
        let found = Diagnostic::warning("access.other_name", label.value.expr.span, message)
            .label(*at, "this is what people read")
            .note("leave out `label`, or begin it with the words that can be read");
        self.found.push(found);
    }
}

/// Whether the outermost view of a component would be called by the texts in it, if there was no label.
fn is_called_by_texts(program: &Program, usage: &CompUse) -> bool {
    let mut comp = usage.comp;
    for _ in 0..DEEPEST {
        let root = program.comps[comp].blocks.iter().next();
        match root.map(|block| &block.views[..]) {
            Some([View::Node(node)]) => {
                return node.kind != NodeKind::TextInput && takes_texts(node);
            }
            Some([View::Comp(inner)]) => comp = inner.comp,
            _ => return false,
        }
    }
    false
}

/// A text for comparing: only its letters and digits, with one space between words.
fn plain(text: &str) -> String {
    let lower = text.to_lowercase();
    let words = lower.split(|c: char| !c.is_alphanumeric());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

/// Whether nobody sees or hears a view.
pub(super) fn is_hidden(attrs: &[Attr]) -> bool {
    attrs.iter().any(|attr| {
        attr.prop == PropId::Hidden
            && matches!(attr.value.expr.kind, ExprKind::Const(Const::Bool(true)))
    })
}

impl Read<'_> {
    fn views(&mut self, scope: &Scope<'_>, views: &[View]) -> Option<()> {
        views.iter().try_for_each(|view| self.view(scope, view))
    }

    fn block(&mut self, scope: &Scope<'_>, block: BlockId) -> Option<()> {
        self.views(scope, &scope.comp.blocks[block].views)
    }

    fn view(&mut self, scope: &Scope<'_>, view: &View) -> Option<()> {
        self.left = self.left.checked_sub(1)?;
        match view {
            View::Node(node) if is_hidden(&node.attrs) => Some(()),
            View::Node(node) => {
                let is_outermost = std::mem::take(&mut self.is_outermost);
                if !is_outermost && takes_texts(node) {
                    return Some(());
                }
                self.node(scope, node)
            }
            View::Comp(usage) if is_hidden(&usage.outer) => Some(()),
            View::Comp(usage) => {
                if !self.is_outermost && is_called_by_texts(self.program, usage) {
                    return Some(());
                }
                self.call(scope, usage)
            }
            View::Slot { value, .. } => self.shown(scope, &value.expr),
            // Whatever can be there may be what the label says.
            _ => {
                let mut blocks = Vec::new();
                blocks_of(view, &mut |block, _| blocks.push(block));
                let mut blocks = blocks.into_iter();
                blocks.try_for_each(|block| self.block(scope, block))
            }
        }
    }

    fn node(&mut self, scope: &Scope<'_>, node: &Node) -> Option<()> {
        match node.kind {
            // A menu or a tooltip is something else.
            NodeKind::Layer | NodeKind::Icon | NodeKind::Image => return Some(()),
            NodeKind::TextInput => return None,
            _ => {}
        }
        if has_any(&[], &node.rules, &[PropId::Text]) {
            return None;
        }
        if let Some(text) = node.attrs.iter().find(|attr| attr.prop == PropId::Text) {
            let found = self.values(scope, &text.value.expr)?;
            self.texts.extend(found);
        }
        self.views(scope, &node.children)
    }

    /// What can be read in a component.
    fn call(&mut self, scope: &Scope<'_>, usage: &CompUse) -> Option<()> {
        let comp = &self.program.comps[usage.comp];
        let inside = Scope {
            comp,
            call: Some((usage, scope)),
            depth: scope.depth + 1,
        };
        if inside.depth > DEEPEST {
            return None;
        }
        if !comp.blocks.is_empty() {
            return self.block(&inside, BlockId(0));
        }
        // A layout or a drawing shows what it is given.
        let mut props = usage.props.iter();
        props.try_for_each(|(cell, value)| {
            let is_view = matches!(
                self.program.types.get(comp.cells[*cell].ty),
                mosaic_ir::Ty::View
            );
            if is_view {
                self.shown(scope, &value.expr)
            } else {
                Some(())
            }
        })
    }

    /// What a value of the type `View` shows.
    fn shown(&mut self, scope: &Scope<'_>, value: &Expr) -> Option<()> {
        match &value.kind {
            ExprKind::ViewBlock(block) => self.block(scope, *block),
            ExprKind::MakeView(usage) => self.call(scope, usage),
            ExprKind::Convert(mosaic_ir::Conversion::TextView, text) => {
                let found = self.values(scope, text)?;
                self.texts.extend(found);
                Some(())
            }
            ExprKind::Some(inner) | ExprKind::Convert(_, inner) => self.shown(scope, inner),
            ExprKind::Block(stmts, Some(last)) if stmts.is_empty() => self.shown(scope, last),
            ExprKind::None => Some(()),
            ExprKind::If(_, then, Some(or_else)) => {
                self.shown(scope, then)?;
                self.shown(scope, or_else)
            }
            ExprKind::Cell(cell) => {
                scope.follow(*cell, |scope, code| self.shown(scope, &code.expr))
            }
            _ => None,
        }
    }

    /// The texts that a value can be, if each is written down.
    fn values(&mut self, scope: &Scope<'_>, value: &Expr) -> Option<Vec<Written>> {
        match &value.kind {
            ExprKind::Const(Const::Str(text)) => Some(vec![(text.as_str().to_owned(), value.span)]),
            ExprKind::Block(stmts, Some(last)) if stmts.is_empty() => self.values(scope, last),
            ExprKind::None => Some(Vec::new()),
            ExprKind::Some(inner) | ExprKind::Convert(_, inner) | ExprKind::Field(inner, 0) => {
                self.values(scope, inner)
            }
            ExprKind::Struct(parts) | ExprKind::Variant(_, parts) => match &parts[..] {
                [] => Some(Vec::new()),
                [first, ..] => self.values(scope, first),
            },
            ExprKind::If(_, then, Some(or_else)) => {
                let mut all = self.values(scope, then)?;
                all.extend(self.values(scope, or_else)?);
                Some(all)
            }
            // A `Label` that has to be worked out is taken apart like this: the text in its first case.
            ExprKind::Match(value, arms) => match &arms[..] {
                [text, other]
                    if matches!(text.pattern, Pattern::Variant(0, _))
                        && matches!(&text.body.kind, ExprKind::Some(it) if matches!(it.kind, ExprKind::Local(_)))
                        && matches!(other.body.kind, ExprKind::None) =>
                {
                    self.values(scope, value)
                }
                _ => None,
            },
            ExprKind::Cell(cell) => {
                scope.follow(*cell, |scope, code| self.values(scope, &code.expr))
            }
            _ => None,
        }
    }
}

impl Scope<'_> {
    /// Looks at the value of a cell in the component that wrote it. `None` if it is no property that a call gives, and isn't computed either.
    pub fn follow<T>(
        &self,
        cell: CellId,
        look: impl FnOnce(&Scope<'_>, &Code) -> Option<T>,
    ) -> Option<T> {
        if self.depth > DEEPEST {
            return None;
        }
        let deeper = |scope: &Self| Self {
            depth: self.depth + 1,
            ..*scope
        };
        match &self.comp.cells[cell].kind {
            CellKind::Computed(code) | CellKind::Let(code) => look(&deeper(self), code),
            CellKind::Prop => {
                let (usage, around) = self.call?;
                if let Some((_, code)) = usage.props.iter().rev().find(|(of, _)| *of == cell) {
                    let around = Scope {
                        depth: self.depth + 1,
                        ..*around
                    };
                    return look(&around, code);
                }
                let prop = self.comp.props.iter().find(|prop| prop.cell == cell)?;
                look(&deeper(self), prop.default.as_ref()?)
            }
            _ => None,
        }
    }
}
