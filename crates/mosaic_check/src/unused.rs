//! What nothing in a program uses. Nobody can know that of what a library exports, so all of this is only for packages with an
//! `app` that no other package depends on. In others, it is about what a module keeps for itself.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::ServiceId;
use mosaic_syntax::ast::{Ident, Item, ItemKind, MemberKind, ThemeEntry};

use crate::checker::Checker;
use crate::decl::{ModuleId, Needed};
use crate::hash::{Map, Set};
use crate::index::DefinitionId;
use crate::project::PackageId;

/// Where names are used, for everything that is declared in a package.
struct Uses {
    /// The definitions by the places of their names.
    names: Map<Span, DefinitionId>,
    places: Map<DefinitionId, Vec<Span>>,
    /// The services that something consumes or needs.
    services: Set<ServiceId>,
}

impl Uses {
    /// Whether other code uses something by its name, or a token that a theme brings.
    fn knows(&self, item: &Item, name: Ident) -> bool {
        let is_inside = |at: &Span| {
            at.file == item.span.file && item.span.start <= at.start && at.end <= item.span.end
        };
        let mut is_known = !self.of(name).iter().all(is_inside);
        if let ItemKind::Theme(theme) = &item.kind {
            each_token(&theme.entries, &mut |_, token| {
                let places = self.names.get(&token).and_then(|def| self.places.get(def));
                is_known |= places.is_some_and(|places| !places.iter().all(is_inside));
            });
        }
        is_known
    }

    fn of(&self, name: Ident) -> &[Span] {
        let found = self.names.get(&name.span);
        found
            .and_then(|def| self.places.get(def))
            .map_or(&[], |places| places)
    }
}

