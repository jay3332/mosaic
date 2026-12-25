//! Follows the values of a program to where they go.
//!
//! [`Flow::flow`] looks at an expression with what is wanted where it stands ([`To`]), which goes on into its branches, items and lambdas
//! as types do while checking. So a string is found with the place that it is for. Everything has its type here, and what is done without a
//! word in the source is an expression of its own, so types fit exactly.
//!
//! Strings that aren't for people by their types may be shown all the same: `let title = "Hello"` and then `Text(title)`. For these, the
//! way of values from place to place is kept, where a place is a name with a value: a variable, a property, a field, a parameter, or a
//! function with its result.

use std::sync::Arc;

use mosaic_abi::PropId;
use mosaic_base::{BitSet, FileId, Idx, IndexVec, Span, Symbol};
use mosaic_ir::{
    Arm, CellId, Code, CompId, Const, Conversion, Expr, ExprKind, Func, FuncBody, FuncId, Local,
    LocalId, Program, ServiceId, TyId,
};
use mosaic_locale::files::Shown;
use mosaic_syntax::ast;

use super::mark::{Mark, beginning, holds_text, parts};
use crate::checker::Checker;
use crate::comps::ViewSig;
use crate::decl::Source;
use crate::hash::Map;

/// Stands for all places that people see.
pub(super) const SHOWN: Span = Span::new(FileId(u32::MAX), 0, 0);

/// What a value is for.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Role {
    /// Nothing that says much.
    #[default]
    Nothing,
    /// A property of a component.
    Property(CompId, CellId),
    /// A property of a view that the language brings.
    Attr(PropId),
    /// The title of the program or of a window.
    Title(&'static str),
    /// A place in another text.
    Hole(Span),
}

/// Where a value goes.
#[derive(Clone, Default)]
pub(super) struct To {
    pub mark: Mark,
    /// The name that has it then.
    pub place: Option<Span>,
    pub role: Role,
    /// What `by` gives a text to choose by.
    pub cases: Option<Arc<[String]>>,
}

impl To {
    pub fn new(mark: Mark, place: Span) -> To {
        To {
            mark,
            place: Some(place),
            ..To::default()
        }
    }

    pub fn words(role: Role) -> To {
        To {
            mark: Mark::Words,
            role,
            ..To::default()
        }
    }

    /// The same for a part of a value.
    pub fn part(&self, index: usize) -> To {
        self.with(self.mark.part(index))
    }

    pub fn with(&self, mark: Mark) -> To {
        To {
            mark,
            ..self.clone()
        }
    }
}

/// What is known about a value.
#[derive(Clone, Default)]
pub(super) struct Value {
    /// What its type says where it comes from.
    pub mark: Mark,
    /// The places from which it comes as it is.
    pub from: Vec<Span>,
}

impl Value {
    /// What comes from a `Words` was looked at when it went there, so its way isn't followed further back.
    pub fn new(mark: Mark, from: Vec<Span>) -> Value {
        let from = if mark == Mark::Words {
            Vec::new()
        } else {
            from
        };
        Value { mark, from }
    }

    /// Something that is made of this.
    pub fn whole(self) -> Value {
        Value::new(Mark::of_parts(vec![self.mark]), self.from)
    }

    pub fn part(self, index: usize) -> Value {
        Value::new(self.mark.part(index), self.from)
    }

    pub fn and(&mut self, other: Value) {
        self.mark = self.mark.or(&other.mark);
        self.from.extend(other.from);
    }
}

/// A string that people read.
#[derive(Clone, Debug)]
pub(super) struct Found<'a> {
    pub parts: Vec<Piece<'a>>,
    /// Its words have an order, so none of them should be a text of its own.
    pub is_sentence: bool,
    pub role: Role,
    /// The components in whose braces it stands, the innermost last.
    pub inside: Vec<Symbol>,
    pub cases: Option<Arc<[String]>>,
}

/// A part of a text.
#[derive(Clone, Copy, Debug)]
pub(super) enum Piece<'a> {
    Text(&'a str),
    Hole {
        /// The place of its code.
        at: Span,
        /// Its code, if it stands in a string.
        code: Option<&'a ast::Expr>,
        kind: Hole,
    },
    /// Here begins a part with a style of its own.
    Open(u32),
    Close(u32),
}

