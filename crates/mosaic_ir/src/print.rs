//! Programs as text, for golden tests and debugging.
//!
//! The text only depends on the program: the same program always prints the same. It reads like Mosaic where that is possible, and shows what
//! source leaves out. Functions are written `name#id`. Locals and cells go by name (cells with `@` in front), with `.id` added when the name occurs more than
//! once and `%id` when there is none.

use std::fmt::Write as _;

use mosaic_base::{BitSet, IndexVec, Symbol};

use crate::{
    Attr, BinaryOp, BlockId, CellId, CellKind, Code, CompId, CompKind, CompUse, Component, Const,
    Conversion, Dim, Expr, ExprKind, Func, FuncBody, FuncId, GenericParam, Handler, HandlerEvent,
    IntTy, Iter, JsonOp, Local, LocalId, Node, Pattern, PatternVar, Place, PlaceRoot, PlaceStep,
    Program, Provided, Rule, Stmt, StmtKind, StyleCond, Ty, TyId, UnaryOp, View,
};

/// A whole program.
pub fn program(program: &Program) -> String {
    let mut p = Printer::new(program);
    p.program();
    p.out
}

/// One function.
pub fn func(program: &Program, id: FuncId) -> String {
    let mut p = Printer::new(program);
    p.func(id);
    p.out
}

/// One component.
pub fn component(program: &Program, id: CompId) -> String {
    let mut p = Printer::new(program);
    p.component(id);
    p.out
}

/// An expression using these locals, inside of `comp` when given.
pub fn expr(
    program: &Program,
    comp: Option<CompId>,
    locals: &IndexVec<LocalId, Local>,
    expr: &Expr,
) -> String {
    let mut p = Printer::new(program);
    p.comp = comp;
    p.with_locals(locals, |p| p.expr(expr));
    p.out
}

/// A type as in source: `List<int>?`, `(Track) -> void`.
pub fn ty(program: &Program, id: TyId) -> String {
    let mut out = String::new();
    write_ty(program, id, &mut out);
    out
}

fn write_ty(program: &Program, id: TyId, out: &mut String) {
    let list = |out: &mut String, items: &[TyId]| {
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_ty(program, *item, out);
        }
    };
    let named = |out: &mut String, name: &str, args: &[TyId]| {
        out.push_str(name);
        if !args.is_empty() {
            out.push('<');
            list(out, args);
            out.push('>');
        }
    };
    match program.types.get(id) {
        Ty::Error => out.push_str("<error>"),
        Ty::Never => out.push_str("never"),
        Ty::Void => out.push_str("void"),
        Ty::Bool => out.push_str("bool"),
        Ty::Char => out.push_str("char"),
        Ty::Str => out.push_str("string"),
        Ty::Color => out.push_str("Color"),
        Ty::Int(int) => out.push_str(int.name()),
        Ty::Float32 => out.push_str("float32"),
        Ty::Float => out.push_str("float"),
        Ty::Dim(dim) => out.push_str(dim.name()),
        Ty::View => out.push_str("View"),
        Ty::Optional(inner) => {
            let parens = matches!(program.types.get(*inner), Ty::Func { .. });
            if parens {
                out.push('(');
            }
            write_ty(program, *inner, out);
            out.push_str(if parens { ")?" } else { "?" });
        }
        Ty::Tuple(parts) => {
            out.push('(');
            list(out, parts);
            out.push(')');
        }
        Ty::List(item) => named(out, "List", &[*item]),
        Ty::Map(key, value) => named(out, "Map", &[*key, *value]),
        Ty::Set(item) => named(out, "Set", &[*item]),
        Ty::Struct(id, args) => named(out, program.structs[*id].name.as_str(), args),
        Ty::Enum(id, args) => named(out, program.enums[*id].name.as_str(), args),
        Ty::Refined(id) => out.push_str(program.refined[*id].name.as_str()),
        Ty::Func {
            is_async,
            params,
            ret,
        } => {
            out.push_str(if *is_async { "async (" } else { "(" });
            list(out, params);
            out.push_str(") -> ");
            write_ty(program, *ret, out);
        }
        Ty::Task(result) => named(out, "Task", &[*result]),
        Ty::Opaque(id) => out.push_str(program.opaques[*id].name.as_str()),
        Ty::Service(service, comp) => {
            let _ = write!(
                out,
                "{} as {}",
                program.comps[*comp].name, program.services[*service].name
            );
        }
        Ty::Rendered(comp) => {
            let _ = write!(out, "rendered {}", program.comps[*comp].name);
        }
        Ty::ViewRef => out.push_str("view in spec"),
        Ty::StateRef(comp) => {
            let _ = write!(out, "state of {}", program.comps[*comp].name);
        }
        Ty::TransitionRef(comp) => {
            let _ = write!(out, "transition of {}", program.comps[*comp].name);
        }
        Ty::Param(_, name) => out.push_str(name.as_str()),
        Ty::SelfTy => out.push_str("Self"),
        Ty::Infer(n) => {
            let _ = write!(out, "?{n}");
        }
    }
}

struct Printer<'a> {
    program: &'a Program,
    out: String,
    indent: usize,
    comp: Option<CompId>,
    locals: &'a [Local],
}

/// Writes formatted text to the printer.
macro_rules! put {
    ($p:expr, $($arg:tt)*) => {{ let _ = write!($p.out, $($arg)*); }};
}

impl<'a> Printer<'a> {
    fn new(program: &'a Program) -> Self {
        Self {
            program,
            out: String::new(),
            indent: 0,
            comp: None,
            locals: &[],
        }
    }

    fn with_locals<'b>(
        &mut self,
        locals: &'b IndexVec<LocalId, Local>,
        f: impl FnOnce(&mut Printer<'b>),
    ) where
        'a: 'b,
    {
        let mut inner = Printer {
            program: self.program,
            out: std::mem::take(&mut self.out),
            indent: self.indent,
            comp: self.comp,
            locals: &locals.raw,
        };
        f(&mut inner);
        self.out = inner.out;
    }

    fn line(&mut self) {
        self.out.push('\n');
        for _ in 0..self.indent {
            self.out.push_str("  ");
        }
    }

