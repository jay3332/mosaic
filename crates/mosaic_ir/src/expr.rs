//! Expressions and statements.
//!
//! # Order
//!
//! The parts of an expression are evaluated from left to right, each exactly once, before what the expression itself does. When something
//! stops the program or leaves early, nothing after it happens. These need more words:
//!
//! - `place = e`: the positions and keys in the path, then `e`; then the path is followed, which is where a position out of range stops
//!   the program, and the value is written.
//! - `place += e`: the positions and keys, then the place is read, then `e`, then the operation, then the write.
//! - [`ExprKind::CallMut`]: the positions and keys, then the arguments; then the place is read, the function runs, and what it leaves in its
//!   first parameter is written to the place. The function never sees the place itself.
//! - [`ExprKind::Match`]: the value once, then patterns and guards from the first arm on, up to the first that holds.
//! - `for`: the value, or start and end, once. Changing a list while going through it doesn't change what is gone through.
//! - [`StmtKind::Defer`]: when the block is left in any way but by stopping the program, after its value, the last one first.
//! - `computed` and `let` cells run their code when they are read and something it depends on has changed, so that is when such code can
//!   stop the program.
//!
//! Passes and backends may leave out, repeat or move code only where none of this can be noticed.
//!
//! # Locals
//!
//! Every local is introduced in exactly one place: as a parameter, or by one `let`, pattern or loop. It has a value from there to the end of
//! the block, and in what an `is` guards. Only locals with [`crate::Local::mutable`] are changed later. Codes inside of
//! [`ExprKind::MakeView`] use the locals of the function around them.

use std::sync::Arc;

use mosaic_base::{BitSet, Span, Symbol, index::IndexVec};

use crate::{
    BlockId, CellId, CompId, FuncId, GlobalId, Local, LocalId, RefinedId, ServiceId, TokenId,
    TraitId, TyId,
};

/// An expression with its own locals, evaluated in a component instance or on its own.
#[derive(Clone, Debug)]
pub struct Code {
    /// Locals used inside.
    pub locals: IndexVec<LocalId, Local>,
    /// The expression.
    pub expr: Expr,
    /// Cells of the component it reads, directly or through functions and computed cells.
    pub deps: BitSet,
    /// Its text names the size of the instance, directly or through computed values, defaults and functions. Views, watches and
    /// `async computed` with such a code wait until the size is known. Set by [`crate::mono`], and [`crate::opt`] leaves it as it is,
    /// also when nothing is left that reads the size. Code inside of an expression, as in [`ExprKind::MakeView`], has it for itself, and then the
    /// code around it has it too. See [`crate::text`].
    pub needs_size: bool,
}

/// An expression.
#[derive(Clone, Debug)]
pub struct Expr {
    /// What it is.
    pub kind: ExprKind,
    /// Its type.
    pub ty: TyId,
    /// Where it was written.
    pub span: Span,
}

/// A constant.
#[derive(Clone, PartialEq, Debug)]
pub enum Const {
    /// `bool`
    Bool(bool),
    /// Any integer type, and [`crate::Dim::Bytes`]. Of the type `Theme`, the number of a theme of the program: its name in the source.
    Int(i128),
    /// `float`, `float32` and the other dimensions.
    Float(f64),
    /// `char`
    Char(char),
    /// `string`
    Str(Symbol),
    /// `Color` as `0xRRGGBBAA`
    Color(u32),
    /// `void`
    Void,
    /// A `List<uint8>` that comes from a file, such as `asset.bytes("a.pdf")`. It means the same as [`ExprKind::List`] with a number for each byte,
    /// which would be some hundred times larger. Not in patterns.
    Bytes(Arc<[u8]>),
}

/// The kinds of [`Expr`].
#[derive(Clone, Debug)]
pub enum ExprKind {
    /// A constant of a primitive type.
    Const(Const),
    /// A local variable.
    Local(LocalId),
    /// A cell of the instance this code runs in.
    Cell(CellId),
    /// A module constant.
    Global(GlobalId),
    /// The current theme's value of a token.
    Token(TokenId),

    /// `!`, `-`
    Unary(UnaryOp, Box<Expr>),
    /// Arithmetic, comparison and bit operations. Both sides are evaluated, left first.
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    /// `&&`
    And(Box<Expr>, Box<Expr>),
    /// `||`
    Or(Box<Expr>, Box<Expr>),
    /// A conversion that can't fail.
    Convert(Conversion, Box<Expr>),

