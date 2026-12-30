//! The syntax tree.
//!
//! The tree keeps everything the checker, formatter and editors need except whitespace and comments, which
//! stay in the token list ([`crate::token::Token`]) and are found by position. Every node has a [`Span`].
//! The parser always produces a tree: broken parts become [`ExprKind::Error`] or are left out, and a
//! diagnostic says why.
//!
//! One [`Block`] type is used for code and for views. `Row { … }`, `if c { … }` and lambda bodies all hold a
//! list of [`Stmt`]s; the checker decides from context whether a block is a view block, and rejects what does
//! not belong there.

use mosaic_base::{Span, Symbol};

/// A name with its position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ident {
    /// The text.
    pub name: Symbol,
    /// Where it is.
    pub span: Span,
}

/// A parsed file.
#[derive(Clone, Debug, Default)]
pub struct Module {
    /// Items in order.
    pub items: Vec<Item>,
    /// `//!` lines at the top, without the markers.
    pub docs: Option<String>,
    /// Every annotation in the file, in order.
    pub annotations: Vec<Annotation>,
    /// Whether a type such as `int[4]` is somewhere in it.
    pub has_fixed: bool,
}

impl Module {
    /// Whether the program allows a warning at its place.
    pub fn is_allowed(&self, code: &str, at: Span) -> bool {
        self.annotations.iter().any(|annotation| {
            annotation.is_about(at) && annotation.allowed().is_some_and(|(of, _)| of.name == *code)
        })
    }
}

/// `@allow(layout.overflow, "why")` in front of a declaration, a member, a statement or a view.
#[derive(Clone, Debug)]
pub struct Annotation {
    /// From the `@` to the last bracket.
    pub span: Span,
    /// The name behind the `@`.
    pub name: Ident,
    /// What stands in the brackets.
    pub parts: Vec<AnnotationPart>,
    /// What it is about: what follows, up to each `{` and from each `}`, without what is between these.
    pub covers: Vec<Span>,
}

impl Annotation {
    /// The code and the reason, if there are both and nothing else.
    pub fn allowed(&self) -> Option<(Ident, &str)> {
        match &self.parts[..] {
            [AnnotationPart::Name(code), AnnotationPart::Text(reason)] => {
                let reason = reason.value.trim();
                (!reason.is_empty()).then_some((*code, reason))
            }
            _ => None,
        }
    }

    /// Whether it is about something that begins there.
    pub fn is_about(&self, at: Span) -> bool {
        let mut covers = self.covers.iter();
        covers.any(|part| part.start <= at.start && at.start <= part.end)
    }
}

/// One part of an annotation.
#[derive(Clone, Debug)]
pub enum AnnotationPart {
    /// A name, which can have dots.
    Name(Ident),
    /// A text.
    Text(StrLit),
}

/// A top-level declaration.
#[derive(Clone, Debug)]
pub struct Item {
    /// `export` before it.
    pub exported: bool,
    /// `///` lines before it, without the markers.
    pub docs: Option<String>,
    /// Everything from the first annotation, `export` or the keyword to the end.
    pub span: Span,
    /// What it declares.
    pub kind: ItemKind,
}

/// The kinds of [`Item`].
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)] // A file has few kernels.
pub enum ItemKind {
    /// `import a.b.{C, D as E}`
    Import(Import),
    /// `const name: T = e`
    Const(Const),
    /// `func f(x: T) -> U { … }`
    Func(Func),
    /// `struct S { … }`
    Struct(Struct),
    /// `enum E { … }`
    Enum(Enum),
    /// `type A = T where …`
    Alias(Alias),
    /// `trait T { … }`
    Trait(Trait),
    /// `extend T: Trait { … }`
    Extend(Extend),
    /// `intrinsic type Canvas`, `intrinsic type TestView<E>`: implemented by each target, in the standard library
    /// only.
    IntrinsicType(Ident, Vec<Generic>),
    /// `component C { … }`
    Component(Component),
    /// `template T for C { … }`
    Template(Template),
    /// `theme T: Base { … }`
    Theme(Theme),
    /// `context c: T = e`
    Context(Context),
    /// `service s { … }` or `service S for s { … }`
    Service(Service),
    /// `layout L(…) { … }`
    Layout(Primitive),
    /// `draw D(…) { … }`
    Draw(Primitive),
    /// `gesture G(…) { … }`
    Gesture(Gesture),
    /// `platform P { … }`
    Platform(Platform),
    /// `extern c "lib.h" { … }`
    Extern(Extern),
    /// `kernel k(…) -> T { … }`
    Kernel(Kernel),
    /// `test "name" { … }`
    Test(Test),
    /// `explore C { … }`
    Explore(Explore),
    /// `app A { … }`
    App(App),
}

/// `import cards.track_row.{TrackRow, Track as T}` or `import icons`.
#[derive(Clone, Debug)]
pub struct Import {
    /// `cards`, `track_row`.
    pub path: Vec<Ident>,
    /// `None` binds the module's last segment; otherwise the listed names.
    pub names: Option<Vec<ImportName>>,
}

/// One name in an import list.
#[derive(Clone, Copy, Debug)]
pub struct ImportName {
    /// The name in the other module.
    pub name: Ident,
    /// `as` name.
    pub alias: Option<Ident>,
}

/// A constant, at module level or inside a type.
#[derive(Clone, Debug)]
pub struct Const {
    /// Its name.
    pub name: Ident,
    /// Written type.
    pub ty: Option<Type>,
    /// Its value.
    pub value: Expr,
}

/// A type parameter with its constraints.
#[derive(Clone, Debug)]
pub struct Generic {
    /// `T`
    pub name: Ident,
    /// `Comparable + Describable`
    pub bounds: Vec<Type>,
    /// `Self` in `trait Multiply<By = Self>`. Only traits have it.
    pub default: Option<Type>,
}

