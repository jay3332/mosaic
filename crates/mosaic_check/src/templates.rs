//! Templates: named lists of settings for a component.
//!
//! The code of a template is checked once, in a component that is made for it: a *shape*, whose properties are the parameters
//! of the template and the properties of the component that it is for. What it says is a [`Styling`] in terms of these. Each
//! use puts values in their place, in `body::view::template`. The shapes themselves are emptied in the end.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, IndexVec, Span, Symbol, define_index};
use mosaic_ir::{
    Cell, CellId, CellKind, CompId, CompKind, FuncBody, GenericParam, Prop, TypeTable, ViewKind,
};
use mosaic_syntax::ast::{self, Ident, ItemKind, TypeKind};

use crate::body::Styling;
use crate::checker::Checker;
use crate::comps::{CellInfo, CellState, Change, InstanceKind, InstanceName, Sort, no_code};
use crate::decl::{Def, ModuleId, OtherId, Sig, TypeDef, TypeParams};
use crate::hash::{Map, Set};
use crate::library::home_of;
use crate::members::Env;
use crate::shared::added;
use crate::text::similar;
use crate::types::{TypeScope, Wanted};

define_index! {
    /// A template, by its place in [`Templates::infos`].
    TemplateId;
}

/// All templates of a program.
#[derive(Clone, Default)]
pub(crate) struct Templates<'a> {
    pub infos: IndexVec<TemplateId, TemplateInfo<'a>>,
    /// Those of a module, by name.
    named: Map<(ModuleId, Symbol), Vec<TemplateId>>,
    /// Those that the library exports, by name.
    library: Map<Symbol, Vec<TemplateId>>,
    /// Those that are being checked, the last one innermost, with the use that asked for each.
    pub open: Vec<(TemplateId, Span)>,
}

/// What is known of a template.
#[derive(Clone)]
pub(crate) struct TemplateInfo<'a> {
    pub item: OtherId,
    pub ast: &'a ast::Template,
    pub module: ModuleId,
    exported: bool,
    /// The component that it is for, or `View`. `None` after a mistake in its name.
    pub target: Option<OtherId>,
    /// Its parameters.
    pub sig: Arc<Sig>,
    pub shape: CompId,
    /// The cells of its parameters in the shape.
    pub params: Vec<CellId>,
    /// The cells of the properties of the component in the shape.
    pub props: Vec<CellId>,
    /// What it says, once it has been checked. `None` inside if that isn't known because of a mistake.
    pub says: Option<Option<Arc<Styling>>>,
}

/// What the name after `use` stands for.
pub(crate) enum Used {
    Template(TemplateId),
    Gesture,
}

impl<'a> Checker<'a> {
    /// Resolves the heads of all templates.
    pub fn declare_templates(&mut self) {
        for id in added!(self.others) {
            if let ItemKind::Template(ast) = &self.others[id].item.kind {
                self.declare_template(id, ast);
            }
        }
    }

