//! What a library has, in terms of Mosaic: what both sides make, and what [`write`](crate::write) turns into text.
//!
//! It has the parts that chapter 18 of the specification has for C and JavaScript. Much of what the chapter forbids can't
//! be said here. [`rules`](crate::rules) looks for the rest.

use std::collections::BTreeSet;

/// The language of a library.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    /// C
    C,
    /// JavaScript
    Js,
}

impl Lang {
    /// The word after `extern`.
    pub const fn word(self) -> &'static str {
        match self {
            Self::C => "c",
            Self::Js => "js",
        }
    }
}

/// A foreign library: a file with one `extern` block.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Library {
    /// Its language, and the options that this language has.
    pub origin: Origin,
    /// What the file says about itself, as `//!`. See [`docs`](crate::docs) for the form of such texts.
    pub docs: String,
    /// What isn't certain about the whole library.
    pub doubts: Vec<Doubt>,
    /// Enums that stand before the block, because a block can't have any. Only for JavaScript.
    pub enums: Vec<Enum>,
    /// What the block declares. The order here is the order in the file.
    pub groups: Vec<Group>,
    /// Functions from another header that the first ones need. They get a block of their own, behind the first. Only for C.
    pub helpers: Vec<Helper>,
    /// What isn't declared though it was wanted.
    pub left_out: Vec<LeftOut>,
}

/// Where a library comes from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Origin {
    /// `extern c "sqlite3.h" link "sqlite3"`
    C {
        /// The header, as after `#include`. One that starts with `./` is next to the module.
        header: String,
        /// Native libraries to link.
        link: Vec<String>,
    },
    /// `extern js "marked" version "18"`
    Js {
        /// The package, with an entry of it such as `chart.js/auto`.
        package: String,
        /// The version. `None` only for files next to the module.
        version: Option<String>,
    },
}

impl Library {
    /// A library in which nothing is declared yet.
    pub fn new(origin: Origin) -> Self {
        Self {
            origin,
            docs: String::new(),
            doubts: Vec::new(),
            enums: Vec::new(),
            groups: Vec::new(),
            helpers: Vec::new(),
            left_out: Vec::new(),
        }
    }

    /// Its language.
    pub const fn lang(&self) -> Lang {
        match self.origin {
            Origin::C { .. } => Lang::C,
            Origin::Js { .. } => Lang::Js,
        }
    }

    /// Everything that is declared, in order.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        let helpers = self.helpers.iter().map(|helper| &helper.item);
        self.groups
            .iter()
            .flat_map(|group| &group.items)
            .chain(helpers)
    }

    /// True if nothing is declared.
    pub fn is_empty(&self) -> bool {
        self.enums.is_empty() && self.items().next().is_none()
    }

    /// Takes away types that no function and no constant needs. The sides meet them on the way to something that they leave
    /// out then.
    pub fn drop_unused_types(&mut self) {
        let mut used = BTreeSet::new();
        for item in self.items() {
            match &item.kind {
                ItemKind::Const(it) => it.ty.names(&mut used),
                ItemKind::Func(it) => {
                    let params = it.params.iter().map(|param| &param.ty);
                    params
                        .chain([&it.result])
                        .for_each(|ty| ty.names(&mut used));
                }
                ItemKind::Handle(_) | ItemKind::Struct(_) | ItemKind::Enum(_) => {}
            }
        }
        // What the fields of a struct need, until there is nothing new.
        loop {
            let before = used.len();
            for item in self.items() {
                if let ItemKind::Struct(it) = &item.kind
                    && used.contains(&it.name)
                {
                    it.fields.iter().for_each(|field| field.ty.names(&mut used));
                }
            }
            if used.len() == before {
                break;
            }
        }
        self.enums.retain(|it| used.contains(&it.name));
        for group in &mut self.groups {
            let is_type = |item: &Item| {
                matches!(
                    item.kind,
                    ItemKind::Handle(_) | ItemKind::Struct(_) | ItemKind::Enum(_)
                )
            };
            group
                .items
                .retain(|item| !is_type(item) || used.contains(item.kind.name()));
        }
    }
}

/// A function that another library than the one of the file has.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Helper {
    /// Its header.
    pub header: String,
    /// The function.
    pub item: Item,
}

/// Declarations that belong together.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Group {
    /// What they are, as a comment above them: "Flags for `sqlite3_open_v2`".
    pub title: Option<String>,
    /// The declarations.
    pub items: Vec<Item>,
}

/// Something that a block declares.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Item {
    /// What it is.
    pub kind: ItemKind,
    /// Its documentation, for people who use it.
    pub docs: String,
    /// What isn't certain about it.
    pub doubts: Vec<Doubt>,
}

/// The kinds of declarations.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ItemKind {
    /// `type Database = "sqlite3*" close: sqlite3_close`
    Handle(Handle),
    /// `struct SDL_Point { x: int, y: int }`
    Struct(Struct),
    /// `enum Answer = "sqlite3_answer" { case ok = "SQLITE_OK" }`, only for C.
    Enum(ForeignEnum),
    /// `const SQLITE_OK: int`
    Const(Const),
    /// `func sqlite3_open(path: string, out db: Database?) -> int`
    Func(Func),
}

