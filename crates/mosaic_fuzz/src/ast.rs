//! Programs as trees, with the type of every expression.
//!
//! Names are numbers into [`Program::names`], so that a name can be changed in one place. What the
//! text doesn't say, such as implicit conversions, is in the tree.

use std::rc::Rc;

use crate::value::Value;

/// A name, by its position in [`Program::names`].
pub type Id = u32;

/// Kinds of whole numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IntKind {
    /// `int`.
    Int,
    /// `int8`.
    I8,
    /// `int16`.
    I16,
    /// `int64`.
    I64,
    /// `uint8`.
    U8,
    /// `uint16`.
    U16,
    /// `uint32`.
    U32,
    /// `uint64`.
    U64,
}

impl IntKind {
    /// All of them.
    pub const ALL: [Self; 8] = [
        Self::Int,
        Self::I8,
        Self::I16,
        Self::I64,
        Self::U8,
        Self::U16,
        Self::U32,
        Self::U64,
    ];

    /// The least and the greatest value.
    pub fn range(self) -> (i128, i128) {
        let bits = self.bits();
        if self.is_signed() {
            (-(1 << (bits - 1)), (1 << (bits - 1)) - 1)
        } else {
            (0, (1 << bits) - 1)
        }
    }

    /// The number of bits.
    pub fn bits(self) -> u32 {
        match self {
            Self::I8 | Self::U8 => 8,
            Self::I16 | Self::U16 => 16,
            Self::Int | Self::U32 => 32,
            Self::I64 | Self::U64 => 64,
        }
    }

    /// Whether it has negative numbers.
    pub fn is_signed(self) -> bool {
        matches!(self, Self::Int | Self::I8 | Self::I16 | Self::I64)
    }

    /// Whether a value of it is used where a `float` is needed.
    pub fn fits_float(self) -> bool {
        matches!(
            self,
            Self::Int | Self::I8 | Self::I16 | Self::U8 | Self::U16
        )
    }

    /// Its name in a program.
    pub fn name(self) -> &'static str {
        match self {
            Self::Int => "int",
            Self::I8 => "int8",
            Self::I16 => "int16",
            Self::I64 => "int64",
            Self::U8 => "uint8",
            Self::U16 => "uint16",
            Self::U32 => "uint32",
            Self::U64 => "uint64",
        }
    }
}

/// Dimensions that are stored as a `float`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dim {
    /// `px`.
    Px,
    /// `fr`.
    Fr,
    /// `deg`.
    Deg,
    /// `Duration`, in milliseconds.
    Time,
    /// `Ratio`.
    Ratio,
}

impl Dim {
    /// Its name in a program.
    pub fn name(self) -> &'static str {
        match self {
            Self::Px => "px",
            Self::Fr => "fr",
            Self::Deg => "deg",
            Self::Time => "Duration",
            Self::Ratio => "Ratio",
        }
    }
}

/// Types.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    /// `void`.
    Void,
    /// `bool`.
    Bool,
    /// Whole numbers.
    Int(IntKind),
    /// `float`.
    Float,
    /// `float32`.
    Float32,
    /// Dimensions.
    Dim(Dim),
    /// `ByteSize`.
    Bytes,
    /// `char`.
    Char,
    /// `string`.
    Str,
    /// `Color`.
    Color,
    /// `T?`.
    Optional(Rc<Type>),
    /// `List<T>`.
    List(Rc<Type>),
    /// `Set<T>`.
    Set(Rc<Type>),
    /// `Map<K, V>`.
    Map(Rc<Type>, Rc<Type>),
    /// `(A, B)`.
    Tuple(Vec<Type>),
    /// `(A) -> R`. With the result `void` it is an action.
    Func(Vec<Type>, Rc<Type>),
    /// A struct, enum or refinement type, by its position in [`Program::types`].
    Named(usize, Vec<Type>),
    /// A type parameter.
    Param(Id),
    /// `T.Item`: what a type gives for the type of a trait with this name, which is one of [`Trait::types`].
    Of(Rc<Type>, Id),
    /// `View`.
    View,
    /// A type that only the text knows.
    Text(Rc<str>),
}

/// `int`.
pub const INT: Type = Type::Int(IntKind::Int);