impl Checker<'_> {
    /// Reports declarations, properties and tokens that nothing uses. Everything has been checked by now.
    pub fn unused_declarations(&mut self) {
        // A name may well be used in what couldn't be understood, or isn't checked.
        let is_broken = |file| {
            self.parsed(file)
                .diagnostics
                .iter()
                .any(Diagnostic::is_error)
        };
        if self.diagnostics.iter().any(Diagnostic::is_error)
            || self.project.files().any(is_broken)
            || self.project.unreadable().next().is_some()
        {
            return;
        }
        let packages = &self.project.packages;
        let mut programs: Set<PackageId> = Set::default();
        for module in &self.modules {
            let has_app = |item: &Item| matches!(item.kind, ItemKind::App(_));
            let is_used = |package| {
                let mut others = packages.iter().flat_map(|p| &p.dependencies);
                others.any(|(_, on)| *on == package)
            };
            if module.ast.items.iter().any(has_app) && !is_used(module.package) {
                programs.insert(module.package);
            }
        }
        let partly = self.partly_checked();
        let mut modules = Vec::new();
        for (id, module) in self.modules.iter_enumerated() {
            let is_partly_known = partly.contains(&module.file);
            if programs.contains(&module.package) {
                if is_partly_known {
                    return;
                }
                modules.push(id);
            } else if !is_partly_known
                // The compiler asks for some of the library by name.
                && !module.is_std
                // One that exports nothing, such as a sketch, is there for all that it has.
                && module.ast.items.iter().any(|item| item.exported)
            {
                modules.push(id);
            }
        }
        if modules.is_empty() {
            return;
        }
        let uses = self.where_used(&modules);
        let mut found = Vec::new();
        for id in modules {
            let module = &self.modules[id];
            let in_program = programs.contains(&module.package);
            for item in &module.ast.items {
                match in_program {
                    true => self.unused_item(item, &uses, &mut found),
                    false => found.extend(self.kept_for_nothing(item, &uses)),
                }
            }
        }
        self.diagnostics.extend(found);
    }

    /// Where what these modules declare is used. The name of a token in a theme isn't a use: it gives the value.
    fn where_used(&self, modules: &[ModuleId]) -> Uses {
        let modules = modules.iter().map(|id| &self.modules[*id]);
        let files: Set<_> = modules.clone().map(|m| m.file).collect();
        let mut values: Set<Span> = Set::default();
        for item in modules.flat_map(|m| &m.ast.items) {
            if let ItemKind::Theme(theme) = &item.kind {
                each_token(&theme.entries, &mut |_, token| {
                    values.insert(token);
                });
            }
        }
        let definitions = self.index.definitions.iter_enumerated();
        let own = definitions.filter(|(_, d)| files.contains(&d.span.file));
        let names: Map<Span, DefinitionId> = own.map(|(id, d)| (d.span, id)).collect();
        let mut places: Map<DefinitionId, Vec<Span>> = Map::default();
        for (at, def) in self.index.references.iter().chain(&self.index.arguments) {
            let is_own = self.index.definitions[*def].span;
            if files.contains(&is_own.file) && *at != is_own && !values.contains(at) {
                places.entry(*def).or_default().push(*at);
            }
        }
        let consumed = self.comps.iter().flat_map(|c| &c.consumed);
        let needed = self.funcs.iter().flat_map(|f| f.needs.iter().flatten());
        let asked = consumed.map(|c| c.what).chain(needed.map(|n| n.what));
        let services = asked.filter_map(|what| match what {
            Needed::Service(id) => Some(id),
            Needed::Context(_) | Needed::Error => None,
        });
        Uses {
            names,
            places,
            services: services.collect(),
        }
    }

    /// Something of a library that isn't exported, and that nothing in its module uses.
    fn kept_for_nothing(&self, item: &Item, uses: &Uses) -> Option<Diagnostic> {
        let (name, what) = named(&item.kind).filter(|_| !item.exported)?;
        // An implementation is there for its service.
        if matches!(&item.kind, ItemKind::Service(service) if service.implements.is_some()) {
            return None;
        }
        if uses.knows(item, name) {
            return None;
        }
        let message = format!("nothing in this module uses the {what} `{}`", name.name);
        let line = self.whole_line(self.with_docs(item.span));
        Some(
            Diagnostic::warning("name.unused", name.span, message)
                .note("without `export`, others can't use it either")
                .fix(FixStatus::Likely, "remove it", line, "")
                .fix(
                    FixStatus::Likely,
                    "export it",
                    item.span.at_start(),
                    "export ",
                ),
        )
    }

    fn unused_item(&self, item: &Item, uses: &Uses, found: &mut Vec<Diagnostic>) {
        let is_inside = |at: &Span| {
            at.file == item.span.file && item.span.start <= at.start && at.end <= item.span.end
        };
        // Another implementation of a service that the program asks for: one line in `app` puts it in the place of the first one.
        let can_be_another = match &item.kind {
            ItemKind::Service(service) => service.implements.is_some(),
            ItemKind::Component(_) => item.exported,
            _ => false,
        };
        let is_another =
            |(at, service): &(Span, ServiceId)| is_inside(at) && uses.services.contains(service);
        if let Some((name, what)) = named(&item.kind)
            && !uses.knows(item, name)
            && !(can_be_another && self.implemented.iter().any(is_another))
        {
            let line = self.whole_line(self.with_docs(item.span));
            found.push(
                Diagnostic::warning(
                    "name.unused",
                    name.span,
                    format!("nothing in this program uses the {what} `{}`", name.name),
                )
                .fix(FixStatus::Likely, "remove it", line, ""),
            );
            return;
        }
        match &item.kind {
            // One with `export` is written for more than one place, so it may offer more than this program gives.
            ItemKind::Component(component) if !item.exported => {
                for member in &component.members {
                    let MemberKind::Property(property) = &member.kind else {
                        continue;
                    };
                    let name = property.name;
                    // What stands in braces behind the call has no name there.
                    if property.default.is_none() || name.name == Symbol::new("children") {
                        continue;
                    }
                    // A component can show itself, and give the property then.
                    let is_given = |at: &Span| !is_inside(at) || self.is_argument(*at);
                    if uses.of(name).iter().any(is_given) {
                        continue;
                    }
                    found.push(Diagnostic::warning(
                        "name.unused",
                        name.span,
                        format!(
                            "nothing in this program gives the property `{}` of `{}`, so it always has its default",
                            name.name, component.name.name
                        ),
                    ));
                }
            }
            ItemKind::Theme(theme) => each_token(&theme.entries, &mut |group, token| {
                // Only where it is declared: elsewhere, this gives another value to a token.
                if !uses.names.contains_key(&token) {
                    return;
                }
                let name = Ident {
                    name: Symbol::new(self.text(token)),
                    span: token,
                };
                if uses.of(name).is_empty() {
                    found.push(Diagnostic::warning(
                        "name.unused",
                        token,
                        format!(
                            "nothing in this program uses the token `{group}.{}`",
                            name.name
                        ),
                    ));
                }
            }),
            _ => {}
        }
    }

    /// An item with the `///` lines above it.
    fn with_docs(&self, item: Span) -> Span {
        let text = &self.project.sources.file(item.file).text;
        let mut start = item.start as usize;
        for line in text[..start].split_inclusive('\n').rev() {
            if !line.starts_with("///") {
                break;
            }
            start -= line.len();
        }
        Span::new(item.file, start as u32, item.end)
    }

    /// Whether a name stands in front of the value of an argument, and isn't one that is read.
    fn is_argument(&self, name: Span) -> bool {
        let text = &self.project.sources.file(name.file).text;
        text[name.end as usize..].trim_start().starts_with(':')
    }
}

/// Calls `f` for each token of a theme, with its group and its name.
fn each_token(entries: &[ThemeEntry], f: &mut impl FnMut(Symbol, Span)) {
    for entry in entries {
        if let ThemeEntry::Group(group, entries) = entry {
            for entry in entries {
                if let ThemeEntry::Token(token) = entry {
                    f(group.name, token.name.span);
                }
            }
        }
    }
}

/// The name of something that other code uses by its name, with the word for it.
fn named(kind: &ItemKind) -> Option<(Ident, &'static str)> {
    Some(match kind {
        ItemKind::Const(ast) => (ast.name, "constant"),
        ItemKind::Func(ast) => (ast.name, "function"),
        ItemKind::Struct(ast) => (ast.name, "type"),
        ItemKind::Enum(ast) => (ast.name, "type"),
        ItemKind::Alias(ast) => (ast.name, "type"),
        ItemKind::Trait(ast) => (ast.name, "trait"),
        ItemKind::Component(ast) => (ast.name, "component"),
        ItemKind::Template(ast) => (ast.name, "template"),
        ItemKind::Theme(ast) => (ast.name, "theme"),
        ItemKind::Context(ast) => (ast.name, "context"),
        ItemKind::Service(ast) => (ast.name, "service"),
        ItemKind::Layout(ast) => (ast.name, "layout"),
        ItemKind::Draw(ast) => (ast.name, "drawing"),
        ItemKind::Gesture(ast) => (ast.name, "gesture"),
        ItemKind::Platform(ast) => (ast.name, "view"),
        ItemKind::Kernel(ast) => (ast.name, "kernel"),
        _ => return None,
    })
}