    /// Items between braces, one per line; `{}` when there are none.
    fn braces<T>(&mut self, items: impl IntoIterator<Item = T>, mut f: impl FnMut(&mut Self, T)) {
        self.out.push('{');
        self.indent += 1;
        let mut any = false;
        for item in items {
            any = true;
            self.line();
            f(self, item);
        }
        self.indent -= 1;
        if any {
            self.line();
        }
        self.out.push('}');
    }

    fn commas<T>(&mut self, items: impl IntoIterator<Item = T>, mut f: impl FnMut(&mut Self, T)) {
        for (i, item) in items.into_iter().enumerate() {
            if i > 0 {
                self.out.push_str(", ");
            }
            f(self, item);
        }
    }

    fn ty(&mut self, id: TyId) {
        write_ty(self.program, id, &mut self.out);
    }

    fn generics(&mut self, generics: &[GenericParam]) {
        if generics.is_empty() {
            return;
        }
        self.out.push('<');
        self.commas(generics, |p, g| {
            put!(p, "{}", g.name);
            for (i, (of, args)) in g.bounds.iter().enumerate() {
                p.out.push_str(if i == 0 { ": " } else { " + " });
                put!(p, "{}", p.program.traits[*of].name);
                p.type_args(args);
            }
        });
        self.out.push('>');
    }

    fn type_args(&mut self, args: &[TyId]) {
        if !args.is_empty() {
            self.out.push('<');
            self.commas(args, |p, ty| p.ty(*ty));
            self.out.push('>');
        }
    }

    // Names

    fn func_name(&mut self, id: FuncId) {
        match self.program.funcs.get(id) {
            Some(f) => put!(self, "{}#{}", f.name, id.0),
            None => put!(self, "?#{}", id.0),
        }
    }

    fn local(&mut self, id: LocalId) {
        let names = self.locals.iter().map(|l| l.name);
        self.name("", names, id.0 as usize);
    }

    fn cell(&mut self, id: CellId) {
        match self.comp {
            Some(comp) => self.cell_of(comp, id),
            None => put!(self, "@%{}", id.0),
        }
    }

    fn cell_of(&mut self, comp: CompId, id: CellId) {
        let names = self.program.comps[comp].cells.iter().map(|c| c.name);
        self.name("@", names, id.0 as usize);
    }

    fn name(&mut self, prefix: &str, names: impl Iterator<Item = Symbol> + Clone, index: usize) {
        match names.clone().nth(index) {
            Some(name) if !name.is_empty() => {
                put!(self, "{prefix}{name}");
                if names.filter(|n| *n == name).count() > 1 {
                    put!(self, ".{index}");
                }
            }
            _ => put!(self, "{prefix}%{index}"),
        }
    }

    // Declarations

    fn program(&mut self) {
        let program = self.program;
        for s in &program.structs {
            put!(self, "struct {}", s.name);
            self.generics(&s.generics);
            self.out.push(' ');
            self.braces(&s.fields, |p, field| {
                put!(p, "{}: ", field.name);
                p.ty(field.ty);
                if let Some(default) = &field.default {
                    p.out.push_str(" = ");
                    p.code(default);
                }
            });
            self.out.push('\n');
        }
        for e in &program.enums {
            put!(self, "enum {}", e.name);
            self.generics(&e.generics);
            self.out.push(' ');
            self.braces(&e.cases, |p, case| {
                put!(p, "{}", case.name);
                if !case.payload.is_empty() {
                    p.out.push('(');
                    p.commas(&case.payload, |p, (name, ty)| {
                        if let Some(name) = name {
                            put!(p, "{name}: ");
                        }
                        p.ty(*ty);
                    });
                    p.out.push(')');
                }
            });
            self.out.push('\n');
        }
        for r in &program.refined {
            put!(self, "type {} = ", r.name);
            self.ty(r.base);
            self.out.push_str(" where ");
            self.func_name(r.condition);
            self.out.push('\n');
        }
        for o in &program.opaques {
            put!(self, "opaque {}", o.name);
            if let Some(foreign) = &o.foreign {
                put!(self, " = {foreign:?}");
            }
            if let Some(close) = o.close {
                self.out.push_str(" close ");
                self.func_name(close);
            }
            self.out.push('\n');
        }
        self.traits();
        for (i, g) in program.globals.iter().enumerate() {
            put!(self, "const {}#{i}: ", g.name);
            self.ty(g.ty);
            self.out.push_str(" = ");
            self.code(&g.value);
            self.out.push('\n');
        }
        self.themes();
        for s in &program.services {
            put!(self, "service {}", s.name);
            if let Some(default) = s.default {
                put!(self, " default {}", program.comps[default].path);
            }
            self.out.push(' ');
            let cells = s.cells.iter().map(Err);
            self.braces(s.methods.iter().map(Ok).chain(cells), |p, item| match item {
                Ok(method) => p.func_name(*method),
                Err((name, ty)) => {
                    put!(p, "{name}: ");
                    p.ty(*ty);
                }
            });
            self.out.push('\n');
        }
        for e in &program.externs {
            put!(self, "extern {} {:?}", e.lang, e.source);
            for (name, value) in &e.options {
                put!(self, " {name} {value:?}");
            }
            self.out.push(' ');
            self.braces(&e.funcs, |p, f| {
                p.func_name(f.func);
                if let Some(foreign) = &f.foreign {
                    put!(p, " = {foreign:?}");
                }
                if f.outs.contains(&true) {
                    put!(p, " outs {:?}", f.outs);
                }
            });
            self.out.push('\n');
        }
        for k in &program.kernels {
            self.out.push_str("kernel ");
            self.func_name(k.func);
            self.out.push_str(" = ");
            self.func_name(k.reference);
            put!(self, " verify {:?}", k.verify);
            if let Some(keep) = k.keep {
                put!(self, " keep {keep:?}");
            }
            for (target, func) in &k.impls {
                put!(self, ", {target}: ");
                self.func_name(*func);
            }
            self.out.push('\n');
        }
        for id in program.funcs.indices() {
            self.func(id);
        }
        for id in program.comps.indices() {
            self.component(id);
        }
        self.entry_points();
    }