impl Type {
    /// `T?`.
    pub fn optional(self) -> Self {
        Self::Optional(Rc::new(self))
    }

    /// `List<T>`.
    pub fn list(self) -> Self {
        Self::List(Rc::new(self))
    }

    /// The type with other types for its parameters.
    pub fn with(&self, given: &[(Id, Type)]) -> Self {
        let on = |t: &Rc<Type>| Rc::new(t.with(given));
        let all = |ts: &[Type]| ts.iter().map(|t| t.with(given)).collect();
        match self {
            Self::Param(id) => given
                .iter()
                .rev()
                .find(|(of, _)| of == id)
                .map_or_else(|| self.clone(), |(_, t)| t.clone()),
            Self::Optional(t) => Self::Optional(on(t)),
            Self::List(t) => Self::List(on(t)),
            Self::Set(t) => Self::Set(on(t)),
            Self::Map(k, v) => Self::Map(on(k), on(v)),
            Self::Tuple(ts) => Self::Tuple(all(ts)),
            Self::Func(ts, r) => Self::Func(all(ts), on(r)),
            Self::Named(def, ts) => Self::Named(*def, all(ts)),
            Self::Of(t, id) => Self::Of(on(t), *id),
            _ => self.clone(),
        }
    }

    /// Whether only generic code knows it by this name: a type parameter or a type of one.
    pub fn is_open(&self) -> bool {
        matches!(self, Self::Param(_) | Self::Of(..))
    }

    /// Whether this type, or one inside of it, is as asked. The `T` of `T.Item` isn't inside of it: a value of the one says
    /// nothing about the other.
    pub fn any(&self, test: &dyn Fn(&Self) -> bool) -> bool {
        test(self)
            || match self {
                Self::Optional(t) | Self::List(t) | Self::Set(t) => t.any(test),
                Self::Map(k, v) => k.any(test) || v.any(test),
                Self::Tuple(ts) | Self::Named(_, ts) => ts.iter().any(|t| t.any(test)),
                Self::Func(ts, r) => ts.iter().any(|t| t.any(test)) || r.any(test),
                _ => false,
            }
    }
}

/// Signs between two values, apart from those that don't always need both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    Xor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Op {
    /// As it is written.
    pub fn sign(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Rem => "%",
            Self::And => "&",
            Self::Or => "|",
            Self::Xor => "^",
            Self::Shl => "<<",
            Self::Shr => ">>",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
        }
    }
}

/// An argument, at the place where it is written.
#[derive(Clone, Debug)]
pub struct Arg {
    /// Which parameter it is for.
    pub param: usize,
    /// Whether its name is written.
    pub named: bool,
    /// Its value.
    pub value: Expr,
}

/// A part of a string with interpolations.
#[derive(Clone, Debug)]
pub enum Piece {
    /// Text as it is.
    Text(String),
    /// `$name` or `${…}`.
    Value(Expr),
}

/// An expression.
#[derive(Clone, Debug)]
pub struct Expr {
    /// What it is.
    pub kind: Kind,
    /// The type of its value.
    pub ty: Type,
}