    /// Every field, in declaration order.
    Struct(Vec<Expr>),
    /// `a.field`, also tuple parts. For a value of type [`crate::Ty::Service`], the number is that of a cell of the implementation.
    Field(Box<Expr>, u32),
    /// `(a, b)`
    Tuple(Vec<Expr>),
    /// An enum case by number, with every payload part.
    Variant(u32, Vec<Expr>),
    /// `none`
    None,
    /// An optional holding a value.
    Some(Box<Expr>),
    /// `[a, b]`; also `Set` when the type is one. In a set, equal items count once, at the place of the first.
    List(Vec<Expr>),
    /// `[k: v]`, evaluated and added in order. Of equal keys, the place of the first and the value of the last count.
    Map(Vec<(Expr, Expr)>),
    /// A string built from parts, each a `string`.
    Concat(Vec<Expr>),

    /// A call with every argument. Type arguments are empty after `mono`.
    ///
    /// For a function of a service implementation called on a value of it, as in `clock.advance(1s)` with a `TestClock`, that value
    /// (of type [`crate::Ty::Service`]) is one more argument, in front of the others. The function runs in that instance.
    Call(FuncId, Vec<TyId>, Vec<Expr>),
    /// Calls a function whose first parameter is changed in place ([`crate::Func::inout_self`]): a `mutating func`.
    /// The positions in the path are evaluated once, before the arguments; the value is read after them.
    ///
    /// Before `mono`, this can be a function that a trait declares. Then it stands for that of the implementation for the type of
    /// the place, and the trait's type arguments come before the function's own, as in [`ExprKind::CallTrait`].
    CallMut(FuncId, Vec<TyId>, Box<Place>, Vec<Expr>),
    /// Calls a function value.
    CallValue(Box<Expr>, Vec<Expr>),
    /// Calls a trait function for the type given; replaced by `Call` in `mono`.
    CallTrait {
        /// The trait.
        of: TraitId,
        /// The trait's type arguments.
        args: Vec<TyId>,
        /// Which function.
        method: u32,
        /// The type whose implementation is used.
        self_ty: TyId,
        /// Type arguments of the function itself.
        type_args: Vec<TyId>,
        /// Arguments, starting with `self`.
        values: Vec<Expr>,
    },
    /// Calls the service implementation in scope.
    CallService(ServiceId, u32, Vec<Expr>),
    /// Reads a cell of the service implementation in scope. In views, consumed cells are [`ExprKind::Cell`]s instead.
    ServiceCell(ServiceId, u32),
    /// Tells the parent. Does nothing when an optional event has no handler.
    Emit(u32, Vec<Expr>),
    /// `tracks.reload()` on an `async computed` cell.
    Reload(CellId),
    /// A function value. The captures are evaluated now. If the function has type parameters, they are the first ones of
    /// the code around it.
    Closure(FuncId, Vec<Expr>),
    /// `in_background(() => …)`: a task that ends with what the function gives. It has no parameters, and its captures are evaluated now, as in
    /// [`ExprKind::Closure`]. The function runs later, in no instance and outside of all turns, and may run on another core. Its value, or
    /// the reason why it stops, arrives in a later turn, also if it is there at once.
    ///
    /// After `mono` it reads no cell, service or token, not even in what it calls: all of that is captured (see [`crate::background`]).
    Background(FuncId, Vec<Expr>),
    /// The value of a cell that is computed, if it is known without working anything out: an optional. `none` is always right too, and
    /// only slower. There after `mono`, among what an [`ExprKind::Background`] captures.
    Known(CellId),

    /// `{ … }` with an optional value at the end.
    Block(Vec<Stmt>, Option<Box<Expr>>),
    /// `if c { a } else { b }`; without `else`, the type is `void`.
    If(Box<Expr>, Box<Expr>, Option<Box<Expr>>),
    /// Tries arms in order. The checker has shown that one always matches.
    Match(Box<Expr>, Vec<Arm>),
    /// Tests a pattern. Names bound by it are set when it matches; used by `is` and `if let`.
    Is(Box<Expr>, Box<Pattern>),
    /// `e?`: gives the value inside, or returns early. `wrap` is the case of the function's error type that holds this error.
    Try {
        /// An optional or `Result`.
        value: Box<Expr>,
        /// Case that wraps the error, if its type differs.
        wrap: Option<u32>,
    },
    /// Waits for a task. A tuple of tasks runs them all and gives a tuple.
    Await(Box<Expr>),
    /// Starts a call as a task owned by the current instance.
    Spawn(Box<Expr>),
    /// `panic(message)`, or anything else that always stops.
    Panic(Box<Expr>),
    /// Checks a value against a refinement type: gives an optional, which is `none` where the condition isn't true or would stop the
    /// program. See [`crate::stops`].
    CheckRefined(RefinedId, Box<Expr>),
    /// A view block of the current component as a value. With parameters it is a function value returning `View`.
    ViewBlock(BlockId),
    /// Makes an instance of a component as a view, outside of any block (used by functions that return `View`).
    MakeView(Box<crate::CompUse>),
    /// Makes an instance of a service implementation, as in `FakePayments(limit: 3)`.
    MakeService(CompId, Vec<(CellId, Expr)>),
    /// A value of any type as JSON, or JSON as a value; implemented structurally.
    Json(JsonOp, Box<Expr>),

