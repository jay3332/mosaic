//! `platform` views, which the platform or a library provides.

use mosaic_abi::NodeKind;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CompId, CompKind, TyId};
use mosaic_syntax::ast::{self, ItemKind, MemberKind};

use super::signature::view_sig;
use super::{Sort, ViewSig, ViewTarget, Written};
use crate::apps::targets::{self, TARGETS};
use crate::checker::Checker;
use crate::decl::{Def, ModuleId, OtherId, TypeParams};
use crate::externs::Lang;
use crate::externs::border::At;
use crate::hash::Map;
use crate::index::DefinitionId;
use crate::members::Env;
use crate::text::{list_of_names, similar};

impl<'a> Checker<'a> {
    pub(super) fn platform_signature(
        &mut self,
        id: OtherId,
        ast: &'a ast::Platform,
        module: ModuleId,
        def: DefinitionId,
    ) -> ViewSig {
        let impls = ast.impls.iter();
        let impls = impls.map(|(target, path)| (target.name, path.value.clone()));
        let kind = CompKind::Platform(impls.collect());
        let env = Env::module(module);
        let names = TypeParams::from([]);
        let comp = self.new_comp(ast.name, module, Sort::Primitive, kind, env, names);
        self.comps[comp].def = Some(def);
        self.program.comps[comp].exported = self.is_exported(module, ast.name.name, Def::Other(id));
        let written = ast.members.iter().map(|member| Written {
            member,
            module,
            quiet: false,
        });
        self.comps[comp].written = written.collect();
        let declared = self.declare_members(comp, def);
        ViewSig {
            sig: view_sig(ast.name.name, Vec::new(), declared.params),
            prop_defs: declared.prop_defs,
            cells: declared.cells,
            events: declared.events,
            def,
            target: ViewTarget::Canvas(comp, NodeKind::Platform),
        }
    }

    /// Checks what platform views have besides their members, when all signatures are there.
    pub fn platform_views(&mut self) {
        for id in (0..self.others.len()).map(|i| OtherId(i as u32)) {
            let ItemKind::Platform(ast) = &self.others[id].item.kind else {
                continue;
            };
            let of = &self.others[id];
            if !self.is_code_looked_at(of.module, Some(of.item.span)) {
                continue;
            }
            let Some(sig) = self.view_sig(id) else {
                continue;
            };
            let ViewTarget::Canvas(comp, _) = sig.target else {
                continue;
            };
            let langs = self.implementations(ast);
            self.names_of_platform(ast);
            self.types_of_platform(comp, ast, &langs);
        }
    }

    /// Checks what stands after each `impl`. Gives the languages of the classes, each with the target that it was found for.
    fn implementations(&mut self, ast: &ast::Platform) -> Vec<(Lang, Symbol)> {
        let mut langs: Vec<(Lang, Symbol)> = Vec::new();
        let mut seen: Map<Symbol, Span> = Map::default();
        for (target, _) in &ast.impls {
            let name = target.name;
            if name == Symbol::EMPTY {
                continue;
            }
            if targets::has_no_views(name) {
                self.report(
                    Diagnostic::error(
                        "platform.impl",
                        target.span,
                        format!(
                            "a {name} has no views of its own, so there is nothing to implement"
                        ),
                    )
                    .note(if name == "terminal" {
                        "there, a platform view is an empty box with its label"
                    } else {
                        "programs for a device can't show platform views"
                    }),
                );
                continue;
            }
            let Some(lang) = language_of(name) else {
                let mut diagnostic = Diagnostic::error(
                    "platform.impl",
                    target.span,
                    format!("there is no target `{name}`"),
                );
                let text = name.as_str().to_lowercase();
                let with_views = TARGETS.iter().copied().filter(|name| *name != "terminal");
                let better = targets::known_as(&text)
                    .filter(|name| !targets::has_no_views(Symbol::new(name)));
                diagnostic = match better.or_else(|| similar(&text, with_views.clone())) {
                    Some(better) => diagnostic.fix(
                        FixStatus::Likely,
                        format!("use `{better}`"),
                        target.span,
                        better,
                    ),
                    None => {
                        diagnostic.note(format!("the targets are {}", list_of_names(with_views)))
                    }
                };
                self.report(diagnostic);
                continue;
            };
            if let Some(first) = seen.insert(name, target.span) {
                self.report(
                    Diagnostic::error(
                        "platform.impl",
                        target.span,
                        format!("`{}` has two classes for `{name}`", ast.name.name),
                    )
                    .label(first, "the first one is here"),
                );
                continue;
            }
            if !langs.iter().any(|(known, _)| *known == lang) {
                langs.push((lang, name));
            }
        }
        langs
    }

    /// Reports properties that would hide what every view has.
    fn names_of_platform(&mut self, ast: &ast::Platform) {
        let Some(every) = self.lang.every_view.and_then(|id| self.view_sig(id)) else {
            return;
        };
        for member in &ast.members {
            let MemberKind::Property(param) = &member.kind else {
                continue;
            };
            let name = param.name;
            if every.prop(name.name).is_none() {
                continue;
            }
            self.report(
                Diagnostic::error(
                    "platform.name",
                    name.span,
                    format!("every view has an argument `{}` already", name.name),
                )
                .note(
                    "it works for platform views without a property; a property needs another name",
                ),
            );
        }
    }

    /// Reports properties and events that a class can't get or send.
    fn types_of_platform(&mut self, comp: CompId, ast: &ast::Platform, langs: &[(Lang, Symbol)]) {
        for member in &ast.members {
            match &member.kind {
                MemberKind::Property(param) => {
                    let comp = &self.program.comps[comp];
                    let mut props = comp.props.iter().map(|prop| &comp.cells[prop.cell]);
                    let Some(prop) = props.find(|prop| prop.name == param.name.name) else {
                        continue;
                    };
                    let ty = prop.ty;
                    let at = param.ty.as_ref().map_or(param.name.span, |ty| ty.span);
                    self.for_classes(langs, ty, At::Property, at);
                }
                MemberKind::Event { name, params, .. } => {
                    let events = &self.program.comps[comp].events;
                    let of = events.iter().find(|event| event.name == name.name);
                    let types: Vec<TyId> = of.map_or(Vec::new(), |of| {
                        of.params.iter().map(|(_, ty)| *ty).collect()
                    });
                    for (param, ty) in params.iter().zip(types) {
                        let at = param.ty.as_ref().map_or(param.name.span, |ty| ty.span);
                        self.for_classes(langs, ty, At::Property, at);
                    }
                }
                _ => {}
            }
        }
    }

    /// Reports a type that one of the languages doesn't know.
    fn for_classes(&mut self, langs: &[(Lang, Symbol)], ty: TyId, at: At, span: Span) {
        for (lang, target) in langs {
            let Err(refused) = self.crosses(*lang, ty, at, None) else {
                continue;
            };
            let shown = self.show(ty);
            let mut message = format!(
                "the class for `{target}` is written in {}, which can't be given a `{shown}`",
                lang.name()
            );
            if refused.part != self.underlying(ty) {
                let part = self.show(refused.part);
                message = format!("{message}, because of the `{part}` in it");
            }
            self.report(Diagnostic::error("extern.type", span, message).note(refused.why));
            return;
        }
    }
}

/// The language of the classes for a target.
fn language_of(target: Symbol) -> Option<Lang> {
    Some(match target.as_str() {
        "ios" | "macos" => Lang::Swift,
        "android" => Lang::Kotlin,
        "web" => Lang::Js,
        "linux" | "windows" => Lang::C,
        _ => return None,
    })
}
