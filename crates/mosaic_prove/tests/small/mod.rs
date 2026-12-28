//! Makes the IR of `.mos` sources that use a small part of the language, without checking them.
//!
//! The tests of the prover are written in Mosaic. This turns them into programs: every declaration, view and expression that they need, and a
//! panic for everything else. It isn't a compiler, and mistakes in a source show as a panic or as a wrong program.

#![allow(dead_code)]

mod calls;
pub mod cases;
mod code;
mod steps;
mod views;

use std::collections::HashMap;

use mosaic_base::{FileId, Idx, IndexVec, SourceMap, Span, Symbol};
use mosaic_ir::{
    BlockId, CellId, Code, CompId, Dim, Expr, ExprKind, Func, FuncBody, FuncId, GlobalId, Local,
    LocalId, Program, Theme, Token, Ty, TyId, TypeTable as T, builder::Builder,
};
use mosaic_syntax::ast::{self, ItemKind};

/// Types of the standard library that are looked at.
const STYLE: &str = include_str!("../../../../std/core/style.mos");
/// The rest of what every source can use.
const PRELUDE: &str = include_str!("prelude.mos");

/// A function that can be called by name.
#[derive(Clone)]
struct Callable {
    id: FuncId,
    params: Vec<ast::Param>,
    /// Gets these cells of its component as they are.
    is_method: bool,
}

/// What is being declared.
#[derive(Default)]
pub struct Small {
    b: Builder,
    types: HashMap<Symbol, TyId>,
    funcs: HashMap<Symbol, Callable>,
    globals: HashMap<Symbol, GlobalId>,
    comps: HashMap<Symbol, CompId>,
    fields: HashMap<TyId, Vec<ast::Field>>,
    /// Functions of the component that is being made.
    methods: HashMap<Symbol, Callable>,
}

/// Where code stands.
#[derive(Default)]
struct Env {
    comp: Option<(CompId, BlockId)>,
    locals: IndexVec<LocalId, Local>,
    names: Vec<(Symbol, LocalId)>,
    /// Patterns bind cells of this block, not locals.
    binds: Option<BlockId>,
    is_spec: bool,
    /// What a `return` gives.
    ret: Option<TyId>,
}

/// Compiles a source. Panics if it has a mistake or uses something that isn't supported.
pub fn compile(source: &str) -> Program {
    let mut small = Small::default();
    small.module(FileId(1), STYLE, true);
    small.module(FileId(2), PRELUDE, false);
    small.module(FileId(0), source, false);
    small.b.finish()
}

/// The files that the places in a program from [`compile`] are about.
pub fn files(source: &str) -> SourceMap {
    let mut files = SourceMap::new();
    files.add("app.mos", source);
    files.add("std/core/style.mos", STYLE);
    files.add("std/ui/prelude.mos", PRELUDE);
    files
}

/// A component by name.
pub fn comp(program: &Program, name: &str) -> CompId {
    let mut comps = program.comps.iter_enumerated();
    comps
        .find(|(_, c)| c.name == name)
        .unwrap_or_else(|| panic!("no component {name}"))
        .0
}

/// A function by name.
pub fn func(program: &Program, name: &str) -> FuncId {
    let mut funcs = program.funcs.iter_enumerated();
    funcs
        .find(|(_, f)| f.name == name)
        .unwrap_or_else(|| panic!("no function {name}"))
        .0
}

fn parse(file: FileId, source: &str) -> ast::Module {
    let parsed = mosaic_syntax::parse(file, source);
    let errors: Vec<_> = parsed
        .diagnostics
        .iter()
        .map(|d| format!("{d:?}"))
        .collect();
    assert!(errors.is_empty(), "{}\nin\n{source}", errors.join("\n"));
    parsed.module
}

