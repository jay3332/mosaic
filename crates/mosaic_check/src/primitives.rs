//! What the declaration of a layout or drawing needs: the function that places the children, or the one that paints. Neither may do
//! anything else.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CompId, CompKind, FuncId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, ItemKind};

use crate::checker::Checker;
use crate::comps::{Sort, ViewTarget};
use crate::decl::{Owner, Source};
use crate::shaders::pixel_of;

/// The function of a layout or drawing, as it has to be.
struct Wanted {
    name: &'static str,
    /// Its parameters with their types.
    params: &'static [(&'static str, &'static str)],
    /// The type of its result, if it has one.
    ret: Option<&'static str>,
    /// What is missing without it.
    without: &'static str,
}

const PAINT: Wanted = Wanted {
    name: "paint",
    params: &[("canvas", "Canvas"), ("size", "Size")],
    ret: None,
    without: "nothing says what it paints",
};

/// A shader. It is only looked for when it is there, so nothing is missing without it.
const PIXEL: Wanted = Wanted {
    name: "pixel",
    params: &[("at", "Point"), ("size", "Size")],
    ret: Some("Color"),
    without: "",
};

/// A shader that sees what is behind it.
const EFFECT: Wanted = Wanted {
    name: "pixel",
    params: &[("at", "Point"), ("size", "Size"), ("behind", "Layer")],
    ret: Some("Color"),
    without: "",
};

const ARRANGE: Wanted = Wanted {
    name: "arrange",
    params: &[("children", "Children"), ("limits", "Limits")],
    ret: Some("Size"),
    without: "nothing says where its children are",
};

impl Wanted {
    /// Its declaration without a body.
    fn head(&self) -> String {
        let params: Vec<_> = self
            .params
            .iter()
            .map(|(name, ty)| format!("{name}: {ty}"))
            .collect();
        let ret = self.ret.map_or(String::new(), |ret| format!(" -> {ret}"));
        format!("func {}({}){ret}", self.name, params.join(", "))
    }
}

impl<'a> Checker<'a> {
    /// Checks that each layout and each drawing has its function, and that nothing else is in it that isn't used.
    pub fn primitives(&mut self) {
        for id in self.others.indices() {
            let item = self.others[id].item;
            let (ast, wanted) = match &item.kind {
                ItemKind::Draw(ast) => match pixel_of(ast) {
                    Some(pixel) if self.sees_behind(pixel) => (ast, &EFFECT),
                    Some(_) => (ast, &PIXEL),
                    None => (ast, &PAINT),
                },
                ItemKind::Layout(ast) => (ast, &ARRANGE),
                _ => continue,
            };
            let Some(sig) = self.view_sig(id) else {
                continue;
            };
            let ViewTarget::Canvas(comp, _) = sig.target else {
                continue;
            };
            // Its code is only checked if the program uses it, and has no mistakes.
            if self.is_known_right(self.comps[comp].module) {
                continue;
            }
            let funcs = self.program.comps[comp].funcs.clone();
            for (name, func) in &funcs {
                self.no_effects_in_head(comp, *name, *func);
            }
            let name = Symbol::new(wanted.name);
            match funcs.iter().find(|(own, _)| *own == name) {
                Some((_, func)) => {
                    self.has_shape(*func, ast, wanted);
                    // Code of the library that waits until something uses it hasn't said yet what it uses itself.
                    if !self.is_known_right(self.comps[comp].module) {
                        self.unused_helpers(comp, ast, wanted);
                    }
                }
                None => self.no_function(comp, item, ast, wanted),
            }
        }
    }

