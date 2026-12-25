//! What a `layout` or `draw` consists of: the function that places the children, or the one that paints.

use mosaic_base::{Diagnostic, FixStatus, IndexVec, Span, Symbol};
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
    /// Its parameters with their types.
    params: [(&'static str, &'static str); 2],
    /// The type of its result, if it has one.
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

/// The functions of which a `layout` or `draw` has one.
fn choices(item: &ast::Item) -> &'static [&'static Main] {
    match item.kind {
        ItemKind::Layout(_) => &[&ARRANGE],
        _ => &[&PAINT, &PIXEL],
    }
}

impl<'a> Checker<'a> {
    /// Finds the function of each `layout` and `draw` that places or paints, and checks its type.
    pub fn primitives(&mut self) {
        for (comp, item) in self.all_primitives() {
            let mut found = self.mains(comp, item).into_iter();
            let (Some((main, func)), second) = (found.next(), found.next()) else {
                continue;
            };
            if let Some((_, second)) = second {
                let span = self.program.funcs[second].span;
                let first = self.program.funcs[func].span;
                let diagnostic = Diagnostic::error(
                    "layout.function",
                    span,
                    "a drawing has `paint` or `pixel`, and not both",
                );
                self.report(diagnostic.label(first, "the other one is here"));
                continue;
            }
            self.comps[comp].used.insert(Symbol::new(main.name));
            if self.has_right_type(func, main) {
                self.is_main(comp, main, func);
            }
        }
    }

    /// Says which of them have no such function, and which functions in them nothing uses. When all code is checked.
    pub fn primitive_rules(&mut self) {
        for (comp, item) in self.all_primitives() {
            let (ItemKind::Layout(ast) | ItemKind::Draw(ast)) = &item.kind else {
                continue;
            };
            if self.mains(comp, item).is_empty() {
                self.no_main(comp, item, ast);
            } else {
                self.unused_helpers(comp, ast);
            }
        }
    }

    fn all_primitives(&self) -> Vec<(CompId, &'a ast::Item)> {
        let ids = (0..self.others.len()).map(|i| OtherId(i as u32));
        let all = ids.filter_map(|id| {
            let item = self.others[id].item;
            let target = &self.views.get(&id)?.target;
            match (&item.kind, target) {
                (ItemKind::Layout(_) | ItemKind::Draw(_), ViewTarget::Canvas(comp, _)) => {
                    Some((*comp, item))
                }
                _ => None,
            }
        });
        all.collect()
    }

    /// Those of its functions that make it what it is. There should be one.
    fn mains(&self, comp: CompId, item: &ast::Item) -> Vec<(&'static Main, FuncId)> {
        let funcs = &self.program.comps[comp].funcs;
        let mains = choices(item).iter().filter_map(|main| {
            let func = funcs.iter().find(|(name, _)| *name == main.name);
            func.map(|(_, func)| (*main, *func))
        });
        mains.collect()
    }

    fn is_main(&mut self, comp: CompId, main: &Main, func: FuncId) {
        let kind = match main.name {
            "arrange" => CompKind::Layout(func),
            "paint" => CompKind::Draw(func),
            _ => match self.painter(comp, func) {
                Some(paint) => CompKind::Draw(paint),
                None => return,
            },
        };
        self.program.comps[comp].kind = kind;
    }