/// Kinds of expressions.
#[derive(Clone, Debug)]
pub enum Kind {
    /// A value, and how it is written if that isn't the usual way.
    Lit(Value, Option<Rc<str>>),
    /// `none`.
    None,
    /// A local name.
    Var(Id),
    /// A constant of the module.
    Const(Id),
    /// A member of the component or service around it: a state, a property or a computed value.
    Member(Id),
    /// A context or service that is consumed, by its position in [`Program::parts`].
    Consumed(usize),
    /// A cell of a service that is consumed.
    Shared(usize, Id),
    /// A conversion that isn't written.
    Convert(Box<Expr>),
    /// A call of a function of the module or, on `Member`, of the component.
    Call {
        /// Position in [`Program::funcs`].
        func: usize,
        /// The type arguments.
        types: Vec<Type>,
        /// Whether they are written.
        written: bool,
        /// The arguments in the order in which they are written.
        args: Vec<Arg>,
    },
    /// A call of a function of a value, or on a service.
    Method {
        /// The value before the dot. For a mutating function a place.
        on: Box<Expr>,
        /// Position in [`Program::funcs`].
        func: usize,
        /// The arguments.
        args: Vec<Arg>,
    },
    /// A call of a function of a type parameter's or type's trait or `static` function, `T.zero()`.
    TypeCall {
        /// The type before the dot.
        of: Type,
        /// Position in [`Program::funcs`], or that of the trait's function.
        func: usize,
        /// The arguments.
        args: Vec<Arg>,
    },
    /// A function or computed value of the library, on a value.
    Library {
        /// The value before the dot.
        on: Box<Expr>,
        /// Its name.
        name: &'static str,
        /// The arguments, or nothing for a computed value.
        args: Option<Vec<LibArg>>,
    },
    /// A function of the library that belongs to a type, or to none.
    LibraryStatic {
        /// The type, if there is one.
        of: Option<Type>,
        /// Its name.
        name: &'static str,
        /// The arguments.
        args: Vec<LibArg>,
    },
    /// A field of a struct.
    Field(Box<Expr>, usize),
    /// A computed value of a struct or enum: the position in [`Program::funcs`].
    Computed(Box<Expr>, usize),
    /// A part of a tuple.
    Part(Box<Expr>, usize),
    /// An item of a list, or an entry of a map. With a range, whose type is [`Type::Void`] there, a part of a list.
    Index(Box<Expr>, Box<Expr>),
    /// `&a.b`: the argument for a parameter that is lent.
    Lend(Box<Place>),
    /// `a?.b.c`: the value, a name for what is in it, and what follows, which starts with this
    /// name.
    Chain(Box<Expr>, Id, Box<Expr>),
    /// Two values and a sign.
    Binary(Op, Box<Expr>, Box<Expr>),
    /// `-a`.
    Negate(Box<Expr>),
    /// `!a`.
    Not(Box<Expr>),
    /// `a && b`.
    Both(Box<Expr>, Box<Expr>),
    /// `a || b`.
    Either(Box<Expr>, Box<Expr>),
    /// `a ?? b`.
    Default(Box<Expr>, Box<Expr>),
    /// `a in b`.
    In(Box<Expr>, Box<Expr>),
    /// `a in b..c`, with the last one or not.
    Within(Box<Expr>, Box<Expr>, Box<Expr>, bool),
    /// `a is p`.
    Is(Box<Expr>, Box<Pat>),
    /// `a..b`, or `a..<b`.
    Range(Box<Expr>, Box<Expr>, bool),
    /// `forall` or `exists`.
    Quantifier {
        /// Whether it is `forall`.
        all: bool,
        /// The names.
        names: Vec<Id>,
        /// The items.
        over: Box<Expr>,
        /// Which of them count.
        only: Option<Box<Expr>>,
        /// What holds.
        body: Box<Expr>,
    },
    /// `if`.
    If(Box<If>),
    /// `match`.
    Match(Box<Match>),
    /// A list or set, as its type says.
    List(Vec<Expr>),
    /// A map.
    Map(Vec<(Expr, Expr)>),
    /// A tuple.
    Tuple(Vec<Expr>),
    /// A new struct.
    New(Vec<Arg>),
    /// `a.with(b: c)`.
    With(Box<Expr>, Vec<(usize, Expr)>),
    /// A case of an enum, and whether only `.case` is written.
    Case {
        /// Which case.
        case: usize,
        /// Its payload.
        args: Vec<Arg>,
        /// Whether the name of the enum is left out.
        implied: bool,
    },
    /// `x => e`.
    Lambda(Rc<Lambda>),
    /// The call of a function value.
    Apply(Box<Expr>, Vec<Expr>),
    /// A string with values in it.
    Interpolation(Vec<Piece>),
    /// `e?`.
    Try(Box<Expr>),
    /// A function of the module as a value.
    FuncValue(usize),
    /// `T.from(e)` for a refinement type.
    Refine(usize, Box<Expr>),
    /// An event of the component is sent.
    Emit(Id, Vec<Expr>),
    /// `await e`, for one of the calls that wait.
    Await(Box<Expr>),
    /// `spawn e`, or just `e` if the type is `void`.
    Spawn(Box<Expr>),
    /// `clock.sleep(e)`.
    Sleep(Box<Expr>),
    /// `in_background(e)`, for a lambda. The type is that of its value.
    Background(Box<Expr>),
    /// Any text. Nothing is known about its value.
    Raw(Rc<str>),
}

