//! What specs need besides their own code: functions about components, and what `given` can say.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::visit::{Visitor, VisitorMut, read, write};
use mosaic_ir::{
    CellId, CellKind, Code, CompId, Expr, ExprKind, Func, FuncBody, FuncId, Program, Ty, TyId,
    TypeTable,
};
use mosaic_syntax::ast::{self, TypeKind};

use crate::checker::Checker;
use crate::decl::{Def, FuncInfo, ModuleId, Owner, ParamSig, TypeDef, TypeParams};
use crate::hash::{Map, Set};

/// Stands for the component in the types of states and turns, in functions that are about any component.
pub(crate) const ANY: CompId = CompId::ANY;

/// What the parameter of a function wants, if that is something that only specs have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Takes {
    /// Something that all code has.
    Value,
    /// `ViewFacts`, or something with it.
    View,
    /// `Component`
    Component,
}

impl<'a> Checker<'a> {
    /// Notes which parameters of a function are for views and components. `before` counts the locals before them.
    pub fn takes_views_of(
        &mut self,
        id: FuncId,
        ast: &[ast::Param],
        params: &[ParamSig],
        before: usize,
        module: ModuleId,
    ) {
        let mut takes = vec![Takes::Value; before];
        for (param, written) in params.iter().zip(ast) {
            let is_component = written
                .ty
                .as_ref()
                .is_some_and(|ty| self.is_component_type(ty, module, 0));
            takes.push(match () {
                () if param.ty == TypeTable::VIEW_REF && is_component => Takes::Component,
                () if self.holds_facts(param.ty) => Takes::View,
                () => Takes::Value,
            });
        }
        if takes.iter().any(|t| *t != Takes::Value) {
            self.takes_views.insert(id, takes);
        }
    }

    /// Whether a type is written as `Component`, or with another name for it.
    fn is_component_type(&mut self, ty: &ast::Type, module: ModuleId, depth: usize) -> bool {
        let TypeKind::Named(path, _) = &ty.kind else {
            return false;
        };
        let [name] = path.parts[..] else {
            return false;
        };
        match self.lookup(module, name.name).map(|entry| entry.def) {
            Some(Def::Type(TypeDef::Component)) => true,
            Some(Def::Type(TypeDef::Alias(id))) if depth < 10 => {
                let alias = &self.aliases[id];
                let (ast, module) = (alias.ast, alias.module);
                let ty = ast.ty.as_ref();
                ty.is_some_and(|ty| self.is_component_type(ty, module, depth + 1))
            }
            _ => false,
        }
    }

    /// Whether views, states or turns are a part of a type.
    fn holds_facts(&self, ty: TyId) -> bool {
        match self.kind(ty) {
            Ty::ViewRef | Ty::StateRef(_) | Ty::TransitionRef(_) => true,
            other => {
                let mut found = false;
                crate::checker::each_part(other, &mut |part| found |= self.holds_facts(part));
                found
            }
        }
    }

    /// Finishes specs when all code is there.
    pub fn finish_specs(&mut self) {
        self.what_is_given();
        self.states_of_any();
    }

    // Functions about the states of any component

    /// Gives each component its own copy of the functions that ask it for its states: their types name the component.
    fn states_of_any(&mut self) {
        let about = self.about_states();
        if about.is_empty() {
            return;
        }
        let mut copies = Copies {
            about: &about,
            comp: ANY,
            known: Map::default(),
            open: Vec::new(),
            next: self.program.funcs.len() as u32,
        };
        let mut made: Vec<(FuncId, FuncId, Func)> = Vec::new();
        for comp in self.program.comps.indices() {
            copies.comp = comp;
            let mut specs = std::mem::take(&mut self.program.comps[comp].specs);
            specs.iter_mut().for_each(|spec| copies.spec(spec));
            self.program.comps[comp].specs = specs;
            while let Some((of, id)) = copies.open.pop() {
                let mut func = self.program.funcs[of].clone();
                copies.func(&mut func);
                let mut types = Types {
                    checker: self,
                    comp,
                };
                types.func(&mut func);
                made.push((id, of, func));
            }
        }
        made.sort_by_key(|(id, ..)| *id);
        for (id, of, func) in made {
            let module = self.funcs[of].module;
            let info = FuncInfo::made(module, Owner::Made, TypeParams::from([]));
            self.funcs.push(info);
            let same = self.program.funcs.push(func);
            debug_assert_eq!(id, same);
        }
        // What is left of the functions themselves is their head.
        for id in about {
            let func = &mut self.program.funcs[id];
            func.body = FuncBody::None;
            let given = (func.captures + func.params) as usize;
            func.locals.raw.truncate(given);
            for local in &mut func.locals.raw {
                if mentions_any(&self.program.types, local.ty) {
                    local.ty = TypeTable::ERROR;
                }
            }
        }
    }

