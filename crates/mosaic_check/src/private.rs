//! `private` in front of a member: only its module knows it, and only its module makes a value that needs it.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CompId, ServiceId, StructId, Ty, TyId};
use mosaic_syntax::ast::{self, Ident};

use crate::checker::Checker;
use crate::comps::services::member_name;
use crate::comps::{Sort, Written};
use crate::decl::{ExtendId, ModuleId, Structural};
use crate::members::Env;
use crate::shared::added;

const JSON_KEYS: &str = "the keys of a map in JSON are strings, integers or enums without payloads";
const JSON_PAIRS: &str = "a list of pairs can have any keys: `map.entries` is one, and `Map.from(pairs)` makes a map of it again";

impl<'a> Checker<'a> {
    /// Who knows what is private in a module. The files of the library have no names that programs could use.
    fn who_knows(&self, module: ModuleId) -> String {
        let of = &self.modules[module];
        match of.is_std {
            true => "the standard library".to_owned(),
            false => format!("the module `{}`", of.path),
        }
    }

    /// Says that a member that is used belongs to another module.
    pub fn private_member(
        &self,
        name: Ident,
        of: &str,
        declared: Span,
        module: ModuleId,
    ) -> Diagnostic {
        let who = self.who_knows(module);
        Diagnostic::error(
            "export.private_member",
            name.span,
            format!(
                "`{}` of `{of}` is private, so only {who} knows it",
                name.name
            ),
        )
        .label(declared, "declared here")
    }

    /// Says that something is made only in the module that declares it.
    pub fn made_elsewhere(
        &self,
        at: Span,
        of: Symbol,
        part: (&str, Ident),
        module: ModuleId,
    ) -> Diagnostic {
        let who = self.who_knows(module);
        let (what, name) = part;
        Diagnostic::error(
            "export.private_member",
            at,
            format!(
                "only {who} can make a `{of}`, because the {what} `{}` is private and has no default",
                name.name
            ),
        )
        .label(name.span, "declared here")
        .note(format!("a function of {who} can make it for others"))
    }

    // Structs