    fn declare_template(&mut self, item: OtherId, ast: &'a ast::Template) {
        let id = self.templates.infos.next_id();
        let (module, def) = (self.others[item].module, self.others[item].def);
        let target = self.template_target(&ast.target, module);
        let view = target.and_then(|target| self.view_sig(target));
        let generics: Vec<GenericParam> = match view.as_ref().and_then(|v| v.comp()) {
            Some(comp) => self.comps[comp].env.generics.to_vec(),
            None => Vec::new(),
        };
        let env = Env {
            module,
            generics: generics.into(),
            this_trait: None,
        };
        let names = TypeParams::from([]);
        let sort = Sort::Template(id);
        let shape = self.new_comp(ast.name, module, sort, CompKind::View, env, names);
        self.comps[shape].def = Some(def);
        self.new_block(shape, None);

        let mut members: Map<Symbol, InstanceName> = Map::default();
        let mut props = Vec::new();
        // What every view takes isn't something that a view has.
        let has_props = target.is_some() && !self.lang.every.contains(&target);
        let view = view.filter(|_| has_props);
        for (i, param) in view.iter().flat_map(|v| v.sig.params.iter().enumerate()) {
            let cell = Cell {
                name: param.name,
                ty: param.ty,
                kind: CellKind::Prop,
                block: None,
                span: param.span,
            };
            let cell = self.new_cell(shape, cell, CellInfo::done(module));
            let def = view.as_ref().expect("it has parameters").prop_defs[i];
            let kind = InstanceKind::Cell(cell, Change::Property);
            members.insert(param.name, InstanceName::new(def, kind));
            props.push(cell);
        }
        let scope = TypeScope::module(module);
        let mut params = Vec::new();
        let mut sigs = Vec::new();
        for (i, param) in ast.params.iter().enumerate() {
            self.no_lending(param, "a template");
            let sig = self.param(&ast.params[..i], &[], param, &scope);
            let Ident { name, span } = param.name;
            let of = self.index.define_param(name, span, sig.ty, Some(def));
            let cell = Cell {
                name,
                ty: sig.ty,
                kind: CellKind::Prop,
                block: None,
                span,
            };
            let info = CellInfo {
                state: match param.default {
                    Some(_) => CellState::New,
                    None => CellState::Done,
                },
                value: param.default.as_ref(),
                def: Some(of),
                ..CellInfo::done(module)
            };
            let cell = self.new_cell(shape, cell, info);
            let default = param.default.as_ref().map(|d| no_code(d.span));
            let into = &mut self.program.comps[shape].props;
            into.push(Prop { cell, default });
            let kind = InstanceKind::Cell(cell, Change::Property);
            // A parameter hides a property with its name.
            members.insert(name, InstanceName::new(of, kind));
            params.push(cell);
            sigs.push(sig);
        }
        self.comps[shape].members = Arc::new(members);
        let sig = Sig {
            name: ast.name.name,
            generics: Vec::new(),
            params: sigs,
            this: None,
            ret: TypeTable::VIEW,
            is_async: false,
        };
        let exported = self.others[item].item.exported;
        self.templates.infos.push(TemplateInfo {
            item,
            ast,
            module,
            exported,
            target,
            sig: Arc::new(sig),
            shape,
            params,
            props,
            says: None,
        });
        self.same_template(id);
        let name = ast.name.name;
        self.templates
            .named
            .entry((module, name))
            .or_default()
            .push(id);
        if exported && self.modules[module].is_std {
            self.templates.library.entry(name).or_default().push(id);
        }
    }

    /// Reports a second template of a module with the same name for the same component.
    fn same_template(&mut self, id: TemplateId) {
        let info = &self.templates.infos[id];
        let (name, target) = (info.ast.name, info.target);
        let known = self.templates.named.get(&(info.module, name.name));
        let first = known.into_iter().flatten().copied();
        let mut first = first.filter(|other| self.templates.infos[*other].target == target);
        if let (Some(first), Some(_)) = (first.next(), target) {
            let of = self.text(info.ast.target.span);
            self.report(
                Diagnostic::error(
                    "template.duplicate",
                    name.span,
                    format!(
                        "this module already has a template `{name}` for `{of}`",
                        name = name.name
                    ),
                )
                .label(
                    self.templates.infos[first].ast.name.span,
                    "the first one is here",
                )
                .note("templates for different components can have the same name"),
            );
        }
    }

