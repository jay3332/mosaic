//! What editors ask about a program: definitions, references, and the type of every expression.

use mosaic_base::{FileId, IndexVec, Span, Symbol, define_index};
use mosaic_ir::{FuncId, Program, Ty, TyId, print};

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
    pub docs: Option<Box<str>>,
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
    pub definitions: IndexVec<DefinitionId, Definition>,
    /// Names that refer to a definition, sorted by position. The name in the declaration itself is one too.
    pub references: Vec<(Span, DefinitionId)>,
    /// Expressions with their types, sorted by position, outer ones first.
    pub types: Vec<(Span, TyId)>,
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

    pub(crate) fn refer(&mut self, span: Span, to: DefinitionId) {
        self.references.push((span, to));
    }

    /// Brings everything into order.
    pub(crate) fn finish(&mut self) {
        self.references.sort_unstable();
        self.references.dedup();
        // Outer expressions first.
        self.types
            .sort_unstable_by_key(|(s, ty)| (s.file, s.start, std::cmp::Reverse(s.end), *ty));
        self.types.dedup_by_key(|(span, _)| *span);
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
        let key = |s: &Span| (s.file, s.start, std::cmp::Reverse(s.end));
        let found = self.types.binary_search_by_key(&key(&span), |(s, _)| key(s));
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
        let start = if word.is_empty() { name.to_string() } else { format!("{word} {name}") };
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
    out.push_str("func ");
    out.push_str(name.as_str());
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