/// An argument of a function of the library, with its name if that is written.
#[derive(Clone, Debug)]
pub struct LibArg {
    /// The name, if it is written.
    pub label: Option<&'static str>,
    /// The value.
    pub value: Expr,
}

/// A condition of `if` or `while`.
#[derive(Clone, Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "there are few, and they are never moved around"
)]
pub enum Cond {
    /// A `bool`.
    Test(Expr),
    /// `let p = e`.
    Let(Pat, Expr),
}

/// `if` with its blocks.
#[derive(Clone, Debug)]
pub struct If {
    /// The conditions.
    pub conds: Vec<Cond>,
    /// If all hold.
    pub then: Block,
    /// Otherwise.
    pub other: Option<Block>,
}

/// `match` with its arms.
#[derive(Clone, Debug)]
pub struct Match {
    /// What is looked at.
    pub on: Expr,
    /// The arms.
    pub arms: Vec<Arm>,
}

/// An arm of a `match`.
#[derive(Clone, Debug)]
pub struct Arm {
    /// The pattern.
    pub pat: Pat,
    /// The guard.
    pub guard: Option<Expr>,
    /// What it does. A single expression is written after `=>`.
    pub body: Block,
}

/// A pattern.
#[derive(Clone, Debug)]
pub enum Pat {
    /// `_`.
    Any,
    /// A name.
    Name(Id),
    /// A literal.
    Lit(Expr),
    /// `a..b` or `a..<b`.
    Range(Expr, Expr, bool),
    /// `none`.
    None,
    /// A case of an enum: the type, the case, and the patterns of the payload if there are `( )`.
    Case(usize, usize, Option<Vec<Pat>>),
    /// A tuple.
    Tuple(Vec<Pat>),
    /// `p | q`.
    Or(Vec<Pat>),
}

/// A lambda.
#[derive(Clone, Debug)]
pub struct Lambda {
    /// The parameters: a name or `_`, and the type if it is written.
    pub params: Vec<(Option<Id>, Option<Type>)>,
    /// A block, or one expression.
    pub body: Body,
}

/// The body of a function or lambda.
#[derive(Clone, Debug)]
pub enum Body {
    /// `= e`, or `=> e`.
    Expr(Expr),
    /// `{ … }`.
    Block(Block),
}

/// Statements in `{ }`.
pub type Block = Vec<Stmt>;

/// A place that can be assigned to.
#[derive(Clone, Debug)]
pub struct Place {
    /// The variable: a local one, or a state.
    pub root: Root,
    /// The way from it to the part.
    pub path: Vec<Step>,
    /// The type of what is there.
    pub ty: Type,
}

/// Where a place starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Root {
    /// A local variable.
    Local(Id),
    /// A state of the component or service.
    State(Id),
    /// `self` of a mutating function.
    This,
}

/// A step from a value to a part of it.
#[derive(Clone, Debug)]
pub enum Step {
    /// A field.
    Field(usize, usize),
    /// A part of a tuple.
    Part(usize),
    /// An item of a list, or an entry of a map. With a range, whose type is [`Type::Void`] there, a part of a list.
    Index(Expr),
}

/// A statement.
#[derive(Clone, Debug)]
pub enum Stmt {
    /// `let` or `var`.
    Let {
        /// Whether it is `var`.
        mutable: bool,
        /// The names.
        pat: Pat,
        /// The type, if it is written.
        ty: Option<Type>,
        /// The value.
        value: Expr,
        /// The block after `else`.
        other: Option<Block>,
    },
    /// `t = e`, or `t += e`.
    Assign(Place, Option<Op>, Expr),
    /// A call of a mutating function of the library.
    Mutate {
        /// The variable or part that changes.
        on: Place,
        /// The function.
        name: &'static str,
        /// The arguments.
        args: Vec<LibArg>,
        /// Where its result goes, if it is used.
        into: Option<(Id, Type)>,
    },
    /// A call of a mutating function of a type of the program.
    MutateOwn {
        /// The variable or part that changes.
        on: Place,
        /// Position in [`Program::funcs`].
        func: usize,
        /// The arguments.
        args: Vec<Arg>,
        /// Where its result goes, if it is used.
        into: Option<(Id, Type)>,
    },
    /// An expression.
    Expr(Expr),
    /// `print(e)`.
    Print(Expr),
    /// `while`.
    While(Vec<Cond>, Block),
    /// `for`.
    For(Pat, Expr, Block),
    /// `return`.
    Return(Option<Expr>),
    /// `break`.
    Break,
    /// `continue`.
    Continue,
    /// `defer`.
    Defer(Block),
    /// Any text.
    Raw(Rc<str>),
}

