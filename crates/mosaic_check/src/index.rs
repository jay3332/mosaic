//! What editors ask about a program: definitions, references, and the type of every expression.

use std::sync::Arc;

use mosaic_base::{FileId, Span, Symbol, Table, define_index};
use mosaic_ir::{FuncBody, FuncId, GenericParam, Program, Ty, TyId, print};

use crate::decl::ParamSig;
use crate::hash::{Set, SharedMap};

define_index! {
    /// Something with a name that can be referred to.
    DefinitionId;
}

/// What a definition is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DefinitionKind {
    /// A module; its span is the start of the file.
    Module,
    /// `struct`
    Struct,
    /// `enum`
    Enum,
    /// `type A = T`
    Alias,
    /// `type A = T where …`
    Refinement,
    /// `intrinsic type`, and a type in an `extern` block.
    Opaque,
    /// `trait`
    Trait,
    /// `const`, in a module or a type.
    Const,
    /// `func`, in a module, type, trait or service.
    Func,
    /// `computed` in a type.
    Computed,
    /// A field of a struct.
    Field,
    /// A case of an enum.
    Case,
    /// `service`
    Service,
    /// `context`
    Context,
    /// `component`, `layout`, `draw` and `platform`
    Component,
    /// `template`, `theme`, `gesture`, `kernel`, `app` and others.
    Other,
    /// A `state`, `property`, `event` or `computed` of a component or service.
    Cell,
    /// A type parameter.
    TypeParam,
    /// A parameter of a function or lambda.
    Param,
    /// `let`, and names in patterns.
    Let,
    /// `var`
    Var,
}

/// One definition.
#[derive(Clone, Debug)]
pub struct Definition {
    /// Its name.
    pub name: Symbol,
    /// What it is.
    pub kind: DefinitionKind,
    /// The name where it is declared.
    pub span: Span,
    /// The `///` lines before it.
    pub docs: Option<Arc<str>>,
    /// What it is a member of.
    pub parent: Option<DefinitionId>,
    /// The type of a value, or the function.
    pub meaning: Meaning,
}

/// What is known about a definition in the [`Program`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Meaning {
    /// Only its name.
    None,
    /// A value of this type, or a type.
    Type(TyId),
    /// A function.
    Func(FuncId),
}

/// Where things are defined, used, and what type they have. Everything is in the order of the files.
#[derive(Clone, Debug, Default)]
pub struct SemanticIndex {
    /// All definitions.
    pub definitions: Table<DefinitionId, Definition>,
    /// Names that refer to a definition, sorted by position. The name in the declaration itself is one too.
    pub references: Vec<(Span, DefinitionId)>,
    /// Expressions with their types, sorted by position, outer ones first.
    pub types: Vec<(Span, TyId)>,
    /// Arguments without a name, sorted by position, with the parameter, property or field that each is for. The name of
    /// one that has one is a reference.
    pub arguments: Vec<(Span, DefinitionId)>,
    open: Open,
}

/// What is only needed until everything is in order.
#[derive(Clone, Debug, Default)]
struct Open {
    given: Vec<Given>,
    /// The first definition with its name at each place.
    first: SharedMap<Span, DefinitionId>,
    /// What stands for each definition: see [`SemanticIndex::merge`].
    merged: Vec<DefinitionId>,
    /// How many references, types and arguments are in order.
    settled: [usize; 3],
}

/// An argument of a call.
#[derive(Clone, Copy, Debug)]
struct Given {
    /// The name, or the value of an argument without one.
    at: Span,
    is_named: bool,
    param: Symbol,
    ty: TyId,
    /// The name of the parameter where it is declared.
    declared: Span,
}

impl SemanticIndex {
    pub(crate) fn define(
        &mut self,
        name: Symbol,
        kind: DefinitionKind,
        span: Span,
        docs: Option<&str>,
        parent: Option<DefinitionId>,
    ) -> DefinitionId {
        let id = self.definitions.push(Definition {
            name,
            kind,
            span,
            docs: docs.map(Into::into),
            parent,
            meaning: Meaning::None,
        });
        self.references.push((span, id));
        id
    }

