//! What is declared where: the tables that names, types and members are looked up in.

use std::sync::Arc;

use mosaic_base::{Span, Symbol, define_index};
use mosaic_ir::{
    CompId, ContextId, Dim, EnumId, ExternId, FuncId, GenericParam, GlobalId, IntTy, KernelId,
    OpaqueId, RefinedId, ServiceId, StructId, ThemeId, TraitId, Ty, TyId,
};
use mosaic_syntax::ast;

use crate::checker::Mention;
use crate::effects::Effect;
use crate::hash::Map;
use crate::index::DefinitionId;
use crate::library::Public;
use crate::project::PackageId;

define_index! {
    /// A module.
    ModuleId;
    /// A block with members: an `extend`, or the braces of a type.
    ExtendId;
    /// `type A = …`
    AliasId;
    /// A member of a type.
    MemberId;
    /// Something that only views or tests use, by its place in [`crate::checker::Checker::others`].
    OtherId;
    /// A public module of the library, by its place in [`crate::library::MODULES`].
    PublicId;
}

/// A file with its names.
#[derive(Clone)]
pub(crate) struct Module<'a> {
    pub package: PackageId,
    /// `cards.track_row`
    pub path: String,
    pub file: mosaic_base::FileId,
    pub ast: &'a ast::Module,
    pub is_std: bool,
    /// Items and imports.
    pub names: Map<Symbol, Entry>,
    /// Which imports something in the module has used, by [`Entry::import`].
    pub imports: Vec<Imported>,
    pub def: DefinitionId,
}

impl Module<'_> {
    /// The function with a name.
    pub fn func(&self, name: Symbol) -> Option<FuncId> {
        match self.names.get(&name)?.def {
            Def::Func(id) => Some(id),
            _ => None,
        }
    }
}

/// A public module of the library: names from several of its files.
#[derive(Clone)]
pub(crate) struct PublicModule {
    pub about: &'static Public,
    pub names: Map<Symbol, Entry>,
    /// The definition of the file that stands for it. Files that nothing needs aren't there.
    pub def: Option<DefinitionId>,
}

/// Something whose names stand behind a dot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Inside {
    Module(ModuleId),
    Public(PublicId),
}

impl Inside {
    /// The module itself, as something with a name.
    pub fn def(self) -> Def {
        match self {
            Self::Module(id) => Def::Module(id),
            Self::Public(id) => Def::Public(id),
        }
    }
}

/// A name that an import binds.
#[derive(Clone)]
pub(crate) struct Imported {
    pub name: Symbol,
    /// The name in the import.
    pub span: Span,
    /// The module that it is from, or is.
    pub from: Option<Inside>,
    /// The whole import and how many names it binds, for the fix that removes it.
    pub item: Span,
    pub alone: bool,
    pub used: bool,
}

/// What a name of a module stands for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub def: Def,
    pub exported: bool,
    /// Where the name is given.
    pub span: Span,
    /// For names bound by an import, its place in [`Module::imports`].
    pub import: Option<u32>,
}

/// Something with a name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Def {
    /// Reported where it is declared or imported.
    Error,
    Type(TypeDef),
    Trait(TraitId),
    Func(FuncId),
    Const(GlobalId),
    Module(ModuleId),
    /// `std.ui`
    Public(PublicId),
    Service(ServiceId),
    Context(ContextId),
    Other(OtherId),
}

impl Def {
    /// The module that it is, if it is one.
    pub fn inside(self) -> Option<Inside> {
        match self {
            Self::Module(id) => Some(Inside::Module(id)),
            Self::Public(id) => Some(Inside::Public(id)),
            _ => None,
        }
    }
}

/// A name of a type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum TypeDef {
    Struct(StructId),
    Enum(EnumId),
    Alias(AliasId),
    /// `intrinsic type`, and types of foreign code.
    Opaque(OpaqueDeclId),
    /// Types without parameters that are built in: `Color`, `Duration`, `View`, …
    Plain(TyId),
    /// `Component`, a view with states, which only functions for specs take.
    Component,
    List,
    Map,
    Set,
}

define_index! {
    /// The declaration of an opaque type. One with type parameters stands for many [`OpaqueId`]s.
    OpaqueDeclId;
}

/// The type constructor that members are found by.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Head {
    Struct(StructId),
    Enum(EnumId),
    Refined(RefinedId),
    Opaque(OpaqueDeclId),
    Int(IntTy),
    Dim(Dim),
    Float,
    Float32,
    Bool,
    Char,
    Str,
    Color,
    List,
    Map,
    Set,
    Optional,
    View,
}