impl ItemKind {
    /// The name in Mosaic.
    pub fn name(&self) -> &str {
        match self {
            Self::Handle(it) => &it.name,
            Self::Struct(it) => &it.name,
            Self::Enum(it) => &it.name,
            Self::Const(it) => &it.name,
            Self::Func(it) => &it.name,
        }
    }

    /// Makes a declaration without documentation and doubts of it.
    pub fn item(self) -> Item {
        Item {
            kind: self,
            docs: String::new(),
            doubts: Vec::new(),
        }
    }
}

impl Item {
    /// Adds documentation.
    #[must_use]
    pub fn docs(mut self, docs: impl Into<String>) -> Self {
        self.docs = docs.into();
        self
    }

    /// Adds doubts.
    #[must_use]
    pub fn doubts(mut self, doubts: impl IntoIterator<Item = Doubt>) -> Self {
        self.doubts.extend(doubts);
        self
    }
}

/// A type whose values can only be stored and passed on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Handle {
    /// The name in Mosaic.
    pub name: String,
    /// The type in the foreign language. For C any type that can be cast to and compared with null.
    pub foreign: String,
    /// The function of this block that is called when nobody has the handle any more, by its name in Mosaic.
    pub close: Option<String>,
}

/// A struct that crosses the border by value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Struct {
    /// The name in Mosaic, which for C is the one of the type there.
    pub name: String,
    /// The fields, with the names and in the order of the foreign type.
    pub fields: Vec<Field>,
}

/// A field of a [`Struct`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Field {
    /// The name, which can't be another one than the foreign one.
    pub name: String,
    /// Its type.
    pub ty: Type,
    /// `= none`: it can be left out when the struct is made. Only for optional types.
    pub can_leave_out: bool,
    /// Its documentation.
    pub docs: String,
}

/// An enum of a C header, which has the numbers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ForeignEnum {
    /// The name in Mosaic.
    pub name: String,
    /// The type in C.
    pub foreign: String,
    /// The cases, each with another number.
    pub cases: Vec<ForeignCase>,
}

/// A case of a [`ForeignEnum`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ForeignCase {
    /// The name in Mosaic.
    pub name: String,
    /// The name of the constant in C.
    pub foreign: String,
    /// Its documentation.
    pub docs: String,
}

/// A value of the library that never changes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Const {
    /// The name, which can't be another one than the foreign one.
    pub name: String,
    /// Its type.
    pub ty: Type,
}

/// A foreign function.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Func {
    /// The name in Mosaic.
    pub name: String,
    /// What stands after `=`: another name in C, or an expression in JavaScript. `None` if it has the same name there.
    pub foreign: Option<String>,
    /// The parameters, in the order of the foreign function.
    pub params: Vec<Param>,
    /// The result without `out` parameters. [`Type::Void`] if there is none.
    pub result: Type,
    /// What it does besides giving a result.
    pub effect: Effect,
}

/// What a function does besides giving a result.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Effect {
    /// `pure`: nothing, and the result depends on the arguments only. Nobody checks this promise, see the README.
    Pure,
    /// Something, or nobody knows.
    Acts {
        /// The services whose work it does, such as `files`.
        needs: Vec<String>,
        /// Whether the result comes later: a promise in JavaScript, another thread for C.
        is_async: bool,
    },
}

impl Effect {
    /// The effect of a function about which nothing is known.
    pub const UNKNOWN: Self = Self::Acts {
        needs: Vec::new(),
        is_async: false,
    };
}

/// A parameter of a foreign function.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Param {
    /// The name in Mosaic, which is free: nobody compares it with the foreign one.
    pub name: String,
    /// Its type. For [`Pass::Out`] that of the value that comes back.
    pub ty: Type,
    /// Which way it goes.
    pub pass: Pass,
}

/// Which way a parameter goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pass {
    /// Into the function.
    In,
    /// Into the function, or left out: `= none`. Only for optional types.
    Optional,
    /// Into the function, or left out: `= ""`. Only for strings.
    Empty,
    /// `out`: a pointer to a place that the function fills in. Only in C.
    Out,
}

/// The types that can cross the border.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Type {
    /// No value. Only as a result.
    Void,
    /// `bool`
    Bool,
    /// `int`, `uint8`, …
    Int(Int),
    /// `float`
    Float,
    /// `float32`
    Float32,
    /// `char`
    Char,
    /// `string`
    String,
    /// `Bytes`: in C a pointer and a count, so it stands for two parameters there.
    Bytes,
    /// `Color`
    Color,
    /// `Duration`, `px`, …: the number that is stored for it.
    Dimension(Dimension),
    /// `List<T>`: in C a pointer and a count, for numbers.
    List(Box<Self>),
    /// `Map<K, V>`
    Map(Box<Self>, Box<Self>),
    /// `Set<T>`
    Set(Box<Self>),
    /// `(A, B)`, with at least two parts.
    Tuple(Vec<Self>),
    /// `T?`
    Optional(Box<Self>),
    /// `Result<T, string>`: an exception is the error.
    Result(Box<Self>),
    /// `(A, B) -> T`
    Func(Vec<Self>, Box<Self>),
    /// A handle, a struct or an enum of the library, by its name in Mosaic.
    Named(String),
}

