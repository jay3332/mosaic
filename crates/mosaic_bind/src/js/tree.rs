//! What a file with declarations of TypeScript says. Names and texts are pieces of the file.

use std::borrow::Cow;

/// A type.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Ty<'a> {
    /// A name with its arguments: `number`, `Map<string, T>`, `Intl.Locale`. The words of the language are names too.
    Name(Path<'a>, Vec<Self>),
    /// `"left"`, without its quotes.
    Text(Cow<'a, str>),
    /// `1` or `-1`
    Number(Cow<'a, str>),
    /// `` `a${B}` ``: what stands between the types, and the types.
    Template(Vec<&'a str>, Vec<Self>),
    /// `T[]`
    Array(Box<Self>),
    /// `[A, b?: B, ...C[]]`
    Tuple(Vec<Part<'a>>),
    Union(Vec<Self>),
    Intersection(Vec<Self>),
    Object(Vec<Member<'a>>),
    Mapped(Box<Mapped<'a>>),
    Func(Box<Sig<'a>>),
    /// `new (a: A) => B`
    New(Box<Sig<'a>>),
    Keyof(Box<Self>),
    /// `readonly T[]`
    Readonly(Box<Self>),
    /// `unique symbol`
    Unique,
    /// `infer T extends Limit`
    Infer(&'a str, Option<Box<Self>>),
    /// `T["a"]`
    Index(Box<Self>, Box<Self>),
    /// `A extends B ? C : D`
    Conditional(Box<[Self; 4]>),
    /// `typeof a.b<C>`
    Typeof(Path<'a>, Vec<Self>),
    /// `import("x").A<B>`, and whether it has `typeof` before it.
    Import(Cow<'a, str>, Path<'a>, Vec<Self>, bool),
    /// `x is T`, and `asserts x is T` if the last one is true.
    Is(&'a str, Option<Box<Self>>, bool),
}

/// `A.B`. Nearly all have one name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Path<'a> {
    pub first: &'a str,
    pub rest: Vec<&'a str>,
}

impl<'a> Path<'a> {
    pub(super) const fn one(name: &'a str) -> Self {
        Self {
            first: name,
            rest: Vec::new(),
        }
    }
}

/// A part of a tuple.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Part<'a> {
    pub name: &'a str,
    pub ty: Ty<'a>,
    pub is_optional: bool,
    /// `...rest`
    pub is_rest: bool,
}

/// `{ readonly [K in From as Name]?: To }`
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Mapped<'a> {
    pub key: &'a str,
    pub from: Ty<'a>,
    pub name: Option<Ty<'a>>,
    pub to: Option<Ty<'a>>,
    /// `?` and `+?` make fields optional, `-?` makes them needed.
    pub optional: Change,
    pub readonly: Change,
}

/// What a mapped type does with a mark.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Change {
    Keep,
    Add,
    Remove,
}

/// The parameters and the result of a function.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Sig<'a> {
    pub generics: Vec<Generic<'a>>,
    /// Without `this: T`.
    pub params: Vec<Param<'a>>,
    /// `None` if it isn't written.
    pub result: Option<Ty<'a>>,
}

/// `T extends Limit = Default`
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Generic<'a> {
    pub name: &'a str,
    pub limit: Option<Ty<'a>>,
    pub default: Option<Ty<'a>>,
}

/// A parameter.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Param<'a> {
    /// Empty for `{ a, b }: T`.
    pub name: &'a str,
    pub ty: Option<Ty<'a>>,
    pub is_optional: bool,
    /// `...rest`
    pub is_rest: bool,
}

/// Something in an object, an interface or a class.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Member<'a> {
    pub key: Key<'a>,
    pub kind: MemberKind<'a>,
    pub is_optional: bool,
    pub is_static: bool,
    pub is_readonly: bool,
    /// `private`, `protected` or `#name`
    pub is_hidden: bool,
    /// The comment before it, with its signs.
    pub docs: &'a str,
}

/// How a member is named.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Key<'a> {
    Name(Cow<'a, str>),
    /// `[Symbol.iterator]`
    Computed(Path<'a>),
    /// `(…)`, `new (…)` and `[key: string]`
    None,
}

/// What a member is.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum MemberKind<'a> {
    Property(Option<Ty<'a>>),
    Method(Sig<'a>),
    /// `get a(): T`
    Get(Option<Ty<'a>>),
    /// `set a(value: T)`
    Set(Option<Ty<'a>>),
    /// `constructor(…)`, or `new (…)` in an interface.
    New(Sig<'a>),
    /// `(…): T`
    Call(Sig<'a>),
    /// `[key: string]: T`: both types.
    Index(Ty<'a>, Ty<'a>),
}

/// Something with a name in a file.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Decl<'a> {
    /// Empty for `export default function ()`.
    pub name: &'a str,
    pub kind: DeclKind<'a>,
    /// It has `export` before it.
    pub is_exported: bool,
    /// It has `export default` before it.
    pub is_default: bool,
    /// The comment before it, with its signs.
    pub docs: &'a str,
    pub line: u32,
}

/// What is declared.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum DeclKind<'a> {
    Func(Sig<'a>),
    /// `const a: T`, `let a: T`, and `const a = 1`, whose type is the value.
    Value(Option<Ty<'a>>),
    Alias(Vec<Generic<'a>>, Ty<'a>),
    Interface(Object<'a>),
    Class(Object<'a>),
    /// The cases, and whether it is `const enum`, of which nothing is left in JavaScript.
    Enum(Vec<Case<'a>>, bool),
    /// `namespace A { … }`. `namespace A.B` is one in another.
    Namespace(Body<'a>),
    /// `declare module "x" { … }`
    Module(Cow<'a, str>, Body<'a>),
    /// `declare global { … }`
    Global(Body<'a>),
    /// `import a = b.c`
    Import(Path<'a>),
}

/// A case of an enum.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Case<'a> {
    pub name: Cow<'a, str>,
    pub value: Value<'a>,
    pub docs: &'a str,
}

/// The value of a case.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Value<'a> {
    /// Nothing is written: one more than the case before, from 0.
    Next,
    Text(Cow<'a, str>),
    Number(Cow<'a, str>),
    /// `1 << 2`
    Other,
}

/// What an interface and a class have.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Object<'a> {
    pub generics: Vec<Generic<'a>>,
    pub extends: Vec<Ty<'a>>,
    pub implements: Vec<Ty<'a>>,
    pub members: Vec<Member<'a>>,
    pub is_abstract: bool,
}

/// A file.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct File<'a> {
    /// If it has no `import` and no `export` at its top, everything in it is global.
    pub body: Body<'a>,
    /// Other files that it needs, from `/// <reference path="…" />`.
    pub paths: Vec<&'a str>,
    /// Packages that it needs, from `/// <reference types="…" />`.
    pub packages: Vec<&'a str>,
    /// The lines of what couldn't be read.
    pub unread: Vec<u32>,
}

/// What is in a file, in a module that a file declares, or in a namespace.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct Body<'a> {
    pub decls: Vec<Decl<'a>>,
    pub links: Vec<Link<'a>>,
    /// Whether it has `export { … }` or the like, so that only what it names is for others. Without it, everything in a
    /// module or a namespace that is declared is.
    pub is_explicit: bool,
}

/// How names come into a file and leave it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Link<'a> {
    /// `import { from as name } from "file"`. `from` is `default` for `import name`, `*` for `import * as name`, and
    /// `=` for `import name = require("file")`.
    Import {
        name: &'a str,
        from: Cow<'a, str>,
        file: Cow<'a, str>,
    },
    /// `export { from as name }`, perhaps of another file. `from` is `*` for `export * as name`.
    Export {
        name: Cow<'a, str>,
        from: Cow<'a, str>,
        file: Option<Cow<'a, str>>,
        /// `export type { … }`: only for types.
        is_type: bool,
    },
    /// `export * from "file"`
    All { file: Cow<'a, str>, is_type: bool },
    /// `export = a.b`
    Equals(Path<'a>),
    /// `export default a.b`
    Default(Path<'a>),
    /// `import "file"`
    Run(Cow<'a, str>),
}