    /// The functions with states of any component in their code, and those that use them.
    fn about_states(&self) -> Set<FuncId> {
        let mut uses: Map<FuncId, Vec<FuncId>> = Map::default();
        let mut found: Set<FuncId> = Set::default();
        let mut open = Vec::new();
        for (id, func) in self.program.funcs.iter_enumerated() {
            let mut look = Look {
                program: &self.program,
                funcs: Vec::new(),
                has_any: false,
            };
            look.func(func);
            for used in look.funcs {
                uses.entry(used).or_default().push(id);
            }
            if look.has_any && found.insert(id) {
                open.push(id);
            }
        }
        while let Some(id) = open.pop() {
            for user in uses.get(&id).into_iter().flatten() {
                // Those of components are checked where they are.
                if found.insert(*user) {
                    open.push(*user);
                }
            }
        }
        found
    }

    // `given`

    /// Reports conditions that use what the component decides itself.
    fn what_is_given(&mut self) {
        for comp in self.program.comps.indices().collect::<Vec<_>>() {
            let mut wrong: Vec<(Span, Symbol, Vec<Symbol>)> = Vec::new();
            for spec in &self.program.comps[comp].specs {
                for given in &spec.givens {
                    let mut own = Own {
                        program: &self.program,
                        comp,
                        seen: Set::default(),
                        path: Vec::new(),
                        found: None,
                        at: None,
                    };
                    own.code(given);
                    wrong.extend(own.found);
                }
            }
            for (span, state, path) in wrong {
                self.report_given(comp, span, state, &path);
            }
        }
    }

    fn report_given(&mut self, comp: CompId, span: Span, state: Symbol, path: &[Symbol]) {
        let name = self.program.comps[comp].name;
        let mut diagnostic = Diagnostic::error(
            "spec.given",
            span,
            match path.first() {
                None => format!("`{state}` is a state, which `{name}` decides itself"),
                Some(first) => {
                    format!(
                        "`{first}` depends on the state `{state}`, which `{name}` decides itself"
                    )
                }
            },
        );
        if let [first, rest @ ..] = path
            && !rest.is_empty()
        {
            let rest = rest.iter().chain([&state]);
            let rest: Vec<String> = rest.map(|name| format!("`{name}`")).collect();
            diagnostic = diagnostic.note(format!("`{first}` uses {}", rest.join(", which uses ")));
        }
        self.report(diagnostic.note(
            "`given` says what comes from outside; what a state can be is something to `assert`",
        ));
    }
}

/// Finds what functions use, and whether a type in one mentions the states of any component.
struct Look<'p> {
    program: &'p Program,
    funcs: Vec<FuncId>,
    has_any: bool,
}

impl Visitor for Look<'_> {
    fn ty(&mut self, id: &TyId) {
        self.has_any |= mentions_any(&self.program.types, *id);
    }

    fn func_id(&mut self, id: &FuncId, args: Option<&Vec<TyId>>) {
        self.funcs.push(*id);
        read::walk_type_args(self, args);
    }
}

fn mentions_any(types: &TypeTable, ty: TyId) -> bool {
    match types.get(ty) {
        Ty::StateRef(comp) | Ty::TransitionRef(comp) => *comp == ANY,
        other => {
            let mut found = false;
            crate::checker::each_part(other, &mut |part| found |= mentions_any(types, part));
            found
        }
    }
}

/// Puts the copies for a component in the place of functions about any.
struct Copies<'s> {
    about: &'s Set<FuncId>,
    comp: CompId,
    known: Map<(FuncId, CompId), FuncId>,
    /// Those that still have to be made, with their new ids.
    open: Vec<(FuncId, FuncId)>,
    next: u32,
}