impl Type {
    /// Adds the names of the library's own types in it.
    pub fn names(&self, out: &mut BTreeSet<String>) {
        match self {
            Self::Named(name) => _ = out.insert(name.clone()),
            Self::List(of) | Self::Set(of) | Self::Optional(of) | Self::Result(of) => of.names(out),
            Self::Map(key, value) => {
                key.names(out);
                value.names(out);
            }
            Self::Tuple(parts) => parts.iter().for_each(|part| part.names(out)),
            Self::Func(params, result) => params
                .iter()
                .chain([&**result])
                .for_each(|part| part.names(out)),
            _ => {}
        }
    }

    /// `T?`, which it stays if it is one already.
    #[must_use]
    pub fn optional(self) -> Self {
        match self {
            Self::Optional(_) => self,
            _ => Self::Optional(Box::new(self)),
        }
    }

    /// `List<T>`, which is `Bytes` for `uint8`.
    #[must_use]
    pub fn list(self) -> Self {
        match self {
            Self::Int(Int::Uint8) => Self::Bytes,
            _ => Self::List(Box::new(self)),
        }
    }
}

/// Whole numbers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(missing_docs)]
pub enum Int {
    Int8,
    Int16,
    Int32,
    Int64,
    Uint8,
    Uint16,
    Uint32,
    Uint64,
}

impl Int {
    /// The type with a number of bits, if there is one.
    pub const fn of(bits: u32, is_signed: bool) -> Option<Self> {
        Some(match (bits, is_signed) {
            (8, true) => Self::Int8,
            (16, true) => Self::Int16,
            (32, true) => Self::Int32,
            (64, true) => Self::Int64,
            (8, false) => Self::Uint8,
            (16, false) => Self::Uint16,
            (32, false) => Self::Uint32,
            (64, false) => Self::Uint64,
            _ => return None,
        })
    }

    /// The name in Mosaic.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Int8 => "int8",
            Self::Int16 => "int16",
            Self::Int32 => "int",
            Self::Int64 => "int64",
            Self::Uint8 => "uint8",
            Self::Uint16 => "uint16",
            Self::Uint32 => "uint32",
            Self::Uint64 => "uint64",
        }
    }
}

/// Numbers with a unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dimension {
    /// Milliseconds.
    Duration,
    /// 0.5 for `50%`.
    Ratio,
    /// Bytes.
    ByteSize,
    /// `px`
    Px,
    /// `fr`
    Fr,
    /// `deg`
    Deg,
}

impl Dimension {
    /// The name in Mosaic.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Duration => "Duration",
            Self::Ratio => "Ratio",
            Self::ByteSize => "ByteSize",
            Self::Px => "px",
            Self::Fr => "fr",
            Self::Deg => "deg",
        }
    }
}

/// An enum without payloads: in JavaScript a string with the name of the case.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Enum {
    /// The name in Mosaic.
    pub name: String,
    /// The cases, whose names are the strings.
    pub cases: Vec<String>,
    /// Its documentation.
    pub docs: String,
}

/// Something that the tool can't know, and somebody has to look at. In the file it is a comment that starts with
/// `// Check:`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Doubt {
    /// What to find out, as a question that begins in upper case: "Does the caller have to free the text?".
    pub question: String,
    /// Why the tool asks, and what depends on it, in one or two sentences.
    pub reason: String,
}

impl Doubt {
    /// Makes one.
    pub fn new(question: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            question: question.into(),
            reason: reason.into(),
        }
    }
}

/// Something that somebody could miss.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LeftOut {
    /// Its foreign name.
    pub name: String,
    /// Why, as the title of a list with all that have the same reason: "takes a function, which can't be passed to C".
    pub reason: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unused_types_go() {
        let handle = |name: &str| {
            ItemKind::Handle(Handle {
                name: name.into(),
                foreign: name.into(),
                close: None,
            })
            .item()
        };
        let field = |ty: Type| Field {
            name: "a".into(),
            ty,
            can_leave_out: false,
            docs: String::new(),
        };
        let data = |name: &str, ty: Type| {
            ItemKind::Struct(Struct {
                name: name.into(),
                fields: vec![field(ty)],
            })
            .item()
        };
        let named = |name: &str| Type::Named(name.into());
        let mut library = Library::new(Origin::Js {
            package: "a".into(),
            version: None,
        });
        let func = Func {
            name: "f".into(),
            foreign: None,
            params: Vec::new(),
            result: named("A").list(),
            effect: Effect::UNKNOWN,
        };
        let items = vec![
            handle("C"),
            data("B", named("C").optional()),
            data("A", named("B")),
            data("D", named("E")),
            handle("E"),
            ItemKind::Func(func).item(),
        ];
        library.groups.push(Group { title: None, items });
        library.drop_unused_types();
        let left: Vec<&str> = library.items().map(|item| item.kind.name()).collect();
        assert_eq!(left, ["C", "B", "A", "f"]);
    }
}