    /// `render C(…) with { … } at (w, h)`, in tests.
    Render(Box<Render>),
    /// `forall`/`exists`, in specs.
    Quantifier(Box<Quantifier>),
    /// An attribute of a view, state or transition, in specs.
    SpecAttr(Box<Expr>, Symbol),
    /// A function of a view, state or transition, in specs: `overlaps`, `reaches`, `handles`, …
    SpecCall(Box<Expr>, Symbol, Vec<Expr>),
    /// `self` in a spec: the component's root view.
    SpecSelf,
    /// Tests the pattern against a state in a spec: `s is paid`. The cell says which state cell is meant.
    SpecStateIs(Box<Expr>, CellId, Box<Pattern>),

    /// Already reported.
    Error,
}

/// Structural JSON operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonOp {
    /// Value to `string`.
    Encode,
    /// `string` to `Result<T, JsonError>`.
    Decode,
}

/// `!`, `-`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnaryOp {
    /// `bool`, or bits of an integer.
    Not,
    /// Integers stop on overflow.
    Neg,
}

/// Two-sided operators. Both sides have the same type, except: shifts take an `int` on the right; `Mul` and `Div` may have a
/// dimension on the left and `float` on the right (never the other way around); `Div` of equal dimensions gives `float`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    /// Structural equality, on every equatable type.
    Eq,
    /// Not equal.
    Ne,
    /// Ordered types.
    Lt,
    /// At most.
    Le,
    /// Greater.
    Gt,
    /// At least.
    Ge,
    /// Integers stop on overflow.
    Add,
    /// Integers stop on overflow.
    Sub,
    /// Integers stop on overflow.
    Mul,
    /// Integers truncate, and stop on zero and on overflow.
    Div,
    /// Sign of the left side; integers stop on zero.
    Rem,
    /// Integers.
    BitAnd,
    /// Integers.
    BitOr,
    /// Integers.
    BitXor,
    /// Integers. Stops when the amount is negative or not less than the width. Bits shifted out are lost.
    Shl,
    /// Integers; arithmetic for signed ones.
    Shr,
}

/// Conversions that can't fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Conversion {
    /// Between integer types, wider or known to fit.
    IntToInt,
    /// Integer to `float` or `float32`.
    IntToFloat,
    /// Between `float32` and `float`.
    FloatToFloat,
    /// A dimension stored as `f64` to `float`, or back. Same bits. Also the result of `render` to the `TestView` of the
    /// library, for the events of the component.
    Retag,
    /// `never` to anything.
    FromNever,
    /// A refinement type to its base, or a base to the refinement when it has been proved. Same bits.
    Refine,
    /// A primitive to `string`, as in interpolation. A `float32` is written like the `float` of the same value.
    ToString,
    /// `string` to `View`.
    TextView,
    /// `T` to `T?`, when written implicitly.
    Wrap,
}

/// A statement.
#[derive(Clone, Debug)]
pub struct Stmt {
    /// What it does.
    pub kind: StmtKind,
    /// Where it is.
    pub span: Span,
}

