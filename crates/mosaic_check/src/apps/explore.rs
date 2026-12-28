//! `explore C { vary … across … judge … }`

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CompId, Dimension, DimensionKind, Explore, ExprKind, TyId, TypeTable};
use mosaic_syntax::ast::{self, BinaryOp, Ident};

use super::constants::{Constant, Goal};
use super::or_similar;
use crate::checker::Checker;
use crate::comps::ViewSig;
use crate::decl::{Def, ModuleId};
use crate::hash::Map;
use crate::members::Env;
use crate::types::Wanted;

/// What pictures are ranked by.
const MEASURES: [&str; 6] = [
    "contrast",
    "alignment",
    "rhythm",
    "hierarchy",
    "balance",
    "density",
];

/// What can be changed around a component.
const AROUND: [(&str, DimensionKind); 5] = [
    ("dark", DimensionKind::Dark),
    ("can_hover", DimensionKind::CanHover),
    ("direction", DimensionKind::Direction),
    ("reduced_motion", DimensionKind::ReducedMotion),
    ("theme", DimensionKind::Theme),
];

impl<'a> Checker<'a> {
    pub(super) fn explore(&mut self, module: ModuleId, ast: &'a ast::Explore, word: Span) {
        let found = self.explored(module, &ast.target);
        let mut seen = Map::default();
        let mut of = |c: &mut Self, dimensions: &'a [(ast::Expr, ast::Expr)]| {
            let each = dimensions.iter().filter_map(|(what, values)| {
                c.dimension(
                    module,
                    found.as_ref().map(|(_, sig)| &**sig),
                    what,
                    values,
                    &mut seen,
                )
            });
            each.collect::<Vec<_>>()
        };
        let vary = of(self, &ast.vary);
        let across = of(self, &ast.across);
        let mut judge = Vec::new();
        if let Some(e) = &ast.judge {
            self.measures(e, &mut judge);
        }
        let Some((comp, _)) = found else {
            return;
        };
        self.program.explores.push(Explore {
            comp,
            vary,
            across,
            judge,
            span: word,
        });
    }

    /// The component after `explore`.
    fn explored(
        &mut self,
        module: ModuleId,
        path: &'a ast::Path,
    ) -> Option<(CompId, std::sync::Arc<ViewSig>)> {
        let span = path.parts.last()?.span;
        let entry = self.path_entry(path, module, Wanted::Value)?;
        let sig = match entry.def {
            Def::Error => return None,
            Def::Other(id) => self.view_sig(id),
            _ => None,
        };
        let comp = sig.as_ref().and_then(|sig| sig.comp());
        let name = self.text(span);
        let (Some(sig), Some(comp)) = (sig, comp) else {
            let what = match entry.def {
                Def::Other(id) if self.others[id].is_view() => "built in",
                def => self.what(def),
            };
            self.report(Diagnostic::error(
                "explore.target",
                span,
                format!(
                    "`{name}` is {what}, and `explore` makes variants of a component of the program"
                ),
            ));
            return None;
        };
        if !sig.sig.generics.is_empty() {
            self.report(
                Diagnostic::error(
                    "explore.target",
                    span,
                    format!("nothing says which types `{name}` should have"),
                )
                .note(
                    "write a component without type parameters that shows it, and explore that one",
                ),
            );
            return None;
        }
        Some((comp, sig))
    }

    fn dimension(
        &mut self,
        module: ModuleId,
        sig: Option<&ViewSig>,
        what: &'a ast::Expr,
        values: &'a ast::Expr,
        seen: &mut Map<String, Span>,
    ) -> Option<Dimension> {
        let found = self.what_changes(module, sig, what);
        let kind = found.as_ref().map(|(kind, _)| kind.clone());
        if let Some((_, ty)) = found {
            // Editors want to say what it is.
            self.index.types.push((what.span, ty));
        }
        let ty = match found {
            Some((_, ty)) if ty != TypeTable::ERROR => Some(self.list(ty)),
            _ => Some(TypeTable::ERROR),
        };
        if kind.is_some() {
            // However it is written, with spaces or in brackets.
            let text: String = self.text(what.span).split_whitespace().collect();
            if let Some(first) = seen.insert(text, what.span) {
                self.report(
                    Diagnostic::error(
                        "explore.target",
                        what.span,
                        format!("`{}` is changed twice", self.text(what.span)),
                    )
                    .label(first, "the first time is here"),
                );
            }
        }
        let (code, effects, _) = self.constant_code(values, ty, Env::module(module), None);
        let what = kind?;
        if self.has_error(code.expr.ty) || code.expr.ty == TypeTable::ERROR {
            return None;
        }
        if matches!(&code.expr.kind, ExprKind::List(values) if values.is_empty()) {
            self.report(Diagnostic::error(
                "explore.target",
                code.expr.span,
                "this list is empty, so there is nothing to try",
            ));
            return None;
        }
        self.apps.constants.push(Constant {
            effects,
            what: "a list of values to try",
            code: "const.not_pure",
            goal: Goal::Nowhere,
        });
        Some(Dimension { what, values: code })
    }

    /// What stands before `in`, with the type of its values.
    fn what_changes(
        &mut self,
        module: ModuleId,
        sig: Option<&ViewSig>,
        what: &'a ast::Expr,
    ) -> Option<(DimensionKind, TyId)> {
        use ast::ExprKind as K;
        match &what.kind {
            K::Error => return None,
            K::Paren(inner) => return self.what_changes(module, sig, inner),
            K::Name(name) => {
                let name = Ident {
                    name: *name,
                    span: what.span,
                };
                if let Some(sig) = sig
                    && let Some(prop) = sig.prop(name.name)
                {
                    self.index.refer(name.span, sig.prop_defs[prop]);
                    let ty = sig.sig.params[prop].ty;
                    return Some((DimensionKind::Property(sig.cells[prop]), ty));
                }
                let around = AROUND.iter().find(|(n, _)| name.name == *n);
                if let Some((text, kind)) = around {
                    let ty = match *text {
                        "direction" => self.enum_called("TextDirection")?,
                        "theme" => self.theme_ty()?,
                        _ => TypeTable::BOOL,
                    };
                    return Some((kind.clone(), ty));
                }
                // Without the component nobody knows its properties.
                let sig = sig?;
                let diagnostic = Diagnostic::error(
                    "explore.target",
                    name.span,
                    format!("`{}` has no property `{}`", sig.sig.name, name.name),
                );
                if matches!(name.name.as_str(), "width" | "height") {
                    let new = format!("self.{}", name.name);
                    let title = format!("use `{new}`");
                    self.report(diagnostic.fix(FixStatus::Certain, title, name.span, new));
                    return None;
                }
                let props = sig.sig.params.iter().map(|p| p.name.as_str());
                let known = props.chain(AROUND.iter().map(|(n, _)| *n));
                let diagnostic = or_similar(diagnostic, name, known);
                self.report(diagnostic.note(HOW));
                return None;
            }
            K::Member { object, name, .. } => match &object.kind {
                K::SelfValue if name.name == "width" => {
                    return Some((DimensionKind::Width, TypeTable::PX));
                }
                K::SelfValue if name.name == "height" => {
                    return Some((DimensionKind::Height, TypeTable::PX));
                }
                K::SelfValue => {
                    if let Some(sig) = sig
                        && let Some(prop) = sig.prop(name.name)
                    {
                        self.index.refer(name.span, sig.prop_defs[prop]);
                        let ty = sig.sig.params[prop].ty;
                        return Some((DimensionKind::Property(sig.cells[prop]), ty));
                    }
                    let diagnostic = Diagnostic::error(
                        "explore.target",
                        name.span,
                        format!("`self.{}` can't be set from outside", name.name),
                    );
                    self.report(or_similar(diagnostic, *name, ["width", "height"]).note(HOW));
                    return None;
                }
                K::Member {
                    object: theme,
                    name: group,
                    ..
                } if matches!(theme.kind, K::Name(n) if n == "theme") => {
                    return self.explored_token(module, *group, *name);
                }
                _ => {}
            },
            _ => {}
        }
        self.report(
            Diagnostic::error(
                "explore.target",
                what.span,
                "this is nothing that can be changed from outside",
            )
            .note(HOW),
        );
        None
    }

    /// `theme.color.accent`
    fn explored_token(
        &mut self,
        module: ModuleId,
        group: Ident,
        name: Ident,
    ) -> Option<(DimensionKind, TyId)> {
        let token = self.known_token(module, group.name, name.name);
        if token.is_none() && self.is_of_base(group.name, Some(name.name)) {
            self.unknown_token(module, group, name, None);
            return None;
        }
        if !self.knows_group(module, group.name) {
            let diagnostic = Diagnostic::error(
                "explore.target",
                group.span,
                format!("themes have no group of tokens `{}`", group.name),
            );
            let groups: Vec<Symbol> = self.known_groups(module).collect();
            let diagnostic = or_similar(diagnostic, group, groups.iter().map(|g| g.as_str()));
            self.report(diagnostic);
            return None;
        }
        let Some(token) = token else {
            let names = self.known_tokens(module, group.name);
            let mut names: Vec<&str> = names.iter().map(|(name, _)| name.as_str()).collect();
            names.sort_unstable();
            let diagnostic = Diagnostic::error(
                "explore.target",
                name.span,
                format!("there is no token `{}.{}`", group.name, name.name),
            );
            self.report(or_similar(diagnostic, name, names));
            return None;
        };
        self.uses_token(module, token);
        let ty = self.token_type(token);
        self.index.refer(name.span, self.tokens.infos[token].def);
        Some((DimensionKind::Token(self.program.tokens[token].name), ty))
    }

    /// `contrast && balance`
    fn measures(&mut self, e: &'a ast::Expr, found: &mut Vec<Symbol>) {
        use ast::ExprKind as K;
        match &e.kind {
            K::Error => {}
            K::Paren(inner) => self.measures(inner, found),
            K::Binary(BinaryOp::And, left, right) => {
                self.measures(left, found);
                self.measures(right, found);
            }
            K::Name(name) if MEASURES.contains(&name.as_str()) => {
                if !found.contains(name) {
                    found.push(*name);
                }
            }
            kind => {
                let names = crate::text::list_of_names(MEASURES.iter());
                let mut diagnostic = Diagnostic::error(
                    "explore.judge",
                    e.span,
                    match kind {
                        K::Name(name) => format!("pictures can't be ranked by `{name}`"),
                        _ => "`judge` takes names, joined by `&&`".to_owned(),
                    },
                );
                if let K::Name(name) = kind {
                    let name = Ident {
                        name: *name,
                        span: e.span,
                    };
                    diagnostic = or_similar(diagnostic, name, MEASURES);
                }
                self.report(diagnostic.note(format!("the measures are {names}")));
            }
        }
    }
}

const HOW: &str = "what can be changed is a property of the component, a token as in `theme.color.accent`, an input of the look as in `theme.look.hue`, `self.width`, `self.height`, `dark`, `direction`, `reduced_motion`, `can_hover` or `theme`";
