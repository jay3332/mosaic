//! `page(…)`: what a component says about the page that it is shown on.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CompId, PageFact, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, ArgKind, ArgMode, Ident};

use super::super::Body;
use crate::checker::Checker;
use crate::comps::CodeRole;
use crate::decl::ModuleId;
use crate::suggest::similar;

impl<'a> Checker<'a> {
    /// Lowers `page(title: …, description: …)`.
    pub fn page_facts(&mut self, comp: CompId, module: ModuleId, args: &'a [ast::Arg]) {
        let mut body = self.comp_body(comp, module);
        body.role = Some(CodeRole::View);
        let mut given: Vec<(PageFact, Span)> = Vec::new();
        for arg in args {
            let ArgKind::Value {
                name: Some(name),
                mode: ArgMode::Plain,
                value,
            } = &arg.kind
            else {
                body.report(Diagnostic::error(
                    "component.page",
                    arg.span,
                    "`page` only takes facts with a name, such as `title: \"Our menu\"`",
                ));
                continue;
            };
            let Some(fact) = PageFact::named(name.name.as_str()) else {
                body.no_such_fact(*name, args);
                body.code(|b| b.expr(value, Some(TypeTable::ERROR)));
                continue;
            };
            if let Some((_, first)) = given.iter().find(|(of, _)| *of == fact) {
                body.report(
                    Diagnostic::error(
                        "component.duplicate_argument",
                        name.span,
                        format!("`{}` is given twice", name.name),
                    )
                    .label(*first, "the first time here"),
                );
                continue;
            }
            given.push((fact, name.span));
            let ty = body.c.type_of_fact(fact);
            let code = body.code(|b| b.check(value, ty));
            body.c.program.comps[comp].page.push((fact, code));
        }
    }

    fn type_of_fact(&mut self, fact: PageFact) -> TyId {
        let optional = match fact {
            PageFact::Title | PageFact::Description => return TypeTable::STR,
            PageFact::Listed => return TypeTable::BOOL,
            PageFact::Also => return self.ty(Ty::List(TypeTable::STR)),
            PageFact::Picture => (self.lang.image).map(|image| self.opaque(image, Vec::new())),
            PageFact::About => {
                let json = self.lang.enums.get(&Symbol::new("Json")).copied();
                json.map(|json| self.ty(Ty::Enum(json, Vec::new())))
            }
        };
        // The library has both, or the program isn't checked at all.
        optional.map_or(TypeTable::ERROR, |ty| self.ty(Ty::Optional(ty)))
    }
}

impl Body<'_, '_> {
    fn no_such_fact(&mut self, name: Ident, args: &[ast::Arg]) {
        let diagnostic = Diagnostic::error(
            "component.page",
            name.span,
            format!("a page says nothing with the name `{}`", name.name),
        );
        // One that is given already is not what was meant.
        let is_given = |fact: &str| {
            args.iter().any(|arg| match &arg.kind {
                ArgKind::Value {
                    name: Some(given), ..
                } => given.name.as_str() == fact,
                _ => false,
            })
        };
        let names = PageFact::ALL.map(PageFact::name);
        let names = names.into_iter().filter(|fact| !is_given(fact));
        self.report(match similar(name.name.as_str(), names) {
            Some(better) => diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            ),
            None => diagnostic
                .note("there are `title`, `description`, `picture`, `listed`, `about` and `also`"),
        });
    }
}
