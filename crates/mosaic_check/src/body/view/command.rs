//! `command: save` and `commands: [save, find]`: what a click and keys do, without a handler for each.
//!
//! Both become a handler for `shortcut`, which is offered a key that nothing else has used and says whether it has used it, as one for `key`
//! does. `command` also becomes a part of the handler for `click`, a part of `disabled`, and the keys that assistive technology says. What they
//! call is in `std/core/commands.mos`.

use mosaic_abi::{EventId, PropId};
use mosaic_base::{Span, Symbol};
use mosaic_ir::{
    CellKind, Code, Const, Expr, ExprKind, FuncId, Handler, HandlerEvent, Pattern, PatternVar,
    Stmt, StmtKind, Ty, TypeTable,
};
use mosaic_syntax::ast::Ident;

use super::super::Body;
use super::args::{EventOf, Use, Value};
use super::guard::answer;
use super::handler::Made;
use super::sheet::{Own, moved};
use super::style::Ranked;
use crate::checker::Mention;
use crate::comps::ViewTarget;
use crate::effects::EffectKind;
use crate::lang::Commands;

/// The argument, and the property of a component that is given to its view.
pub(super) const COMMAND: &str = "command";
pub(super) const COMMANDS: &str = "commands";

/// What a call says with `command` and `commands`. Each is an expression that several codes can have.
#[derive(Default)]
pub(super) struct Commanded {
    pub one: Option<Expr>,
    pub all: Option<Expr>,
    /// What it says with `disabled` beside a `command`.
    is_off: Option<Code>,
}