/// Whether a function of a type can have this sign as its name, as in `func +(other: Money) -> Money`.
pub fn is_sign(name: &str) -> bool {
    matches!(name, "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "!")
}

/// Parameters, result, effects and body of a function.
#[derive(Clone, Debug)]
pub struct Func {
    /// `///` lines, for functions inside other declarations.
    pub docs: Option<String>,
    /// Has `private` in front: only its module knows it.
    pub is_private: bool,
    /// The whole declaration.
    pub span: Span,
    /// `async func`
    pub is_async: bool,
    /// `static func`
    pub is_static: bool,
    /// `const func`: a call whose arguments are constant is computed when the program is checked.
    pub is_const: bool,
    /// `mutating func`: may assign to `self`, which must be a `var` or `state` at the call.
    pub is_mutating: bool,
    /// `pure func`, in extern blocks.
    pub is_pure: bool,
    /// `intrinsic func`, in the standard library.
    pub is_intrinsic: bool,
    /// Its name, or its sign: see [`is_sign`].
    pub name: Ident,
    /// `<T: Comparable>`
    pub generics: Vec<Generic>,
    /// Parameters in order.
    pub params: Vec<Param>,
    /// Result type; `None` is `void`.
    pub ret: Option<Type>,
    /// What stands behind the result, in extern blocks.
    pub given: Option<Box<Given>>,
    /// `needs { http, clock }`
    pub needs: Vec<Ident>,
    /// Where `needs { … }` is written, also with nothing between the braces: `needs { }` allows effects without a service.
    pub needs_span: Option<Span>,
    /// `None` for signatures.
    pub body: Option<FuncBody>,
}

/// How a function body is written.
#[derive(Clone, Debug)]
pub enum FuncBody {
    /// `= e`
    Expr(Expr),
    /// `{ … }`
    Block(Block),
}

/// A parameter of a function, event, template, layout, …
#[derive(Clone, Debug)]
pub struct Param {
    /// `out x: T`, in extern blocks.
    pub is_out: bool,
    /// `keep x: T`, in extern blocks: C goes on using it after the call.
    pub is_kept: bool,
    /// `mutating x: T`: the function changes what its caller has, who writes `&` in front of it.
    pub is_mutating: bool,
    /// Its name.
    pub name: Ident,
    /// Its type; optional only in lambdas.
    pub ty: Option<Type>,
    /// `= e`
    pub default: Option<Expr>,
    /// What stands behind the type of an `out` parameter, in extern blocks.
    pub given: Option<Box<Given>>,
}

impl Param {
    /// A parameter that is only a name.
    pub const fn named(name: Ident) -> Self {
        Self {
            is_out: false,
            is_kept: false,
            is_mutating: false,
            name,
            ty: None,
            default: None,
            given: None,
        }
    }
}

/// What a program has to know about memory that C gives it: `count: size free: "pack_free"`.
#[derive(Clone, Debug)]
pub struct Given {
    /// How many items there are.
    pub count: Option<Expr>,
    /// The function in C that frees the memory.
    pub free: Option<StrLit>,
    /// All of it.
    pub span: Span,
}

/// `struct S<T> { fields, methods }`
#[derive(Clone, Debug)]
pub struct Struct {
    /// Its name.
    pub name: Ident,
    /// Type parameters.
    pub generics: Vec<Generic>,
    /// Fields in order.
    pub fields: Vec<Field>,
    /// Constants and functions in the braces.
    pub members: Vec<TypeMember>,
}

/// A struct field.
#[derive(Clone, Debug)]
pub struct Field {
    /// `///` lines.
    pub docs: Option<String>,
    /// Has `private` in front.
    pub is_private: bool,
    /// Its name.
    pub name: Ident,
    /// Its type.
    pub ty: Type,
    /// `= e`
    pub default: Option<Expr>,
}

/// Something other than a field or case inside a type or `extend`.
#[derive(Clone, Debug)]
pub enum TypeMember {
    /// `const zero: Point = …`
    Const {
        /// `///` lines.
        docs: Option<String>,
        /// Has `private` in front.
        is_private: bool,
        /// The constant.
        decl: Const,
    },
    /// `computed count: int = e`: read without parentheses.
    Computed {
        /// `///` lines.
        docs: Option<String>,
        /// Has `private` in front.
        is_private: bool,
        /// Has `intrinsic`; then there is no value.
        is_intrinsic: bool,
        /// Its name.
        name: Ident,
        /// Its type, always written.
        ty: Type,
        /// Its value.
        value: Option<Expr>,
    },
    /// `func`, `static func` or `mutating func`
    Func(Func),
    /// `type Item = string`, what a type gives for one of a trait.
    Type {
        /// `///` lines.
        docs: Option<String>,
        /// Its name in the trait.
        name: Ident,
        /// What it is.
        ty: Type,
    },
}

impl TypeMember {
    /// Its name.
    pub fn name(&self) -> Ident {
        match self {
            Self::Const { decl, .. } => decl.name,
            Self::Computed { name, .. } | Self::Type { name, .. } => *name,
            Self::Func(func) => func.name,
        }
    }

    /// Whether it has `private` in front.
    pub fn is_private(&self) -> bool {
        match self {
            Self::Const { is_private, .. } | Self::Computed { is_private, .. } => *is_private,
            Self::Func(func) => func.is_private,
            Self::Type { .. } => false,
        }
    }
}

/// `enum E<T> { cases, methods }`
#[derive(Clone, Debug)]
pub struct Enum {
    /// Its name.
    pub name: Ident,
    /// Type parameters.
    pub generics: Vec<Generic>,
    /// `: uint8`, the type of the numbers of its cases.
    pub number_type: Option<Type>,
    /// `= "int"`, its type in C, for one in an `extern` block.
    pub foreign: Option<StrLit>,
    /// Cases in order.
    pub cases: Vec<Case>,
    /// Constants and functions in the braces.
    pub members: Vec<TypeMember>,
    /// `number` and `from`, which nobody wrote, if all cases have a number. Their places have no letters.
    pub made: Vec<TypeMember>,
}

/// An enum case.
#[derive(Clone, Debug)]
pub struct Case {
    /// `///` lines.
    pub docs: Option<String>,
    /// Its name.
    pub name: Ident,
    /// Payload parts.
    pub payload: Vec<CasePart>,
    /// `= 1`: a whole number, or what didn't parse.
    pub number: Option<Expr>,
    /// `= "SQLITE_OK"`, its name in C, for one in an `extern` block.
    pub foreign: Option<StrLit>,
}

/// A part of the payload of a case.
#[derive(Clone, Debug)]
pub struct CasePart {
    /// Its name, if it has one.
    pub name: Option<Ident>,
    /// Its type.
    pub ty: Type,
    /// Used when a value is made without it.
    pub default: Option<Expr>,
}

/// `type A<T> = B where self > 0`
#[derive(Clone, Debug)]
pub struct Alias {
    /// Its name.
    pub name: Ident,
    /// Type parameters.
    pub generics: Vec<Generic>,
    /// The type it stands for. `None` only for opaque types in extern blocks.
    pub ty: Option<Type>,
    /// The refinement condition, about `self`.
    pub condition: Option<Expr>,
}

/// `trait T { func f() -> U }`
#[derive(Clone, Debug)]
pub struct Trait {
    /// Its name.
    pub name: Ident,
    /// Type parameters.
    pub generics: Vec<Generic>,
    /// `: Named + Counted`, the traits that a type needs before it can have this one.
    pub above: Vec<Type>,
    /// What a type with the trait has.
    pub members: Vec<TraitMember>,
}

impl Trait {
    /// Required functions, and functions with a default body.
    pub fn funcs(&self) -> impl Iterator<Item = &Func> + Clone {
        self.members.iter().filter_map(|member| match member {
            TraitMember::Func(func) => Some(func),
            _ => None,
        })
    }
}

/// Something that belongs to a trait.
#[derive(Clone, Debug)]
pub enum TraitMember {
    /// `type Item: Hashable`
    Type(TraitType),
    /// `const limit: int = 1000`
    Const(TraitConst),
    /// `func next() -> Item?`
    Func(Func),
}

impl TraitMember {
    /// Its name.
    pub fn name(&self) -> Ident {
        match self {
            Self::Type(of) => of.name,
            Self::Const(of) => of.name,
            Self::Func(of) => of.name,
        }
    }
}

/// A type that each type with the trait says.
#[derive(Clone, Debug)]
pub struct TraitType {
    /// `///` lines.
    pub docs: Option<String>,
    /// Its name.
    pub name: Ident,
    /// What it must have.
    pub bounds: Vec<Type>,
    /// What it is for types that say nothing.
    pub default: Option<Type>,
}

/// A constant of which each type with the trait says the value.
#[derive(Clone, Debug)]
pub struct TraitConst {
    /// `///` lines.
    pub docs: Option<String>,
    /// Its name.
    pub name: Ident,
    /// Its type, always written.
    pub ty: Type,
    /// Its value for types that say none.
    pub value: Option<Expr>,
}

/// `extend T: Trait { … }`
#[derive(Clone, Debug)]
pub struct Extend {
    /// `extend<T> List<T> …`
    pub generics: Vec<Generic>,
    /// The type being extended.
    pub ty: Type,
    /// The trait implemented, if any.
    pub implements: Option<Type>,
    /// Constants and functions.
    pub members: Vec<TypeMember>,
}

/// `component C<T> { … }`
#[derive(Clone, Debug)]
pub struct Component {
    /// `intrinsic component`, in the standard library: implemented by each target.
    pub is_intrinsic: bool,
    /// Its name.
    pub name: Ident,
    /// Type parameters.
    pub generics: Vec<Generic>,
    /// Members in order. Views are members too, so source order is kept.
    pub members: Vec<Member>,
}

/// A member of a component or service.
#[derive(Clone, Debug)]
pub struct Member {
    /// `///` lines.
    pub docs: Option<String>,
    /// Has `private` in front, in a service: only its module knows it.
    pub is_private: bool,
    /// The whole member.
    pub span: Span,
    /// What it is.
    pub kind: MemberKind,
}

/// The kinds of [`Member`].
#[derive(Clone, Debug)]
pub enum MemberKind {
    /// `property p: T = e`
    Property(Param),
    /// `event e?(x: T)`
    Event {
        /// Its name.
        name: Ident,
        /// Has a `?`.
        optional: bool,
        /// Parameters.
        params: Vec<Param>,
    },
    /// `state s: T = e`
    State(Const),
    /// `computed c: T = e`, `async computed c = f()`
    Computed {
        /// `async computed`
        is_async: bool,
        /// Name, optional type and expression.
        decl: Const,
    },
    /// `state s: T` and `computed c: T` in a service, which leaves the value to its implementations.
    Open {
        /// `computed`
        is_computed: bool,
        /// Its name.
        name: Ident,
        /// Its type.
        ty: Type,
    },
    /// `consume locale, cart`
    Consume(Vec<Ident>),
    /// `watch e needs { … } { … }` or `watch e needs { … } => s`
    Watch {
        /// The value watched.
        value: Expr,
        /// Services used.
        needs: Vec<Ident>,
        /// What to run.
        body: Block,
    },
    /// `mount needs { … } { … }`
    Mount {
        /// Services used.
        needs: Vec<Ident>,
        /// What to run.
        body: Block,
    },
    /// `semantics(role: …)`
    Semantics(Vec<Arg>),
    /// `page(title: …)`
    Page(Vec<Arg>),
    /// A local function.
    Func(Func),
    /// `spec { … }`
    Spec(Spec),
    /// A view, or a `let`, `if`, `for`, `match` or `provide` holding views.
    View(Stmt),
}

/// `spec { given … assert … budget … }`
#[derive(Clone, Debug)]
pub struct Spec {
    /// The whole block.
    pub span: Span,
    /// Clauses in order.
    pub clauses: Vec<SpecClause>,
}

/// One line of a spec.
#[derive(Clone, Debug)]
pub struct SpecClause {
    /// The whole clause.
    pub span: Span,
    /// What it states.
    pub kind: SpecClauseKind,
}

/// The kinds of [`SpecClause`].
#[derive(Clone, Debug)]
pub enum SpecClauseKind {
    /// `given e`; `given x in r` is the expression `x in r`.
    Given(Expr),
    /// `assert e`
    Assert(Expr),
    /// `budget e on profile`
    Budget(Expr, Option<Expr>),
}

/// `template T(p: X) for C { … }`
#[derive(Clone, Debug)]
pub struct Template {
    /// Its name.
    pub name: Ident,
    /// Parameters.
    pub params: Vec<Param>,
    /// `Button`, or `View` for any.
    pub target: Type,
    /// Its rules.
    pub rules: Vec<Style>,
}

/// One rule in a template or `when` block.
#[derive(Clone, Debug)]
pub struct Style {
    /// The whole rule.
    pub span: Span,
    /// What it does.
    pub kind: StyleKind,
}

/// The kinds of [`Style`].
#[derive(Clone, Debug)]
pub enum StyleKind {
    /// `use Other(args)`
    Use(Use),
    /// `set p = raw e`
    Set {
        /// The property.
        name: Ident,
        /// Has `raw`.
        raw: bool,
        /// The value.
        value: Expr,
    },
    /// `when c { … }`
    When {
        /// The condition.
        cond: Expr,
        /// Rules applied while it holds.
        rules: Vec<Style>,
    },
}

/// `use Primary` or `use Swipe(threshold: 60px, on end => …)`
#[derive(Clone, Debug)]
pub struct Use {
    /// The template or gesture.
    pub name: Path,
    /// Arguments; `None` when there are no parentheses.
    pub args: Option<Vec<Arg>>,
}

/// A dotted name such as `icons.play`.
#[derive(Clone, Debug)]
pub struct Path {
    /// At least one part.
    pub parts: Vec<Ident>,
}

/// `theme T: Base { … }`
#[derive(Clone, Debug)]
pub struct Theme {
    /// Its name.
    pub name: Ident,
    /// The theme it extends.
    pub base: Option<Path>,
    /// Token groups, `use T for C` lines and private functions.
    pub entries: Vec<ThemeEntry>,
}

/// Something in a theme.
#[derive(Clone, Debug)]
pub enum ThemeEntry {
    /// `color { accent = … }`
    Group(Ident, Vec<ThemeEntry>),
    /// `accent = e`
    Token(ThemeToken),
    /// `use StudioButton for Button`
    Use(Use, Type),
    /// `func tone(l: float) -> Color = …`, directly in the theme. Private to it and to themes that extend it.
    Func(Func),
}

/// `accent: Color = e`
#[derive(Clone, Debug)]
pub struct ThemeToken {
    /// `///` lines before it, without the markers.
    pub docs: Option<String>,
    /// Its name.
    pub name: Ident,
    /// Its type, usually written only where the token is first declared.
    pub ty: Option<Type>,
    /// Its value, which may use other tokens and the theme's functions.
    pub value: Expr,
}

/// `context c: T = e` or `context c: T`
#[derive(Clone, Debug)]
pub struct Context {
    /// Its name.
    pub name: Ident,
    /// Its type.
    pub ty: Type,
    /// The value outside any `provide`. Without one, something has to provide it.
    pub default: Option<Expr>,
}

/// `service s { … }` declares one; `service S for s { … }` implements one.
#[derive(Clone, Debug)]
pub struct Service {
    /// Its name.
    pub name: Ident,
    /// The service implemented.
    pub implements: Option<Path>,
    /// Properties, state, computed, consume, functions. What has no body or value is left to implementations.
    pub members: Vec<Member>,
}

/// A `layout` or `draw`.
#[derive(Clone, Debug)]
pub struct Primitive {
    /// Its name.
    pub name: Ident,
    /// Parameters, passed like component properties.
    pub params: Vec<Param>,
    /// `arrange`, `paint` and helpers.
    pub funcs: Vec<Func>,
    /// Specs.
    pub specs: Vec<Spec>,
}

/// `gesture G(…) { … }`
#[derive(Clone, Debug)]
pub struct Gesture {
    /// Its name.
    pub name: Ident,
    /// Parameters.
    pub params: Vec<Param>,
    /// `event`, `state`, `computed`, `consume` and `func` members.
    pub members: Vec<Member>,
    /// `when name { on … }`, the first being where it starts.
    pub phases: Vec<Phase>,
}

/// One state of a gesture.
#[derive(Clone, Debug)]
pub struct Phase {
    /// Its name.
    pub name: Ident,
    /// Handlers active in it.
    pub handlers: Vec<Handler>,
}

/// `if g` behind the parameters of a handler.
#[derive(Clone, Debug)]
pub struct Guard {
    /// From `if` to the end of the condition.
    pub span: Span,
    /// When the handler runs.
    pub cond: Condition,
}

/// `on e(p) => s`, `on e(p) { … }`, or `on e` alone
#[derive(Clone, Debug)]
pub struct Handler {
    /// The whole handler.
    pub span: Span,
    /// The event.
    pub event: Ident,
    /// Parameter names; fewer than the event has is fine. Only those of `drop` have types.
    pub params: Vec<Param>,
    /// `if g`, for a handler that only runs then.
    pub guard: Option<Guard>,
    /// The body; `=> s` is a block holding one statement.
    pub body: Block,
    /// Written with `=>`.
    pub arrow: bool,
    /// Only `on e`: it calls the event `e` of the component around. The body is empty.
    pub passed_on: bool,
}

/// `platform P { … }`
#[derive(Clone, Debug)]
pub struct Platform {
    /// Its name.
    pub name: Ident,
    /// `property` and `event` members.
    pub members: Vec<Member>,
    /// `impl web "name"`
    pub impls: Vec<(Ident, StrLit)>,
}

/// `extern c "h" version "1" link "l" { … }`
#[derive(Clone, Debug)]
pub struct Extern {
    /// `c`, `rust`, `js`, `swift`, `kotlin`, `wasm`.
    pub lang: Ident,
    /// The header, crate or package.
    pub source: StrLit,
    /// `version "…"`, `link "…"`, `sandbox true` and similar, in order.
    pub options: Vec<(Ident, Expr)>,
    /// Types and functions.
    pub items: Vec<ExternItem>,
}

/// Something declared in an extern block.
// Nearly all are functions, so a box would only cost.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum ExternItem {
    /// `enum E = "foreign type" { case a = "FOREIGN_NAME" }`, with its documentation.
    Enum(Option<String>, Enum),
    /// `type T = "foreign name" close: f cancel: g`
    Type {
        /// `///` lines.
        docs: Option<String>,
        /// Its name.
        name: Ident,
        /// Foreign spelling.
        foreign: Option<StrLit>,
        /// The function that frees it.
        close: Option<Ident>,
        /// The function that ends a call with it that nobody waits for any more.
        cancel: Option<Ident>,
    },
    /// `struct S { … }`, passed by value.
    Struct(Option<String>, Struct),
    /// `const N: int`
    Const(Option<String>, Ident, Type),
    /// A function; the string is the foreign spelling after `=`.
    Func(Func, Option<StrLit>),
}