/// An opaque type as declared.
#[derive(Clone)]
pub(crate) struct OpaqueDecl<'a> {
    pub name: Symbol,
    pub module: ModuleId,
    pub generics: Vec<GenericParam>,
    /// The declaration, for its type parameters.
    pub item: Option<&'a ast::Item>,
    pub def: DefinitionId,
    /// The `extern` block that declares it, and its name there.
    pub library: Option<ExternId>,
    pub foreign: Option<String>,
}

/// Something that only views, tests or the app use. Collected here, checked by the modules for components.
#[derive(Clone)]
pub(crate) struct Other<'a> {
    pub module: ModuleId,
    pub item: &'a ast::Item,
    pub def: DefinitionId,
}

impl Other<'_> {
    /// What it is, for messages: `a component`.
    pub fn what(&self) -> &'static str {
        use ast::ItemKind as K;
        match self.item.kind {
            K::Component(_) => "a component",
            K::Template(_) => "a template",
            K::Theme(_) => "a theme",
            K::Service(_) => "an implementation of a service",
            K::Layout(_) => "a layout",
            K::Draw(_) => "a drawing",
            K::Gesture(_) => "a gesture",
            K::Platform(_) => "a platform view",
            K::App(_) => "an app",
            _ => "a declaration",
        }
    }

    pub fn is_gesture(&self) -> bool {
        matches!(self.item.kind, ast::ItemKind::Gesture(_))
    }

    /// Whether it is an implementation of a service.
    pub fn is_service(&self) -> bool {
        matches!(self.item.kind, ast::ItemKind::Service(_))
    }

    /// Whether a call of it gives a `View`.
    pub fn is_view(&self) -> bool {
        use ast::ItemKind as K;
        matches!(
            self.item.kind,
            K::Component(_) | K::Layout(_) | K::Draw(_) | K::Platform(_)
        )
    }
}

/// `type A = T` or `type A = T where …`
#[derive(Clone)]
pub(crate) struct AliasDecl<'a> {
    pub ast: &'a ast::Alias,
    pub module: ModuleId,
    pub exported: bool,
    pub state: AliasState,
    pub def: DefinitionId,
}

/// How far an alias has been followed.
#[derive(Clone)]
pub(crate) enum AliasState {
    New,
    /// Being followed. Meeting it again is a cycle.
    Open,
    /// What it stands for, with the type parameters it declares.
    Known(Vec<GenericParam>, TyId),
}

/// The names of type parameters by position, with their definitions.
pub(crate) type TypeParams = Arc<[(Symbol, DefinitionId)]>;

/// Where a struct, enum, trait, service or context is declared.
#[derive(Clone, Copy)]
pub(crate) struct Place<A> {
    pub ast: A,
    pub module: ModuleId,
    pub exported: bool,
    pub def: DefinitionId,
}

/// Where the members of a block can be seen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Visibility {
    Everywhere,
    /// In a package and in those that use it.
    Users(PackageId),
    Package(PackageId),
    Module(ModuleId),
}

/// A block with members.
#[derive(Clone)]
pub(crate) struct Extend<'a> {
    pub module: ModuleId,
    pub seen: Visibility,
    /// Where a name alone finds the members in a function of the type, without `self.`.
    pub seen_alone: Visibility,
    pub generics: Vec<GenericParam>,
    /// The type that has the members, with [`Ty::Param`]s for `generics`.
    pub ty: TyId,
    /// The trait implemented.
    pub implements: Option<(TraitId, Vec<TyId>)>,
    /// The braces of the type itself.
    pub own: bool,
    pub ast: Option<&'a ast::Extend>,
    /// The written type.
    pub span: Span,
    /// Names of type parameters.
    pub names: TypeParams,
}

/// What kind of member something is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MemberKind {
    Field(u32),
    /// A function that is called without parentheses.
    Computed(FuncId),
    Func(FuncId),
    Mutating(FuncId),
    Static(FuncId),
    Const(GlobalId),
    /// A constant of a type with type parameters: a function without parameters.
    GenericConst(FuncId),
    Case(u32),
}

impl MemberKind {
    /// Used on values; the others are used on the type.
    pub fn is_for_values(self) -> bool {
        matches!(
            self,
            Self::Field(_) | Self::Computed(_) | Self::Func(_) | Self::Mutating(_)
        )
    }