    /// Defines a parameter of something without code, or a part of a payload. Those of functions are defined with their
    /// code. One without a name is only there for the arguments that are given for it.
    pub(crate) fn define_param(
        &mut self,
        name: Symbol,
        span: Span,
        ty: TyId,
        parent: Option<DefinitionId>,
    ) -> DefinitionId {
        let references = self.references.len();
        let id = self.define(name, DefinitionKind::Param, span, None, parent);
        self.definitions[id].meaning = Meaning::Type(ty);
        if name == Symbol::EMPTY {
            self.references.truncate(references);
        }
        id
    }

    pub(crate) fn refer(&mut self, span: Span, to: DefinitionId) {
        self.references.push((span, to));
    }

    /// Notes what an argument of a call is for. What was said about the same argument before doesn't count any more.
    pub(crate) fn argument(&mut self, at: Span, is_named: bool, param: &ParamSig) {
        if !param.span.is_empty() {
            self.open.given.push(Given {
                at,
                is_named,
                param: param.name,
                ty: param.ty,
                declared: param.span,
            });
        }
    }

    /// Turns the new arguments of calls into references.
    fn arguments(&mut self) {
        for id in self.definitions.indices_from(self.open.merged.len()) {
            let span = self.definitions[id].span;
            if !self.open.first.contains_key(&span) {
                self.open.first.insert(span, id);
            }
        }
        let mut seen: Set<Span> = Set::default();
        for given in std::mem::take(&mut self.open.given).into_iter().rev() {
            if !seen.insert(given.at) {
                continue;
            }
            // Parameters of functions in files that nobody looks at have no definition yet.
            let known = self.open.first.get(&given.declared).copied();
            let id = known
                .unwrap_or_else(|| self.define_param(given.param, given.declared, given.ty, None));
            self.open.first.insert(given.declared, id);
            match given.is_named {
                true => self.refer(given.at, id),
                false => self.arguments.push((given.at, id)),
            }
        }
    }

    /// Lets everything new refer to the first definition of those for the same name in the text. What a service declares and its
    /// implementations take over is defined for each of them.
    fn merge(&mut self) {
        let Open { first, merged, .. } = &mut self.open;
        for id in self.definitions.indices_from(merged.len()) {
            let d = &self.definitions[id];
            let of = first.get(&d.span).copied().unwrap_or(id);
            let other = &self.definitions[of];
            let same = (other.name, other.kind) == (d.name, d.kind) && !d.span.is_empty();
            merged.push(if same { of } else { id });
        }
        let [references, _, arguments] = self.open.settled;
        let references = self.references[references..].iter_mut();
        for (_, id) in references.chain(&mut self.arguments[arguments..]) {
            *id = self.open.merged[id.0 as usize];
        }
    }

    /// Brings into order what has come since the last time.
    pub(crate) fn settle(&mut self) {
        self.arguments();
        self.merge();
        let [references, types, arguments] = self.open.settled;
        let mut new = sorted(self.references.split_off(references));
        // Only names that mean several things are still out of order.
        let same_place = new.chunk_by_mut(|a, b| a.0 == b.0);
        same_place.for_each(|names| names.sort_unstable_by_key(|(_, id)| *id));
        put_among(&mut self.references, new, |(span, id)| (order(*span), *id));
        self.references.dedup();
        let new = sorted(self.types.split_off(types));
        put_among(&mut self.types, new, |(span, _)| order(*span));
        self.types.dedup_by_key(|(span, _)| *span);
        let new = sorted(self.arguments.split_off(arguments));
        put_among(&mut self.arguments, new, |(span, _)| order(*span));
        self.open.settled = [
            self.references.len(),
            self.types.len(),
            self.arguments.len(),
        ];
    }