    /// Whether the function of a shader is meant for an effect.
    fn sees_behind(&self, pixel: &ast::Func) -> bool {
        let mut types = pixel.params.iter().flat_map(|param| &param.ty);
        pixel.params.len() > 2 || types.any(|ty| self.text(ty.span) == "Layer")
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
            ty == TypeTable::ERROR || self.is_called(ty, name) && self.is_library_type(ty)
        };
        let ret_fits = match wanted.ret {
            Some(name) => is(ret, name),
            None => ret == TypeTable::VOID,
        };
        let types = wanted.params.iter().map(|(_, ty)| *ty);
        let ast = self.funcs[func].source.func();
        ret_fits
            && ast.is_none_or(|ast| ast.generics.is_empty())
            && params.len() == wanted.params.len()
            && params.iter().zip(types).all(|(ty, name)| is(*ty, name))
    }

    /// Whether a type has the name of one that a layout or drawing needs. It can still be another one.
    fn is_called(&self, ty: TyId, name: &str) -> bool {
        let name = match name {
            "Children" => "List<Child>",
            _ => name,
        };
        self.show(ty) == name
    }

    /// Whether a type isn't one that the program has declared itself.
    fn is_library_type(&self, ty: TyId) -> bool {
        let module = match self.kind(ty) {
            Ty::List(item) => return self.is_library_type(*item),
            Ty::Struct(id, _) => self.structs[*id].module,
            Ty::Enum(id, _) => self.enums[*id].module,
            Ty::Refined(id) => self.refined[*id].module,
            Ty::Opaque(id) => self.opaque_decls[self.opaques[*id].0].module,
            _ => return true,
        };
        self.modules[module].is_std
    }

    /// The name of a type of the program in the place of one of the library that has the same name.
    fn other_type(&self, func: FuncId, wanted: &Wanted) -> Option<&'static str> {
        let (params, ret) = self.takes_and_gives(func);
        let types = wanted.params.iter().map(|(_, ty)| *ty);
        let mut pairs = params
            .into_iter()
            .zip(types)
            .chain(wanted.ret.map(|name| (ret, name)));
        let found =
            pairs.find(|(ty, name)| self.is_called(*ty, name) && !self.is_library_type(*ty));
        found.map(|(_, name)| name)
    }

    fn has_shape(&mut self, func: FuncId, ast: &'a ast::Primitive, wanted: &Wanted) {
        if self.fits(func, wanted) {
            return;
        }
        let span = self.program.funcs[func].span;
        let head = wanted.head();
        let message = format!(
            "`{}` needs `{head}`, and this one is different",
            ast.name.name
        );
        let mut diagnostic = Diagnostic::error("layout.function", span, message);
        if let Some(name) = self.other_type(func, wanted) {
            diagnostic = diagnostic.note(format!(
                "`{name}` is a type of the program here, and not the one of the library: give the type another name"
            ));
        }
        if let Some(edits) = self.in_order(func, wanted) {
            let title = "put them in this order";
            diagnostic = diagnostic.fix_edits(FixStatus::Certain, title, edits);
        } else if let Some(edits) = self.with_types(func, wanted) {
            let title = "give it these parameters";
            diagnostic = diagnostic.fix_edits(FixStatus::Likely, title, edits);
        }
        self.report(diagnostic);
    }

    /// The edits that correct the types of parameters and add those that are missing, if the rest of the head is right.
    fn with_types(&self, func: FuncId, wanted: &Wanted) -> Option<Vec<Edit>> {
        let ast = self.funcs[func].source.func()?;
        let ret = ast.ret.as_ref().map(|ret| self.text(ret.span));
        if ast.params.len() > wanted.params.len() || ret != wanted.ret {
            return None;
        }
        let mut edits = Vec::new();
        for (param, (_, ty)) in ast.params.iter().zip(wanted.params) {
            let written = param.ty.as_ref()?.span;
            if self.text(written) != *ty {
                edits.push(Edit {
                    span: written,
                    text: ty.to_string(),
                });
            }
        }
        let missing = &wanted.params[ast.params.len()..];
        if !missing.is_empty() {
            let missing: Vec<String> = missing.iter().map(|(n, ty)| format!("{n}: {ty}")).collect();
            let missing = missing.join(", ");
            edits.push(match ast.params.last() {
                Some(last) => Edit {
                    span: last.ty.as_ref()?.span.at_end(),
                    text: format!(", {missing}"),
                },
                // After the parenthesis.
                None => {
                    let end = ast.name.span.end + 1;
                    Edit {
                        span: Span::new(ast.name.span.file, end, end),
                        text: missing,
                    }
                }
            });
        }
        (!edits.is_empty()).then_some(edits)
    }

    /// How to put the parameters in order if that is all that is wrong.
    fn in_order(&self, func: FuncId, wanted: &Wanted) -> Option<Vec<Edit>> {
        let params = &self.funcs[func].source.func()?.params;
        let written = |param: &ast::Param| param.ty.as_ref().map(|ty| self.text(ty.span));
        let gives = self.text(self.funcs[func].source.func()?.ret.as_ref()?.span);
        if params.len() != wanted.params.len() || wanted.ret != Some(gives) {
            return None;
        }
        let whole = |param: &ast::Param| {
            let end = param
                .ty
                .as_ref()
                .map_or(param.name.span.end, |ty| ty.span.end);
            Span::new(param.name.span.file, param.name.span.start, end)
        };
        let mut edits = Vec::new();
        for (param, (_, ty)) in params.iter().zip(wanted.params) {
            let meant = params.iter().find(|other| written(other) == Some(ty))?;
            if !std::ptr::eq(meant, param) {
                edits.push(Edit {
                    span: whole(param),
                    text: self.text(whole(meant)).to_owned(),
                });
            }
        }
        (!edits.is_empty()).then_some(edits)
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
        // A drawing can also have a function that gives colors.
        let wanted = match meant {
            Some((_, func)) if wanted.name == PAINT.name => [&PIXEL, &EFFECT]
                .into_iter()
                .find(|other| self.fits(func, other))
                .unwrap_or(wanted),
            _ => wanted,
        };
        let diagnostic = if let Some((name, func)) = meant
            && self.fits(func, wanted)
        {
            let span = self.program.funcs[func].span;
            let title = format!("call `{name}` so");
            diagnostic.fix(FixStatus::Certain, title, span, wanted.name)
        } else if let Some((name, _)) = meant
            && ast.funcs.len() == 1
        {
            diagnostic.note(format!(
                "if `{name}` is meant, it needs this name and these parameters"
            ))
        } else {
            let file = item.span.file;
            let end = self.closing(item.span, '}').start as usize;
            let text = &self.project.sources.file(file).text[..end];
            // On one line, a `;` separates it from other functions.
            let before = text.trim_end_matches(' ');
            let (at, new) = if text.ends_with('\n') {
                (text, format!("  {head} {{ … }}\n"))
            } else {
                let sign = if before.ends_with('{') { "" } else { ";" };
                let space = &" "[..usize::from(before.len() == text.len())];
                (before, format!("{sign} {head} {{ … }}{space}"))
            };
            let at = Span::new(file, at.len() as u32, at.len() as u32);
            diagnostic.fix(FixStatus::Likely, "add it", at, new)
        };
        self.report(diagnostic);
    }

    /// Functions that neither the layout or drawing itself nor its other functions use.
    fn unused_helpers(&mut self, comp: CompId, ast: &'a ast::Primitive, wanted: &Wanted) {
        // Nothing of a drawing of the library that waits is checked, so it uses nothing yet.
        if self.is_known_right(self.comps[comp].module) {
            return;
        }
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
            let mut diagnostic = Diagnostic::warning("name.unused", name.span, message);
            if name.name == PIXEL.name && wanted.name == PAINT.name {
                diagnostic = diagnostic.note(
                    "a `draw` is painted by one of `paint` and `pixel`: with both, by `paint`",
                );
            }
            self.report(diagnostic.fix(FixStatus::Likely, "remove it", self.whole_line(whole), ""));
        }
    }

    /// Whether a function is written in a layout or drawing, where everything has to be pure. What it does with the canvas or the
    /// children isn't an effect.
    pub fn is_in_drawing(&self, func: FuncId) -> bool {
        let info = &self.funcs[func];
        matches!(info.owner, Owner::Component(comp) if self.comps[comp].sort == Sort::Primitive)
            && matches!(info.source, Source::Func(_))
    }

    /// Whether the head of a function says that it can have effects.
    pub fn promises_effects(&self, func: FuncId) -> bool {
        self.funcs[func].needs.is_some() || self.program.funcs[func].is_async
    }

    /// Reports `needs` and `async` in a layout or drawing.
    fn no_effects_in_head(&mut self, comp: CompId, name: Symbol, func: FuncId) {
        let Some(ast) = self.funcs[func].source.func() else {
            return;
        };
        let kind = match self.program.comps[comp].kind {
            CompKind::Layout(_) => "layout",
            _ => "draw",
        };
        if let Some(span) = ast.needs_span {
            let message =
                format!("`{name}` is in a `{kind}`, where no function can need something");
            let mut diagnostic = Diagnostic::error("effect.not_pure", span, message)
                .note(self.why_pure_drawing(comp));
            if !ast.needs.is_empty() {
                diagnostic = diagnostic
                    .note("layouts and drawings only know their parameters: pass the value as one");
            }
            self.report(diagnostic);
        }
        if ast.is_async {
            let before = Span::new(ast.span.file, ast.span.start, ast.name.span.start);
            let at = self.text(before).find("async").unwrap_or(0) as u32 + before.start;
            let word = Span::new(before.file, at, at + "async".len() as u32);
            let message = format!("`{name}` is in a `{kind}`, where no function can wait");
            self.report(
                Diagnostic::error("effect.not_pure", word, message)
                    .note(self.why_pure_drawing(comp)),
            );
        }
    }

    /// Why nothing in it can have an effect, as a note.
    pub fn why_pure_drawing(&self, comp: CompId) -> &'static str {
        match self.program.comps[comp].kind {
            CompKind::Layout(_) => {
                "a `layout` only places its children, and does it as often as their sizes are asked for"
            }
            _ => {
                "a `draw` only paints, and does it again whenever something that it uses has changed"
            }
        }
    }
}