/// A plain string literal without interpolation.
#[derive(Clone, Debug)]
pub struct StrLit {
    /// Its value.
    pub value: String,
    /// Where it is.
    pub span: Span,
}

/// `kernel k(…) -> T { … }`
#[derive(Clone, Debug)]
pub struct Kernel {
    /// Its name.
    pub name: Ident,
    /// Parameters.
    pub params: Vec<Param>,
    /// Result type.
    pub ret: Type,
    /// The definition.
    pub reference: Option<FuncBody>,
    /// `impl avx2 { … }`, `impl portable = e`
    pub impls: Vec<(Ident, FuncBody)>,
    /// `impl gpu`: the name
    pub gpu: Option<Ident>,
    /// `verify exhaustive`, `verify sampled(1000)`
    pub verify: Option<Expr>,
    /// `verify … within 2`
    pub within: Option<Expr>,
    /// `keep if e`
    pub keep: Option<Expr>,
}

/// `test "name" with { clock: c, http } { … }`
#[derive(Clone, Debug)]
pub struct Test {
    /// Its name.
    pub name: StrLit,
    /// What stands in for services and contexts in the whole test; `clock` alone means `clock: clock`.
    pub with: Vec<(Ident, Option<Expr>)>,
    /// What it does.
    pub body: Block,
}