/// A field, or a part of a payload.
#[derive(Clone, Debug)]
pub struct Field {
    /// Its name. A part of a payload can be without one.
    pub name: Option<Id>,
    /// Its type.
    pub ty: Type,
    /// Its default.
    pub default: Option<Expr>,
    /// Whether it is a parameter with `mutating`.
    pub lent: bool,
}

/// What a declared type is.
#[derive(Clone, Debug)]
pub enum Shape {
    /// `struct`.
    Struct(Vec<Field>),
    /// `enum`, with the names of the cases and their payloads.
    Enum(Vec<(Id, Vec<Field>)>),
    /// `type T = B where c`. In the condition, `self` is [`Kind::Var`] of the name.
    Refined(Type, Id, Expr),
}

impl Shape {
    /// The item and the count of a list with a fixed count, which is written as `T[4]`.
    pub fn fixed_list(&self) -> Option<(&Type, usize)> {
        let Self::Refined(Type::List(item), _, cond) = self else {
            return None;
        };
        let Kind::Binary(Op::Eq, _, count) = &cond.kind else {
            return None;
        };
        match &count.kind {
            Kind::Lit(Value::Int(_, count), _) => Some((&**item, usize::try_from(*count).ok()?)),
            _ => None,
        }
    }
}

/// A type that the program or the library declares.
#[derive(Clone, Debug)]
pub struct TypeDef {
    /// Its name.
    pub name: Id,
    /// Its type parameters.
    pub params: Vec<Id>,
    /// What it is.
    pub shape: Shape,
    /// Whether the library declares it.
    pub is_library: bool,
    /// The functions and computed values in it: positions in [`Program::funcs`].
    pub members: Vec<usize>,
}

/// What a function belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The module.
    Module,
    /// A type, by its position in [`Program::types`].
    Type(usize),
    /// A trait, by its position in [`Program::traits`].
    Trait(usize),
    /// An implementation of a trait, by its position in [`Program::impls`].
    Impl(usize),
    /// A component or service, by its position in [`Program::parts`].
    Part(usize),
}

/// How a function is called and what it may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// An ordinary function.
    Plain,
    /// `static`.
    Static,
    /// `mutating`.
    Mutating,
    /// `computed` in a type or component.
    Computed,
    /// `async`.
    Async,
    /// `const` in a trait or an `extend` with it. It has no parameters, and its body is its value.
    Const,
}

/// A function.
#[derive(Clone, Debug)]
pub struct Func {
    /// Its name.
    pub name: Id,
    /// Where it stands.
    pub owner: Owner,
    /// What it is.
    pub mode: Mode,
    /// Type parameters, each with a bound or without.
    pub generics: Vec<(Id, Option<Bound>)>,
    /// Its parameters.
    pub params: Vec<Field>,
    /// Its result.
    pub result: Type,
    /// The services after `needs`, if that is written.
    pub needs: Option<Vec<Id>>,
    /// The name that stands for `self` in the body.
    pub this: Id,
    /// The body. A trait has functions without one.
    pub body: Option<Body>,
}

/// What a type parameter must have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    /// `Equatable`.
    Equatable,
    /// `Hashable`.
    Hashable,
    /// `Comparable`.
    Comparable,
    /// `Describable`.
    Describable,
    /// One of the program.
    Trait(usize),
}

/// A bound with what it says about the types of its trait: `Source<Item = int>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// The trait.
    pub of: Bound,
    /// Types of the trait by their names, and what they must be or have.
    pub types: Vec<(Id, Known)>,
}

/// What a bound says about a type of its trait.
#[derive(Clone, Debug, PartialEq)]
pub enum Known {
    /// `Item = T`.
    Is(Type),
    /// `Item: B`.
    Has(Vec<Ask>),
}

impl Ask {
    /// A bound that says no more than its name.
    pub fn plain(of: Bound) -> Self {
        Self {
            of,
            types: Vec::new(),
        }
    }
}

