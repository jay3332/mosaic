//! Handlers for `drop`: `on drop(task: Task, before: Task?) if !full => …`. A view can have several.
//!
//! The function takes what was carried, then the item behind the new place if the program asks for it. With a condition it
//! takes a last `bool` and gives a `bool`. With `true`, it only answers whether the condition holds; with `false`, it does
//! what the handler does if the condition holds, and answers the same.

use mosaic_abi::{EventId, PropId};

use crate::visit::each_expr;
use crate::{
    Attr, BlockId, CompId, CompUse, ExprKind, FuncId, Handler, HandlerEvent, LocalId, Program, Ty,
    TyId, TypeTable, View,
};

/// What a handler for `drop` takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Takes {
    /// What a view carries. `None` for files and text from other programs, which come as a list.
    pub item: Option<TyId>,
    /// The item behind the new place, without its optional.
    pub before: Option<TyId>,
    /// It has a condition.
    pub is_asked: bool,
}

impl Program {
    /// What a handler for `drop` takes.
    pub fn takes(&self, func: FuncId) -> Takes {
        let f = &self.funcs[func];
        let params = f.captures..f.captures + f.params;
        let mut types: Vec<TyId> = params.map(|i| f.locals[LocalId(i)].ty).collect();
        let is_asked = is_asked(&types, f.ret);
        if is_asked {
            types.pop();
        }
        Takes {
            item: (types.first().copied()).filter(|ty| !matches!(self.types.get(*ty), Ty::List(_))),
            before: types.get(1).map(|ty| self.types.without_optional(*ty)),
            is_asked,
        }
    }

    /// Whether a handler is for something that a view of the program carries.
    pub fn is_for_carried(&self, handler: &Handler) -> bool {
        handler.event == HandlerEvent::Scene(EventId::Drop)
            && self.takes(handler.func).item.is_some()
    }

    /// Whether a type says something about type parameters, so that it can stand for several.
    pub fn is_open(&self, ty: TyId) -> bool {
        crate::types_util::is_generic(&self.types, ty)
    }

    /// Whether a type can be carried: its values can be told apart.
    pub fn can_be_carried(&self, ty: TyId) -> bool {
        crate::types_util::equatable(self, ty)
    }

    /// The number of a type that is carried, never 0. A view and a target with the same number belong together.
    pub fn carried(&self, ty: TyId) -> i32 {
        self.types.without_optional(ty).0 as i32 + 1
    }

    /// The numbers of the types that a handler for `drop` takes: of what is carried, or [`FILES`], and of the item behind the
    /// place, or 0 if it goes onto the view as a whole.
    pub fn numbers(&self, func: FuncId) -> (i32, i32) {
        let takes = self.takes(func);
        let number = |ty: TyId| self.carried(ty);
        (
            takes.item.map_or(FILES, number),
            takes.before.map_or(0, number),
        )
    }
}

/// In place of the number of a type: files and text from other programs.
pub const FILES: i32 = -1;

/// Whether a function with these parameters is first asked whether it takes something.
pub(crate) fn is_asked(params: &[TyId], ret: TyId) -> bool {
    ret == TypeTable::BOOL && params.len() > 1 && params.last() == Some(&TypeTable::BOOL)
}

/// Whether the views of a block carry something.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Carries {
    /// They don't.
    No,
    /// They show views from somewhere else, which may.
    Maybe,
    /// They do.
    Yes,
}

/// What [`Program::carries`] looks for.
struct Search<'p> {
    program: &'p Program,
    what: i32,
    before: i32,
    /// The components around the place.
    around: Vec<CompId>,
}

impl Program {
    /// Whether the block of a `for` shows an item of a target that takes these types, by their numbers. What another `for` in
    /// it carries belongs to that one.
    pub fn carries(&self, comp: CompId, body: BlockId, what: i32, before: i32) -> Carries {
        let mut search = Search {
            program: self,
            what,
            before,
            around: vec![comp],
        };
        search.block(comp, body, true)
    }

    /// The number of the type that a view carries, if it carries something.
    fn carried_by(&self, attrs: &[Attr]) -> Option<i32> {
        let carry = attrs.iter().find(|attr| attr.prop == PropId::Carry)?;
        Some(self.carried(carry.value.expr.ty))
    }
}

impl Search<'_> {
    /// `is_open` says that it isn't known what a slot of the component shows.
    fn block(&mut self, comp: CompId, block: BlockId, is_open: bool) -> Carries {
        let program = self.program;
        match program.comps[comp].blocks.get(block) {
            Some(block) => self.views(comp, &block.views, is_open),
            None => Carries::No,
        }
    }

    fn views(&mut self, comp: CompId, views: &[View], is_open: bool) -> Carries {
        let mut all = Carries::No;
        for view in views {
            all = all.max(self.view(comp, view, is_open));
            if all == Carries::Yes {
                break;
            }
        }
        all
    }

    fn view(&mut self, comp: CompId, view: &View, is_open: bool) -> Carries {
        let mut blocks = Vec::new();
        match view {
            View::Node(node) => {
                if self.program.carried_by(&node.attrs) == Some(self.before) {
                    return Carries::Yes;
                }
                // The items of a target inside belong to that one.
                return match self.is_target(&node.handlers) {
                    true => Carries::No,
                    false => self.views(comp, &node.children, is_open),
                };
            }
            View::Comp(usage) => return self.usage(comp, usage, is_open),
            View::Slot { .. } if is_open => return Carries::Maybe,
            View::Slot { .. } | View::For { .. } => {}
            View::If { then, or_else, .. } => {
                blocks.push(*then);
                blocks.extend(*or_else);
            }
            View::Match { arms, .. } => blocks.extend(arms.iter().map(|arm| arm.body)),
            View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                blocks.push(*body);
            }
        }
        let found = blocks.iter().map(|block| self.block(comp, *block, is_open));
        found.max().unwrap_or(Carries::No)
    }

    fn usage(&mut self, comp: CompId, usage: &CompUse, is_open: bool) -> Carries {
        if self.program.carried_by(&usage.outer) == Some(self.before) {
            return Carries::Yes;
        }
        if self.is_target(&usage.outer_handlers) {
            return Carries::No;
        }
        let mut found = Carries::No;
        let mut gives_others = false;
        for (_, value) in &usage.props {
            let mut blocks = Vec::new();
            each_expr(&value.expr, &mut |expr| {
                if let ExprKind::ViewBlock(block) = expr.kind {
                    blocks.push(block);
                }
            });
            gives_others |= blocks.is_empty() && self.shows_views(value.expr.ty);
            for block in blocks {
                found = found.max(self.block(comp, block, is_open));
            }
        }
        if !self.around.contains(&usage.comp) {
            self.around.push(usage.comp);
            found = found.max(self.block(usage.comp, BlockId(0), gives_others));
            self.around.pop();
        }
        found
    }

    /// Whether these are the handlers of a target for the same types.
    fn is_target(&self, handlers: &[Handler]) -> bool {
        handlers.iter().any(|handler| {
            handler.event == HandlerEvent::Scene(EventId::Drop)
                && self.program.numbers(handler.func) == (self.what, self.before)
        })
    }

    /// Whether a value of this type is made of views.
    fn shows_views(&self, ty: TyId) -> bool {
        let types = &self.program.types;
        match types.get(types.without_optional(ty)) {
            Ty::View => true,
            Ty::Func { ret, .. } => matches!(types.get(*ret), Ty::View),
            _ => false,
        }
    }
}