/// `explore C { … }`
#[derive(Clone, Debug)]
pub struct Explore {
    /// What to explore.
    pub target: Path,
    /// `vary x in list`
    pub vary: Vec<(Expr, Expr)>,
    /// `across x in list`
    pub across: Vec<(Expr, Expr)>,
    /// `judge e`
    pub judge: Option<Expr>,
}

/// `app A { … }`
#[derive(Clone, Debug)]
pub struct App {
    /// Its name.
    pub name: Ident,
    /// `title = "Notes"` and similar.
    pub settings: Vec<(Ident, Expr)>,
    /// `targets { web, linux }`
    pub targets: Vec<Ident>,
    /// `route "/x/:id" => View(id: route.id)`, also inside of a `for`.
    pub routes: Vec<AppRoute>,
    /// `provide payments = StripePayments()`
    pub provides: Vec<(Path, Expr)>,
    /// `window Main(…) { … }`
    pub windows: Vec<Window>,
    /// `on stop(problem) { … }`
    pub handlers: Vec<Handler>,
}

impl App {
    /// All routes in the order in which they are written, also those inside of a `for`.
    pub fn all_routes(&self) -> Vec<&Route> {
        fn add<'a>(routes: &'a [AppRoute], all: &mut Vec<&'a Route>) {
            for route in routes {
                match route {
                    AppRoute::One(route) => all.push(route),
                    AppRoute::Each(each) => add(&each.routes, all),
                }
            }
        }
        let mut all = Vec::new();
        add(&self.routes, &mut all);
        all
    }
}