/// What stands in a hole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hole {
    /// A piece of text, or a value that says nothing about plural.
    Any,
    /// A number of things.
    Number(Shown),
    /// A value that people write differently in each language, in the form for machines.
    Plain,
}

pub(super) struct Flow<'c, 'a> {
    pub c: &'c Checker<'a>,
    pub program: &'c Program,
    /// All strings that people read, by their places.
    pub found: Map<Span, Found<'a>>,
    /// Strings that go to a place that isn't for people by its type.
    pub plain: Map<Span, Vec<Span>>,
    /// Texts that are put together with `+`, with the strings in them.
    pub pieces: Map<Span, Vec<Span>>,
    /// `Text`s in which some parts aren't always there, with the strings in them.
    pub changing: Map<Span, Vec<Span>>,
    /// For each place, those from which values come.
    pub from: Map<Span, Vec<Span>>,
    /// Marks of names without a written type.
    pub known: Map<Span, Mark>,
    /// Types of names that could have one in the source.
    pub types: Map<Span, TyId>,
    /// How components look from outside.
    pub sigs: Map<CompId, Arc<ViewSig>>,
    pub seen: BitSet,
    /// Where the code is that is looked at.
    pub comp: Option<CompId>,
    pub locals: &'c IndexVec<LocalId, Local>,
    /// What `return` gives.
    pub ret: To,
    /// The components in whose braces the code is.
    pub inside: Vec<Symbol>,
}

impl<'c, 'a> Flow<'c, 'a> {
    pub fn new(c: &'c Checker<'a>, no_locals: &'c IndexVec<LocalId, Local>) -> Self {
        let sigs = c.views.values();
        let sigs = sigs.filter_map(|sig| Some((sig.comp()?, sig.clone())));
        Flow {
            c,
            program: &c.program,
            found: Map::default(),
            plain: Map::default(),
            pieces: Map::default(),
            changing: Map::default(),
            from: Map::default(),
            known: Map::default(),
            types: Map::default(),
            sigs: sigs.collect(),
            seen: BitSet::new(),
            comp: None,
            locals: no_locals,
            ret: To::default(),
            inside: Vec::new(),
        }
    }

    // Names

    /// The mark of a type by where it is written.
    pub fn written(&self, ty: &ast::Type) -> Mark {
        let types = &self.c.notes.types;
        types
            .get(&beginning(ty.span))
            .map_or(Mark::None, |t| self.c.mark(t))
    }