    /// Lets copies share what is large.
    pub(crate) fn share(&mut self) {
        self.definitions.share();
        self.open.first.share();
    }

    /// Brings everything into order, when nothing more comes.
    pub(crate) fn finish(&mut self) {
        self.settle();
        self.open = Open::default();
    }

    /// Everything that the name that begins at a position means.
    pub fn definitions_at(&self, file: FileId, start: u32) -> impl Iterator<Item = DefinitionId> {
        let after = self
            .references
            .partition_point(|(s, _)| (s.file, s.start) < (file, start));
        let here = self.references[after..].iter();
        let here = here.take_while(move |(s, _)| (s.file, s.start) == (file, start));
        here.map(|(_, id)| *id)
    }

    /// The definition that the name at a position refers to or declares.
    pub fn definition_at(&self, file: FileId, offset: u32) -> Option<DefinitionId> {
        let after = self
            .references
            .partition_point(|(s, _)| (s.file, s.start) <= (file, offset));
        let candidates = self.references[..after].iter().rev().take(4);
        let mut near = candidates.filter(|(s, _)| s.file == file && s.touches(offset));
        near.next().map(|(_, id)| *id)
    }

    /// Where a definition is mentioned, with its declaration.
    pub fn references_to(&self, id: DefinitionId) -> impl Iterator<Item = Span> + '_ {
        let all = self.references.iter();
        all.filter(move |(_, to)| *to == id).map(|(span, _)| *span)
    }

    /// The smallest expression around a position, with its type.
    pub fn type_at(&self, file: FileId, offset: u32) -> Option<(Span, TyId)> {
        let after = self
            .types
            .partition_point(|(s, _)| (s.file, s.start) <= (file, offset));
        let before = self.types[..after].iter().rev();
        before
            .take_while(|(s, _)| s.file == file)
            .filter(|(s, _)| s.touches(offset))
            .min_by_key(|(s, _)| s.len())
            .copied()
    }

    /// The type of exactly this expression.
    pub fn type_of(&self, span: Span) -> Option<TyId> {
        let found = self
            .types
            .binary_search_by_key(&order(span), |(s, _)| order(*s));
        found.ok().map(|i| self.types[i].1)
    }

    /// The declaration in one line, such as `func take(n: int) -> List<T>`.
    pub fn signature(&self, program: &Program, id: DefinitionId) -> String {
        let d = &self.definitions[id];
        let name = d.name;
        let word = match d.kind {
            DefinitionKind::Module => "module",
            DefinitionKind::Struct => "struct",
            DefinitionKind::Enum => "enum",
            DefinitionKind::Alias | DefinitionKind::Refinement | DefinitionKind::Opaque => "type",
            DefinitionKind::Trait => "trait",
            DefinitionKind::Const => "const",
            DefinitionKind::Func => "func",
            DefinitionKind::Computed => "computed",
            DefinitionKind::Case => "case",
            DefinitionKind::Service => "service",
            DefinitionKind::Context => "context",
            DefinitionKind::Component => "component",
            DefinitionKind::Let => "let",
            DefinitionKind::Var => "var",
            DefinitionKind::Field
            | DefinitionKind::Param
            | DefinitionKind::TypeParam
            | DefinitionKind::Cell
            | DefinitionKind::Other => "",
        };
        let start = if word.is_empty() {
            name.to_string()
        } else {
            format!("{word} {name}")
        };
        match (d.meaning, d.kind) {
            (Meaning::None, _) => start,
            (Meaning::Type(ty), DefinitionKind::Alias | DefinitionKind::Refinement) => {
                format!("{start} = {}", print::ty(program, ty))
            }
            (Meaning::Type(ty), _) => format!("{start}: {}", print::ty(program, ty)),
            (Meaning::Func(func), DefinitionKind::Computed) => {
                format!("{start}: {}", print::ty(program, program.funcs[func].ret))
            }
            (Meaning::Func(func), _) => func_signature(program, func, name),
        }
    }
}