impl Small {
    /// `only_types` for a module of the standard library whose functions aren't supported.
    fn module(&mut self, file: FileId, source: &str, only_types: bool) {
        let module = parse(file, source);
        self.declare_types(&module, only_types);
        if only_types {
            return;
        }
        for item in &module.items {
            if let ItemKind::Alias(alias) = &item.kind {
                self.narrowed(alias);
            }
        }
        // Functions can call each other in any order.
        for item in &module.items {
            if let ItemKind::Func(func) = &item.kind {
                let callable = self.declare(func);
                self.funcs.insert(func.name.name, callable);
            }
            if let ItemKind::Component(c) = &item.kind {
                let comp = self.b.component(c.name.name.as_str());
                self.b.program.comps[comp].span = item.span;
                self.comps.insert(c.name.name, comp);
            }
        }
        for item in &module.items {
            match &item.kind {
                ItemKind::Theme(theme) => self.theme(theme),
                ItemKind::Const(c) => {
                    let want = c.ty.as_ref().map(|ty| self.ty(ty));
                    let mut env = Env::default();
                    let value = self.expr(&c.value, want, &mut env);
                    let id = self.b.global(c.name.name.as_str(), value);
                    self.b.program.globals[id].value.locals = env.locals;
                    self.globals.insert(c.name.name, id);
                }
                _ => {}
            }
        }
        // What can be passed to components, before anything uses them.
        for item in &module.items {
            if let ItemKind::Component(c) = &item.kind {
                self.declare_component(c);
            }
        }
        for item in &module.items {
            match &item.kind {
                ItemKind::Func(func) => {
                    let id = self.funcs[&func.name.name].id;
                    self.define(id, func, Env::default());
                }
                ItemKind::Component(c) => self.component(c),
                _ => {}
            }
        }
    }

    fn declare_types(&mut self, module: &ast::Module, quietly: bool) {
        for item in &module.items {
            match &item.kind {
                ItemKind::Struct(s) if s.generics.is_empty() => {
                    let id = self.b.strukt(s.name.name.as_str(), &[], &[]);
                    self.b.program.structs[id].span = item.span;
                    let ty = self.b.struct_ty(id);
                    self.types.insert(s.name.name, ty);
                }
                ItemKind::Enum(e) if e.generics.is_empty() => {
                    let id = self.b.enumeration(e.name.name.as_str(), &[], &[]);
                    self.b.program.enums[id].span = item.span;
                    let ty = self.b.enum_ty(id);
                    self.types.insert(e.name.name, ty);
                }
                _ => {}
            }
        }
        for item in &module.items {
            match &item.kind {
                ItemKind::Struct(s) if s.generics.is_empty() => {
                    let ty = self.types[&s.name.name];
                    let Ty::Struct(id, _) = *self.b.program.types.get(ty) else {
                        unreachable!()
                    };
                    let fields = s.fields.iter().map(|f| mosaic_ir::Field {
                        name: f.name.name,
                        ty: self.ty_or(&f.ty, quietly),
                        default: None,
                        has_other_default: false,
                        is_private: f.is_private,
                    });
                    let fields = fields.collect();
                    self.b.program.structs[id].fields = fields;
                    self.fields.insert(ty, s.fields.clone());
                }
                ItemKind::Enum(e) if e.generics.is_empty() => {
                    let ty = self.types[&e.name.name];
                    let Ty::Enum(id, _) = *self.b.program.types.get(ty) else {
                        unreachable!()
                    };
                    let cases = e.cases.iter().map(|c| mosaic_ir::Case {
                        name: c.name.name,
                        payload: c
                            .payload
                            .iter()
                            .map(|p| (p.name.map(|n| n.name), self.ty_or(&p.ty, quietly)))
                            .collect(),
                        defaults: Vec::new(),
                    });
                    let cases = cases.collect();
                    self.b.program.enums[id].cases = cases;
                }
                _ => {}
            }
        }
    }

    fn ty_or(&mut self, ty: &ast::Type, quietly: bool) -> TyId {
        self.find_ty(ty).unwrap_or_else(|| {
            assert!(quietly, "type {ty:?}");
            T::ERROR
        })
    }

    fn ty(&mut self, ty: &ast::Type) -> TyId {
        self.ty_or(ty, false)
    }