impl VisitorMut for Copies<'_> {
    fn func_id(&mut self, id: &mut FuncId, args: Option<&mut Vec<TyId>>) {
        write::walk_type_args(self, args);
        if !self.about.contains(id) {
            return;
        }
        let of = *id;
        *id = *self.known.entry((of, self.comp)).or_insert_with(|| {
            let new = FuncId(self.next);
            self.next += 1;
            self.open.push((of, new));
            new
        });
    }
}

/// Gives the types in a copy their component.
struct Types<'c, 'a> {
    checker: &'c mut Checker<'a>,
    comp: CompId,
}

impl Types<'_, '_> {
    fn of(&mut self, ty: TyId) -> TyId {
        if !mentions_any(&self.checker.program.types, ty) {
            return ty;
        }
        let new = match self.checker.kind(ty).clone() {
            Ty::StateRef(_) => Ty::StateRef(self.comp),
            Ty::TransitionRef(_) => Ty::TransitionRef(self.comp),
            Ty::Optional(a) => Ty::Optional(self.of(a)),
            Ty::List(a) => Ty::List(self.of(a)),
            Ty::Set(a) => Ty::Set(self.of(a)),
            Ty::Map(a, b) => Ty::Map(self.of(a), self.of(b)),
            Ty::Tuple(parts) => Ty::Tuple(self.all(&parts)),
            Ty::Struct(id, args) => Ty::Struct(id, self.all(&args)),
            Ty::Enum(id, args) => Ty::Enum(id, self.all(&args)),
            Ty::Func {
                is_async,
                params,
                ret,
            } => Ty::Func {
                is_async,
                params: self.all(&params),
                ret: self.of(ret),
            },
            other => other,
        };
        self.checker.ty(new)
    }

    fn all(&mut self, types: &[TyId]) -> Vec<TyId> {
        types.iter().map(|ty| self.of(*ty)).collect()
    }
}

impl VisitorMut for Types<'_, '_> {
    fn ty(&mut self, id: &mut TyId) {
        *id = self.of(*id);
    }
}

/// Looks for something that a component decides itself in what a `given` uses.
struct Own<'p> {
    program: &'p Program,
    comp: CompId,
    seen: Set<Used>,
    /// What leads from the condition to the code that is looked at.
    path: Vec<Symbol>,
    /// The place in the condition, the state, and what leads to it.
    found: Option<(Span, Symbol, Vec<Symbol>)>,
    /// The part of the condition that is looked at, inside of something that it uses.
    at: Option<Span>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Used {
    Cell(CellId),
    Func(FuncId),
}

impl Own<'_> {
    fn uses(&mut self, what: Used, name: Symbol, span: Span, f: impl FnOnce(&mut Self)) {
        if !self.seen.insert(what) {
            return;
        }
        let before = self.at;
        self.at.get_or_insert(span);
        self.path.push(name);
        f(self);
        self.path.pop();
        self.at = before;
    }

    fn uses_func(&mut self, id: FuncId, span: Span) {
        let func = &self.program.funcs[id];
        // The others can't know states.
        if func.owner.is_none_or(|(comp, _)| comp != self.comp) {
            return;
        }
        // `Counter.low` is `low` in the component itself.
        let name = func.name.as_str();
        let name = Symbol::new(name.rsplit('.').next().unwrap_or(name));
        self.uses(Used::Func(id), name, span, |own| own.func(func));
    }

    fn uses_cell(&mut self, id: CellId, span: Span) {
        let cell = &self.program.comps[self.comp].cells[id];
        match &cell.kind {
            CellKind::State(_)
            | CellKind::Async { .. }
            | CellKind::LastValue(_)
            | CellKind::Service(..) => {
                let at = self.at.unwrap_or(span);
                self.found = Some((at, cell.name, self.path.clone()));
            }
            CellKind::Computed(code) | CellKind::Let(code) => {
                self.uses(Used::Cell(id), cell.name, span, |own| own.code(code));
            }
            _ => {}
        }
    }
}

impl Visitor for Own<'_> {
    fn code(&mut self, code: &Code) {
        self.expr(&code.expr);
    }

    fn expr(&mut self, e: &Expr) {
        if self.found.is_some() {
            return;
        }
        match &e.kind {
            ExprKind::Cell(cell) => self.uses_cell(*cell, e.span),
            ExprKind::Call(func, ..)
            | ExprKind::Closure(func, _)
            | ExprKind::Background(func, _) => self.uses_func(*func, e.span),
            _ => {}
        }
        read::walk_expr(self, e);
    }
}
