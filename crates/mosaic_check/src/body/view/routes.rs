//! The routes of an app with the loops around them.
//!
//! A `for` around routes is gone through while the program is built. All lists, addresses and texts of files stand in one body of constant code. What
//! comes out of it are constants: for each route the values in its address, and what the component at this address gets from the loops. A view gets
//! only the number of its item, and looks up the rest, so an address with other data is a page of its own.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{
    BlockId, Cell, CellKind, Code, CompId, Expr, ExprKind, Global, GlobalId, IntTy, Iter, LocalId,
    Pattern, Place, PlaceRoot, Prop, Stmt, StmtKind, Ty, TyId, TypeTable, View,
};
use mosaic_syntax::ast::{self, AppRoute, Ident, StrPart};

use super::super::pattern::Role;
use super::super::{Body, LocalName, Ret, VarId, VarKind};
use super::app::InRoute;
use crate::apps::Address;
use crate::checker::Checker;
use crate::comps::{CellInfo, CodeRole, Sort};
use crate::decl::{Def, ModuleId, TypeParams};
use crate::effects::Effect;
use crate::members::Env;

/// A route of the app, before the constants in it are known.
#[derive(Clone)]
pub(crate) struct Found<'a> {
    pub address: Option<Address<'a>>,
    /// Where the address stands.
    pub span: Span,
    /// The values in the address: a list of texts for each item. `None` if there are none.
    pub values: Option<GlobalId>,
    pub shows: Shows,
    /// It is in a `for`.
    pub is_many: bool,
}

/// What is at an address.
#[derive(Clone, Copy)]
pub(crate) enum Shows {
    /// A view. In a `for`, with the constant that has what each page gets.
    View(CompId, Option<GlobalId>),
    /// A text or bytes, or in a `for` a list of them.
    File(GlobalId),
    /// It is wrong, which was reported.
    Nothing,
}

/// A `for` around a route.
struct Loop {
    /// `None` if the list is wrong.
    iter: Option<Iter>,
    pattern: Pattern,
    span: Span,
}

/// The state while the routes are gone through.
struct Routes<'a> {
    app: Symbol,
    loops: Vec<Loop>,
    found: Vec<Found<'a>>,
    /// Constants whose code uses the variables of the body.
    constants: Vec<GlobalId>,
}

impl<'a> Checker<'a> {
    /// Checks the routes of an app. Gives them with the effects of the code outside of their views.
    pub(crate) fn routes_of(
        &mut self,
        app: Symbol,
        module: ModuleId,
        routes: &'a [AppRoute],
    ) -> (Vec<Found<'a>>, Vec<Effect>) {
        let mut body = Body::new(self, Env::module(module), TypeParams::from([]), None);
        body.is_constant = true;
        body.enter(Ret::Nothing, false);
        let mut state = Routes {
            app,
            loops: Vec::new(),
            found: Vec::new(),
            constants: Vec::new(),
        };
        body.routes(routes, &mut state);
        body.end_names(0);
        let frame = body.leave();
        for id in state.constants {
            self.program.globals[id].value.locals = frame.locals.clone();
        }
        (state.found, frame.effects)
    }
}