    /// A type of which nothing is known but its name.
    fn opaque(&mut self, name: Symbol) -> TyId {
        if let Some(ty) = self.types.get(&name) {
            return *ty;
        }
        let id = self.b.program.opaques.push(mosaic_ir::Opaque {
            name: name.as_str().into(),
            foreign: None,
            close: None,
            cancel: None,
        });
        let ty = self.b.ty(Ty::Opaque(id));
        self.types.insert(name, ty);
        ty
    }

    fn find_ty(&mut self, ty: &ast::Type) -> Option<TyId> {
        Some(match &ty.kind {
            ast::TypeKind::Named(path, args) => {
                let name = path.parts.last()?.name;
                if let Some(ty) = self.types.get(&name) {
                    return Some(*ty);
                }
                let args: Option<Vec<_>> = args.iter().map(|a| self.find_ty(a)).collect();
                let args = args?;
                match (name.as_str(), &args[..]) {
                    ("bool", _) => T::BOOL,
                    ("int", _) => T::INT,
                    ("float", _) => T::FLOAT,
                    ("string" | "Words", _) => T::STR,
                    ("char", _) => T::CHAR,
                    ("void", _) => T::VOID,
                    ("Color", _) => T::COLOR,
                    ("View", _) => T::VIEW,
                    ("Component", _) => T::VIEW_REF,
                    ("px", _) => T::PX,
                    ("fr", _) => self.b.ty(Ty::Dim(Dim::Fr)),
                    ("deg", _) => self.b.ty(Ty::Dim(Dim::Deg)),
                    ("Ratio", _) => self.b.ty(Ty::Dim(Dim::Ratio)),
                    ("Duration", _) => self.b.ty(Ty::Dim(Dim::Duration)),
                    ("i8", _) => self.b.ty(Ty::Int(mosaic_ir::IntTy::I8)),
                    ("u8", _) => self.b.ty(Ty::Int(mosaic_ir::IntTy::U8)),
                    ("i32", _) => self.b.ty(Ty::Int(mosaic_ir::IntTy::I32)),
                    ("List", [item]) => self.b.list(*item),
                    ("Set", [item]) => self.b.ty(Ty::Set(*item)),
                    ("Map", [key, value]) => self.b.ty(Ty::Map(*key, *value)),
                    ("image" | "Theme", _) => self.opaque(name),
                    _ => return None,
                }
            }
            ast::TypeKind::Optional(inner) => {
                let inner = self.find_ty(inner)?;
                self.b.optional(inner)
            }
            ast::TypeKind::Tuple(parts) => {
                let parts: Option<Vec<_>> = parts.iter().map(|p| self.find_ty(p)).collect();
                self.b.tuple(&parts?)
            }
            ast::TypeKind::Func { params, ret, .. } => {
                let params: Option<Vec<_>> = params.iter().map(|p| self.find_ty(p)).collect();
                let ret = self.find_ty(ret)?;
                self.b.func_ty(&params?, ret)
            }
            // The small library has no fixed lists.
            ast::TypeKind::Fixed(_)
            | ast::TypeKind::Given(..)
            | ast::TypeKind::Asked(..)
            | ast::TypeKind::Error => return None,
        })
    }

    /// `type Weight = int where self >= 0`
    fn narrowed(&mut self, alias: &ast::Alias) {
        let name = alias.name.name;
        let base = self.ty(alias.ty.as_ref().expect("a type"));
        let condition = self.b.declare(name.as_str(), &[("self", base)], T::BOOL);
        let mut env = Env::default();
        env.local("self".into(), base, false);
        let holds = alias.condition.as_ref().expect("a condition");
        let holds = self.expr(holds, Some(T::BOOL), &mut env);
        let func = &mut self.b.program.funcs[condition];
        func.locals = env.locals;
        func.body = FuncBody::Expr(holds);
        let id = self.b.program.refined.push(mosaic_ir::Refined {
            name,
            base,
            condition,
            span: alias.name.span,
            count: None,
        });
        let ty = self.b.ty(Ty::Refined(id));
        self.types.insert(name, ty);
    }