/// A route of an [`App`], or a `for` with routes in it.
#[derive(Clone, Debug)]
pub enum AppRoute {
    /// `route "/" => Home()`
    One(Route),
    /// `for post in posts { route "/${post.name}" => … }`
    Each(Routes),
}

/// `route "/x/:id" => View(id: route.id)`
#[derive(Clone, Debug)]
pub struct Route {
    /// Its address, a text that can have values in it. [`ExprKind::Error`] if there is none.
    pub pattern: Expr,
    /// What is there: a view, a text or bytes.
    pub shows: Expr,
}

impl Route {
    /// Its address, if no value of the program is in it.
    pub fn address(&self) -> Option<&str> {
        let ExprKind::Str(parts) = &self.pattern.kind else {
            return None;
        };
        match &parts[..] {
            [] => Some(""),
            [StrPart::Text(text)] => Some(text),
            _ => None,
        }
    }
}

/// `for post in posts { route "/${post.name}" => … }`
#[derive(Clone, Debug)]
pub struct Routes {
    /// The names for each item.
    pub pattern: Pattern,
    /// What is gone through.
    pub list: Expr,
    /// The routes in it.
    pub routes: Vec<AppRoute>,
    /// Where all of it is.
    pub span: Span,
}

/// `window Main(title: …) { … }`
#[derive(Clone, Debug)]
pub struct Window {
    /// Its name.
    pub name: Ident,
    /// Arguments.
    pub args: Vec<Arg>,
    /// Its content.
    pub body: Block,
}