    fn traits(&mut self) {
        let program = self.program;
        for t in &program.traits {
            put!(self, "trait {}", t.name);
            self.generics(&t.generics);
            self.out.push(' ');
            self.braces(&t.methods, |p, method| p.func_name(*method));
            self.out.push('\n');
        }
        for i in &program.impls {
            self.out.push_str("impl");
            self.generics(&i.generics);
            put!(self, " {}", program.traits[i.of].name);
            self.type_args(&i.args);
            self.out.push_str(" for ");
            self.ty(i.ty);
            self.out.push(' ');
            self.braces(&i.methods, |p, method| p.func_name(*method));
            self.out.push('\n');
        }
    }

    fn themes(&mut self) {
        let program = self.program;
        for (i, t) in program.tokens.iter().enumerate() {
            put!(self, "token {}#{i}: ", t.name);
            self.ty(t.ty);
            if let Some(derived) = &t.derived {
                self.out.push_str(" from ");
                self.expr(derived);
            }
            self.out.push('\n');
        }
        for t in &program.themes {
            put!(self, "theme {} ", t.name);
            self.braces(t.values.iter().zip(&program.tokens), |p, (value, token)| {
                put!(p, "{} = ", token.name);
                p.expr(value);
            });
            self.out.push('\n');
        }
        for (i, c) in program.contexts.iter().enumerate() {
            put!(self, "context {}#{i}: ", c.name);
            self.ty(c.ty);
            self.out.push_str(" = ");
            self.code(&c.default);
            self.out.push('\n');
        }
    }

    fn entry_points(&mut self) {
        let program = self.program;
        for t in &program.tests {
            put!(self, "test {:?} ", t.name);
            self.func_name(t.func);
            self.out.push('\n');
        }
        for x in &program.explores {
            put!(self, "explore {} ", program.comps[x.comp].path);
            let vary = x.vary.iter().map(|d| ("vary", d));
            let across = x.across.iter().map(|d| ("across", d));
            self.braces(vary.chain(across), |p, (kind, d)| {
                put!(p, "{kind} ");
                match &d.what {
                    crate::DimensionKind::Theme => p.out.push_str("theme"),
                    crate::DimensionKind::Token(name) => put!(p, "token {name}"),
                    crate::DimensionKind::Width => p.out.push_str("width"),
                    crate::DimensionKind::Property(cell) => p.cell_of(x.comp, *cell),
                }
                p.out.push_str(" in ");
                p.code(&d.values);
            });
            if let Some(judge) = &x.judge {
                self.out.push_str(" judge ");
                self.code(judge);
            }
            self.out.push('\n');
        }
        let Some(app) = &program.app else { return };
        put!(self, "app {} ", app.name);
        self.indent += 1;
        self.out.push('{');
        for (key, value) in [("id", &app.id), ("title", &app.title), ("version", &app.version)] {
            self.line();
            put!(self, "{key} = {value:?}");
        }
        if let Some(icon) = &app.icon {
            self.line();
            put!(self, "icon = {icon:?}");
        }
        if !app.targets.is_empty() {
            self.line();
            self.out.push_str("targets ");
            self.commas(&app.targets, |p, t| put!(p, "{t}"));
        }
        for (key, theme) in [
            ("theme", app.theme),
            ("dark_theme", app.dark_theme),
            ("terminal_theme", app.terminal_theme),
        ] {
            self.line();
            match program.themes.get(theme) {
                Some(theme) => put!(self, "{key} = {}", theme.name),
                None => put!(self, "{key} = none"),
            }
        }
        self.line();
        put!(self, "fidelity = {:?}", app.fidelity);
        self.line();
        put!(self, "optimize = {:?}", app.optimize);
        for w in &app.windows {
            self.line();
            put!(self, "window {} {}(", w.name, program.comps[w.comp].path);
            self.commas(&w.args, |p, (name, value)| {
                put!(p, "{name}: ");
                p.expr(value);
            });
            self.out.push(')');
        }
        for (pattern, comp) in &app.routes {
            self.line();
            put!(self, "route {pattern:?} => {}", program.comps[*comp].path);
        }
        for (service, provided) in &app.provides {
            self.line();
            put!(self, "provide {} = ", program.services[*service].name);
            self.provided(provided);
        }
        self.indent -= 1;
        self.line();
        self.out.push_str("}\n");
    }

