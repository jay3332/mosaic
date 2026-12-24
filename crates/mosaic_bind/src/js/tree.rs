//! What a file with declarations of TypeScript says.

/// A type.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Ty {
    /// A name with its arguments: `number`, `Map<string, T>`, `Intl.Locale`. The words of the language are names too.
    Name(String, Vec<Ty>),
    /// `"left"`, without its quotes.
    Text(String),
    /// `1` or `-1`
    Number(String),
    /// `T[]`
    Array(Box<Ty>),
    /// `[A, B]`
    Tuple(Vec<Ty>),
    Union(Vec<Ty>),
    Intersection(Vec<Ty>),
    Object(Vec<Member>),
    Func(Box<Sig>),
    /// `keyof T`, `T extends U ? A : B`, `T["a"]` and the like.
    Computed,
}

/// The parameters and the result of a function.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Sig {
    pub generics: Vec<Generic>,
    pub params: Vec<Param>,
    /// `void` if it isn't written.
    pub result: Ty,
}

/// `T extends Limit = Default`
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Generic {
    pub name: String,
    pub limit: Option<Ty>,
}

/// A parameter.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Param {
    /// Empty for `{ a, b }: T`.
    pub name: String,
    pub ty: Ty,
    pub is_optional: bool,
    /// `...rest`
    pub is_rest: bool,
}

/// Something in an object, an interface or a class.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Member {
    /// Empty for `new (…)`, `(…)` and `[key: string]`.
    pub name: String,
    pub kind: MemberKind,
    pub is_optional: bool,
    pub is_static: bool,
    /// The comment before it, with its signs.
    pub docs: String,
}

/// What a member is.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum MemberKind {
    Property(Ty),
    Method(Sig),
    /// `constructor(…)`, or `new (…)` in an interface.
    New(Sig),
    /// `(…): T`
    Call(Sig),
    /// `[key: string]: T`
    Index,
}

/// Something with a name in a file.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Decl {
    pub name: String,
    pub kind: DeclKind,
    /// The comment before it, with its signs.
    pub docs: String,
    pub line: u32,
}

/// What is declared.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum DeclKind {
    Func(Sig),
    Const(Ty),
    Alias(Vec<Generic>, Ty),
    Interface(Object),
    Class(Object),
    /// The values, if they are texts.
    Enum(Vec<Option<String>>),
    /// Something that this reader knows but doesn't look into: `namespace`.
    Other,
}

/// What an interface and a class have.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Object {
    pub generics: Vec<Generic>,
    pub extends: Vec<Ty>,
    pub members: Vec<Member>,
}

/// `export { a as b } from "./c"`
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Export {
    /// The name in the file that declares it. `*` for everything.
    pub from: String,
    /// The name for others.
    pub name: String,
    /// The other file, if it isn't this one.
    pub file: Option<String>,
}

/// A file.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct File {
    pub decls: Vec<Decl>,
    pub exports: Vec<Export>,
    /// `import { a as b } from "./c"`, in the same form.
    pub imports: Vec<Export>,
    /// The lines of what couldn't be read.
    pub unread: Vec<u32>,
}