/// A number that is in the order of places, with outer ones before those that they contain.
fn order(span: Span) -> u128 {
    let end = u32::MAX - span.end;
    u128::from(span.file.0) << 64 | u128::from(span.start) << 32 | u128::from(end)
}

/// Sorts by [`order`], and keeps the order of what is at the same place. There is an entry for every expression of a
/// project, so each file is sorted by itself, and plain numbers instead of the entries.
fn sorted<T: Copy>(entries: Vec<(Span, T)>) -> Vec<(Span, T)> {
    let mut by_file: Vec<Vec<u128>> = Vec::new();
    for (i, (span, _)) in entries.iter().enumerate() {
        let file = span.file.0 as usize;
        if by_file.len() <= file {
            by_file.resize(file + 1, Vec::new());
        }
        by_file[file].push(order(*span) << 32 | i as u128);
    }
    by_file.iter_mut().for_each(|keys| keys.sort_unstable());
    let sorted = by_file.iter().flatten();
    sorted.map(|key| entries[*key as u32 as usize]).collect()
}

/// Puts new entries among others, both sorted by the same key. Of those with the same key the new ones come last.
fn put_among<T: Copy, K: Ord>(entries: &mut Vec<T>, new: Vec<T>, key: impl Fn(&T) -> K) {
    let Some(first) = new.first() else {
        return;
    };
    // Mostly nothing: the files of the library come before those of the program.
    let after = entries.partition_point(|old| key(old) <= key(first));
    let old = entries.split_off(after);
    entries.reserve(old.len() + new.len());
    let mut old = &old[..];
    for one in new {
        let (before, after) = old.split_at(first_after(old, |old| key(old) <= key(&one)));
        entries.extend_from_slice(before);
        entries.push(one);
        old = after;
    }
    entries.extend_from_slice(old);
}

/// Where the first entry is that isn't before something. This looks at few entries if there are few before it, and also if there are many.
fn first_after<T>(entries: &[T], is_before: impl Fn(&T) -> bool) -> usize {
    let mut end = 1;
    while entries.get(end - 1).is_some_and(&is_before) {
        end *= 2;
    }
    let (start, end) = (end / 2, end.min(entries.len()));
    start + entries[start..end].partition_point(is_before)
}

/// `async func f<T: Comparable>(a: T, b: int) -> List<T>`, without `self`.
pub(crate) fn func_signature(program: &Program, func: FuncId, name: Symbol) -> String {
    let f = &program.funcs[func];
    let mut out = String::new();
    if f.is_async {
        out.push_str("async ");
    }
    if f.inout_self {
        out.push_str("mutating ");
    }
    let is_kernel = matches!(f.body, FuncBody::Kernel(_));
    out.push_str(if is_kernel { "kernel " } else { "func " });
    out.push_str(name.as_str());
    if !f.generics.is_empty() {
        let bounds = |param: &GenericParam| {
            let bounds = param
                .bounds
                .iter()
                .map(|b| program.traits[b.0].name.to_string());
            bounds.collect::<Vec<_>>().join(" + ")
        };
        let params = f
            .generics
            .iter()
            .map(|param| match param.bounds.is_empty() {
                true => param.name.to_string(),
                false => format!("{}: {}", param.name, bounds(param)),
            });
        out.push_str(&format!("<{}>", params.collect::<Vec<_>>().join(", ")));
    }
    let from = f.captures as usize;
    let params = &f.locals.raw[from..from + f.params as usize];
    let params = params.iter().filter(|p| p.name != "self");
    let params = params.map(|p| format!("{}: {}", p.name, print::ty(program, p.ty)));
    out.push('(');
    out.push_str(&params.collect::<Vec<_>>().join(", "));
    out.push(')');
    if *program.types.get(f.ret) != Ty::Void {
        out.push_str(" -> ");
        out.push_str(&print::ty(program, f.ret));
    }
    out
}