    /// The type that stands behind a name: `title: Words`.
    pub fn type_of_name(&self, name: Span) -> Option<&'a ast::Type> {
        let text = &self.c.project.sources.file(name.file).text;
        let after = text.get(name.end as usize..)?;
        let ty = after.trim_start().strip_prefix(':')?.trim_start();
        let start = (text.len() - ty.len()) as u32;
        Some(self.c.notes.types.get(&(name.file.0, start))?.ast)
    }

    pub fn mark_of_name(&mut self, name: Span) -> Mark {
        if let Some(known) = self.known.get(&name) {
            return known.clone();
        }
        let Some(ty) = self.type_of_name(name) else {
            return Mark::None;
        };
        let mark = self.written(ty);
        self.known.insert(name, mark.clone());
        mark
    }

    /// Remembers what a name without a written type has.
    pub fn name(&mut self, name: Span, value: &Value) {
        if self.type_of_name(name).is_none() {
            let known = self.known.entry(name).or_default();
            *known = known.or(&value.mark);
        }
        self.goes(&value.from, name);
    }

    pub fn goes(&mut self, from: &[Span], to: Span) {
        let all = self.from.entry(to).or_default();
        for place in from {
            if *place != to && !all.contains(place) {
                all.push(*place);
            }
        }
    }

    /// A value ends its way here.
    pub fn give(&mut self, e: &'c Expr, to: &To) -> Value {
        let value = self.flow(e, to);
        self.arrive(&value, e.ty, to);
        value
    }

    pub fn arrive(&mut self, value: &Value, ty: TyId, to: &To) {
        if value.from.is_empty() || !holds_text(self.c, ty) {
            return;
        }
        if to.mark.wants_more_than(&value.mark) {
            self.goes(&value.from, SHOWN);
        }
        if to.mark != Mark::Words
            && let Some(place) = to.place
        {
            self.goes(&value.from, place);
        }
    }

    /// The name of a function, which is the place of its result.
    pub fn name_of(&self, func: FuncId) -> Option<Span> {
        let info = &self.c.funcs[func];
        match info.source {
            Source::Func(ast) => Some(ast.name.span),
            Source::None => None,
            _ => Some(self.c.index.definitions[info.def?].span),
        }
    }

    /// The type of the result of a function, as it is written.
    pub fn result_type(&self, func: FuncId) -> Option<&'a ast::Type> {
        match self.c.funcs[func].source {
            Source::Func(ast) => ast.ret.as_ref(),
            Source::None => None,
            _ => self.type_of_name(self.name_of(func)?),
        }
    }

    pub fn result(&self, func: FuncId) -> Mark {
        self.result_type(func)
            .map_or(Mark::None, |ty| self.written(ty))
    }

    /// The name of a value that a service offers.
    pub fn service_cell(&self, service: ServiceId, cell: u32) -> Option<Span> {
        let (name, _) = *self.program.services[service].cells.get(cell as usize)?;
        let members = &self.c.services[service].place.ast.members;
        members.iter().find_map(|member| match &member.kind {
            ast::MemberKind::State(decl) | ast::MemberKind::Computed { decl, .. } => {
                (decl.name.name == name).then_some(decl.name.span)
            }
            _ => None,
        })
    }

    pub fn cell(&self, cell: CellId) -> Option<Span> {
        Some(self.program.comps[self.comp?].cells[cell].span)
    }

    pub fn local(&self, local: LocalId) -> Option<Span> {
        Some(self.locals.get(local)?.span)
    }

    pub fn of_place(&mut self, name: Option<Span>) -> Value {
        name.map_or_else(Value::default, |name| {
            Value::new(self.mark_of_name(name), vec![name])
        })
    }

    // Code

    /// Uses the variables of a piece of code, and gives those from before. Code inside of a function uses the ones around it.
    pub fn enter(&mut self, locals: &'c IndexVec<LocalId, Local>) -> &'c IndexVec<LocalId, Local> {
        if locals.is_empty() {
            return self.locals;
        }
        std::mem::replace(&mut self.locals, locals)
    }

    /// Looks at code with its own variables.
    pub fn code(&mut self, code: &'c Code, to: &To) -> Value {
        let outer = self.enter(&code.locals);
        let value = self.give(&code.expr, to);
        self.locals = outer;
        value
    }

    /// Looks at a function of its own.
    pub fn func(&mut self, id: FuncId) {
        if !self.seen.insert(id.index()) {
            return;
        }
        let func = &self.program.funcs[id];
        let to = To {
            mark: self.result(id),
            place: self.name_of(id),
            ..To::default()
        };
        self.body(func, to);
        for (default, param) in func.defaults.iter().zip(&func.locals) {
            if let Some(default) = default {
                let to = To::new(self.mark_of_name(param.span), param.span);
                self.code(default, &to);
            }
        }
    }

    pub fn body(&mut self, func: &'c Func, ret: To) -> Value {
        let FuncBody::Expr(body) = &func.body else {
            return Value::default();
        };
        let comp = func.owner.map(|(comp, _)| comp).or(self.comp);
        let comp = std::mem::replace(&mut self.comp, comp);
        let locals = std::mem::replace(&mut self.locals, &func.locals);
        let ret = std::mem::replace(&mut self.ret, ret);
        let to = self.ret.clone();
        let value = self.give(body, &to);
        self.comp = comp;
        self.locals = locals;
        self.ret = ret;
        value
    }

    /// A lambda or handler: something without a head of its own. `params` are those that are wanted.
    pub fn made(&mut self, id: FuncId, params: &[Value], ret: To) -> Value {
        let func = &self.program.funcs[id];
        self.seen.insert(id.index());
        let written = func.locals.iter().skip(func.captures as usize);
        for (local, value) in written.zip(params) {
            self.name(local.span, value);
        }
        self.body(func, ret)
    }

    pub fn all(&mut self, all: &'c [Expr]) {
        for e in all {
            self.give(e, &To::default());
        }
    }

    /// Looks at an expression whose value is wanted `to` go somewhere, and says where it comes from.
    pub fn flow(&mut self, e: &'c Expr, to: &To) -> Value {
        let nowhere = To::default();
        match &e.kind {
            ExprKind::Const(Const::Str(_)) | ExprKind::Concat(_) => {
                self.string(e, to);
                Value::default()
            }
            ExprKind::Const(_)
            | ExprKind::None
            | ExprKind::Token(_)
            | ExprKind::Reload(_)
            | ExprKind::SpecSelf
            | ExprKind::Error => Value::default(),
            ExprKind::Local(id) => self.of_place(self.local(*id)),
            ExprKind::Cell(id) => self.of_place(self.cell(*id)),
            ExprKind::Known(id) => self.of_place(self.cell(*id)).whole(),
            ExprKind::Global(id) => {
                self.of_place(self.c.globals.get(*id).map(|global| global.ast.name.span))
            }
            ExprKind::ServiceCell(id, cell) => self.of_place(self.service_cell(*id, *cell)),

            ExprKind::Binary(_, a, b) | ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                self.give(a, &nowhere);
                self.give(b, &nowhere);
                Value::default()
            }
            ExprKind::Unary(_, a)
            | ExprKind::Panic(a)
            | ExprKind::Json(_, a)
            | ExprKind::SpecAttr(a, _)
            | ExprKind::Is(a, _)
            | ExprKind::SpecStateIs(a, ..) => {
                let value = self.give(a, &nowhere);
                if let ExprKind::Is(_, pattern) = &e.kind {
                    self.pattern(pattern, a.ty, value);
                }
                Value::default()
            }
            ExprKind::Convert(conversion, a) => match conversion {
                Conversion::Wrap => self.flow(a, &to.part(0)).whole(),
                Conversion::Refine => {
                    let refines = parts(self.c, e.ty).contains(&a.ty);
                    if refines {
                        self.flow(a, &to.part(0)).whole()
                    } else {
                        self.flow(a, &nowhere).part(0)
                    }
                }
                Conversion::TextView => {
                    self.give(a, &To::words(Role::Attr(PropId::Text)));
                    Value::default()
                }
                Conversion::FromNever => self.flow(a, &nowhere),
                _ => {
                    self.give(a, &nowhere);
                    Value::default()
                }
            },
            ExprKind::CheckRefined(_, a) => self.flow(a, &to.part(0)).whole(),
            ExprKind::Some(a) => self.flow(a, &to.part(0)).whole(),
            ExprKind::Await(a) => self.flow(a, &to.with(task(&to.mark))).part(0),
            ExprKind::Spawn(a) => self.flow(a, to),
            ExprKind::Try { value, wrap: _ } => self.flow(value, &to.with(task(&to.mark))).part(0),

            ExprKind::Field(a, index) => self.field(a, *index),
            ExprKind::Struct(values) => self.fields(e, values, to),
            ExprKind::Variant(case, values) => self.payload(e, *case, values, to),
            ExprKind::Tuple(values) => {
                let mut all = Value::default();
                let mut marks = Vec::with_capacity(values.len());
                for (i, value) in values.iter().enumerate() {
                    let value = self.flow(value, &to.part(i));
                    marks.push(value.mark);
                    all.from.extend(value.from);
                }
                all.mark = Mark::of_parts(marks);
                all
            }
            ExprKind::List(values) => {
                // What the first items are is wanted of the others too.
                let mut all = Value::default();
                for value in values {
                    let to = to.with(to.mark.part(0).or(&all.mark));
                    let value = self.flow(value, &to);
                    all.and(value);
                }
                all.whole()
            }
            ExprKind::Map(entries) => {
                let (mut keys, mut items) = (Value::default(), Value::default());
                for (key, value) in entries {
                    let wanted = to.with(to.mark.part(0).or(&keys.mark));
                    let key = self.flow(key, &wanted);
                    keys.and(key);
                    let wanted = to.with(to.mark.part(1).or(&items.mark));
                    let value = self.flow(value, &wanted);
                    items.and(value);
                }
                keys.from.extend(items.from);
                Value::new(Mark::of_parts(vec![keys.mark, items.mark]), keys.from)
            }

            ExprKind::Call(id, _, values) => self.call(*id, None, values, e, to),
            ExprKind::CallMut(id, _, place, values) => {
                let on = self.place(place);
                self.call(*id, Some((place.ty, on)), values, e, to)
            }
            ExprKind::CallValue(callee, values) => {
                let func = self.flow(callee, &nowhere);
                for (i, value) in values.iter().enumerate() {
                    self.give(value, &nowhere.with(func.mark.part(i)));
                }
                func.part(values.len())
            }
            ExprKind::CallTrait {
                of, method, values, ..
            } => {
                let id = self.program.traits[*of].methods[*method as usize];
                self.call(id, None, values, e, to)
            }
            ExprKind::CallService(id, method, values) => {
                let id = self.program.services[*id].methods[*method as usize];
                self.call_without_self(id, values)
            }
            ExprKind::Emit(event, values) => {
                let params = self.event_params(self.comp, *event);
                for (i, value) in values.iter().enumerate() {
                    let to = params.get(i).map_or(nowhere.clone(), |name| {
                        To::new(self.mark_of_name(*name), *name)
                    });
                    self.give(value, &to);
                }
                Value::default()
            }
            // The task of a work has one part, as a function without parameters.
            ExprKind::Closure(id, captures) | ExprKind::Background(id, captures) => {
                self.closure(*id, captures, to, &[])
            }

            ExprKind::Block(stmts, value) => {
                for stmt in stmts {
                    self.stmt(stmt);
                }
                value
                    .as_ref()
                    .map_or_else(Value::default, |value| self.flow(value, to))
            }
            ExprKind::If(cond, then, or_else) => {
                self.give(cond, &nowhere);
                let mut value = self.flow(then, to);
                if let Some(or_else) = or_else {
                    let or_else = self.flow(or_else, &to.with(to.mark.or(&value.mark)));
                    value.and(or_else);
                }
                value
            }
            ExprKind::Match(value, arms) => {
                let on = self.flow(value, &nowhere);
                let mut all = Value::default();
                for Arm {
                    pattern,
                    guard,
                    body,
                } in arms
                {
                    self.pattern(pattern, value.ty, on.clone());
                    if let Some(guard) = guard {
                        self.give(guard, &nowhere);
                    }
                    let body = self.flow(body, &to.with(to.mark.or(&all.mark)));
                    all.and(body);
                }
                all
            }

            ExprKind::MakeView(usage) => {
                self.component(usage);
                Value::default()
            }
            ExprKind::ViewBlock(id) => {
                self.block(*id);
                Value::default()
            }
            ExprKind::MakeService(comp, props) => {
                for (cell, value) in props {
                    let to = self.property(*comp, *cell);
                    self.give(value, &to);
                }
                Value::default()
            }
            // Only tests and specs have these.
            ExprKind::Render(_) | ExprKind::Quantifier(_) | ExprKind::SpecCall(..) => {
                Value::default()
            }
        }
    }

    /// Where the value of a property goes.
    pub fn property(&mut self, comp: CompId, cell: CellId) -> To {
        let name = self.program.comps[comp].cells[cell].span;
        To {
            role: Role::Property(comp, cell),
            ..To::new(self.mark_of_name(name), name)
        }
    }

    /// The names of the parameters of an event.
    pub fn event_params(&self, comp: Option<CompId>, event: u32) -> Vec<Span> {
        let sig = comp.and_then(|comp| self.sigs.get(&comp));
        let event = sig.and_then(|sig| sig.events.get(event as usize));
        event.map_or_else(Vec::new, |event| {
            event.sig.params.iter().map(|p| p.span).collect()
        })
    }
}

/// The marks of the arguments of a type.
pub(super) fn args(mark: &Mark) -> Vec<Mark> {
    match mark {
        Mark::Parts(parts) => parts.to_vec(),
        _ => Vec::new(),
    }
}

/// What is wanted of an optional or of the result of something that takes time, if this is wanted of what is in it.
fn task(mark: &Mark) -> Mark {
    Mark::of_parts(vec![mark.clone()])
}