/// A trait of the program.
#[derive(Clone, Debug)]
pub struct Trait {
    /// Its name.
    pub name: Id,
    /// The traits that a type needs to have this one.
    pub above: Vec<Ask>,
    /// The types that belong to it, with their bounds. Each name belongs to one trait only.
    pub types: Vec<(Id, Vec<Ask>)>,
    /// What some of these are in an `extend` that doesn't say it.
    pub defaults: Vec<(Id, Type)>,
    /// Its functions and constants: positions in [`Program::funcs`].
    pub funcs: Vec<usize>,
}

/// `extend T: A { … }`.
#[derive(Clone, Debug)]
pub struct Impl {
    /// The trait: one of the program, `Comparable` or `Describable`.
    pub of: Bound,
    /// The type.
    pub ty: Type,
    /// The type parameters in it. Their bounds are in [`Program::asks`].
    pub params: Vec<Id>,
    /// What it gives for the types of the trait, also if that is the default.
    pub types: Vec<(Id, Type)>,
    /// Its functions and constants: positions in [`Program::funcs`].
    pub funcs: Vec<usize>,
}

/// A thing at the top level of a module.
#[derive(Clone, Debug)]
pub enum Item {
    /// A type.
    Type(usize),
    /// A function.
    Func(usize),
    /// A constant.
    Const(Id, Option<Type>, Expr),
    /// A trait.
    Trait(usize),
    /// An implementation of a trait.
    Impl(usize),
    /// A component, service or context.
    Part(usize),
    /// Any text.
    Raw(Rc<str>),
}

/// A program: one module, and what it declares.
#[derive(Clone, Debug, Default)]
pub struct Program {
    /// The text of every name.
    pub names: Vec<Rc<str>>,
    /// How many of the first names belong to the library, so that they can't be changed.
    pub fixed: Id,
    /// All types.
    pub types: Vec<TypeDef>,
    /// All functions.
    pub funcs: Vec<Func>,
    /// All traits.
    pub traits: Vec<Trait>,
    /// All implementations of traits.
    pub impls: Vec<Impl>,
    /// The bounds of the type parameters that have more than one trait, or one with something to say about its types, or belong
    /// to a type.
    pub asks: Vec<(Id, Vec<Ask>)>,
    /// All components and services.
    pub parts: Vec<crate::ui::Part>,
    /// The module, in the order in which it is written.
    pub items: Vec<Item>,
}

impl Program {
    /// The text of a name.
    pub fn name(&self, id: Id) -> &str {
        &self.names[id as usize]
    }

    /// A new name with this text.
    pub fn add_name(&mut self, text: &str) -> Id {
        self.names.push(text.into());
        (self.names.len() - 1) as Id
    }

    /// The value of the constant with this name.
    pub fn constant(&self, id: Id) -> Option<&Expr> {
        self.items.iter().find_map(|item| match item {
            Item::Const(name, _, value) if *name == id => Some(value),
            _ => None,
        })
    }
}

impl Expr {
    /// An expression.
    pub fn new(kind: Kind, ty: Type) -> Self {
        Self { kind, ty }
    }

    /// A value of a type that can be written as a literal.
    pub fn lit(value: Value, ty: Type) -> Self {
        Self::new(Kind::Lit(value, None), ty)
    }

    /// An `int`.
    pub fn int(value: i64) -> Self {
        Self::lit(Value::Int(IntKind::Int, value.into()), INT)
    }

    /// A text.
    pub fn text(value: &str) -> Self {
        Self::lit(Value::Str(value.into()), Type::Str)
    }

    /// A local name.
    pub fn var(id: Id, ty: Type) -> Self {
        Self::new(Kind::Var(id), ty)
    }

    /// Two values and a sign, with the type of the left one.
    pub fn binary(op: Op, a: Self, b: Self) -> Self {
        let ty = if matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge) {
            Type::Bool
        } else {
            a.ty.clone()
        };
        Self::new(Kind::Binary(op, Box::new(a), Box::new(b)), ty)
    }

    /// The value where a type is expected that it converts to.
    pub fn converted(self, ty: Type) -> Self {
        if self.ty == ty {
            self
        } else {
            Self::new(Kind::Convert(Box::new(self)), ty)
        }
    }
}