    /// The fields of a struct that code in another module doesn't know. In the own module there are none.
    pub fn hidden_fields(
        &self,
        id: StructId,
        from: ModuleId,
    ) -> impl Iterator<Item = (usize, &'a ast::Field)> + use<'a> {
        let place = &self.structs[id];
        let is_own = place.module == from;
        let fields = place.ast.fields.iter().enumerate();
        fields.filter(move |(_, field)| field.is_private && !is_own)
    }

    /// Whether a struct can become JSON, as far as its private fields matter: with one, its module has to say so.
    pub fn says_codable(&self, id: StructId) -> bool {
        self.codable.contains(&id) || !self.structs[id].ast.fields.iter().any(|f| f.is_private)
    }

    /// Looks for all `extend Token: Codable { }`, before anything asks which types have it.
    pub fn codable_structs(&mut self) {
        for block in added!(self.extends) {
            let extend = &self.extends[block];
            let Some((of, _)) = &extend.implements else {
                continue;
            };
            if Structural::of(*of) == Some(Structural::Codable)
                && let Ty::Struct(id, args) = self.kind(extend.ty)
                && self.structs[*id].module == extend.module
                && !self.says_codable(*id)
                && self.are_different_params(args)
            {
                let id = *id;
                self.codable.insert(id);
                self.codable_blocks.insert(block);
            }
        }
    }

    fn are_different_params(&self, args: &[TyId]) -> bool {
        args.iter()
            .enumerate()
            .all(|(i, arg)| matches!(self.kind(*arg), Ty::Param(..)) && !args[..i].contains(arg))
    }

    /// Checks an `extend` with `Codable`. Gives `false` if the type can't have one.
    pub fn codable_block(&mut self, block: ExtendId, at: Span) -> bool {
        let extend = &self.extends[block];
        let (ty, module) = (extend.ty, extend.module);
        let shown = self.show(ty);
        if self.codable_blocks.contains(&block) {
            let env = Env {
                module,
                generics: self.extends[block].generics.clone().into(),
                this_trait: None,
            };
            let part = self.culprit(ty, Structural::Codable, &env);
            // What the type parameters are decides later.
            let is_open = |part: &TyId| match self.kind(*part) {
                Ty::Param(..) => true,
                Ty::Map(key, _) => matches!(self.kind(*key), Ty::Param(..)),
                _ => false,
            };
            if let Some(part) = part.filter(|part| !is_open(part)) {
                let why = match self.kind(part) {
                    Ty::Map(..) => JSON_KEYS,
                    _ => "JSON has nothing for functions, views and handles",
                };
                let part = self.show(part);
                self.report(
                    Diagnostic::error(
                        "generic.bound",
                        at,
                        format!("`{shown}` can't be `Codable`, because it holds a `{part}`"),
                    )
                    .note(why),
                );
            }
            return true;
        }
        let Ty::Struct(id, _) = *self.kind(ty) else {
            return false;
        };
        let place = &self.structs[id];
        let private = place.ast.fields.iter().find(|f| f.is_private);
        let Some(field) = private.filter(|_| place.module != module) else {
            return false;
        };
        let who = self.who_knows(place.module);
        self.report(
            Diagnostic::error(
                "export.private_member",
                at,
                format!(
                    "only {who} can say that `{shown}` is `Codable`, because the field `{}` is private",
                    field.name.name
                ),
            )
            .label(field.name.span, "declared here"),
        );
        true
    }

    /// Says how a struct gets `Codable` that lacks it only because of a private field, and what the keys of a map can be.
    pub fn with_codable(&self, diagnostic: Diagnostic, ty: TyId) -> Option<Diagnostic> {
        let id = match self.kind(ty) {
            Ty::Struct(id, _) => id,
            Ty::Map(key, value) if !self.is_json_key(*key) => {
                let diagnostic = diagnostic.note(JSON_KEYS);
                let (key, value) = (self.kind(*key), self.show(*value));
                return Some(match key {
                    Ty::Param(_, name) => diagnostic.note(format!(
                        "`{name}` can be another type; a function for one kind of key works, as for `Map<string, {value}>`",
                    )),
                    _ => diagnostic.note(JSON_PAIRS),
                });
            }
            _ => return None,
        };
        if self.says_codable(*id) {
            return None;
        }
        let ast = self.structs[*id].ast;
        let field = ast.fields.iter().find(|f| f.is_private)?;
        let name = ast.name.name;
        let params = match ast.generics.is_empty() {
            true => String::new(),
            false => {
                let names = ast.generics.iter().map(|g| g.name.name.as_str());
                format!("<{}>", names.collect::<Vec<_>>().join(", "))
            }
        };
        Some(diagnostic.note(format!(
            "`{name}` has the private field `{}`, which JSON would show; `extend{params} {name}{params}: Codable {{ }}` in its module allows it",
            field.name.name
        )))
    }

    // Services

    /// Where a service declares a member as private.
    pub fn private_of_service(&self, id: ServiceId, name: Symbol) -> Option<(Span, ModuleId)> {
        let place = self.services[id].place;
        let found = place.ast.members.iter().filter(|m| m.is_private);
        let mut found = found.filter_map(member_name).filter(|n| n.name == name);
        found.next().map(|name| (name.span, place.module))
    }

    /// The module that keeps a member of something with instances to itself.
    pub fn private_in(&self, comp: CompId, of: Written<'a>) -> Option<ModuleId> {
        if of.member.is_private {
            return Some(of.module);
        }
        let Sort::Service(service) = self.comps[comp].sort else {
            return None;
        };
        let name = member_name(of.member)?.name;
        self.private_of_service(service, name).map(|(_, m)| m)
    }

    /// Checks `private` where an implementation declares a member of its service itself. Gives whether it may do that.
    pub fn private_instead(
        &mut self,
        service: ServiceId,
        wanted: &ast::Member,
        own: &'a ast::Member,
        module: ModuleId,
    ) -> bool {
        let Some(name) = member_name(own) else {
            return true;
        };
        let place = self.services[service].place;
        let of = place.ast.name.name;
        if let Some((declared, home)) = self.private_of_service(service, name.name)
            && home != module
        {
            let who = self.who_knows(home);
            self.report(
                Diagnostic::error(
                    "export.private_member",
                    name.span,
                    format!(
                        "`{}` of `{of}` is private, so only an implementation in {who} can have its own",
                        name.name
                    ),
                )
                .label(declared, "declared here"),
            );
            return false;
        }
        if own.is_private && !wanted.is_private {
            let word = self.word_private(own.span, name.span);
            self.report(
                Diagnostic::error(
                    "service.signature",
                    name.span,
                    format!(
                        "`{}` belongs to the service `{of}`, where everyone knows it, so it can't be private here",
                        name.name
                    ),
                )
                .fix(FixStatus::Likely, "remove `private`", word, ""),
            );
        }
        true
    }

    /// The word `private` with the space behind it, between the start of a member and its name.
    fn word_private(&self, member: Span, name: Span) -> Span {
        let text = &self.project.sources.file(member.file).text;
        let head = &text[member.start as usize..name.start as usize];
        let start = head.rfind("private").unwrap_or(head.len());
        let rest = head[start..].trim_start_matches("private");
        let end = head.len() - rest.trim_start().len();
        Span::new(
            member.file,
            member.start + start as u32,
            member.start + end as u32,
        )
    }

    /// Reports an implementation in another module of a service that leaves something private open.
    pub fn private_missing(
        &mut self,
        ast: &ast::Service,
        service: ServiceId,
        missing: &[Ident],
        module: ModuleId,
    ) -> bool {
        let place = self.services[service].place;
        if place.module == module {
            return false;
        }
        let is_private = |n: &&Ident| self.private_of_service(service, n.name).is_some();
        let Some(name) = missing.iter().find(is_private) else {
            return false;
        };
        let of = place.ast.name.name;
        let who = self.who_knows(place.module);
        self.report(
            Diagnostic::error(
                "export.private_member",
                ast.name.span,
                format!(
                    "only {who} can implement `{of}`, because it leaves the private `{}` open",
                    name.name
                ),
            )
            .label(name.span, "declared here"),
        );
        true
    }
}