impl<'a> Body<'_, 'a> {
    /// Whether a call gives a component a `command` of its own.
    fn has_own_command(&mut self, call: &Use<'a>) -> bool {
        let Some(given) = call.own.iter().find(|value| value.name == COMMAND) else {
            return false;
        };
        let command = self.c.struct_called("Command");
        command == Some(self.c.below_optionals(call.types[given.prop]))
    }

    /// Takes an argument that belongs to a command, and gives back the value of all others.
    pub(super) fn commanded(
        &mut self,
        call: &mut Use<'a>,
        value: &Value<'a>,
        code: Code,
    ) -> Option<Code> {
        let name = value.name.as_str();
        if name == PropId::Disabled.name() {
            let has_command = call.universal.iter().any(|value| value.name == COMMAND);
            if !has_command && !self.has_own_command(call) {
                return Some(code);
            }
            call.commands.is_off = Some(code);
            return None;
        }
        if name != COMMAND && name != COMMANDS {
            return Some(code);
        }
        if !self.c.has_error(code.expr.ty) && !matches!(code.expr.kind, ExprKind::Error) {
            let read = self.kept(code, value.value.span);
            match name {
                COMMAND => call.commands.one = Some(read),
                _ => call.commands.all = Some(read),
            }
        }
        None
    }

    /// A value that several codes read, which is worked out in one place.
    fn kept(&mut self, code: Code, span: Span) -> Expr {
        if matches!(code.expr.kind, ExprKind::Cell(_) | ExprKind::None) {
            return code.expr;
        }
        let (_, block) = self.here();
        let name = Symbol::EMPTY;
        let ty = code.expr.ty;
        let cell = self.block_cell(block, Ident { name, span }, ty, CellKind::Let(code));
        Expr::new(ExprKind::Cell(cell), ty, span)
    }

    /// Adds what a command says about its view: whether it is `disabled`, and its keys.
    pub(super) fn attrs_of_command(
        &mut self,
        call: &mut Use<'a>,
        own: &mut [Own],
        ranked: &mut Ranked,
    ) {
        let given = call.commands.is_off.take();
        let one = match &call.commands.one {
            Some(one) => Some(one.clone()),
            // What a component does with its command doesn't count any more where a call says something else about `disabled`.
            None if given.is_some() => self.own_command(call, own),
            None => None,
        };
        let disabled = Symbol::new(PropId::Disabled.name());
        let (Some(one), Some(of)) = (one, self.c.lang.commands) else {
            if let Some(given) = given {
                self.attrs(disabled, given, ranked);
            }
            return;
        };
        let span = one.span;
        // Without a command, a click on a built-in view may have nothing to do. What a component does with one isn't known here.
        let is_node = !matches!(
            call.sig.target,
            ViewTarget::Comp(_) | ViewTarget::Gesture(_)
        );
        let is_idle = is_node && !does_more(call);
        let code = match given {
            Some(given) => {
                let mut code = self.code(|b| {
                    let is_off = |b: &mut Self, c| b.called(of.is_off, c, TypeTable::BOOL);
                    b.if_command(&one, is_off, answer(is_idle, span))
                });
                let given = moved(&given.locals, given.expr, &mut code.locals);
                let either = ExprKind::Or(Box::new(given), Box::new(code.expr));
                code.expr = Expr::new(either, TypeTable::BOOL, span);
                code
            }
            None if is_node => self.code(|b| {
                let is_off = |b: &mut Self, c| b.called(of.is_off, c, TypeTable::BOOL);
                b.if_command(&one, is_off, answer(is_idle, span))
            }),
            None => self.if_there(&one, of.is_off, TypeTable::BOOL),
        };
        self.attrs(disabled, code, ranked);
        if call.commands.one.is_some() {
            let keys = self.if_there(&one, of.spoken, TypeTable::STR);
            self.attrs(Symbol::new(PropId::CommandKeys.name()), keys, ranked);
        }
    }

    /// The properties whose default comes from the `command` of a component, in a call that gives none. Such a call has to say itself what
    /// the command would have said.
    pub(super) fn taken_from_command(&mut self, call: &Use<'a>) -> Vec<usize> {
        let given = call.own.iter().any(|value| value.name == COMMAND);
        let (Some(prop), Some(comp)) = (call.sig.prop(Symbol::new(COMMAND)), call.sig.comp())
        else {
            return Vec::new();
        };
        let command = self.c.struct_called("Command");
        if given || command != Some(self.c.below_optionals(call.types[prop])) {
            return Vec::new();
        }
        let cell = call.sig.cells[prop];
        let mut found = Vec::new();
        for (other, param) in call.sig.sig.params.iter().enumerate() {
            if param.has_default
                && let Some(default) = self.default_code(call, comp, other)
                && self.c.cells_read(comp, &default).contains(&cell)
            {
                found.push(other);
            }
        }
        found
    }

    /// The value that a component gets for its own `command`, which other code can read from then on.
    fn own_command(&mut self, call: &Use<'a>, own: &mut [Own]) -> Option<Expr> {
        let prop = call.own.iter().find(|value| value.name == COMMAND)?.prop;
        let given = own.iter_mut().find(|own| own.prop == prop)?;
        let span = given.value.expr.span;
        let empty = Code::constant(Expr::new(ExprKind::None, given.value.expr.ty, span));
        let read = self.kept(std::mem::replace(&mut given.value, empty), span);
        given.value = Code::constant(read.clone());
        Some(read)
    }

    /// What a function says about a command: an optional, which is `none` without a command.
    fn if_there(&mut self, one: &Expr, func: FuncId, ty: mosaic_ir::TyId) -> Code {
        let optional = self.c.optional(ty);
        let none = Expr::new(ExprKind::None, optional, one.span);
        self.code(|b| {
            let some = |b: &mut Self, c| {
                let value = b.called(func, c, ty);
                let span = value.span;
                Expr::new(ExprKind::Some(Box::new(value)), optional, span)
            };
            b.if_command(one, some, none)
        })
    }

    /// `if let c = command { then } else { or_else }`
    fn if_command(
        &mut self,
        one: &Expr,
        then: impl FnOnce(&mut Self, Expr) -> Expr,
        or_else: Expr,
    ) -> Expr {
        let span = one.span;
        let Ty::Optional(command) = *self.c.kind(one.ty) else {
            return then(self, one.clone());
        };
        let local = self.temporary(command, span);
        let bound = Pattern::Bind(PatternVar::Local(local));
        let some = Pattern::Some(Box::new(bound));
        let is = ExprKind::Is(Box::new(one.clone()), Box::new(some));
        let is = Expr::new(is, TypeTable::BOOL, span);
        let then = then(self, Expr::new(ExprKind::Local(local), command, span));
        let ty = then.ty;
        let or_else = (ty != TypeTable::VOID).then(|| Box::new(or_else));
        let kind = ExprKind::If(Box::new(is), Box::new(then), or_else);
        Expr::new(kind, ty, span)
    }

    /// A call of one of the functions for commands.
    fn called(&mut self, func: FuncId, command: Expr, ty: mosaic_ir::TyId) -> Expr {
        let span = command.span;
        self.calls(func, vec![command], ty, span)
    }

    fn calls(&mut self, func: FuncId, values: Vec<Expr>, ty: mosaic_ir::TyId, at: Span) -> Expr {
        self.mention(Mention::Func(func), at);
        self.effect(EffectKind::Call(func), at);
        Expr::new(ExprKind::Call(func, Vec::new(), values), ty, at)
    }

    /// What a click on the view of a command does, before the handler of the view.
    pub(super) fn click_of_command(&mut self, one: &Expr) -> Option<Stmt> {
        let of = self.c.lang.commands?;
        let span = one.span;
        let nothing = self.void(span);
        let run = |b: &mut Self, c| b.called(of.clicked, c, TypeTable::VOID);
        let kind = StmtKind::Expr(self.if_command(one, run, nothing));
        Some(Stmt { kind, span })
    }

    /// The handler that is offered a key which nothing else has used.
    pub(super) fn shortcut_handler(&mut self, call: &Use<'a>) -> Option<Handler> {
        let of = self.c.lang.commands?;
        let (one, all) = (&call.commands.one, &call.commands.all);
        let span = one.as_ref().or(all.as_ref())?.span;
        let key = self.c.struct_called("Key")?;
        let made = Made {
            name: EventId::Shortcut.name(),
            types: &[key],
            ret: TypeTable::BOOL,
            is_async: false,
            must_wait: false,
            brings: None,
            span,
        };
        let func = self.made_handler(made, |b| {
            let k = b.temporary(key, span);
            let k = Expr::new(ExprKind::Local(k), key, span);
            let one = one.as_ref().map(|one| {
                let hears = |b: &mut Self, c| {
                    let all = only(b, c);
                    b.hears(of, all, k.clone())
                };
                b.if_command(one, hears, answer(false, span))
            });
            let all = (all.as_ref()).map(|all| b.hears(of, all.clone(), k.clone()));
            match (one, all) {
                (Some(one), Some(all)) => {
                    let either = ExprKind::Or(Box::new(one), Box::new(all));
                    Expr::new(either, TypeTable::BOOL, span)
                }
                (Some(only), None) | (None, Some(only)) => only,
                (None, None) => answer(false, span),
            }
        });
        Some(Handler {
            event: HandlerEvent::Scene(EventId::Shortcut),
            func,
            span,
        })
    }

    fn hears(&mut self, of: Commands, all: Expr, k: Expr) -> Expr {
        let span = all.span;
        self.calls(of.hears, vec![all, k], TypeTable::BOOL, span)
    }
}

/// A list with one command.
fn only(b: &mut Body<'_, '_>, command: Expr) -> Expr {
    let (ty, span) = (b.c.list(command.ty), command.span);
    Expr::new(ExprKind::List(vec![command]), ty, span)
}

/// Whether a click has something to do besides the command.
fn does_more(call: &Use<'_>) -> bool {
    let is_click = |event: EventOf| call.event(event).sig.name == EventId::Click.name();
    let mut values = call.own.iter().chain(&call.universal);
    call.handlers.iter().any(|on| is_click(on.event))
        || values.any(|value| value.name == PropId::Href.name())
}
