//! Members of values and types, and what can be done with something that has a name.

use std::rc::Rc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    Arm, CellId, Const, Conversion, EnumId, Expr, ExprKind, FuncId, Pattern, RefinedId, ServiceId,
    StructId, TraitId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, Ident};

use super::names::Prefix;
use super::{Body, Passing, Want};
use crate::checker::{Mention, ServiceMember};
use crate::decl::{Def, MemberKind, OtherId, Sig};
use crate::effects::EffectKind;
use crate::members::{Candidate, TypeOrName};
use crate::syms::sym;
use crate::text::{is_inside, similar};

/// What can stand before the parentheses of a call, or be used without them.
#[derive(Debug)]
pub(super) enum Target<'a> {
    /// A value.
    Value(Expr),
    Func {
        func: FuncId,
        /// Type arguments that are known from the type it is a member of.
        known: Vec<Option<TyId>>,
        /// `self`, for a function of values.
        this: Option<Box<Expr>>,
    },
    /// Functions of the same name, which the arguments tell apart.
    Several {
        funcs: Vec<(FuncId, Vec<Option<TyId>>)>,
        this: Option<Box<Expr>>,
    },
    Mutating {
        func: FuncId,
        known: Vec<Option<TyId>>,
        this: Box<Expr>,
        object: Object<'a>,
    },
    /// A function of a trait, for a type whose own function isn't known here.
    Trait {
        of: TraitId,
        args: Vec<TyId>,
        method: u32,
        on: TyId,
        this: Option<Box<Expr>>,
    },
    /// `value.with`
    With(StructId, TyId, Box<Expr>),
    /// A case with a payload.
    Case(EnumId, u32, Vec<Option<TyId>>),
    /// A type.
    Type(TypeOrName),
    /// `Percent.from`
    From(RefinedId),
    /// `Percent.clamp`
    Clamp(RefinedId),
    /// An event of the component around the code.
    Event(u32, Rc<Sig>),
    /// A function of a service.
    Service(ServiceId, u32),
    /// `x.reload` of an `async computed`.
    Reload(CellId),
    /// Something of components, views or tests.
    Other(OtherId),
    NotAValue(Def),
    /// Reported.
    Error,
}

/// What a mutating function is called on.
#[derive(Clone, Copy, Debug)]
pub(super) enum Object<'a> {
    Written(&'a ast::Expr),
    /// `self`, which isn't written.
    SelfValue,
}