    /// For messages: `a field`.
    pub fn what(self) -> &'static str {
        match self {
            Self::Field(_) => "a field",
            Self::Computed(_) => "a computed value",
            Self::Func(_) => "a function",
            Self::Mutating(_) => "a mutating function",
            Self::Static(_) => "a static function",
            Self::Const(_) | Self::GenericConst(_) => "a constant",
            Self::Case(_) => "a case",
        }
    }

    pub fn func(self) -> Option<FuncId> {
        match self {
            Self::Computed(f) | Self::Func(f) | Self::Mutating(f) | Self::Static(f) => Some(f),
            Self::GenericConst(f) => Some(f),
            _ => None,
        }
    }
}

/// A member of a type.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Member {
    pub name: Symbol,
    pub span: Span,
    pub of: ExtendId,
    pub kind: MemberKind,
    pub def: DefinitionId,
    /// Only the module of its block knows it.
    pub is_private: bool,
}

/// What a function belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Owner {
    Module,
    Extend(ExtendId),
    Trait(TraitId),
    Service(ServiceId),
    /// Anything with instances: a component, an implementation of a service, a drawing. Handlers belong to it too.
    Component(CompId),
    /// The condition of a refinement type.
    Condition(RefinedId),
    /// Written in another language.
    Extern(ExternId),
    /// Known in the theme and in those that extend it.
    Theme(ThemeId),
    /// Made by the compiler: a default value, a closure.
    Made,
}

/// Where the code of a function is written.
#[derive(Clone, Copy)]
pub(crate) enum Source<'a> {
    /// Nowhere: it was made with its body, or has none.
    None,
    Func(&'a ast::Func),
    /// `computed`, or a constant of a type with type parameters: an expression of the result type.
    Value(&'a ast::Expr),
    /// `intrinsic computed`
    Intrinsic,
    /// What callers of a kernel see: a head without code of its own.
    Kernel(&'a ast::Kernel),
    /// The `reference` or an `impl` of a kernel, which have the head of the kernel.
    Version(KernelId, &'a ast::FuncBody),
    /// What stands after `keep if` in a kernel.
    Keep(&'a ast::Expr),
}

impl<'a> Source<'a> {
    pub fn func(self) -> Option<&'a ast::Func> {
        match self {
            Self::Func(ast) => Some(ast),
            _ => None,
        }
    }

    /// The place of something in it that says where it is.
    pub fn place(self) -> Option<Span> {
        match self {
            Self::Func(ast) => Some(ast.name.span),
            Self::Value(ast) | Self::Keep(ast) => Some(ast.span),
            Self::Kernel(ast) => Some(ast.name.span),
            Self::None | Self::Intrinsic | Self::Version(..) => None,
        }
    }

    /// The written parameters.
    pub fn params(self) -> &'a [ast::Param] {
        match self {
            Self::Func(ast) => &ast.params,
            Self::Kernel(ast) => &ast.params,
            _ => &[],
        }
    }
}

/// What the program says about a function, next to [`mosaic_ir::Func`].
#[derive(Clone)]
pub(crate) struct FuncInfo<'a> {
    pub source: Source<'a>,
    pub module: ModuleId,
    pub owner: Owner,
    pub def: Option<DefinitionId>,
    /// `None` until signatures are resolved, and for closures.
    pub sig: Option<Arc<Sig>>,
    /// What stands in `needs`; `None` when it isn't written.
    pub needs: Option<Vec<Need>>,
    /// What the body does besides giving a value.
    pub effects: Vec<Effect>,
    /// Constants and functions that it mentions, to find constants that need themselves.
    pub uses: Vec<(Mention, Span)>,
    pub names: TypeParams,
    pub exported: bool,
    /// The lambdas directly inside.
    pub closures: Vec<FuncId>,
    /// It uses a service or context that isn't in its `needs`, which was reported.
    pub needs_wrong: bool,
    /// Mistakes in it are reported elsewhere.
    pub quiet: bool,
}

impl<'a> FuncInfo<'a> {
    /// The contexts that callers pass along, in the order of the parameters for them, which come after the written ones. A
    /// component has the contexts that its functions need, so nobody passes them.
    pub fn contexts(&self) -> Vec<ContextId> {
        if matches!(
            self.owner,
            Owner::Service(_) | Owner::Component(_) | Owner::Extern(_)
        ) {
            return Vec::new();
        }
        let needs = self.needs.iter().flatten();
        let mut contexts: Vec<ContextId> = needs
            .filter_map(|n| match n.what {
                Needed::Context(id) => Some(id),
                _ => None,
            })
            .collect();
        contexts.sort_unstable();
        contexts.dedup();
        contexts
    }

    /// For a function in the text of the program.
    pub fn written(
        ast: &'a ast::Func,
        module: ModuleId,
        owner: Owner,
        def: DefinitionId,
        exported: bool,
    ) -> Self {
        Self {
            source: Source::Func(ast),
            def: Some(def),
            exported,
            ..Self::made(module, owner, Arc::from([]))
        }
    }

    /// For a function that is made while checking.
    pub fn made(module: ModuleId, owner: Owner, names: TypeParams) -> Self {
        Self {
            source: Source::None,
            module,
            owner,
            def: None,
            sig: None,
            needs: None,
            effects: Vec::new(),
            uses: Vec::new(),
            names,
            exported: false,
            closures: Vec::new(),
            needs_wrong: false,
            quiet: false,
        }
    }
}

/// A service or context in `needs`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Need {
    pub name: ast::Ident,
    pub what: Needed,
    pub used: bool,
}