/// A written type.
#[derive(Clone, Debug)]
pub struct Type {
    /// Where it is.
    pub span: Span,
    /// What it is.
    pub kind: TypeKind,
}

/// The kinds of [`Type`].
#[derive(Clone, Debug)]
pub enum TypeKind {
    /// `a.B<C>`
    Named(Path, Vec<Type>),
    /// `T?`
    Optional(Box<Type>),
    /// `(A, B)`
    Tuple(Vec<Type>),
    /// `T[4]`
    Fixed(Box<Fixed>),
    /// `(A) -> B`, `async (A) -> B`, `(a: A) -> B`
    Func {
        /// Has `async`.
        is_async: bool,
        /// Parameter types.
        params: Vec<Type>,
        /// Names of the parameters, for those who read the type. They mean nothing else. As many as there are parameters, or none.
        names: Vec<Option<Ident>>,
        /// Result type.
        ret: Box<Type>,
    },
    /// `Item = int` in `Source<Item = int>`: which type one of a trait is. Only between the `<` and `>` of a trait.
    Given(Ident, Box<Type>),
    /// `Item: Hashable` in `Source<Item: Hashable>`: what one of a trait must have. Only between the `<` and `>` of a trait.
    Asked(Ident, Vec<Type>),
    /// Didn't parse.
    Error,
}

/// `T[4]`: a list with a number of items that its type says.
#[derive(Clone, Debug)]
pub struct Fixed {
    /// The type of the items.
    pub item: Type,
    /// How many there are: a whole number.
    pub count: Expr,
    /// What it stands for, as if somebody had written it: `type … = … where self.count == 4`.
    pub alias: Alias,
}

/// `{ … }` or, for `=> s`, one statement without braces.
#[derive(Clone, Debug)]
pub struct Block {
    /// With the braces.
    pub span: Span,
    /// Statements in order.
    pub stmts: Vec<Stmt>,
}

impl Block {
    /// Whether this is the statement after a `=>`, without braces.
    pub fn is_bare(&self) -> bool {
        matches!(&self.stmts[..], [stmt] if stmt.span == self.span)
    }
}

/// A statement or a view.
#[derive(Clone, Debug)]
pub struct Stmt {
    /// Where it is.
    pub span: Span,
    /// What it is.
    pub kind: StmtKind,
}

/// Whether a loop with these items and this key is written as `key e { … }`: then both are the same place in the program.
pub fn is_key_view(items: &Expr, key: &Expr) -> bool {
    matches!(&items.kind, ExprKind::List(all) if matches!(&all[..], [only] if only.span == key.span))
}

/// The kinds of [`Stmt`].
#[derive(Clone, Debug)]
pub enum StmtKind {
    /// `let p: T = e else { … }`, `var x = e`
    Let {
        /// `var`
        mutable: bool,
        /// Usually a name; may be a tuple pattern.
        pattern: Pattern,
        /// Written type.
        ty: Option<Type>,
        /// The value.
        value: Expr,
        /// `else { … }`, which must leave.
        or_else: Option<Block>,
    },
    /// `x = e`, `x += e`
    Assign {
        /// What is assigned.
        target: Expr,
        /// `None` for `=`.
        op: Option<BinaryOp>,
        /// The value.
        value: Expr,
    },
    /// An expression, `if`, `match` or a view.
    Expr(Expr),
    /// `return e`
    Return(Option<Expr>),
    /// `break`
    Break,
    /// `continue`
    Continue,
    /// `while e { … }`
    While(Condition, Block),
    /// `for p in e key k { … }`. `key k { … }` alone is read as `for _ in [k] key k { … }`, see [`is_key_view`].
    For {
        /// What each item is bound to.
        pattern: Pattern,
        /// The items.
        iter: Expr,
        /// `key e`
        key: Option<Expr>,
        /// What to do or show for each.
        body: Block,
    },
    /// `provide c = e { … }`
    Provide {
        /// The context or service.
        name: Path,
        /// Its value.
        value: Expr,
        /// Views it applies to.
        body: Block,
    },
    /// `defer e`; `defer { … }` holds a block expression.
    Defer(Expr),
    /// `expect e`
    Expect(Expr),
    /// `go tracking`
    Go(Ident),
}

/// The condition of `if` or `while`: parts joined with `,` that must all hold.
#[derive(Clone, Debug)]
pub struct Condition {
    /// At least one part.
    pub parts: Vec<ConditionPart>,
}