    /// What stands after `for`.
    pub fn template_target(&mut self, ty: &'a ast::Type, module: ModuleId) -> Option<OtherId> {
        let every = self.lang.every[ViewKind::Flat as usize];
        let TypeKind::Named(path, args) = &ty.kind else {
            self.no_target(ty.span, "a type");
            return None;
        };
        for arg in args {
            // A template is for all of them.
            self.report(Diagnostic::error(
                "type.arguments",
                arg.span,
                "a template is for a component with all of its type arguments, so there are none here",
            ));
        }
        let [name, ..] = &path.parts[..] else {
            return None;
        };
        if path.parts.len() == 1 && name.name == "View" {
            if let Some(every) = every {
                let def = self.others[every].def;
                self.index.refer(name.span, def);
            }
            return every;
        }
        if path.parts.len() == 1 && self.lookup(module, name.name).is_none() {
            let views = self.others.iter().filter(|other| other.is_view());
            let names = views.map(|o| self.index.definitions[o.def].name);
            let mut names: Vec<Symbol> = names.collect();
            // One that has to be imported first is no better.
            names.retain(|name| self.lookup(module, *name).is_some());
            let names = names.iter().map(|name| name.as_str()).collect();
            self.unknown_of(*name, module, Wanted::View, names);
            return None;
        }
        let entry = self.path_entry(path, module, Wanted::Value)?;
        match entry.def {
            Def::Other(id) if self.others[id].is_view() => Some(id),
            Def::Type(TypeDef::Plain(ty)) if let Some(kind) = ViewKind::of(ty) => {
                self.lang.every[kind as usize]
            }
            Def::Error => None,
            def => {
                let what = self.what(def);
                self.no_target(ty.span, what);
                None
            }
        }
    }