    /// The first thing that is different from what a function should take and give. `Err` if it has errors of its own.
    fn difference(&mut self, func: FuncId, main: &Main) -> Result<Option<Span>, ()> {
        let of = &self.program.funcs[func];
        let (whole, ret) = (of.span, of.ret);
        let params: Vec<(TyId, Span)> = (of.locals.iter().take(of.params as usize))
            .map(|local| (local.ty, local.span))
            .collect();
        let mut types = params.iter().map(|(ty, _)| *ty).chain([ret]);
        if types.any(|ty| self.has_error(ty)) {
            return Err(());
        }
        let is = |ty: TyId, name: &str| match name {
            // It is an alias.
            "Children" => self.show(ty) == "List<Child>",
            _ => self.show(ty) == name,
        };
        if params.len() != main.params.len() {
            return Ok(Some(whole));
        }
        let pairs = params.iter().zip(main.params);
        let wrong = pairs.filter(|((ty, _), (_, name))| !is(*ty, name));
        let is_ret = match main.ret {
            Some(name) => is(ret, name),
            None => ret == TypeTable::VOID,
        };
        let wrong = wrong.map(|((_, span), _)| *span).next();
        Ok(wrong.or((!is_ret).then_some(whole)))
    }

    fn has_right_type(&mut self, func: FuncId, main: &Main) -> bool {
        match self.difference(func, main) {
            Ok(None) => true,
            Err(()) => false,
            Ok(Some(span)) => {
                let message = format!("`{}` is written `{}`", main.name, main.text());
                self.report(Diagnostic::error("layout.function", span, message));
                false
            }
        }
    }

    fn no_main(&mut self, comp: CompId, item: &'a ast::Item, ast: &'a ast::Primitive) {
        let choices = choices(item);
        let (first, name) = (choices[0], ast.name.name);
        let without = match first.name {
            "arrange" => "nothing says where its children are",
            _ => "nothing says what it paints",
        };
        let message = format!("`{name}` has no `{}`, so {without}", first.text());
        let mut diagnostic = Diagnostic::error("layout.function", ast.name.span, message);
        if let Some(second) = choices.get(1) {
            let text = second.text();
            diagnostic = diagnostic.note(format!("`{text}` gives each point its color instead"));
        }
        // A function that nothing uses is probably meant.
        let used = &self.comps[comp].used;
        let funcs = self.program.comps[comp].funcs.iter();
        let mut unused = funcs.filter(|(name, _)| !used.contains(name));
        let meant = match (unused.next(), unused.next()) {
            (Some((name, func)), None) => Some((*name, *func)),
            _ => None,
        };
        let mut fix = None;
        if let Some((name, func)) = meant {
            let fits = |main: &&&'static Main| self.difference(func, main) == Ok(None);
            fix = match choices.iter().find(fits) {
                Some(main) => Some((name, func, *main, FixStatus::Certain)),
                None if ast.funcs.len() == 1 => Some((name, func, first, FixStatus::Likely)),
                None => None,
            };
        }
        let diagnostic = if let Some((name, func, main, status)) = fix {
            let span = self.program.funcs[func].span;
            diagnostic.fix(status, format!("call `{name}` so"), span, main.name)
        } else {
            let end = Span::new(item.span.file, item.span.end - 1, item.span.end - 1);
            let text = &self.project.sources.file(end.file).text[..end.start as usize];
            let head = first.text();
            let new = match text.ends_with('\n') {
                true => format!("  {head} {{ … }}\n"),
                false => format!(" {head} {{ … }} "),
            };
            diagnostic.fix(FixStatus::Likely, "add it", end, new)
        };
        self.report(diagnostic);
    }

    /// Functions that neither the layout or drawing itself nor its other functions use.
    fn unused_helpers(&mut self, comp: CompId, ast: &'a ast::Primitive) {
        for func in &ast.funcs {
            let name = func.name;
            if self.comps[comp].used.contains(&name.name) {
                continue;
            }
            let whole = Span::new(name.span.file, func.span.start, func.span.end);
            let message = format!(
                "nothing in `{}` uses the function `{}`",
                ast.name.name, name.name
            );
            self.report(Diagnostic::warning("name.unused", name.span, message).fix(
                FixStatus::Likely,
                "remove it",
                self.whole_line(whole),
                "",
            ));
        }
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
        self.program.comps[comp]
            .funcs
            .push((Symbol::new("paint"), id));
        Some(id)
    }
}