/// One part of a [`Condition`].
#[derive(Clone, Debug)]
pub enum ConditionPart {
    /// A `bool` expression.
    Expr(Expr),
    /// `let p = e`: a bare name unwraps an optional; another pattern must match.
    Let(Pattern, Expr),
}

/// An expression.
#[derive(Clone, Debug)]
pub struct Expr {
    /// Where it is.
    pub span: Span,
    /// What it is.
    pub kind: ExprKind,
}

impl Expr {
    /// The value of a whole number without a unit, also with `-` in front.
    pub fn whole_number(&self) -> Option<i128> {
        match &self.kind {
            ExprKind::Number(Number {
                value: NumberValue::Int(value),
                unit: None,
            }) => Some(i128::from(*value)),
            ExprKind::Unary(UnaryOp::Neg, of) => match of.kind {
                ExprKind::Number(_) => of.whole_number().map(|value| -value),
                _ => None,
            },
            _ => None,
        }
    }
}

/// The kinds of [`Expr`].
#[derive(Clone, Debug)]
pub enum ExprKind {
    /// A number, with its unit if any.
    Number(Number),
    /// `true`, `false`
    Bool(bool),
    /// `none`
    None,
    /// `'a'`
    Char(char),
    /// `"a $b ${c}"`. A string without interpolation has at most one part.
    Str(Vec<StrPart>),
    /// `#2bc0de` as `0xRRGGBBAA`
    Color(u32),
    /// A name.
    Name(Symbol),
    /// `self`
    SelfValue,
    /// `.name`, completed by the expected type.
    Implied(Ident),
    /// `[a, b]`
    List(Vec<Expr>),
    /// `[k: v]`, `[:]`
    Map(Vec<(Expr, Expr)>),
    /// `(a, b)`; `()` is not a tuple.
    Tuple(Vec<Expr>),
    /// `(e)`, kept so the formatter and `mosaic why` show what was written.
    Paren(Box<Expr>),
    /// `!e`, `-e`
    Unary(UnaryOp, Box<Expr>),
    /// `a + b` and other two-sided operators.
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    /// `a..b`, `a..<b`
    Range {
        /// `..<`
        exclusive: bool,
        /// First value.
        start: Box<Expr>,
        /// Last value, or one past it.
        end: Box<Expr>,
    },
    /// `e is p`
    Is(Box<Expr>, Pattern),
    /// `a.b`, `a?.b`, `a.0`
    Member {
        /// The left side.
        object: Box<Expr>,
        /// The name, or a number for tuple fields.
        name: Ident,
        /// `?.`
        optional: bool,
    },
    /// `a[i]`
    Index(Box<Expr>, Box<Expr>),
    /// `f(a, b: c) { … }`; also structs, enum cases and components.
    Call(Box<Call>),
    /// `e?`
    Try(Box<Expr>),
    /// `await e`
    Await(Box<Expr>),
    /// `spawn e`
    Spawn(Box<Expr>),
    /// `raw "GitHub"`: a text that is the same in every language. Before anything else it is the value of a branch, as in
    /// `pad: if wide { raw 7px } else { space.sm }`. `raw` before the whole of such an argument is an [`ArgMode::Raw`].
    Raw(Box<Expr>),
    /// `x => e`, `(a, b: T) => { … }`
    Lambda(Box<Lambda>),
    /// `if c { … } else { … }`; `else if` is an `else` block holding one `if` expression.
    If(Box<If>),
    /// `match e { … }`
    Match(Box<Match>),
    /// `{ … }` where a value is expected, as after `=>` or `defer`.
    Block(Block),
    /// `{ … }` as an argument: views, for what takes a `View`.
    Views(Block),
    /// `forall a, b in e where c { e }`
    Quantifier(Box<Quantifier>),
    /// `render C(…) with { … } at (w, h)`
    Render(Box<Render>),
    /// Didn't parse.
    Error,
}

/// A number literal.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Number {
    /// The value.
    pub value: NumberValue,
    /// Its suffix.
    pub unit: Option<Unit>,
}

/// The digits of a [`Number`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum NumberValue {
    /// Written without `.` or exponent.
    Int(u64),
    /// Written with one.
    Float(f64),
}

/// Unit suffixes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[allow(missing_docs)]
pub enum Unit {
    Px,
    Fr,
    Deg,
    Ms,
    S,
    Min,
    H,
    Percent,
    Times,
    B,
    Kb,
    Mb,
    Gb,
}

/// A piece of a string literal.
#[derive(Clone, Debug)]
pub enum StrPart {
    /// Text with escapes resolved.
    Text(String),
    /// `$name` or `${e}`
    Expr(Expr),
}

/// Prefix operators.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[allow(missing_docs)]
pub enum UnaryOp {
    Not,
    Neg,
}

/// Two-sided operators, except ranges and `is`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[allow(missing_docs)]
pub enum BinaryOp {
    Coalesce,
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    In,
    BitOr,
    BitXor,
    BitAnd,
    Shl,
    Shr,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

/// Anything called with parentheses or given a children block.
#[derive(Clone, Debug)]
pub struct Call {
    /// What is called: a name, `a.b`, `.case`, or any expression.
    pub callee: Expr,
    /// `<int>` before the parentheses.
    pub type_args: Vec<Type>,
    /// Arguments in order. `None` when there were no parentheses (`Row { … }`).
    pub args: Option<Vec<Arg>>,
    /// The parentheses.
    pub args_span: Option<Span>,
    /// `{ … }` after them.
    pub children: Option<Block>,
}

/// One argument.
#[derive(Clone, Debug)]
pub struct Arg {
    /// The whole argument.
    pub span: Span,
    /// What it is.
    pub kind: ArgKind,
}

/// The kinds of [`Arg`].
#[derive(Clone, Debug)]
pub enum ArgKind {
    /// `e`, `name: e`, `name: bind e`, `name: raw e`, `name: &e`
    Value {
        /// The label.
        name: Option<Ident>,
        /// Prefix word.
        mode: ArgMode,
        /// The value.
        value: Expr,
    },
    /// `on click => …`
    On(Handler),
    /// `use Primary`
    Use(Use),
    /// `when hovered { set … }`
    When(Expr, Vec<Style>),
}

/// Words that change what an argument means.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArgMode {
    /// Nothing.
    Plain,
    /// `bind`: two-way.
    Bind,
    /// `raw`: a deliberate literal.
    Raw,
    /// `&`: a place that the function changes.
    Lent,
}

