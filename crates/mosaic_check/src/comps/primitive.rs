//! What a `layout` or `draw` consists of: `arrange`, `paint` or `pixel`.

use mosaic_base::{Diagnostic, IndexVec, Span, Symbol};
use mosaic_ir::{
    BlockId, CompId, CompKind, Expr, ExprKind, FuncBody, FuncId, Local, LocalId, Ty, TyId,
    TypeTable,
};
use mosaic_syntax::ast::{self, ItemKind};

use crate::checker::Checker;
use crate::comps::ViewTarget;
use crate::decl::{Def, FuncInfo, OtherId, Owner, TypeDef, TypeParams};

/// A function that makes a `layout` or `draw` what it is.
struct Main {
    name: &'static str,
    params: [(&'static str, &'static str); 2],
    ret: Option<&'static str>,
}

const ARRANGE: Main = Main {
    name: "arrange",
    params: [("children", "Children"), ("limits", "Limits")],
    ret: Some("Size"),
};
const PAINT: Main = Main {
    name: "paint",
    params: [("canvas", "Canvas"), ("size", "Size")],
    ret: None,
};
const PIXEL: Main = Main {
    name: "pixel",
    params: [("at", "Point"), ("size", "Size")],
    ret: Some("Color"),
};

impl Main {
    /// As it is written: `func paint(canvas: Canvas, size: Size)`
    fn text(&self) -> String {
        let [(a, of_a), (b, of_b)] = self.params;
        let ret = self.ret.map(|ty| format!(" -> {ty}")).unwrap_or_default();
        format!("func {}({a}: {of_a}, {b}: {of_b}){ret}", self.name)
    }
}

impl<'a> Checker<'a> {
    /// Finds the function of each `layout` and `draw` that places or paints, and checks its type.
    pub fn primitives(&mut self) {
        for id in (0..self.others.len()).map(|i| OtherId(i as u32)) {
            let (ast, is_layout) = match &self.others[id].item.kind {
                ItemKind::Layout(ast) => (ast, true),
                ItemKind::Draw(ast) => (ast, false),
                _ => continue,
            };
            let Some(sig) = self.views.get(&id).cloned() else {
                continue;
            };
            let ViewTarget::Canvas(comp, _) = sig.target else {
                continue;
            };
            let choices: &[&Main] = match is_layout {
                true => &[&ARRANGE],
                false => &[&PAINT, &PIXEL],
            };
            self.primitive(comp, ast, choices);
        }
    }

    fn primitive(&mut self, comp: CompId, ast: &'a ast::Primitive, choices: &[&Main]) {
        let funcs = &self.program.comps[comp].funcs;
        let mut found = choices.iter().filter_map(|main| {
            let func = funcs.iter().find(|(name, _)| *name == main.name);
            func.map(|(_, func)| (*main, *func))
        });
        let (Some((main, func)), second) = (found.next(), found.next()) else {
            let texts: Vec<String> = choices.iter().map(|m| format!("`{}`", m.text())).collect();
            let what = if choices.len() == 1 {
                "places its children"
            } else {
                "paints something"
            };
            let name = ast.name.name;
            self.report(
                Diagnostic::error(
                    "component.root",
                    ast.name.span,
                    format!("nothing in `{name}` {what}"),
                )
                .note(format!("it needs {}", texts.join(" or "))),
            );
            return;
        };
        if let Some((_, second)) = second {
            let span = self.program.funcs[second].span;
            let first = self.program.funcs[func].span;
            self.report(
                Diagnostic::error(
                    "component.root",
                    span,
                    "a drawing has `paint` or `pixel`, and not both",
                )
                .label(first, "the other one is here"),
            );
            return;
        }
        self.comps[comp].used.insert(Symbol::new(main.name));
        if !self.has_right_type(func, main) {
            return;
        }
        self.program.comps[comp].kind = match main.name {
            "arrange" => CompKind::Layout(func),
            "paint" => CompKind::Draw(func),
            _ => match self.painter(comp, func) {
                Some(paint) => CompKind::Draw(paint),
                None => return,
            },
        };
    }

    /// Whether a function takes and gives what it should. Reports the first thing that is different.
    fn has_right_type(&mut self, func: FuncId, main: &Main) -> bool {
        let of = &self.program.funcs[func];
        let (span, ret, count) = (of.span, of.ret, of.params as usize);
        let params: Vec<(TyId, Span)> = (of.locals.iter().take(count))
            .map(|local| (local.ty, local.span))
            .collect();
        let types = params.iter().map(|(ty, _)| *ty).chain([ret]);
        if types.clone().any(|ty| self.has_error(ty)) {
            return false;
        }
        let named = |ty: TyId| self.show(ty);
        let is_same = |ty: TyId, name: &str| match name {
            // It is an alias.
            "Children" => named(ty) == "List<Child>",
            _ => named(ty) == name,
        };
        let wrong = if params.len() != 2 {
            Some(span)
        } else {
            let wrong = (params.iter().zip(main.params)).find(|((ty, _), (_, name))| !is_same(*ty, name));
            let is_ret = match main.ret {
                Some(name) => is_same(ret, name),
                None => ret == TypeTable::VOID,
            };
            let wrong = wrong.map(|((_, span), _)| *span);
            wrong.or((!is_ret).then_some(span))
        };
        let Some(wrong) = wrong else {
            return true;
        };
        self.report(Diagnostic::error(
            "component.root",
            wrong,
            format!("`{}` is written `{}`", main.name, main.text()),
        ));
        false
    }

    /// `func paint(canvas: Canvas, size: Size) { canvas.shade(size, pixel) }`, for a drawing with `pixel`.
    fn painter(&mut self, comp: CompId, pixel: FuncId) -> Option<FuncId> {
        let entry = self.prelude.get(&Symbol::new("Canvas"))?;
        let Def::Type(TypeDef::Opaque(canvas)) = entry.def else {
            return None;
        };
        let canvas = self.opaque(canvas, Vec::new());
        let shade = self.func_named(canvas, "shade")?;
        let of = &self.program.funcs[pixel];
        let (span, ret) = (of.span, of.ret);
        let types: Vec<TyId> = of.locals.iter().take(2).map(|local| local.ty).collect();
        let size = types[1];
        let ty = self.ty(Ty::Func {
            is_async: false,
            params: types,
            ret,
        });
        let module = self.comps[comp].module;
        let info = FuncInfo::made(module, Owner::Component(comp), TypeParams::from([]));
        let name = format!("{}.paint", self.comps[comp].name);
        let id = self.new_func(Symbol::new(&name), span, info);
        let read = |i: u32, ty: TyId| Expr::new(ExprKind::Local(LocalId(i)), ty, span);
        let values = vec![
            read(0, canvas),
            read(1, size),
            Expr::new(ExprKind::Closure(pixel, Vec::new()), ty, span),
        ];
        let call = ExprKind::Call(shade, Vec::new(), values);
        let func = &mut self.program.funcs[id];
        func.owner = Some((comp, BlockId(0)));
        func.params = 2;
        func.defaults = vec![None; 2];
        let local = |name: &str, ty| Local {
            name: Symbol::new(name),
            ty,
            mutable: false,
            span,
        };
        func.locals = IndexVec::from_iter([local("canvas", canvas), local("size", size)]);
        func.body = FuncBody::Expr(Expr::new(call, TypeTable::VOID, span));
        self.program.comps[comp].funcs.push((Symbol::new("paint"), id));
        Some(id)
    }
}