/// The kinds of [`Stmt`].
#[derive(Clone, Debug)]
pub enum StmtKind {
    /// Sets a new local.
    Let(LocalId, Expr),
    /// Binds the names in a pattern; runs the block, which leaves, when it doesn't match.
    LetPattern(Pattern, Expr, Option<Expr>),
    /// Replaces the value in a place.
    Assign(Place, Expr),
    /// `x += e`: reads the place, computes, writes it, evaluating the path once.
    AssignOp(BinaryOp, Place, Expr),
    /// Evaluates and drops the result.
    Expr(Expr),
    /// Leaves the function.
    Return(Option<Expr>),
    /// Leaves the innermost loop.
    Break,
    /// Starts the innermost loop's next round.
    Continue,
    /// `while c { … }`
    While(Expr, Expr),
    /// `for x in xs { … }`. The iterated value is a list, set, map (pairs), string (chars) or a range.
    For {
        /// Bound to each item; always matches.
        pattern: Pattern,
        /// What to go through.
        iter: Iter,
        /// What to do.
        body: Expr,
    },
    /// Runs when the enclosing block ends.
    Defer(Expr),
    /// `expect e` in tests. When `e` is a comparison, both sides are shown on failure.
    Expect(Expr),
}

/// What a `for` goes through.
#[derive(Clone, Debug)]
pub enum Iter {
    /// A list, set, map or string.
    Value(Expr),
    /// Integers from the first to the last.
    Range {
        /// First.
        start: Expr,
        /// Last, or one past it.
        end: Expr,
        /// `..<`
        exclusive: bool,
    },
}

/// Something that can be assigned.
#[derive(Clone, Debug)]
pub struct Place {
    /// Where the path starts.
    pub root: PlaceRoot,
    /// Steps from the root.
    pub path: Vec<PlaceStep>,
    /// Type of the place.
    pub ty: TyId,
}

/// Where a [`Place`] starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlaceRoot {
    /// A `var`.
    Local(LocalId),
    /// A `state` cell.
    Cell(CellId),
}

/// One step of a [`Place`].
#[derive(Clone, Debug)]
pub enum PlaceStep {
    /// A struct field or tuple part.
    Field(u32),
    /// A list item; stops when out of range.
    Index(Expr),
    /// A map entry; assigning inserts.
    Key(Expr),
}

/// `case p if g { … }`
#[derive(Clone, Debug)]
pub struct Arm {
    /// What it matches.
    pub pattern: Pattern,
    /// Extra condition.
    pub guard: Option<Expr>,
    /// Its value.
    pub body: Expr,
}

/// A pattern, with every name resolved.
///
/// For a value of a refinement type, constants, ranges, cases and tuples are those of its base.
#[derive(Clone, Debug)]
pub enum Pattern {
    /// Matches everything.
    Any,
    /// Matches everything and names it.
    Bind(PatternVar),
    /// A constant.
    Const(Const),
    /// Numbers or chars from the first to the last.
    Range(Const, Const, bool),
    /// An enum case, with a pattern for every payload part.
    Variant(u32, Vec<Pattern>),
    /// `none`
    None,
    /// An optional holding a value that matches.
    Some(Box<Pattern>),
    /// A tuple.
    Tuple(Vec<Pattern>),
    /// Any of these. All bind the same names.
    Or(Vec<Pattern>),
}

/// Where a pattern puts what it binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternVar {
    /// In a function or expression.
    Local(LocalId),
    /// In a view `match`, `if let` or `for`.
    Cell(CellId),
}

/// `render C(…) with { … } at (w, h)`
#[derive(Clone, Debug)]
pub struct Render {
    /// The component.
    pub comp: CompId,
    /// Property values.
    pub props: Vec<(CellId, Expr)>,
    /// Replaced services.
    pub services: Vec<(ServiceId, Expr)>,
    /// Replaced contexts.
    pub contexts: Vec<(crate::ContextId, Expr)>,
    /// Window size.
    pub size: Option<(Expr, Expr)>,
}

/// `forall a, b in e where c { e }`
#[derive(Clone, Debug)]
pub struct Quantifier {
    /// `exists`
    pub exists: bool,
    /// Bound names, all of the domain's item type.
    pub names: Vec<LocalId>,
    /// A list of things.
    pub domain: Expr,
    /// `where`
    pub filter: Option<Expr>,
    /// What must hold.
    pub body: Expr,
}

/// A service made for a scope.
#[derive(Clone, Debug)]
pub struct Provided {
    /// The implementation.
    pub comp: CompId,
    /// Property values.
    pub props: Vec<(CellId, Code)>,
}

impl Expr {
    /// Makes an expression.
    pub const fn new(kind: ExprKind, ty: TyId, span: Span) -> Self {
        Self { kind, ty, span }
    }
}

impl Code {
    /// An expression without locals or dependencies.
    pub fn constant(expr: Expr) -> Self {
        Self {
            locals: IndexVec::new(),
            expr,
            deps: BitSet::new(),
            needs_size: false,
        }
    }
}