/// What a function can need.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Needed {
    Service(ServiceId),
    Context(ContextId),
    /// Already reported.
    Error,
}

/// How something is called: a function, the construction of a struct, or a case.
#[derive(Clone, Debug)]
pub(crate) struct Sig {
    /// For messages: `slice`.
    pub name: Symbol,
    pub generics: Vec<GenericParam>,
    /// Without `self`.
    pub params: Vec<ParamSig>,
    /// The type of `self`, for functions of values.
    pub this: Option<TyId>,
    pub ret: TyId,
    pub is_async: bool,
}

impl Sig {
    /// Whether this function and another one can have the same number of arguments.
    pub fn takes_as_many(&self, other: &Self) -> bool {
        let least = |sig: &Self| sig.params.iter().filter(|p| !p.has_default).count();
        least(self) <= other.params.len() && least(other) <= self.params.len()
    }

    pub fn has_label(&self, label: Symbol) -> bool {
        self.params.iter().any(|p| p.name == label)
    }

    /// Whether every call of this function can have a label that another one doesn't have.
    pub fn has_own_label(&self, other: &Self) -> bool {
        let mut needed = self.params.iter().filter(|p| !p.has_default);
        needed.any(|p| p.name != Symbol::EMPTY && !other.has_label(p.name))
    }

    /// Whether no call with all labels fits both functions.
    pub fn can_tell_apart(&self, other: &Self) -> bool {
        !self.takes_as_many(other) || self.has_own_label(other) || other.has_own_label(self)
    }
}

/// A parameter as seen by callers.
#[derive(Clone, Debug)]
pub(crate) struct ParamSig {
    /// Empty for parts of a payload without a name, and for parameters called `_`.
    pub name: Symbol,
    pub ty: TyId,
    /// `mutating x: T`: the call lends a place for it.
    pub is_mutating: bool,
    pub has_default: bool,
    pub span: Span,
}

/// Where the default values of a call come from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum DefaultOf {
    Param(FuncId, u32),
    Field(StructId, u32),
    /// The number of a case, and that of a part in it.
    Part(EnumId, u32, u32),
}

/// Trait-like properties that follow from the structure of a type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Structural {
    Equatable,
    Hashable,
    Codable,
}

impl Structural {
    /// These come first among the traits of every program.
    pub const ALL: [Self; 3] = [Self::Equatable, Self::Hashable, Self::Codable];

    pub fn of(id: TraitId) -> Option<Self> {
        Self::ALL.get(id.0 as usize).copied()
    }
    pub fn id(self) -> TraitId {
        TraitId(self as u32)
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Equatable => "Equatable",
            Self::Hashable => "Hashable",
            Self::Codable => "Codable",
        }
    }
}

/// The head of a type that isn't a type parameter, a function, a tuple, or something without members.
pub(crate) fn head(ty: &Ty, opaque: impl Fn(OpaqueId) -> OpaqueDeclId) -> Option<Head> {
    Some(match ty {
        Ty::Bool => Head::Bool,
        Ty::Char => Head::Char,
        Ty::Str => Head::Str,
        Ty::Color => Head::Color,
        Ty::Int(int) => Head::Int(*int),
        Ty::Float32 => Head::Float32,
        Ty::Float => Head::Float,
        Ty::Dim(dim) => Head::Dim(*dim),
        Ty::Optional(_) => Head::Optional,
        Ty::List(_) => Head::List,
        Ty::Map(..) => Head::Map,
        Ty::Set(_) => Head::Set,
        Ty::Struct(id, _) => Head::Struct(*id),
        Ty::Enum(id, _) => Head::Enum(*id),
        Ty::Refined(id) => Head::Refined(*id),
        Ty::Opaque(id) => Head::Opaque(opaque(*id)),
        Ty::View => Head::View,
        _ => return None,
    })
}