impl<'a> Body<'_, 'a> {
    /// What `object.name` stands for.
    pub(super) fn member(
        &mut self,
        e: &'a ast::Expr,
        object: &'a ast::Expr,
        name: Ident,
    ) -> Target<'a> {
        if let Some(value) = self.found_in_chain(e) {
            return self.value_member(value, object, name);
        }
        match self.prefix(object) {
            Some(Prefix::Module(module)) => {
                return match self.c.module_item(module, name, self.env.module) {
                    Some(entry) => self.entry(entry, name),
                    None => Target::Error,
                };
            }
            Some(Prefix::Type(of)) => return self.type_member(of, name),
            Some(Prefix::Service(id)) => return self.service_member(id, name),
            Some(Prefix::Group(group)) => return self.token(group, name),
            Some(Prefix::Window) => {
                let fact = match name.name.as_str() {
                    "width" => "window.width",
                    "height" => "window.height",
                    _ => {
                        self.report(Diagnostic::error(
                            "type.unknown_member",
                            name.span,
                            format!("`window` has `width` and `height`, and no `{}`", name.name),
                        ));
                        return Target::Error;
                    }
                };
                let whole = object.span.to(name.span);
                return Target::Value(self.fact(fact, whole));
            }
            Some(Prefix::Other(id)) => return self.component_member(id, name),
            Some(Prefix::Instance) => {
                return match self.instance_name(name.name) {
                    Some(member) => self.instance_member(&member, name.span),
                    None => {
                        let fact = match name.name.as_str() {
                            "width" => Some("self.width"),
                            "height" => Some("self.height"),
                            _ => None,
                        };
                        if let Some(fact) = fact.filter(|_| self.has_facts()) {
                            let whole = object.span.to(name.span);
                            return Target::Value(self.fact(fact, whole));
                        }
                        self.unknown_of_instance(name);
                        Target::Error
                    }
                };
            }
            Some(Prefix::Error) => return Target::Error,
            None => {}
        }
        let value = self.object(object);
        self.value_member(value, object, name)
    }

    fn unknown_of_instance(&mut self, name: Ident) {
        let Some(comp) = self.comp() else {
            return;
        };
        let instance = &self.c.comps[comp];
        let mut diagnostic = Diagnostic::error(
            "type.unknown_member",
            name.span,
            format!("`{}` has no member `{}`", instance.name, name.name),
        );
        let mut names: Vec<&str> = instance.members.keys().map(|n| n.as_str()).collect();
        if self.has_facts() {
            names.extend(["width", "height"]);
        }
        names.sort_unstable();
        if let Some(better) = similar(name.name.as_str(), names) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            );
        }
        self.report(diagnostic);
    }

    fn service_member(&mut self, id: ServiceId, name: Ident) -> Target<'a> {
        if self.role == Some(crate::comps::CodeRole::Default) {
            self.not_in_default(self.c.program.services[id].name, "the service", name.span);
            return Target::Error;
        }
        self.uses_service(id);
        let service = &self.c.services[id];
        match service.members.get(&name.name).copied() {
            Some(ServiceMember::Method(method)) => {
                let func = self.c.program.services[id].methods[method as usize];
                if let Some(def) = self.c.funcs[func].def {
                    self.c.index.refer(name.span, def);
                }
                Target::Service(id, method)
            }
            Some(ServiceMember::Cell(cell)) => {
                if let Some(def) = self.c.service_cells.get(&(id, name.name)) {
                    self.c.index.refer(name.span, *def);
                }
                self.effect(EffectKind::Read(name.name), name.span);
                let ty = self.c.service_cell_type(id, cell);
                // An instance follows the cells of a service like its own.
                let kind = match self.comp() {
                    Some(comp) => ExprKind::Cell(self.c.service_cell(comp, id, cell)),
                    None => ExprKind::ServiceCell(id, cell),
                };
                Target::Value(Expr::new(kind, ty, name.span))
            }
            None => {
                let mut names: Vec<&str> = service.members.keys().map(|n| n.as_str()).collect();
                names.sort_unstable();
                let service = self.c.program.services[id].name;
                let mut diagnostic = Diagnostic::error(
                    "type.unknown_member",
                    name.span,
                    format!("the service `{service}` has no member `{}`", name.name),
                );
                if let Some(better) = similar(name.name.as_str(), names) {
                    diagnostic = diagnostic.fix(
                        FixStatus::Likely,
                        format!("use `{better}`"),
                        name.span,
                        better,
                    );
                }
                self.report(diagnostic);
                Target::Error
            }
        }
    }

    /// A member of a value.
    fn value_member(&mut self, value: Expr, object: &'a ast::Expr, name: Ident) -> Target<'a> {
        if let ExprKind::Cell(cell) = value.kind
            && let Some(target) = self.load_member(cell, name)
        {
            return target;
        }
        if value.ty == TypeTable::ERROR || name.name == Symbol::EMPTY {
            return Target::Error;
        }
        if value.ty == TypeTable::NEVER {
            return Target::Value(value);
        }
        if name.name.as_str().starts_with(|c: char| c.is_ascii_digit()) {
            return self.tuple_part(value, name);
        }
        let found = self.c.value_members(value.ty, name.name, &self.env);
        if found.is_empty() {
            if self.is_entry(&value)
                && let below = self.c.below_optionals(value.ty)
                && let Some(first) = self.c.value_members(below, name.name, &self.env).first()
                && (self.assigning.is_some_and(|a| is_inside(name.span, a))
                    || self.c.changes_value(first))
            {
                self.change_in_entry(value.span, name.span);
                return Target::Error;
            }
            let needs_value =
                self.needs_value.file == name.span.file && self.needs_value.end == name.span.end;
            self.c
                .unknown_member(value.ty, name, true, object.span, needs_value, &self.env);
            return Target::Error;
        }
        self.candidates(value, Object::Written(object), found, name)
    }

    fn tuple_part(&mut self, value: Expr, name: Ident) -> Target<'a> {
        let value = self.without_refinement(value);
        let shown = self.show(value.ty);
        let Ty::Tuple(parts) = self.c.kind(value.ty).clone() else {
            self.report(Diagnostic::error(
                "type.unknown_member",
                name.span,
                format!(
                    "`.{}` is a part of a tuple, and this is a `{shown}`",
                    name.name
                ),
            ));
            return Target::Error;
        };
        let index = name.name.as_str().parse::<usize>().ok();
        let Some((index, ty)) = index.and_then(|i| Some((i, *parts.get(i)?))) else {
            self.report(
                Diagnostic::error(
                    "type.tuple_index",
                    name.span,
                    format!("`{shown}` has no part `.{}`", name.name),
                )
                .note(format!(
                    "parts are counted from 0, so the last one is `.{}`",
                    parts.len().saturating_sub(1)
                )),
            );
            return Target::Error;
        };
        let span = value.span.to(name.span);
        Target::Value(Expr::new(
            ExprKind::Field(Box::new(value), index as u32),
            ty,
            span,
        ))
    }

    /// Goes from a value of a refinement type to the type that has the member, or from a ratio to its number.
    pub(super) fn up_to(&mut self, mut value: Expr, on: TyId) -> Expr {
        while value.ty != on {
            let span = value.span;
            let (how, to) = match self.c.kind(value.ty) {
                Ty::Refined(id) => (Conversion::Refine, self.c.program.refined[*id].base),
                _ if value.ty == TypeTable::RATIO => (Conversion::Retag, TypeTable::FLOAT),
                _ => return value,
            };
            value = Expr::new(ExprKind::Convert(how, Box::new(value)), to, span);
        }
        value
    }

    /// The value without its refinement types.
    pub(super) fn without_refinement(&mut self, value: Expr) -> Expr {
        let base = self.c.underlying(value.ty);
        self.up_to(value, base)
    }

    /// What was found under a name, for a value.
    pub(super) fn candidates(
        &mut self,
        value: Expr,
        object: Object<'a>,
        found: Vec<Candidate>,
        name: Ident,
    ) -> Target<'a> {
        if found.len() > 1 {
            return self.several(Some(value), &found, name);
        }
        let Some(one) = found.into_iter().next() else {
            return Target::Error;
        };
        let span = value.span.to(name.span);
        match one {
            Candidate::Member { id, args, on } => {
                let member = self.c.members[id];
                self.c.index.refer(name.span, member.def);
                let value = self.up_to(value, on);
                match member.kind {
                    MemberKind::Field(index) => {
                        let ty = match self.c.kind(on).clone() {
                            Ty::Struct(id, args) => {
                                let ty = self.c.program.structs[id].fields[index as usize].ty;
                                self.c.subst(ty, &args, None)
                            }
                            _ => TypeTable::ERROR,
                        };
                        Target::Value(Expr::new(ExprKind::Field(Box::new(value), index), ty, span))
                    }
                    MemberKind::Computed(func) => {
                        let args = known_types(&args);
                        let ret = self.c.program.funcs[func].ret;
                        let ty = self.c.subst(ret, &args, None);
                        self.effect(EffectKind::Call(func), name.span);
                        self.mention(Mention::Func(func), name.span);
                        Target::Value(Expr::new(ExprKind::Call(func, args, vec![value]), ty, span))
                    }
                    MemberKind::Func(func) => Target::Func {
                        func,
                        known: args,
                        this: Some(Box::new(value)),
                    },
                    MemberKind::Mutating(func) => Target::Mutating {
                        func,
                        known: args,
                        this: Box::new(value),
                        object,
                    },
                    _ => Target::Error,
                }
            }
            Candidate::Trait {
                of,
                args,
                method,
                on,
            } => {
                let func = self.c.program.traits[of].methods[method as usize];
                if let Some(def) = self.c.funcs[func].def {
                    self.c.index.refer(name.span, def);
                }
                let value = self.up_to(value, on);
                Target::Trait {
                    of,
                    args,
                    method,
                    on,
                    this: Some(Box::new(value)),
                }
            }
            Candidate::With(id, on) => {
                let value = self.up_to(value, on);
                Target::With(id, on, Box::new(value))
            }
            Candidate::CaseName(id, on) => {
                let value = self.up_to(value, on);
                let cases = self.c.program.enums[id].cases.iter().enumerate();
                let arms = cases.map(|(i, case)| Arm {
                    pattern: Pattern::Variant(i as u32, Vec::new()),
                    guard: None,
                    body: Expr::new(ExprKind::Const(Const::Str(case.name)), TypeTable::STR, span),
                });
                let arms = arms.collect();
                Target::Value(Expr::new(
                    ExprKind::Match(Box::new(value), arms),
                    TypeTable::STR,
                    span,
                ))
            }
            Candidate::AllCases(_) => Target::Error,
        }
    }

    /// Several functions with the same name.
    fn several(&mut self, value: Option<Expr>, found: &[Candidate], name: Ident) -> Target<'a> {
        let is_function = |candidate: &Candidate| match candidate {
            Candidate::Member { id, .. } => matches!(
                self.c.members[*id].kind,
                MemberKind::Func(_) | MemberKind::Mutating(_) | MemberKind::Static(_)
            ),
            _ => true,
        };
        if !found.iter().all(is_function) {
            // Only functions can share a name. The declarations have been reported.
            return Target::Error;
        }
        let mut funcs = Vec::new();
        let mut on = None;
        let mut traits = Vec::new();
        for candidate in found {
            match candidate {
                Candidate::Member { id, args, on: ty } => {
                    if let Some(func) = self.c.members[*id].kind.func() {
                        funcs.push((func, args.clone()));
                        on = Some(*ty);
                    }
                }
                Candidate::Trait { of, args, .. } => {
                    traits.push(self.c.show_trait(*of, args));
                }
                _ => {}
            }
        }
        if !traits.is_empty() {
            self.report(
                Diagnostic::error(
                    "trait.overlap",
                    name.span,
                    format!(
                        "`{}` could be the function of {}",
                        name.name,
                        crate::text::list_of_names(traits.iter())
                    ),
                )
                .note("only one of the traits in a bound can have a function with this name"),
            );
            return Target::Error;
        }
        let this = match (value, on) {
            (Some(value), Some(on)) => Some(Box::new(self.up_to(value, on))),
            (value, _) => value.map(Box::new),
        };
        Target::Several { funcs, this }
    }

    /// `Type.name`
    pub(super) fn type_member(&mut self, of: TypeOrName, name: Ident) -> Target<'a> {
        if name.name == Symbol::EMPTY {
            return Target::Error;
        }
        if let TypeOrName::Type(ty) = of
            && let Ty::Refined(id) = *self.c.kind(ty)
        {
            if name.name == sym().from {
                return Target::From(id);
            }
            if name.name == sym().clamp {
                return Target::Clamp(id);
            }
        }
        let found = self.c.type_members(of, name.name, &self.env);
        if found.is_empty() {
            let ty = match of {
                TypeOrName::Type(ty) => ty,
                TypeOrName::Name(def) => {
                    let args = self.c.type_params(def);
                    let args = crate::types::params_of(&args);
                    let args = args.into_iter().map(|t| self.c.ty(t)).collect();
                    self.c.applied(def, args)
                }
            };
            self.c
                .unknown_member(ty, name, false, name.span, false, &self.env);
            return Target::Error;
        }
        self.type_candidates(&found, name, of)
    }

    /// Members of a type that were found under a name.
    fn type_candidates(&mut self, found: &[Candidate], name: Ident, of: TypeOrName) -> Target<'a> {
        let span = name.span;
        let one = match found {
            [one] => one.clone(),
            _ => return self.several(None, found, name),
        };
        match one {
            Candidate::Member { id, args, on } => {
                let member = self.c.members[id];
                self.c.index.refer(span, member.def);
                match member.kind {
                    MemberKind::Const(global) => Target::Value(self.global(global, span)),
                    MemberKind::GenericConst(func) => Target::Func {
                        func,
                        known: args,
                        this: None,
                    },
                    MemberKind::Static(func) => Target::Func {
                        func,
                        known: args,
                        this: None,
                    },
                    MemberKind::Case(case) => match self.c.kind(on) {
                        Ty::Enum(id, _) => {
                            let id = *id;
                            // The block of an enum has its type parameters.
                            Target::Case(id, case, args)
                        }
                        _ => Target::Error,
                    },
                    _ => Target::Error,
                }
            }
            Candidate::Trait {
                of,
                args,
                method,
                on,
            } => {
                let func = self.c.program.traits[of].methods[method as usize];
                if let Some(def) = self.c.funcs[func].def {
                    self.c.index.refer(span, def);
                }
                Target::Trait {
                    of,
                    args,
                    method,
                    on,
                    this: None,
                }
            }
            Candidate::AllCases(id) => {
                let ty = self.c.ty(Ty::Enum(id, Vec::new()));
                let list = self.c.list(ty);
                let count = self.c.program.enums[id].cases.len();
                let cases = (0..count)
                    .map(|i| Expr::new(ExprKind::Variant(i as u32, Vec::new()), ty, span));
                Target::Value(Expr::new(ExprKind::List(cases.collect()), list, span))
            }
            _ => {
                let _ = of;
                Target::Error
            }
        }
    }

    /// `.name`, a member of the type that is expected.
    pub(super) fn implied(&mut self, name: Ident, want: Want) -> Target<'a> {
        if name.name == Symbol::EMPTY {
            return Target::Error;
        }
        let Some(want) = want else {
            if !self.quiet_implied {
                self.report(
                    Diagnostic::error(
                        "type.unknown",
                        name.span,
                        format!("nothing here says which type `.{}` belongs to", name.name),
                    )
                    .note(format!(
                        "write the type before it: `Direction.{}`",
                        name.name
                    )),
                );
            }
            return Target::Error;
        };
        let ty = self.c.below_optionals(want);
        if self.c.has_error(ty) {
            return Target::Error;
        }
        if self.c.is_open(ty) && self.c.head(ty).is_none() {
            return self.implied(name, None);
        }
        let ty = if matches!(self.c.kind(ty), Ty::Refined(_))
            && self
                .c
                .type_members(TypeOrName::Type(ty), name.name, &self.env)
                .is_empty()
        {
            self.c.underlying(ty)
        } else {
            ty
        };
        let found = self
            .c
            .type_members(TypeOrName::Type(ty), name.name, &self.env);
        if found.is_empty() {
            self.unknown_implied(ty, name);
            return Target::Error;
        }
        self.type_candidates(&found, name, TypeOrName::Type(ty))
    }

    fn unknown_implied(&mut self, ty: TyId, name: Ident) {
        let shown = self.show(ty);
        let mut diagnostic = Diagnostic::error(
            "type.unknown_implied",
            name.span,
            format!("`{shown}` has nothing named `.{}`", name.name),
        );
        let names = self.c.member_names(ty, false, &self.env);
        let mut names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
        if let Some(better) = similar(name.name.as_str(), names.iter().copied()) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `.{better}`"),
                name.span,
                better,
            );
        } else if let Some((other, how)) = self.implied_of_similar_type(ty, name) {
            // `.white` where a `Paint` is expected.
            diagnostic = diagnostic
                .note(format!(
                    "`{other}` has it, and becomes a `{shown}` by itself{how}"
                ))
                .fix(
                    FixStatus::Certain,
                    format!("use `{other}.{}`", name.name),
                    Span::new(name.span.file, name.span.start - 1, name.span.start),
                    format!("{other}."),
                );
        } else if names.is_empty() {
            diagnostic = diagnostic.note(format!("a `{shown}` has no cases or constants"));
        } else {
            let more = names.len() > 12;
            names.truncate(12);
            let list = crate::text::list_of_names(names.iter().map(|n| format!(".{n}")));
            diagnostic = diagnostic.note(if more {
                format!("some of what it has: {list}")
            } else {
                format!("it has {list}")
            });
        }
        self.report(diagnostic);
    }

    /// A type that converts to the expected one and has the member.
    fn implied_of_similar_type(&mut self, ty: TyId, name: Ident) -> Option<(String, String)> {
        let from = match self.show(ty).as_str() {
            "Paint" | "Border" => vec![TypeTable::COLOR],
            _ => return None,
        };
        for from in from {
            let found = self
                .c
                .type_members(TypeOrName::Type(from), name.name, &self.env);
            if !found.is_empty() {
                return Some((self.show(from), String::new()));
            }
        }
        None
    }

    // Using a name without calling it

    pub(super) fn use_target(&mut self, target: Target<'a>, want: Want, span: Span) -> Expr {
        let passing = self.passing.take();
        let function = want.map(|w| self.c.below_optionals(w));
        match target {
            Target::Value(value) => self.pass_value(value, passing, span),
            Target::Error => self.error(span),
            Target::Func { func, known, this } => {
                // A constant of a type with type parameters.
                if let crate::decl::Source::Value(_) = self.c.funcs[func].source
                    && this.is_none()
                {
                    return self.generic_const(func, &known, want, span);
                }
                self.func_value(
                    super::func_value::Named::Func(func),
                    known,
                    this,
                    function,
                    passing,
                    span,
                )
            }
            Target::Several { funcs, this } => {
                let wanted = function.map(|w| self.c.kind(w).clone());
                let count = match &wanted {
                    Some(Ty::Func { params, .. }) => Some(params.len()),
                    _ => None,
                };
                let fits = funcs
                    .iter()
                    .find(|(f, _)| Some(self.c.sig(*f).params.len()) == count);
                let (func, known) = fits.unwrap_or(&funcs[0]).clone();
                self.func_value(
                    super::func_value::Named::Func(func),
                    known,
                    this,
                    function,
                    passing,
                    span,
                )
            }
            Target::Trait {
                of,
                args,
                method,
                on,
                this,
            } => {
                let known = args.iter().map(|a| Some(*a)).collect();
                let named = super::func_value::Named::Trait {
                    of,
                    args,
                    method,
                    on,
                };
                self.func_value(named, known, this, function, passing, span)
            }
            Target::Service(id, method) => self.func_value(
                super::func_value::Named::Service(id, method),
                Vec::new(),
                None,
                function,
                passing,
                span,
            ),
            Target::Event(number, sig) => self.event_value(number, &sig, span),
            Target::Reload(cell) => self.reload_value(cell, span),
            Target::Case(id, case, known) => self.case_value(id, case, known, want, span),
            Target::Type(of) => {
                let shown = self.shorten(span);
                let mut diagnostic = Diagnostic::error(
                    "name.not_a_value",
                    span,
                    format!("`{shown}` is a type, not a value"),
                );
                if let TypeOrName::Type(ty) = of
                    && let Ty::Struct(id, _) = self.c.kind(ty)
                {
                    let fields = self.c.program.structs[*id].fields.iter();
                    let fields: Vec<&str> = fields.map(|f| f.name.as_str()).collect();
                    diagnostic = diagnostic.note(format!(
                        "a value is made with `{shown}({})`",
                        fields.join(": …, ") + if fields.is_empty() { "" } else { ": …" }
                    ));
                }
                self.report(diagnostic);
                self.error(span)
            }
            Target::Mutating { func, .. } => {
                let name = self.c.sig(func).name;
                self.report(
                    Diagnostic::error(
                        "name.not_a_value",
                        span,
                        format!(
                            "`{name}` changes the value it is called on, so it can only be called"
                        ),
                    )
                    .note(format!(
                        "a lambda can call it: `() => {}(…)`",
                        self.shorten(span)
                    )),
                );
                self.error(span)
            }
            Target::With(..) | Target::From(_) | Target::Clamp(_) => {
                let shown = self.shorten(span);
                self.report(
                    Diagnostic::error(
                        "name.not_a_value",
                        span,
                        format!("`{shown}` can only be called"),
                    )
                    .note(format!("a lambda can call it: `x => {shown}(x)`")),
                );
                self.error(span)
            }
            Target::Other(id) => {
                if self.c.others[id].is_view() {
                    self.not_a_value(Def::Other(id), span);
                    return self.error(span);
                }
                self.later(span)
            }
            Target::NotAValue(def) => {
                self.not_a_value(def, span);
                self.error(span)
            }
        }
    }

    /// A function value with effects goes where only functions without them may go.
    fn pass_value(&mut self, value: Expr, passing: Option<Passing>, span: Span) -> Expr {
        if let Some(passing) = passing
            && passing.must_be_pure
            && let Ty::Func { is_async, ret, .. } = *self.c.kind(value.ty)
            && (is_async || ret == TypeTable::VOID)
        {
            let shown = self.show(value.ty);
            self.report(
                Diagnostic::error(
                    "effect.hidden",
                    span,
                    format!("a `{shown}` can have effects, and the function called here promises that its parameter has none"),
                )
                .note("only parameters with a type such as `() -> void` take functions with effects"),
            );
        }
        value
    }

    /// `Map.empty` and the like: a constant whose type has type parameters.
    fn generic_const(
        &mut self,
        func: FuncId,
        known: &[Option<TyId>],
        want: Want,
        span: Span,
    ) -> Expr {
        let sig = self.c.sig(func);
        let mut known = known.to_vec();
        known.resize(sig.generics.len(), None);
        if let Some(want) = want {
            let want = self.c.below_optionals(want);
            let mut found = known.clone();
            if self.c.unify(sig.ret, want, &mut found) {
                known = found;
            }
        }
        if known.iter().any(Option::is_none) {
            let shown = self.shorten(span);
            self.unknown_type(span, &format!("`{shown}`"), "`let x: … = …`");
            return self.error(span);
        }
        let args = known_types(&known);
        let ty = self.c.subst(sig.ret, &args, None);
        self.effect(EffectKind::Call(func), span);
        self.mention(Mention::Func(func), span);
        Expr::new(ExprKind::Call(func, args, Vec::new()), ty, span)
    }

    /// A case that is used without parentheses.
    fn case_value(
        &mut self,
        id: EnumId,
        case: u32,
        known: Vec<Option<TyId>>,
        want: Want,
        span: Span,
    ) -> Expr {
        let sig = self.c.case_sig(id, case);
        let count = sig.generics.len();
        let mut known = known;
        known.resize(count, None);
        if let Some(want) = want {
            let below = self.c.below_optionals(want);
            let below = self.c.underlying(below);
            let mut found = known.clone();
            if self.c.unify(sig.ret, below, &mut found) {
                known = found;
            }
        }
        let args = known_types(&known);
        let mut payload = Vec::new();
        for param in &sig.params {
            let ty = self.c.subst(param.ty, &args, None);
            if ty != TypeTable::VOID {
                let name = self.c.program.enums[id].name;
                let shown = self.c.show_params(&sig);
                self.report(
                    Diagnostic::error(
                        "name.not_a_value",
                        span,
                        format!(
                            "the case `{}` of `{name}` has a payload, so it needs one here",
                            sig.name
                        ),
                    )
                    .label(param.span, "declared here")
                    .note(format!("it takes {shown}")),
                );
                return self.error(span);
            }
            payload.push(self.void(span));
        }
        if known.iter().any(Option::is_none) {
            let shown = self.shorten(span);
            let name = self.c.program.enums[id].name;
            self.unknown_type(
                span,
                &format!("`{shown}`"),
                &format!("`let x: {name}<…> = …`"),
            );
            return self.error(span);
        }
        let ty = self.c.ty(Ty::Enum(id, args));
        Expr::new(ExprKind::Variant(case, payload), ty, span)
    }
}

/// Type arguments, with errors for those that nobody knows.
pub(super) fn known_types(known: &[Option<TyId>]) -> Vec<TyId> {
    known
        .iter()
        .map(|k| k.unwrap_or(TypeTable::ERROR))
        .collect()
}
