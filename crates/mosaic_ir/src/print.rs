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

/// The name of a component. A function about any component has none in its types.
fn comp_name(program: &Program, id: CompId) -> &'static str {
    let comp = program.comps.get(id);
    comp.map_or("any component", |comp| comp.name.as_str())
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

/// The type arguments that are written: those behind them follow from them.
fn written_args<'a>(generics: &[GenericParam], args: &'a [TyId]) -> &'a [TyId] {
    let hidden = generics
        .iter()
        .rev()
        .take_while(|g| !g.is_written())
        .count();
    &args[..args.len().saturating_sub(hidden)]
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
        Ty::ScenePart => out.push_str("ScenePart"),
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
        Ty::Struct(id, args) => {
            let of = &program.structs[*id];
            named(out, of.name.as_str(), written_args(&of.generics, args));
        }
        Ty::Enum(id, args) => {
            let of = &program.enums[*id];
            named(out, of.name.as_str(), written_args(&of.generics, args));
        }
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
        Ty::ViewRef => out.push_str("ViewFacts"),
        Ty::StateRef(comp) => {
            let _ = write!(out, "state of {}", comp_name(program, *comp));
        }
        Ty::TransitionRef(comp) => {
            let _ = write!(out, "transition of {}", comp_name(program, *comp));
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

mod code;
mod comps;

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
                    p.commas(case.payload.iter().enumerate(), |p, (i, (name, ty))| {
                        if let Some(name) = name {
                            put!(p, "{name}: ");
                        }
                        p.ty(*ty);
                        if let Some(default) = case.default_of(i) {
                            p.out.push_str(" = ");
                            p.code(default);
                        }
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
            if let Some(cancel) = o.cancel {
                self.out.push_str(" cancel ");
                self.func_name(cancel);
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
            self.braces(
                s.methods.iter().map(Ok).chain(cells),
                |p, item| match item {
                    Ok(method) => p.func_name(*method),
                    Err((name, ty)) => {
                        put!(p, "{name}: ");
                        p.ty(*ty);
                    }
                },
            );
            self.out.push('\n');
        }
        for e in &program.externs {
            put!(self, "extern {} {:?}", e.lang, e.source);
            for (name, value) in &e.options {
                put!(self, " {name} {value:?}");
            }
            self.out.push(' ');
            self.braces(&e.funcs, |p, f| {
                if f.is_const {
                    p.out.push_str("const ");
                }
                p.func_name(f.func);
                if let Some(foreign) = &f.foreign {
                    put!(p, " = {foreign:?}");
                }
                if f.outs.contains(&true) {
                    put!(p, " outs {:?}", f.outs);
                }
                if !f.memory.is_empty() {
                    put!(p, " memory {:?}", f.memory);
                }
                if f.keeps.contains(&true) {
                    put!(p, " keeps {:?}", f.keeps);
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
            if let Some(card) = k.card {
                self.out.push_str(" gpu");
                if let Some(within) = card.within {
                    put!(self, " within {within}");
                }
            }
            if let Some(keep) = k.keep {
                self.out.push_str(" keep ");
                self.func_name(keep);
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
            for (id, code) in &t.services {
                put!(self, "with {} = ", program.services[*id].name);
                self.code(code);
                self.out.push(' ');
            }
            for (id, code) in &t.contexts {
                put!(self, "with {} = ", program.contexts[*id].name);
                self.code(code);
                self.out.push(' ');
            }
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
                    crate::DimensionKind::Height => p.out.push_str("height"),
                    crate::DimensionKind::Dark => p.out.push_str("dark"),
                    crate::DimensionKind::Direction => p.out.push_str("direction"),
                    crate::DimensionKind::ReducedMotion => p.out.push_str("reduced_motion"),
                    crate::DimensionKind::CanHover => p.out.push_str("can_hover"),
                    crate::DimensionKind::Property(cell) => p.cell_of(x.comp, *cell),
                }
                p.out.push_str(" in ");
                p.code(&d.values);
            });
            if !x.judge.is_empty() {
                let names: Vec<_> = x.judge.iter().map(|name| name.as_str()).collect();
                put!(self, " judge {}", names.join(" && "));
            }
            self.out.push('\n');
        }
        let Some(app) = &program.app else { return };
        put!(self, "app {} ", app.name);
        self.indent += 1;
        self.out.push('{');
        for (key, value) in [
            ("id", &app.id),
            ("title", &app.title),
            ("version", &app.version),
        ] {
            self.line();
            put!(self, "{key} = {value:?}");
        }
        for (tag, title) in &app.titles {
            self.line();
            put!(self, "title in {tag} = {title:?}");
        }
        for reason in &app.reasons {
            let setting = reason.ask.setting;
            self.line();
            put!(self, "{setting} = {:?}", reason.text);
            for (tag, text) in &reason.others {
                self.line();
                put!(self, "{setting} in {tag} = {text:?}");
            }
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
            ("terminal_dark_theme", app.terminal_dark_theme),
        ] {
            self.line();
            match program.themes.get(theme) {
                Some(theme) => put!(self, "{key} = {}", theme.name),
                None => put!(self, "{key} = none"),
            }
        }
        self.line();
        if app.follows_text_size {
            self.out.push_str("text_scale = system.text_scale");
            self.line();
        }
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
            for (tag, title) in &w.titles {
                put!(self, " title in {tag} = {title:?}");
            }
        }
        if let Some(site) = &app.site {
            self.line();
            put!(self, "site = {site:?}");
        }
        if !app.schemes.is_empty() {
            self.line();
            put!(self, "schemes = {:?}", app.schemes);
        }
        for kind in &app.file_types {
            self.line();
            put!(
                self,
                "file type {:?} {:?} {:?}",
                kind.name,
                kind.endings,
                kind.mime
            );
            if kind.is_own {
                self.out.push_str(" own");
            }
        }
        if let Some(once) = app.once {
            self.line();
            put!(self, "once = {once}");
        }
        for route in &app.routes {
            self.line();
            let comp = &program.comps[route.comp].path;
            put!(self, "route {:?} => {comp}", route.pattern);
            if route.places.iter().ne([&route.pattern]) {
                put!(self, " at {:?}", route.places);
            }
        }
        for file in &app.files {
            self.line();
            let content = program.globals[file.content].name;
            put!(self, "file {content} at {:?}", file.places);
        }
        for (service, provided) in &app.provides {
            self.line();
            put!(self, "provide {} = ", program.services[*service].name);
            self.provided(provided);
        }
        if let Some(func) = app.on_stop {
            self.line();
            self.out.push_str("on stop ");
            self.func_name(func);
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