impl<'a> Body<'_, 'a> {
    fn routes(&mut self, routes: &'a [AppRoute], state: &mut Routes<'a>) {
        for route in routes {
            match route {
                AppRoute::One(route) => self.route(route, state),
                AppRoute::Each(each) => {
                    let (iter, item) = self.items(&each.list);
                    self.scoped(|b| {
                        let role = Role::Bind(VarKind::Pattern);
                        let lowered = b.pattern(&each.pattern, item, false, role);
                        b.must_always_match(&each.pattern, &lowered, item, false);
                        b.name_item(&each.pattern, &each.list);
                        state.loops.push(Loop {
                            iter,
                            pattern: lowered.ir,
                            span: each.list.span,
                        });
                        b.routes(&each.routes, state);
                        state.loops.pop();
                    });
                }
            }
        }
    }

    fn route(&mut self, route: &'a ast::Route, state: &mut Routes<'a>) {
        let span = route.pattern.span;
        let number = state.found.len() + 1;
        let address = match Address::new(&route.pattern) {
            Ok(address) => address,
            Err(wrong) => {
                self.report(*wrong);
                None
            }
        };
        let is_many = !state.loops.is_empty();
        let values = self.values_in(&route.pattern, number, state);
        let shows = if self.is_file(&route.shows) {
            self.file(route, address.as_ref(), number, state)
        } else {
            let names = address.as_ref().map(Address::names);
            self.page(route, names, number, state)
        };
        state.found.push(Found {
            address,
            span,
            values,
            shows,
            is_many,
        });
    }

    /// Makes the constant with the values in an address.
    fn values_in(
        &mut self,
        pattern: &'a ast::Expr,
        number: usize,
        state: &mut Routes<'a>,
    ) -> Option<GlobalId> {
        let ast::ExprKind::Str(parts) = &pattern.kind else {
            return None;
        };
        let values = parts.iter().filter_map(|part| match part {
            StrPart::Expr(e) => Some(e),
            StrPart::Text(_) => None,
        });
        let values: Vec<Expr> = values
            .map(|e| {
                let value = self.value(e, None);
                self.text_of(value, e.span)
            })
            .collect();
        let is_wrong = values.iter().any(super::super::has_errors);
        if is_wrong || values.is_empty() && state.loops.is_empty() {
            return None;
        }
        let texts = self.c.list(TypeTable::STR);
        let values = Expr::new(ExprKind::List(values), texts, pattern.span);
        let all = self.for_each_item(values, pattern.span, state)?;
        Some(self.hidden(format!("route{number}.values"), all, state))
    }

    /// `{ var out = []; for … { for … { out.push(value) } }; out }`, with the loops around the route.
    fn for_each_item(&mut self, value: Expr, span: Span, state: &Routes<'a>) -> Option<Expr> {
        let ty = value.ty;
        let list = self.c.list(ty);
        let push = self.c.func_named(list, "push")?;
        let out = self.temporary(list, span);
        self.frame().locals[out].mutable = true;
        let place = Place {
            root: PlaceRoot::Local(out),
            path: Vec::new(),
            ty: list,
        };
        let stmt = |kind| Stmt { kind, span };
        let add = ExprKind::CallMut(push, vec![ty], Box::new(place), vec![value]);
        let mut inner = stmt(StmtKind::Expr(Expr::new(add, TypeTable::VOID, span)));
        for around in state.loops.iter().rev() {
            let body = ExprKind::Block(vec![inner], None);
            inner = Stmt {
                kind: StmtKind::For {
                    pattern: around.pattern.clone(),
                    iter: around.iter.clone()?,
                    body: Expr::new(body, TypeTable::VOID, span),
                },
                span: around.span,
            };
        }
        let empty = Expr::new(ExprKind::List(Vec::new()), list, span);
        let result = Expr::new(ExprKind::Local(out), list, span);
        let stmts = vec![stmt(StmtKind::Let(out, empty)), inner];
        let all = ExprKind::Block(stmts, Some(Box::new(result)));
        Some(Expr::new(all, list, span))
    }

    /// Makes a constant that no code of the program can name.
    fn hidden(&mut self, name: String, value: Expr, state: &mut Routes<'a>) -> GlobalId {
        let id = self.c.program.globals.push(Global {
            name: Symbol::new(&name),
            ty: value.ty,
            span: value.span,
            value: Code::constant(value),
        });
        state.constants.push(id);
        id
    }

    // Files

    /// Whether a route gives a value, which makes it a file, and no view.
    fn is_file(&mut self, shows: &ast::Expr) -> bool {
        let shows = without_parens(shows);
        let module = self.env.module;
        match &shows.kind {
            // Views can't stand in these, and it is said for views what is wrong.
            ast::ExprKind::Error | ast::ExprKind::If(..) | ast::ExprKind::Match(..) => false,
            ast::ExprKind::Name(name) => !self.names_view(module, *name),
            ast::ExprKind::Call(call) => match &call.callee.kind {
                ast::ExprKind::Name(name) => !self.names_view(module, *name),
                ast::ExprKind::Member { object, name, .. } => {
                    let ast::ExprKind::Name(of) = object.kind else {
                        return true;
                    };
                    if self.is_near(of) {
                        return true;
                    }
                    let def = self.c.lookup(module, of).map(|e| e.def);
                    if let Some(inside) = def.and_then(Def::inside) {
                        let found = self.c.names_in(inside).get(&name.name).map(|e| e.def);
                        return !self.is_view_def(found, name.name);
                    }
                    match def {
                        Some(Def::Error) => false,
                        Some(_) => true,
                        None => !looks_like_view(name.name),
                    }
                }
                _ => true,
            },
            _ => true,
        }
    }

    fn names_view(&mut self, module: ModuleId, name: Symbol) -> bool {
        if self.is_near(name) {
            return false;
        }
        let found = self.c.lookup(module, name).map(|e| e.def);
        self.is_view_def(found, name)
    }

    fn is_view_def(&self, def: Option<Def>, name: Symbol) -> bool {
        match def {
            Some(Def::Other(id)) => self.c.others[id].is_view(),
            Some(Def::Error) => true,
            Some(_) => false,
            None => looks_like_view(name),
        }
    }

    fn file(
        &mut self,
        route: &'a ast::Route,
        address: Option<&Address<'a>>,
        number: usize,
        state: &mut Routes<'a>,
    ) -> Shows {
        if let Some(name) = address.and_then(|address| address.names().first().copied()) {
            self.report(
                Diagnostic::error(
                    "route.file_name",
                    route.pattern.span,
                    format!("a route that gives a text is a file, so its address can't have the name `{name}`"),
                )
                .note("files are written when the program is built: `for post in posts { route \"/${post.name}.txt\" => post.text }`"),
            );
            self.value(&route.shows, None);
            return Shows::Nothing;
        }
        let span = route.shows.span;
        let value = self.value(&route.shows, None);
        let value = self.without_refinement(value);
        if super::super::has_errors(&value) || self.c.has_error(value.ty) {
            return Shows::Nothing;
        }
        let is_right = match *self.c.kind(value.ty) {
            Ty::Str => true,
            Ty::List(item) => matches!(self.c.kind(item), Ty::Int(IntTy::U8)),
            _ => false,
        };
        if !is_right {
            self.report_kind(value.ty, span);
            return Shows::Nothing;
        }
        let content = match state.loops.is_empty() {
            true => value,
            false => match self.for_each_item(value, span, state) {
                Some(all) => all,
                None => return Shows::Nothing,
            },
        };
        Shows::File(self.hidden(format!("route{number}.content"), content, state))
    }

    /// Says that a value is nothing that a route can give.
    fn report_kind(&mut self, ty: TyId, span: Span) {
        let shown = self.show(ty);
        let message = format!(
            "a route shows a view, or is a file with a text or `Bytes`, and this is of the type `{shown}`"
        );
        let diagnostic = Diagnostic::error("route.kind", span, message);
        let has_json = matches!(
            self.c.kind(ty),
            Ty::List(_) | Ty::Map(..) | Ty::Struct(..) | Ty::Tuple(_)
        );
        let text = self.c.text(span);
        let diagnostic = match has_json && !text.contains('\n') {
            true => diagnostic.note(format!("`json.encode({text})` makes a text of it")),
            false => diagnostic,
        };
        self.report(diagnostic);
    }

    // Views

    /// Makes the component for a route with a view.
    fn page(
        &mut self,
        route: &'a ast::Route,
        names: Option<Vec<Symbol>>,
        number: usize,
        state: &mut Routes<'a>,
    ) -> Shows {
        let module = self.env.module;
        let name = Ident {
            name: Symbol::new(&format!("route{number}")),
            span: route.pattern.span,
        };
        let vars = self.loop_vars();
        let items = match state.loops.is_empty() {
            true => None,
            false => self.values_of_loops(&vars, name.span, number, state),
        };
        let is_wrong = !state.loops.is_empty() && items.is_none();
        let comp = self.c.part_of_app(state.app, name, module, Sort::Made);
        let given = |c: &mut Checker<'a>, name: Symbol, ty: TyId| {
            let cell = Cell {
                name,
                ty,
                kind: CellKind::Prop,
                block: None,
                span: route.pattern.span,
            };
            let cell = c.new_cell(comp, cell, CellInfo::done(module));
            let prop = Prop {
                cell,
                default: None,
            };
            c.program.comps[comp].props.push(prop);
            cell
        };
        // No name in a pattern begins with an upper-case letter.
        let place =
            (!state.loops.is_empty()).then(|| given(self.c, Symbol::new("Item"), TypeTable::INT));
        let cells: Vec<_> = (names.iter().flatten())
            .map(|name| (*name, given(self.c, *name, TypeTable::STR)))
            .collect();
        let bound: Vec<_> = (vars.iter())
            .map(|var| {
                let var = &self.vars[*var];
                (var.name, var.span, var.ty, var.def)
            })
            .collect();
        let from = self.c.index.references.len();

        let mut body = self.c.comp_body(comp, module);
        body.role = Some(CodeRole::View);
        body.route = Some(InRoute::new(cells, route.pattern.span, names.is_none()));
        match place {
            None => body.route_view(BlockId(0), &route.shows),
            Some(place) => {
                let inner = body.c.new_block(comp, Some(BlockId(0)));
                body.binding = Some(inner);
                let mut patterns: Vec<Pattern> = (bound.iter())
                    .map(|(name, span, ty, def)| {
                        Pattern::Bind(body.bind_again(*name, *span, *ty, *def))
                    })
                    .collect();
                body.binding = None;
                body.are_items(inner);
                body.route_view(inner, &route.shows);
                let pattern = match patterns.len() {
                    0 => Pattern::Any,
                    1 => patterns.remove(0),
                    _ => Pattern::Tuple(patterns),
                };
                if let Some(items) = items {
                    let number = Expr::new(ExprKind::Cell(place), TypeTable::INT, name.span);
                    let view = body.c.one_item(items, number, pattern, inner, name.span);
                    body.c.program.comps[comp].blocks[BlockId(0)]
                        .views
                        .extend(view);
                }
            }
        }
        body.end_names(0);

        // What the view uses counts for the names of the loops.
        for (var, (_, _, _, def)) in vars.iter().zip(&bound) {
            let mut uses = self.c.index.references[from..].iter();
            if uses.any(|(_, to)| to == def) {
                self.vars[*var].used = true;
            }
        }
        match is_wrong {
            true => Shows::Nothing,
            false => Shows::View(comp, items),
        }
    }

    /// The names that the loops around a route give, each with its innermost meaning.
    fn loop_vars(&self) -> Vec<VarId> {
        let mut vars: Vec<VarId> = Vec::new();
        for (name, what) in self.names.iter().rev() {
            let LocalName::Var(var) = what else {
                continue;
            };
            if !vars.iter().any(|var| self.vars[*var].name == *name) {
                vars.push(*var);
            }
        }
        vars.reverse();
        vars
    }

    /// Makes the constant with what each page gets from the loops: the value of the only name, or a tuple.
    fn values_of_loops(
        &mut self,
        vars: &[VarId],
        span: Span,
        number: usize,
        state: &mut Routes<'a>,
    ) -> Option<GlobalId> {
        let values = vars.iter().map(|var| {
            let var = &self.vars[*var];
            let local: LocalId = var.local;
            Expr::new(ExprKind::Local(local), var.ty, var.span)
        });
        let mut values: Vec<Expr> = values.collect();
        if values.iter().any(|value| self.c.has_error(value.ty)) {
            return None;
        }
        let item = match values.len() {
            0 => Expr::new(
                ExprKind::Const(mosaic_ir::Const::Bool(true)),
                TypeTable::BOOL,
                span,
            ),
            1 => values.remove(0),
            _ => {
                let ty = Ty::Tuple(values.iter().map(|value| value.ty).collect());
                let ty = self.c.ty(ty);
                Expr::new(ExprKind::Tuple(values), ty, span)
            }
        };
        let all = self.for_each_item(item, span, state)?;
        Some(self.hidden(format!("route{number}.items"), all, state))
    }
}

impl Checker<'_> {
    /// `for pattern in [items[number]] key number { … }`: an item with another number is another instance.
    fn one_item(
        &mut self,
        items: GlobalId,
        number: Expr,
        pattern: Pattern,
        body: BlockId,
        span: Span,
    ) -> Option<View> {
        let list = self.program.globals[items].ty;
        let Ty::List(item) = *self.kind(list) else {
            return None;
        };
        let at = self.lang.list_at?;
        let items = Expr::new(ExprKind::Global(items), list, span);
        let one = ExprKind::Call(at, vec![item], vec![items, number.clone()]);
        let one = ExprKind::List(vec![Expr::new(one, item, span)]);
        Some(View::For {
            iter: Code::constant(Expr::new(one, list, span)),
            range: None,
            pattern,
            key: Some(Code::constant(number)),
            body,
            span,
        })
    }
}

fn without_parens(mut e: &ast::Expr) -> &ast::Expr {
    while let ast::ExprKind::Paren(inner) = &e.kind {
        e = inner;
    }
    e
}

/// Whether an unknown name was most likely meant for a component.
fn looks_like_view(name: Symbol) -> bool {
    name.as_str().starts_with(|c: char| c.is_uppercase())
}
