//! What the declaration of a layout or drawing needs: the function that places the children, or the one that paints.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CompId, FuncId, TyId, TypeTable};
use mosaic_syntax::ast::{self, ItemKind};

use crate::checker::Checker;
use crate::comps::ViewTarget;

/// The function of a layout or drawing, as it has to be.
struct Wanted {
    name: &'static str,
    /// Its parameters with their types.
    params: [(&'static str, &'static str); 2],
    /// The type of its result, if it has one.
    ret: Option<&'static str>,
    /// What is missing without it.
    without: &'static str,
}

const PAINT: Wanted = Wanted {
    name: "paint",
    params: [("canvas", "Canvas"), ("size", "Size")],
    ret: None,
    without: "nothing says what it paints",
};

const ARRANGE: Wanted = Wanted {
    name: "arrange",
    params: [("children", "Children"), ("limits", "Limits")],
    ret: Some("Size"),
    without: "nothing says where its children are",
};

impl Wanted {
    /// Its declaration without a body.
    fn head(&self) -> String {
        let [(a, a_type), (b, b_type)] = self.params;
        let ret = self.ret.map_or(String::new(), |ret| format!(" -> {ret}"));
        format!("func {}({a}: {a_type}, {b}: {b_type}){ret}", self.name)
    }
}

impl<'a> Checker<'a> {
    /// Checks that each layout and each drawing has its function, and that nothing else is in it that isn't used.
    pub fn primitives(&mut self) {
        for id in self.others.indices() {
            let item = self.others[id].item;
            let (ast, wanted) = match &item.kind {
                ItemKind::Draw(ast) => (ast, &PAINT),
                ItemKind::Layout(ast) => (ast, &ARRANGE),
                _ => continue,
            };
            let Some(sig) = self.view_sig(id) else {
                continue;
            };
            let ViewTarget::Canvas(comp, _) = sig.target else {
                continue;
            };
            let funcs = self.program.comps[comp].funcs.clone();
            let name = Symbol::new(wanted.name);
            match funcs.iter().find(|(own, _)| *own == name) {
                Some((_, func)) => {
                    self.has_shape(*func, ast, wanted);
                    self.unused_helpers(comp, ast, wanted);
                }
                None => self.no_function(comp, item, ast, wanted),
            }
        }
    }

    /// The types of the parameters of a function, and of its result.
    fn takes_and_gives(&self, func: FuncId) -> (Vec<TyId>, TyId) {
        let of = &self.program.funcs[func];
        let params = of.locals.raw.iter().take(of.params as usize);
        (params.map(|local| local.ty).collect(), of.ret)
    }

    fn fits(&self, func: FuncId, wanted: &Wanted) -> bool {
        let (params, ret) = self.takes_and_gives(func);
        let is = |ty: TyId, name: &str| {
            let name = match name {
                "Children" => "List<Child>",
                _ => name,
            };
            ty == TypeTable::ERROR || self.show(ty) == name
        };
        let ret_fits = match wanted.ret {
            Some(name) => is(ret, name),
            None => ret == TypeTable::VOID,
        };
        let types = wanted.params.iter().map(|(_, ty)| *ty);
        ret_fits
            && params.len() == wanted.params.len()
            && params.iter().zip(types).all(|(ty, name)| is(*ty, name))
    }

    fn has_shape(&mut self, func: FuncId, ast: &'a ast::Primitive, wanted: &Wanted) {
        if self.fits(func, wanted) {
            return;
        }
        let span = self.program.funcs[func].span;
        let head = wanted.head();
        self.report(Diagnostic::error(
            "layout.function",
            span,
            format!(
                "`{}` needs `{head}`, and this one is different",
                ast.name.name
            ),
        ));
    }

    fn no_function(
        &mut self,
        comp: CompId,
        item: &'a ast::Item,
        ast: &'a ast::Primitive,
        wanted: &Wanted,
    ) {
        let head = wanted.head();
        let diagnostic = Diagnostic::error(
            "layout.function",
            ast.name.span,
            format!("`{}` has no `{head}`, so {}", ast.name.name, wanted.without),
        );
        // A function that nothing uses is probably meant.
        let funcs = self.program.comps[comp].funcs.clone();
        let mut unused = funcs
            .iter()
            .filter(|(name, _)| !self.comps[comp].used.contains(name));
        let meant = match (unused.next(), unused.next()) {
            (Some((name, func)), None) => Some((*name, *func)),
            _ => None,
        };
        let diagnostic = if let Some((name, func)) = meant
            && (self.fits(func, wanted) || ast.funcs.len() == 1)
        {
            let status = match self.fits(func, wanted) {
                true => FixStatus::Certain,
                false => FixStatus::Likely,
            };
            let span = self.program.funcs[func].span;
            diagnostic.fix(status, format!("call `{name}` so"), span, wanted.name)
        } else {
            let end = Span::new(item.span.file, item.span.end - 1, item.span.end - 1);
            let text = &self.project.sources.file(end.file).text[..end.start as usize];
            let new = match text.ends_with('\n') {
                true => format!("  {head} {{ … }}\n"),
                false => format!(" {head} {{ … }} "),
            };
            diagnostic.fix(FixStatus::Likely, "add it", end, new)
        };
        self.report(diagnostic);
    }

    /// Functions that neither the layout or drawing itself nor its other functions use.
    fn unused_helpers(&mut self, comp: CompId, ast: &'a ast::Primitive, wanted: &Wanted) {
        for func in &ast.funcs {
            let name = func.name;
            if name.name == wanted.name || self.comps[comp].used.contains(&name.name) {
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
}