    /// Reports a name that means nothing where only one kind of thing can stand.
    pub fn unknown_of(
        &mut self,
        name: Ident,
        module: ModuleId,
        wanted: Wanted,
        known: Vec<&'static str>,
    ) {
        if name.name == Symbol::EMPTY {
            return;
        }
        let kind = match self.is_strict() {
            true => wanted,
            false => Wanted::Value,
        };
        let missing = self.not_imported(name, module, kind, None);
        if self.is_elsewhere(name.name, module, kind) || missing.is_some() {
            self.unknown_name(name, module, kind, &[], None);
            return;
        }
        let what = match wanted {
            Wanted::View => "component",
            _ => wanted.what(),
        };
        let mut diagnostic = Diagnostic::error(
            "name.unknown",
            name.span,
            format!("there is no {what} `{}` here", name.name),
        );
        if let Some(better) = similar(name.name.as_str(), known) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            );
        }
        self.report(diagnostic);
    }

    fn no_target(&mut self, span: Span, what: &str) {
        let text = self.text(span).to_string();
        self.report(
            Diagnostic::error(
                "name.unknown",
                span,
                format!("`{text}` is {what}, and a template is for a component"),
            )
            .note("a template `for View` can be used on everything"),
        );
    }

    /// The template or gesture that a name after `use` stands for in a call of a component: of those that the name can
    /// mean, the one for the component, or else one for `View`. Reports a name that means none.
    pub fn used(&mut self, path: &'a ast::Path, module: ModuleId, on: OtherId) -> Option<Used> {
        let last = *path.parts.last()?;
        if last.name == Symbol::EMPTY {
            return None;
        }
        let all = self.templates_called(path, module, on)?;
        let every = self.every_like(on);
        let is_for = |target| {
            let of = |id: &TemplateId| self.templates.infos[*id].target == target;
            all.templates.iter().copied().find(of)
        };
        if let Some(found) = is_for(Some(on)).or_else(|| is_for(every)) {
            let def = self.others[self.templates.infos[found].item].def;
            self.index.refer(last.span, def);
            return Some(Used::Template(found));
        }
        if let Some(gesture) = all.gesture {
            self.index.refer(last.span, self.others[gesture].def);
            return Some(Used::Gesture);
        }
        // The mistake can be in the head of the template.
        if all
            .templates
            .iter()
            .any(|id| self.templates.infos[*id].target.is_none())
        {
            return None;
        }
        self.unknown_template(last, &all, module, on);
        None
    }

    /// Everything that a name after `use` can mean on a component. `None` if something about it was reported.
    fn templates_called(
        &mut self,
        path: &'a ast::Path,
        module: ModuleId,
        on: OtherId,
    ) -> Option<Called> {
        let mut all = Called::default();
        let (last, before) = path.parts.split_last()?;
        let mut from = Vec::new();
        if before.is_empty() {
            let own = self.templates.named.get(&(module, last.name));
            all.templates.extend(own.into_iter().flatten());
            match self.lookup(module, last.name).map(|entry| entry.def) {
                Some(Def::Error) => return None,
                Some(Def::Other(id)) => from.push(id),
                Some(def) => all.other = Some(def),
                None => {}
            }
        } else {
            let entry = self.path_entry(path, module, Wanted::Value)?;
            match entry.def {
                Def::Error => return None,
                Def::Other(id) => from.push(id),
                def => all.other = Some(def),
            }
        }
        for id in from {
            match &self.others[id].item.kind {
                ItemKind::Template(_) => {
                    let of = self.others[id].module;
                    let named = self.templates.named.get(&(of, last.name));
                    let named = named.into_iter().flatten().copied();
                    let is_seen =
                        |id: &TemplateId| of == module || self.templates.infos[*id].exported;
                    all.templates.extend(named.filter(is_seen));
                }
                ItemKind::Gesture(_) => all.gesture = Some(id),
                _ => all.other = Some(Def::Other(id)),
            }
        }
        if before.is_empty() {
            let beside = self.templates_beside(last.name, module, on);
            all.templates.extend(beside);
        }
        Some(all)
    }

    /// The templates with a name that a module knows because it knows the component: those that are exported beside it.
    fn templates_beside(&self, name: Symbol, module: ModuleId, on: OtherId) -> Vec<TemplateId> {
        let library = self.templates.library.get(&name);
        let library = library.into_iter().flatten().copied();
        if !self.is_strict() || self.modules[module].is_std {
            return library.collect();
        }
        let of = self.others[on].module;
        if !self.modules[of].is_std {
            let named = self.templates.named.get(&(of, name));
            let named = named.into_iter().flatten().copied();
            return named
                .filter(|id| self.templates.infos[*id].exported)
                .collect();
        }
        library.filter(|id| self.is_beside(*id, on)).collect()
    }

    /// Whether a template of the library is in the same public module as a component of the library.
    fn is_beside(&self, template: TemplateId, on: OtherId) -> bool {
        let home =
            |module: ModuleId, name: Symbol| home_of(&self.modules[module].path, name.as_str());
        let (info, on) = (&self.templates.infos[template], &self.others[on]);
        let name = self.index.definitions[on.def].name;
        let of_component = home(on.module, name);
        of_component.is_some() && home(info.module, info.ast.name.name) == of_component
    }

    /// For which components the library has a template with a name, if a component is none of them: `Button` and `Select`.
    fn for_others(&self, name: Symbol, on: OtherId) -> Vec<&'static str> {
        let library = self.templates.library.get(&name);
        let targets = library.into_iter().flatten();
        let targets: Vec<OtherId> = targets
            .filter_map(|id| self.templates.infos[*id].target)
            .collect();
        if targets.contains(&on)
            || self
                .every_like(on)
                .is_some_and(|every| targets.contains(&every))
        {
            return Vec::new();
        }
        let names = targets
            .iter()
            .map(|of| self.index.definitions[self.others[*of].def].name);
        names.map(|name| name.as_str()).collect()
    }

    /// What stands for all views of the same kind after the `for` of a template.
    fn every_like(&self, on: OtherId) -> Option<OtherId> {
        let kind = self.view_sig(on).map(|sig| sig.shows());
        self.lang.every[kind.unwrap_or_default() as usize]
    }

    fn unknown_template(&mut self, name: Ident, all: &Called, module: ModuleId, on: OtherId) {
        let of = self
            .view_sig(on)
            .map_or(Symbol::EMPTY, |view| view.sig.name);
        let mut diagnostic = Diagnostic::error(
            "template.unknown",
            name.span,
            format!("there is no template `{}` for `{of}`", name.name),
        );
        let others = match self.is_strict() {
            true => self.for_others(name.name, on),
            false => Vec::new(),
        };
        if all.is_nothing() && !others.is_empty() {
            let others: Vec<String> = others.iter().map(|of| format!("`{of}`")).collect();
            diagnostic = diagnostic.note(format!(
                "`{}` is a template for {}, and this is a `{of}`",
                name.name,
                others.join(" and ")
            ));
        } else if all.is_nothing() {
            diagnostic = match self.with_import_of_used(diagnostic, name, module) {
                Ok(done) => return self.report(done),
                Err(diagnostic) => *diagnostic,
            };
        }
        let infos = &self.templates.infos;
        if let Some(other) = all.templates.first().map(|id| &infos[*id]) {
            let target = self.text(other.ast.target.span);
            diagnostic =
                diagnostic.label(other.ast.name.span, format!("this one is for `{target}`"));
        } else if let Some(def) = all.other {
            diagnostic = diagnostic.note(format!("`{}` is {}", name.name, self.what(def)));
        }
        // Another one that would do.
        let every = self.every_like(on);
        let mut near: Vec<&str> = infos
            .iter_enumerated()
            .filter(|(_, t)| t.target == Some(on) || t.target == every)
            .filter(|(id, t)| {
                t.module == module
                    || self.modules[t.module].is_std
                        && t.exported
                        && (!self.is_strict() || self.is_beside(*id, on))
            })
            .map(|(_, t)| t.ast.name.name.as_str())
            .collect();
        near.sort_unstable();
        near.dedup();
        if let Some(better) = similar(name.name.as_str(), near.iter().copied()) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            );
        } else if !near.is_empty() && near.len() <= 8 {
            let names: Vec<String> = near.iter().map(|n| format!("`{n}`")).collect();
            diagnostic = diagnostic.note(match &names[..] {
                [one] => format!("there is only {one}"),
                _ => format!("there are {}", names.join(", ")),
            });
        }
        self.report(diagnostic);
    }

    /// The parameter of a template with this name, in its shape.
    pub fn template_param(&self, id: TemplateId, name: Symbol) -> Option<InstanceName> {
        let info = &self.templates.infos[id];
        let is_param = info.sig.params.iter().any(|p| p.name == name);
        let members = &self.comps[info.shape].members;
        is_param.then(|| members.get(&name).cloned()).flatten()
    }

    /// Checks all templates, also those that nothing uses.
    pub fn template_bodies(&mut self) {
        for id in self.templates.infos.indices() {
            let TemplateInfo { module, ast, .. } = self.templates.infos[id];
            let is_looked_at = self.is_code_looked_at(module, Some(ast.name.span));
            let waits = self.is_known_right(module);
            if is_looked_at && !waits && !self.is_stopped() {
                self.template_says(id, None);
            }
        }
    }

    /// Empties the shapes of templates, when nothing asks for them any more.
    pub fn drop_template_shapes(&mut self) {
        let shapes: Set<CompId> = self.templates.infos.iter().map(|t| t.shape).collect();
        for comp in &shapes {
            let of = &mut self.program.comps[*comp];
            of.cells = Default::default();
            of.props.clear();
            of.blocks = Default::default();
            of.generics.clear();
            // It shows nothing, and nobody shows it.
            of.kind = CompKind::Service;
            self.comps[*comp].is_broken = true;
            self.comps[*comp].loops.clear();
        }
        for func in self.program.funcs.iter_mut() {
            if func.owner.is_some_and(|(comp, _)| shapes.contains(&comp)) {
                func.owner = None;
                func.body = FuncBody::None;
            }
        }
    }
}

/// Everything that a name after `use` can mean.
#[derive(Default)]
struct Called {
    /// Those whose place is nearer come first.
    templates: Vec<TemplateId>,
    gesture: Option<OtherId>,
    /// Something that can't be used at all.
    other: Option<Def>,
}

impl Called {
    fn is_nothing(&self) -> bool {
        self.templates.is_empty() && self.gesture.is_none() && self.other.is_none()
    }
}