/// `x => e`
#[derive(Clone, Debug)]
pub struct Lambda {
    /// Has `async`.
    pub is_async: bool,
    /// Parameters, with optional types.
    pub params: Vec<Param>,
    /// An expression, or [`ExprKind::Block`]. An assignment `x => y = x` is a block with one statement.
    pub body: Expr,
}

/// `if c { … } else { … }`
#[derive(Clone, Debug)]
pub struct If {
    /// The condition.
    pub cond: Condition,
    /// When it holds.
    pub then: Block,
    /// Otherwise.
    pub or_else: Option<Block>,
}

/// `match e { … }`
#[derive(Clone, Debug)]
pub struct Match {
    /// The value examined.
    pub value: Expr,
    /// Arms in order.
    pub arms: Vec<Arm>,
}

/// `case p if g => e` or `case p { … }`
#[derive(Clone, Debug)]
pub struct Arm {
    /// The whole arm.
    pub span: Span,
    /// What it matches.
    pub pattern: Pattern,
    /// `if g`
    pub guard: Option<Expr>,
    /// The body; `=> e` is a block with one statement.
    pub body: Block,
    /// Written with `=>`.
    pub arrow: bool,
}

/// A pattern.
#[derive(Clone, Debug)]
pub struct Pattern {
    /// Where it is.
    pub span: Span,
    /// What it matches.
    pub kind: PatternKind,
}

/// The kinds of [`Pattern`].
#[derive(Clone, Debug)]
pub enum PatternKind {
    /// `_`
    Any,
    /// A bare name: a case of the expected enum if there is one with this name, otherwise a binding.
    Name(Symbol),
    /// `.failed`, `failed(e)`, `Load.failed(e)`. `args` is `None` without parentheses.
    Case {
        /// The enum, when written.
        path: Option<Path>,
        /// The case.
        name: Ident,
        /// Payload patterns.
        args: Option<Vec<Pattern>>,
    },
    /// A number, string, char, bool, color or `none`, possibly negative.
    Literal(Box<Expr>),
    /// `1..5`
    Range {
        /// `..<`
        exclusive: bool,
        /// First value.
        start: Box<Expr>,
        /// Last value.
        end: Box<Expr>,
    },
    /// `(a, b)`
    Tuple(Vec<Pattern>),
    /// `a | b`
    Or(Vec<Pattern>),
    /// Didn't parse.
    Error,
}

/// `forall a, b in e where c { e }`
#[derive(Clone, Debug)]
pub struct Quantifier {
    /// `exists` instead of `forall`.
    pub exists: bool,
    /// Bound names.
    pub names: Vec<Ident>,
    /// Where they come from.
    pub domain: Expr,
    /// `where e`
    pub filter: Option<Expr>,
    /// What must hold.
    pub body: Expr,
}

/// `render C(…) with { clock, locale: "fr" } at (w, h)`
#[derive(Clone, Debug)]
pub struct Render {
    /// The component call.
    pub view: Expr,
    /// Replaced services and contexts; `clock` alone means `clock: clock`.
    pub with: Vec<(Ident, Option<Expr>)>,
    /// `at (w, h)`
    pub at: Option<Expr>,
}

impl BinaryOp {
    /// The operator as written.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Coalesce => "??",
            Self::Or => "||",
            Self::And => "&&",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Gt => ">",
            Self::Le => "<=",
            Self::Ge => ">=",
            Self::In => "in",
            Self::BitOr => "|",
            Self::BitXor => "^",
            Self::BitAnd => "&",
            Self::Shl => "<<",
            Self::Shr => ">>",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Rem => "%",
        }
    }
    /// Binding strength; larger binds tighter. Ranges are 5; `is` is 4.
    pub const fn precedence(self) -> u8 {
        match self {
            Self::Coalesce => 1,
            Self::Or => 2,
            Self::And => 3,
            Self::Eq | Self::Ne | Self::Lt | Self::Gt | Self::Le | Self::Ge | Self::In => 4,
            Self::BitOr => 6,
            Self::BitXor => 7,
            Self::BitAnd => 8,
            Self::Shl | Self::Shr => 9,
            Self::Add | Self::Sub => 10,
            Self::Mul | Self::Div | Self::Rem => 11,
        }
    }
}

impl Unit {
    /// How many bytes one is, as a power of ten. `None` for units of anything else.
    pub const fn bytes(self) -> Option<u32> {
        match self {
            Self::B => Some(0),
            Self::Kb => Some(3),
            Self::Mb => Some(6),
            Self::Gb => Some(9),
            _ => None,
        }
    }

    /// The suffix as written.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Px => "px",
            Self::Fr => "fr",
            Self::Deg => "deg",
            Self::Ms => "ms",
            Self::S => "s",
            Self::Min => "min",
            Self::H => "h",
            Self::Percent => "%",
            Self::Times => "x",
            Self::B => "b",
            Self::Kb => "kb",
            Self::Mb => "mb",
            Self::Gb => "gb",
        }
    }
}