    /// The first theme declares the tokens. Every other one has the values of the one before unless it has its own.
    fn theme(&mut self, theme: &ast::Theme) {
        let mut entries = Vec::new();
        flatten("", &theme.entries, &mut entries);
        let before = self.b.program.themes.raw.last().map(|t| t.values.clone());
        let mut values = before.unwrap_or_default();
        for (name, token) in entries {
            let tokens = &mut self.b.program.tokens;
            let known = tokens.iter_enumerated().find(|(_, t)| t.name == *name);
            let known = known.map(|(id, t)| (id, t.ty));
            let mut want = known.map(|(_, ty)| ty);
            if let Some(ty) = &token.ty {
                want = Some(self.ty(ty));
            }
            let value = self.expr(&token.value, want, &mut Env::default());
            match known {
                Some((id, _)) => values[id] = value,
                None => {
                    self.b.program.tokens.push(Token {
                        name: name.as_str().into(),
                        ty: value.ty,
                        derived: None,
                    });
                    values.push(value);
                }
            }
        }
        let spans = values.iter().map(|_| Span::default()).collect();
        self.b.program.themes.push(Theme {
            name: theme.name.name,
            values,
            spans,
            span: Span::default(),
        });
    }

    fn declare(&mut self, func: &ast::Func) -> Callable {
        let params: Vec<_> = func
            .params
            .iter()
            .map(|p| (p.name.name, self.ty(p.ty.as_ref().expect("a type"))))
            .collect();
        let params: Vec<(&str, TyId)> = params.iter().map(|(n, ty)| (n.as_str(), *ty)).collect();
        let ret = func.ret.as_ref().map_or(T::VOID, |ty| self.ty(ty));
        let id = self.b.declare(func.name.name.as_str(), &params, ret);
        self.b.program.funcs[id].span = func.span;
        Callable {
            id,
            params: func.params.clone(),
            is_method: false,
        }
    }

    /// Makes the body of a declared function.
    fn define(&mut self, id: FuncId, func: &ast::Func, mut env: Env) {
        env.locals = std::mem::take(&mut self.b.program.funcs[id].locals);
        env.names = func
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| (p.name.name, LocalId::new(i)))
            .collect();
        let ret = self.b.program.funcs[id].ret;
        env.ret = (ret != T::VOID).then_some(ret);
        let body = match func.body.as_ref().expect("a body") {
            ast::FuncBody::Expr(e) => self.expr(e, Some(ret), &mut env),
            ast::FuncBody::Block(block) => {
                let mut body = self.block(block, Some(ret), &mut env, ret == T::VOID);
                if ret != T::VOID && body.ty == T::VOID {
                    // Every way through it ends in a `return`.
                    body.ty = T::NEVER;
                }
                body
            }
        };
        let f: &mut Func = &mut self.b.program.funcs[id];
        f.locals = env.locals;
        f.body = FuncBody::Expr(body);
    }

    fn cell_ty(&self, comp: CompId, cell: CellId) -> TyId {
        self.b.program.comps[comp].cells[cell].ty
    }
}

impl Env {
    fn in_block(comp: CompId, block: BlockId) -> Self {
        Self {
            comp: Some((comp, block)),
            ..Self::default()
        }
    }

    fn local(&mut self, name: Symbol, ty: TyId, mutable: bool) -> LocalId {
        let id = self.locals.push(Local {
            name,
            ty,
            mutable,
            span: Span::default(),
        });
        self.names.push((name, id));
        id
    }

    /// The code with its locals.
    fn finish(self, expr: Expr) -> Code {
        let mut code = Code::constant(expr);
        code.locals = self.locals;
        code
    }
}

fn flatten<'a>(
    prefix: &str,
    entries: &'a [ast::ThemeEntry],
    out: &mut Vec<(String, &'a ast::ThemeToken)>,
) {
    for entry in entries {
        match entry {
            ast::ThemeEntry::Group(name, inner) => {
                flatten(&format!("{prefix}{}.", name.name), inner, out);
            }
            ast::ThemeEntry::Token(token) => {
                out.push((format!("{prefix}{}", token.name.name), token));
            }
            _ => panic!("a theme can only have tokens here"),
        }
    }
}

fn at(kind: ExprKind, ty: TyId, span: Span) -> Expr {
    Expr::new(kind, ty, span)
}