    fn func(&mut self, id: FuncId) {
        let program = self.program;
        let f: &'a Func = &program.funcs[id];
        if f.is_async {
            self.out.push_str("async ");
        }
        self.out.push_str("fn ");
        self.func_name(id);
        self.generics(&f.generics);
        self.comp = f.owner.map(|(comp, _)| comp);
        self.with_locals(&f.locals, |p| {
            let (captures, params) = (f.captures as usize, f.params as usize);
            let mut param = |p: &mut Printer<'_>, i: usize| {
                p.local(LocalId(i as u32));
                p.out.push_str(": ");
                p.ty(p.locals[i].ty);
            };
            if captures > 0 {
                p.out.push('[');
                p.commas(0..captures, &mut param);
                p.out.push(']');
            }
            p.out.push('(');
            if f.inout_self {
                p.out.push_str("inout ");
            }
            p.commas(captures..captures + params, &mut param);
            p.out.push_str(") -> ");
            p.ty(f.ret);
            if let Some((comp, block)) = f.owner {
                put!(p, " in {}", program.comps[comp].name);
                if block != BlockId(0) {
                    put!(p, " block {}", block.0);
                }
            }
            if f.is_pure {
                p.out.push_str(" pure");
            }
            if !f.needs.is_empty() {
                p.out.push_str(" needs ");
                p.commas(&f.needs, |p, s| put!(p, "{}", program.services[*s].name));
            }
            p.cell_set(" reads", &f.reads);
            p.cell_set(" writes", &f.writes);
            match &f.body {
                FuncBody::Expr(e) => {
                    p.out.push_str(" = ");
                    p.expr(e);
                }
                FuncBody::Intrinsic(name) => put!(p, " intrinsic {name}"),
                FuncBody::Extern(id, i) => {
                    put!(p, " extern {:?} {i}", program.externs[*id].source);
                }
                FuncBody::Kernel(id) => put!(p, " kernel {}", id.0),
                FuncBody::None => {}
            }
        });
        self.comp = None;
        self.out.push('\n');
    }

    fn cell_set(&mut self, title: &str, set: &BitSet) {
        if !set.is_empty() {
            put!(self, "{title} {{");
            self.commas(set.iter(), |p, cell| p.cell(CellId(cell as u32)));
            self.out.push('}');
        }
    }

    fn component(&mut self, id: CompId) {
        let program = self.program;
        let c: &'a Component = &program.comps[id];
        self.comp = Some(id);
        put!(self, "component {}", c.path);
        self.generics(&c.generics);
        match &c.kind {
            CompKind::View => {}
            CompKind::Service => self.out.push_str(" service"),
            CompKind::Gesture { .. } => self.out.push_str(" gesture"),
            CompKind::Layout(f) => {
                self.out.push_str(" layout ");
                self.func_name(*f);
            }
            CompKind::Draw(f) => {
                self.out.push_str(" draw ");
                self.func_name(*f);
            }
            CompKind::Platform(impls) => {
                self.out.push_str(" platform");
                for (target, name) in impls {
                    put!(self, " {target} {name:?}");
                }
            }
        }
        if c.exported {
            self.out.push_str(" export");
        }
        self.out.push_str(" {");
        self.indent += 1;
        if let Some(implements) = &c.implements {
            self.line();
            put!(
                self,
                "implements {} ",
                program.services[implements.service].name
            );
            let cells = implements.cells.iter().map(Err);
            self.braces(
                implements.methods.iter().map(Ok).chain(cells),
                |p, item| match item {
                    Ok(f) => p.func_name(*f),
                    Err(cell) => p.cell(*cell),
                },
            );
        }
        for (cell, _) in c.cells.iter_enumerated() {
            self.line();
            self.cell_decl(c, cell);
        }
        for event in &c.events {
            self.line();
            put!(
                self,
                "event {}{}(",
                event.name,
                if event.optional { "?" } else { "" }
            );
            self.commas(&event.params, |p, (name, ty)| {
                put!(p, "{name}: ");
                p.ty(*ty);
            });
            self.out.push(')');
        }
        if !c.consumes.is_empty() {
            self.line();
            self.out.push_str("consumes ");
            self.commas(&c.consumes, |p, s| {
                put!(p, "{}", program.services[*s].name);
            });
        }
        for (name, f) in &c.funcs {
            self.line();
            put!(self, "func {name} = ");
            self.func_name(*f);
        }
        for watch in &c.watches {
            self.line();
            self.out.push_str("watch ");
            self.code(&watch.value);
            self.out.push_str(" => ");
            self.func_name(watch.func);
        }
        for f in &c.mounts {
            self.line();
            self.out.push_str("mount ");
            self.func_name(*f);
        }
        if let CompKind::Gesture { phases, .. } = &c.kind {
            for (i, handlers) in phases.iter().enumerate() {
                self.line();
                put!(self, "phase {i} ");
                self.braces(handlers, |p, h| p.handler(None, h));
            }
        }
        for spec in &c.specs {
            self.line();
            self.out.push_str("spec ");
            let givens = spec.givens.iter().map(|c| ("given", c, None));
            let asserts = spec.asserts.iter().map(|c| ("assert", c, None));
            let budgets = spec.budgets.iter().map(|(c, on)| ("budget", c, *on));
            self.braces(
                givens.chain(asserts).chain(budgets),
                |p, (kind, code, on)| {
                    put!(p, "{kind} ");
                    p.code(code);
                    if let Some(on) = on {
                        put!(p, " on {on}");
                    }
                },
            );
        }
        for (i, block) in c.blocks.iter_enumerated() {
            self.line();
            put!(self, "block {}", i.0);
            if let Some(parent) = block.parent {
                put!(self, " in {}", parent.0);
            }
            self.out.push('(');
            self.commas(&block.params, |p, cell| p.cell(*cell));
            self.out.push(')');
            if !block.lets.is_empty() {
                self.out.push_str(" let ");
                self.commas(&block.lets, |p, cell| p.cell(*cell));
            }
            self.out.push(' ');
            self.braces(&block.views, |p, view| p.view(view));
        }
        self.indent -= 1;
        self.line();
        self.out.push_str("}\n");
        self.comp = None;
    }

    fn cell_decl(&mut self, c: &'a Component, id: CellId) {
        let cell = &c.cells[id];
        let (kind, value) = match &cell.kind {
            CellKind::Prop => (
                "property",
                c.props
                    .iter()
                    .find(|p| p.cell == id)
                    .and_then(|p| p.default.as_ref()),
            ),
            CellKind::State(code) => ("state", Some(code)),
            CellKind::Computed(code) => ("computed", Some(code)),
            CellKind::Let(code) => ("let", Some(code)),
            CellKind::Async { call, fallible } => (
                if *fallible {
                    "async fallible"
                } else {
                    "async"
                },
                Some(call),
            ),
            CellKind::LastValue(_) => ("last", None),
            CellKind::Context(_) => ("context", None),
            CellKind::Service(..) => ("service", None),
            CellKind::Item => ("item", None),
            CellKind::Bound => ("bound", None),
            CellKind::SlotParam => ("slot", None),
            CellKind::SelfWidth => ("self.width", None),
            CellKind::SelfHeight => ("self.height", None),
            CellKind::Environment(_) => ("environment", None),
        };
        put!(self, "{kind} ");
        self.cell(id);
        self.out.push_str(": ");
        self.ty(cell.ty);
        if let Some(block) = cell.block {
            put!(self, " in {}", block.0);
        }
        match &cell.kind {
            CellKind::LastValue(of) => {
                self.out.push_str(" of ");
                self.cell(*of);
            }
            CellKind::Context(id) => put!(self, " of {}", self.program.contexts[*id].name),
            CellKind::Service(id, i) => {
                let service = &self.program.services[*id];
                match service.cells.get(*i as usize) {
                    Some((name, _)) => put!(self, " of {}.{name}", service.name),
                    None => put!(self, " of {}.?{i}", service.name),
                }
            }
            CellKind::Environment(name) => put!(self, " of {name}"),
            _ => {}
        }
        if let Some(value) = value {
            self.out.push_str(" = ");
            self.code(value);
        }
    }

    // Views

    fn view(&mut self, view: &'a View) {
        match view {
            View::Node(node) => self.node(node),
            View::Comp(usage) => self.comp_use(usage),
            View::If {
                cond,
                then,
                or_else,
                ..
            } => {
                self.out.push_str("if ");
                self.code(cond);
                put!(self, " => block {}", then.0);
                if let Some(or_else) = or_else {
                    put!(self, " else block {}", or_else.0);
                }
            }
            View::Match { value, arms, .. } => {
                self.out.push_str("match ");
                self.code(value);
                self.out.push(' ');
                self.braces(arms, |p, arm| {
                    p.pattern(&arm.pattern, value.expr.ty);
                    if let Some(guard) = &arm.guard {
                        p.out.push_str(" if ");
                        p.code(guard);
                    }
                    put!(p, " => block {}", arm.body.0);
                });
            }
            View::For {
                iter,
                range,
                pattern,
                key,
                body,
                ..
            } => {
                self.out.push_str("for ");
                self.pattern(pattern, TyId(0));
                self.out.push_str(match range {
                    None => " in ",
                    Some(false) => " in range ",
                    Some(true) => " in range (end excluded) ",
                });
                self.code(iter);
                if let Some(key) = key {
                    self.out.push_str(" key ");
                    self.code(key);
                }
                put!(self, " => block {}", body.0);
            }
            View::Slot { value, .. } => {
                self.out.push_str("slot ");
                self.code(value);
            }
            View::ProvideContext {
                context,
                value,
                body,
            } => {
                put!(self, "provide {} = ", self.program.contexts[*context].name);
                self.code(value);
                put!(self, " => block {}", body.0);
            }
            View::ProvideService {
                service,
                value,
                body,
            } => {
                put!(self, "provide {} = ", self.program.services[*service].name);
                self.provided(value);
                put!(self, " => block {}", body.0);
            }
        }
    }

    fn node(&mut self, node: &'a Node) {
        put!(self, "{}", node.kind.name());
        if node.is_root {
            self.out.push_str(" root");
        }
        if let Some(usage) = &node.comp {
            self.out.push(' ');
            self.comp_use(usage);
        }
        self.out.push(' ');
        enum Part<'a> {
            Attr(&'a Attr),
            Rule(&'a Rule),
            Handler(&'a Handler),
            Gesture(&'a CompUse),
            Child(&'a View),
        }
        let parts = (node.attrs.iter().map(Part::Attr))
            .chain(node.rules.iter().map(Part::Rule))
            .chain(node.handlers.iter().map(Part::Handler))
            .chain(node.gestures.iter().map(Part::Gesture))
            .chain(node.children.iter().map(Part::Child));
        self.braces(parts, |p, part| match part {
            Part::Attr(attr) => p.attr(attr),
            Part::Rule(rule) => p.rule(rule),
            Part::Handler(handler) => p.handler(None, handler),
            Part::Gesture(usage) => {
                p.out.push_str("use ");
                p.comp_use(usage);
            }
            Part::Child(view) => p.view(view),
        });
    }

    fn attr(&mut self, attr: &'a Attr) {
        put!(self, "{} = ", attr.prop.name());
        self.code(&attr.value);
    }

    fn rule(&mut self, rule: &'a Rule) {
        self.out.push_str("when ");
        self.style_cond(&rule.cond);
        self.out.push(' ');
        self.braces(&rule.attrs, |p, attr| p.attr(attr));
    }

    fn style_cond(&mut self, cond: &'a StyleCond) {
        let mut sides = |name: &str, low: &Option<f64>, high: &Option<f64>| {
            put!(self, "{name} {low:?}..<{high:?}");
        };
        match cond {
            StyleCond::Interaction(i) => put!(self, "{}", i.name()),
            StyleCond::Dark => self.out.push_str("dark"),
            StyleCond::ReducedMotion => self.out.push_str("reduced_motion"),
            StyleCond::SelfWidth(low, high) => sides("self.width", low, high),
            StyleCond::WindowWidth(low, high) => sides("window.width", low, high),
            StyleCond::Code(code) => self.code(code),
            StyleCond::Not(c) => {
                self.out.push('!');
                self.style_cond(c);
            }
            StyleCond::All(cs) | StyleCond::Any(cs) => {
                let all = matches!(cond, StyleCond::All(_));
                self.out.push_str(if all { "all(" } else { "any(" });
                self.commas(cs, |p, c| p.style_cond(c));
                self.out.push(')');
            }
        }
    }

    /// `of` is the component whose events numbers refer to.
    fn handler(&mut self, of: Option<CompId>, handler: &Handler) {
        match handler.event {
            HandlerEvent::Scene(event) => put!(self, "on {}", event.name()),
            HandlerEvent::Comp(i) => {
                match of.and_then(|of| self.program.comps[of].events.get(i as usize)) {
                    Some(event) => put!(self, "on {}", event.name),
                    None => put!(self, "on event {i}"),
                }
            }
        }
        self.out.push_str(" => ");
        self.func_name(handler.func);
    }

    fn comp_use(&mut self, u: &'a CompUse) {
        put!(self, "{}", self.program.comps[u.comp].path);
        self.type_args(&u.type_args);
        self.out.push(' ');
        enum Part<'a> {
            Prop(&'a (CellId, Code)),
            Handler(Option<CompId>, &'a Handler),
            Attr(&'a Attr),
            Rule(&'a Rule),
            Gesture(&'a CompUse),
        }
        let parts = (u.props.iter().map(Part::Prop))
            .chain(u.handlers.iter().map(|h| Part::Handler(Some(u.comp), h)))
            .chain(u.outer.iter().map(Part::Attr))
            .chain(u.outer_rules.iter().map(Part::Rule))
            .chain(u.outer_handlers.iter().map(|h| Part::Handler(None, h)))
            .chain(u.outer_gestures.iter().map(Part::Gesture));
        self.braces(parts, |p, part| match part {
            Part::Prop((cell, value)) => {
                p.cell_of(u.comp, *cell);
                p.out.push_str(": ");
                p.code(value);
            }
            Part::Handler(of, handler) => p.handler(of, handler),
            Part::Attr(attr) => p.attr(attr),
            Part::Rule(rule) => p.rule(rule),
            Part::Gesture(usage) => {
                p.out.push_str("use ");
                p.comp_use(usage);
            }
        });
    }

    fn provided(&mut self, provided: &'a Provided) {
        put!(self, "{}(", self.program.comps[provided.comp].path);
        self.commas(&provided.props, |p, (cell, value)| {
            p.cell_of(provided.comp, *cell);
            p.out.push_str(": ");
            p.code(value);
        });
        self.out.push(')');
    }

    // Code

    fn code(&mut self, code: &'a Code) {
        if code.locals.is_empty() {
            self.expr(&code.expr);
        } else {
            self.with_locals(&code.locals, |p| p.expr(&code.expr));
        }
        self.cell_set(" deps", &code.deps);
    }

    /// An expression, in parentheses when it is made of several tokens that could be read differently.
    fn part(&mut self, e: &'a Expr) {
        let parens = matches!(
            e.kind,
            ExprKind::Binary(..)
                | ExprKind::And(..)
                | ExprKind::Or(..)
                | ExprKind::Unary(..)
                | ExprKind::Is(..)
                | ExprKind::If(..)
                | ExprKind::Match(..)
                | ExprKind::Quantifier(_)
                | ExprKind::SpecStateIs(..)
        ) || matches!(&e.kind, ExprKind::Convert(c, _) if is_cast(*c));
        if parens {
            self.out.push('(');
        }
        self.expr(e);
        if parens {
            self.out.push(')');
        }
    }

    fn call(&mut self, name: &str, args: &'a [Expr]) {
        put!(self, "{name}(");
        self.commas(args, |p, a| p.expr(a));
        self.out.push(')');
    }

    fn expr(&mut self, e: &'a Expr) {
        match &e.kind {
            ExprKind::Const(c) => self.constant(c, e.ty),
            ExprKind::Local(id) => self.local(*id),
            ExprKind::Cell(id) => self.cell(*id),
            ExprKind::Global(id) => put!(self, "{}#{}", self.program.globals[*id].name, id.0),
            ExprKind::Token(id) => put!(self, "{}", self.program.tokens[*id].name),
            ExprKind::Unary(op, a) => {
                self.out.push(match op {
                    UnaryOp::Not => '!',
                    UnaryOp::Neg => '-',
                });
                self.part(a);
            }
            ExprKind::Binary(op, a, b) => self.sides(a, operator(*op), b),
            ExprKind::And(a, b) => self.sides(a, "&&", b),
            ExprKind::Or(a, b) => self.sides(a, "||", b),
            ExprKind::Convert(c, a) if is_cast(*c) => {
                self.part(a);
                self.out.push_str(" as ");
                self.ty(e.ty);
            }
            ExprKind::Convert(c, a) => {
                self.call(
                    match c {
                        Conversion::FromNever => "never",
                        Conversion::ToString => "text",
                        Conversion::TextView => "view",
                        _ => "wrap",
                    },
                    std::slice::from_ref(a),
                );
            }
            ExprKind::Struct(fields) => {
                self.ty(e.ty);
                let names = match self.program.types.get(e.ty) {
                    Ty::Struct(id, _) => &self.program.structs[*id].fields[..],
                    _ => &[],
                };
                self.out.push('(');
                self.commas(fields.iter().enumerate(), |p, (i, value)| {
                    if let Some(field) = names.get(i) {
                        put!(p, "{}: ", field.name);
                    }
                    p.expr(value);
                });
                self.out.push(')');
            }
            ExprKind::Field(a, i) => {
                self.part(a);
                match self.program.types.get(a.ty) {
                    Ty::Struct(id, _) => match self.program.structs[*id].fields.get(*i as usize) {
                        Some(field) => put!(self, ".{}", field.name),
                        None => put!(self, ".?{i}"),
                    },
                    _ => put!(self, ".{i}"),
                }
            }
            ExprKind::Tuple(parts) => self.call("", parts),
            ExprKind::Variant(case, payload) => {
                self.case(e.ty, *case);
                if !payload.is_empty() {
                    self.call("", payload);
                }
            }
            ExprKind::None => self.out.push_str("none"),
            ExprKind::Some(a) => self.call("some", std::slice::from_ref(a)),
            ExprKind::List(items) => {
                if matches!(self.program.types.get(e.ty), Ty::Set(_)) {
                    self.out.push_str("set");
                }
                self.out.push('[');
                self.commas(items, |p, a| p.expr(a));
                self.out.push(']');
            }
            ExprKind::Map(entries) => {
                self.out.push('[');
                if entries.is_empty() {
                    self.out.push(':');
                }
                self.commas(entries, |p, (k, v)| {
                    p.expr(k);
                    p.out.push_str(": ");
                    p.expr(v);
                });
                self.out.push(']');
            }
            ExprKind::Concat(parts) => self.call("concat", parts),
            ExprKind::Call(func, args, values) => {
                self.func_name(*func);
                self.type_args(args);
                self.call("", values);
            }
            ExprKind::CallMut(func, args, place, values) => {
                self.func_name(*func);
                self.type_args(args);
                self.out.push_str("(inout ");
                self.place(place);
                for value in values {
                    self.out.push_str(", ");
                    self.expr(value);
                }
                self.out.push(')');
            }
            ExprKind::CallValue(callee, values) => {
                self.part(callee);
                self.call("", values);
            }
            ExprKind::CallTrait {
                of,
                args,
                method,
                self_ty,
                type_args,
                values,
            } => {
                self.out.push('<');
                self.ty(*self_ty);
                let of = &self.program.traits[*of];
                put!(self, " as {}", of.name);
                self.type_args(args);
                self.out.push_str(">.");
                match of.methods.get(*method as usize) {
                    Some(f) => self.func_name(*f),
                    None => put!(self, "?{method}"),
                }
                self.type_args(type_args);
                self.call("", values);
            }
            ExprKind::CallService(service, method, values) => {
                let service = &self.program.services[*service];
                put!(self, "{}.", service.name);
                match service.methods.get(*method as usize) {
                    Some(f) => self.func_name(*f),
                    None => put!(self, "?{method}"),
                }
                self.call("", values);
            }
            ExprKind::ServiceCell(service, i) => {
                let service = &self.program.services[*service];
                match service.cells.get(*i as usize) {
                    Some((name, _)) => put!(self, "{}.{name}", service.name),
                    None => put!(self, "{}.?{i}", service.name),
                }
            }
            ExprKind::Emit(event, values) => {
                let comp = self.comp.map(|c| &self.program.comps[c]);
                match comp.and_then(|c| c.events.get(*event as usize)) {
                    Some(event) => self.call(&format!("emit {}", event.name), values),
                    None => self.call(&format!("emit {event}"), values),
                }
            }
            ExprKind::Reload(cell) => {
                self.out.push_str("reload(");
                self.cell(*cell);
                self.out.push(')');
            }
            ExprKind::Closure(func, captures) => {
                self.out.push_str("closure ");
                self.func_name(*func);
                self.out.push('[');
                self.commas(captures, |p, a| p.expr(a));
                self.out.push(']');
            }
            ExprKind::Block(stmts, value) => {
                let items = stmts.iter().map(Ok).chain(value.iter().map(Err));
                self.braces(items, |p, item| match item {
                    Ok(stmt) => p.stmt(stmt),
                    Err(value) => p.expr(value),
                });
            }
            ExprKind::If(cond, then, or_else) => {
                self.out.push_str("if ");
                self.expr(cond);
                self.out.push_str(" then ");
                self.expr(then);
                if let Some(or_else) = or_else {
                    self.out.push_str(" else ");
                    self.expr(or_else);
                }
            }
            ExprKind::Match(value, arms) => {
                self.out.push_str("match ");
                self.expr(value);
                self.out.push(' ');
                self.braces(arms, |p, arm| {
                    p.pattern(&arm.pattern, value.ty);
                    if let Some(guard) = &arm.guard {
                        p.out.push_str(" if ");
                        p.expr(guard);
                    }
                    p.out.push_str(" => ");
                    p.expr(&arm.body);
                });
            }
            ExprKind::Is(value, pattern) => {
                self.part(value);
                self.out.push_str(" is ");
                self.pattern(pattern, value.ty);
            }
            ExprKind::Try { value, wrap } => {
                self.part(value);
                self.out.push('?');
                if let Some(wrap) = wrap {
                    put!(self, "[wrap {wrap}]");
                }
            }
            ExprKind::Await(a) => self.call("await", std::slice::from_ref(a)),
            ExprKind::Spawn(a) => self.call("spawn", std::slice::from_ref(a)),
            ExprKind::Panic(a) => self.call("panic", std::slice::from_ref(a)),
            ExprKind::CheckRefined(id, a) => {
                let name = format!("{}.from", self.program.refined[*id].name);
                self.call(&name, std::slice::from_ref(a));
            }
            ExprKind::ViewBlock(block) => put!(self, "block {}", block.0),
            ExprKind::MakeView(usage) => {
                self.out.push_str("make ");
                self.comp_use(usage);
            }
            ExprKind::MakeService(comp, props) => {
                put!(self, "make {}(", self.program.comps[*comp].path);
                self.props(*comp, props);
                self.out.push(')');
            }
            ExprKind::Json(op, a) => {
                self.out.push_str(match op {
                    JsonOp::Encode => "json.encode<",
                    JsonOp::Decode => "json.decode<",
                });
                self.ty(match op {
                    JsonOp::Encode => a.ty,
                    JsonOp::Decode => e.ty,
                });
                self.out.push('>');
                self.call("", std::slice::from_ref(a));
            }
            ExprKind::Render(render) => {
                put!(self, "render {}(", self.program.comps[render.comp].path);
                self.props(render.comp, &render.props);
                self.out.push(')');
                for (id, value) in &render.services {
                    put!(self, " with {} = ", self.program.services[*id].name);
                    self.expr(value);
                }
                for (id, value) in &render.contexts {
                    put!(self, " with {} = ", self.program.contexts[*id].name);
                    self.expr(value);
                }
                if let Some((width, height)) = &render.size {
                    self.out.push_str(" at (");
                    self.expr(width);
                    self.out.push_str(", ");
                    self.expr(height);
                    self.out.push(')');
                }
            }
            ExprKind::Quantifier(q) => {
                self.out
                    .push_str(if q.exists { "exists " } else { "forall " });
                self.commas(&q.names, |p, id| p.local(*id));
                self.out.push_str(" in ");
                self.expr(&q.domain);
                if let Some(filter) = &q.filter {
                    self.out.push_str(" where ");
                    self.expr(filter);
                }
                self.out.push_str(" { ");
                self.expr(&q.body);
                self.out.push_str(" }");
            }
            ExprKind::SpecAttr(a, name) => {
                self.part(a);
                put!(self, ".{name}");
            }
            ExprKind::SpecCall(a, name, args) => {
                self.part(a);
                self.call(&format!(".{name}"), args);
            }
            ExprKind::SpecSelf => self.out.push_str("self"),
            ExprKind::SpecStateIs(a, cell, pattern) => {
                self.part(a);
                self.out.push('.');
                self.cell(*cell);
                self.out.push_str(" is ");
                let ty = self.comp.map(|c| self.program.comps[c].cells[*cell].ty);
                self.pattern(pattern, ty.unwrap_or(TyId(0)));
            }
            ExprKind::Error => self.out.push_str("<error>"),
        }
    }

    fn props(&mut self, comp: CompId, props: &'a [(CellId, Expr)]) {
        self.commas(props, |p, (cell, value)| {
            p.cell_of(comp, *cell);
            p.out.push_str(": ");
            p.expr(value);
        });
    }

    fn sides(&mut self, a: &'a Expr, op: &str, b: &'a Expr) {
        self.part(a);
        put!(self, " {op} ");
        self.part(b);
    }

    fn case(&mut self, ty: TyId, case: u32) {
        match self.program.types.get(ty) {
            Ty::Enum(id, _) => match self.program.enums[*id].cases.get(case as usize) {
                Some(c) => put!(self, ".{}", c.name),
                None => put!(self, ".?{case}"),
            },
            _ => put!(self, ".{case}"),
        }
    }

    fn constant(&mut self, c: &Const, ty: TyId) {
        match c {
            Const::Bool(b) => put!(self, "{b}"),
            Const::Int(i) => {
                put!(self, "{i}");
                match self.program.types.get(ty) {
                    Ty::Int(IntTy::I32) | Ty::Error => {}
                    Ty::Int(int) => put!(self, ":{}", int.name()),
                    Ty::Dim(Dim::Bytes) => self.out.push('b'),
                    _ => {
                        self.out.push(':');
                        self.ty(ty);
                    }
                }
            }
            Const::Float(f) => {
                put!(self, "{f:?}");
                match self.program.types.get(ty) {
                    Ty::Float | Ty::Error => {}
                    Ty::Dim(Dim::Px) => self.out.push_str("px"),
                    Ty::Dim(Dim::Fr) => self.out.push_str("fr"),
                    Ty::Dim(Dim::Deg) => self.out.push_str("deg"),
                    Ty::Dim(Dim::Duration) => self.out.push_str("ms"),
                    Ty::Dim(Dim::Ratio) => self.out.push('x'),
                    _ => {
                        self.out.push(':');
                        self.ty(ty);
                    }
                }
            }
            Const::Char(c) => put!(self, "{c:?}"),
            Const::Str(s) => put!(self, "{:?}", s.as_str()),
            Const::Color(c) => put!(self, "#{c:08x}"),
            Const::Void => self.out.push_str("()"),
        }
    }

    fn place(&mut self, place: &'a Place) {
        match place.root {
            PlaceRoot::Local(id) => self.local(id),
            PlaceRoot::Cell(id) => self.cell(id),
        }
        for step in &place.path {
            match step {
                PlaceStep::Field(i) => put!(self, ".{i}"),
                PlaceStep::Index(e) => {
                    self.out.push('[');
                    self.expr(e);
                    self.out.push(']');
                }
                PlaceStep::Key(e) => {
                    self.out.push_str("[key ");
                    self.expr(e);
                    self.out.push(']');
                }
            }
        }
    }

    fn pattern(&mut self, pattern: &Pattern, ty: TyId) {
        let inner = |i: usize| match self.program.types.get(ty) {
            Ty::Optional(t) => *t,
            Ty::Tuple(ts) => ts.get(i).copied().unwrap_or(TyId(0)),
            _ => TyId(0),
        };
        match pattern {
            Pattern::Any => self.out.push('_'),
            Pattern::Bind(PatternVar::Local(id)) => self.local(*id),
            Pattern::Bind(PatternVar::Cell(id)) => self.cell(*id),
            Pattern::Const(c) => self.constant(c, TyId(0)),
            Pattern::Range(a, b, exclusive) => {
                self.constant(a, TyId(0));
                self.out.push_str(if *exclusive { "..<" } else { ".." });
                self.constant(b, TyId(0));
            }
            Pattern::Variant(case, parts) => {
                self.case(ty, *case);
                if !parts.is_empty() {
                    let payload: Vec<TyId> = match self.program.types.get(ty) {
                        Ty::Enum(id, _) => self.program.enums[*id]
                            .cases
                            .get(*case as usize)
                            .map(|c| c.payload.iter().map(|(_, t)| *t).collect())
                            .unwrap_or_default(),
                        _ => Vec::new(),
                    };
                    self.out.push('(');
                    self.commas(parts.iter().enumerate(), |p, (i, part)| {
                        p.pattern(part, payload.get(i).copied().unwrap_or(TyId(0)));
                    });
                    self.out.push(')');
                }
            }
            Pattern::None => self.out.push_str("none"),
            Pattern::Some(part) => {
                let ty = inner(0);
                self.out.push_str("some(");
                self.pattern(part, ty);
                self.out.push(')');
            }
            Pattern::Tuple(parts) => {
                let types: Vec<TyId> = (0..parts.len()).map(inner).collect();
                self.out.push('(');
                self.commas(parts.iter().zip(types), |p, (part, ty)| p.pattern(part, ty));
                self.out.push(')');
            }
            Pattern::Or(parts) => {
                for (i, part) in parts.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(" | ");
                    }
                    self.pattern(part, ty);
                }
            }
        }
    }

    fn stmt(&mut self, s: &'a Stmt) {
        match &s.kind {
            StmtKind::Let(id, value) => {
                let mutable = self.locals.get(id.0 as usize).is_some_and(|l| l.mutable);
                self.out.push_str(if mutable { "var " } else { "let " });
                self.local(*id);
                self.out.push_str(" = ");
                self.expr(value);
            }
            StmtKind::LetPattern(pattern, value, or_else) => {
                self.out.push_str("let ");
                self.pattern(pattern, value.ty);
                self.out.push_str(" = ");
                self.expr(value);
                if let Some(or_else) = or_else {
                    self.out.push_str(" else ");
                    self.expr(or_else);
                }
            }
            StmtKind::Assign(place, value) => {
                self.place(place);
                self.out.push_str(" = ");
                self.expr(value);
            }
            StmtKind::AssignOp(op, place, value) => {
                self.place(place);
                put!(self, " {}= ", operator(*op));
                self.expr(value);
            }
            StmtKind::Expr(e) => self.expr(e),
            StmtKind::Return(value) => {
                self.out.push_str("return");
                if let Some(value) = value {
                    self.out.push(' ');
                    self.expr(value);
                }
            }
            StmtKind::Break => self.out.push_str("break"),
            StmtKind::Continue => self.out.push_str("continue"),
            StmtKind::While(cond, body) => {
                self.out.push_str("while ");
                self.expr(cond);
                self.out.push(' ');
                self.expr(body);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                self.out.push_str("for ");
                self.pattern(pattern, TyId(0));
                self.out.push_str(" in ");
                match iter {
                    Iter::Value(value) => self.expr(value),
                    Iter::Range {
                        start,
                        end,
                        exclusive,
                    } => self.sides(start, if *exclusive { "..<" } else { ".." }, end),
                }
                self.out.push(' ');
                self.expr(body);
            }
            StmtKind::Defer(e) => {
                self.out.push_str("defer ");
                self.expr(e);
            }
            StmtKind::Expect(e) => {
                self.out.push_str("expect ");
                self.expr(e);
            }
        }
    }
}

/// Conversions written `x as T`.
const fn is_cast(c: Conversion) -> bool {
    matches!(
        c,
        Conversion::IntToInt
            | Conversion::IntToFloat
            | Conversion::FloatToFloat
            | Conversion::Retag
            | Conversion::Refine
    )
}

/// An operator as in source.
pub const fn operator(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Eq => "==",
        BinaryOp::Ne => "!=",
        BinaryOp::Lt => "<",
        BinaryOp::Le => "<=",
        BinaryOp::Gt => ">",
        BinaryOp::Ge => ">=",
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Rem => "%",
        BinaryOp::BitAnd => "&",
        BinaryOp::BitOr => "|",
        BinaryOp::BitXor => "^",
        BinaryOp::Shl => "<<",
        BinaryOp::Shr => ">>",
    }
}
