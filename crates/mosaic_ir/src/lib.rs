//! Typed intermediate representation.
//!
//! The checker produces a [`Program`]; every later stage (interpreter, C and JavaScript backends, prover, tools)
//! reads it and nothing else. Everything implicit in the source is explicit here: conversions, resolved names,
//! payload wrapping in `?`, flattened style, captured values, and the cells each piece of code reads.
//!
//! A program goes through [`mono`] after checking, which removes type parameters and trait calls, and through
//! [`opt`], which folds constants and drops unreachable code. Backends only accept the result of [`mono`].
//!
//! # Components
//!
//! Everything with instances is a [`Component`]: view components, services, gestures, layouts, draws and platform
//! views. An instance owns one value per [`Cell`]. Code that runs in an instance ([`Code`], and [`Func`]s with
//! [`Func::owner`]) reads cells directly and always sees current values.
//!
//! View code is a tree of [`Block`]s. A block is instantiated once (root, `if` branch, `match` arm, slot) or per item
//! (`for`). Cells introduced by a block ([`Cell::block`]) have one value per block instance, and code nested
//! inside that block reads the value of the instance it belongs to.
//!
//! # Updating
//!
//! [`Code::deps`] is the set of cells an expression reads, directly or through functions and computed cells. After
//! cells change, a backend re-evaluates exactly the code whose `deps` contain one of them. Code with empty
//! `deps` never changes after creation.
#![forbid(unsafe_code)]

pub mod background;
pub mod builder;
pub mod card;
pub mod carry;
pub mod const_intrinsics;
mod direction;
pub mod effects;
pub mod entries;
pub mod expr;
mod guards;
pub mod intrinsics;
pub mod json;
pub mod lets;
pub mod locale;
pub mod math;
pub mod mono;
pub mod offsets;
pub mod opt;
pub mod outside;
pub mod pieces;
pub mod print;
pub mod proofs;
mod scenes;
pub mod shape;
pub mod stacks;
pub mod stops;
pub mod style;
pub mod text;
pub mod types;
mod types_util;
pub mod uses;
pub mod validate;
pub mod view;
pub mod visit;

use mosaic_base::index::IndexVec;
use mosaic_base::{Ask, Span, Symbol, define_index};

pub use expr::*;
pub use scenes::first_scene;
pub use types::*;
pub use view::*;

define_index! {
    /// An interned type in [`TypeTable`].
    TyId;
    /// A struct declaration.
    StructId;
    /// An enum declaration.
    EnumId;
    /// A refinement type declaration.
    RefinedId;
    /// An opaque type declared in an extern block, or built in.
    OpaqueId;
    /// A trait declaration.
    TraitId;
    /// A function.
    FuncId;
    /// A module-level constant.
    GlobalId;
    /// A component, service, gesture, layout, draw or platform view.
    CompId;
    /// A service interface.
    ServiceId;
    /// A context.
    ContextId;
    /// A theme token, or a value computed from tokens.
    TokenId;
    /// A theme.
    ThemeId;
    /// A foreign library.
    ExternId;
    /// A kernel.
    KernelId;
    /// A local variable of a [`Func`] or [`Code`].
    LocalId;
    /// A cell of a [`Component`].
    CellId;
    /// A view block of a [`Component`].
    BlockId;
}

impl CompId {
    /// Stands for the component in the types of states and transitions, in the head of a function about any component. The code that calls such
    /// a function has a copy of it for its own component.
    pub const ANY: Self = Self(u32::MAX);
}

/// A whole program.
#[derive(Clone, Debug, Default)]
pub struct Program {
    /// Every type.
    pub types: TypeTable,
    /// Structs.
    pub structs: IndexVec<StructId, Struct>,
    /// Enums.
    pub enums: IndexVec<EnumId, Enum>,
    /// Refinement types.
    pub refined: IndexVec<RefinedId, Refined>,
    /// Opaque types.
    pub opaques: IndexVec<OpaqueId, Opaque>,
    /// Traits. Not used after [`mono`].
    pub traits: IndexVec<TraitId, Trait>,
    /// Trait implementations. Not used after [`mono`].
    pub impls: Vec<Impl>,
    /// Constants.
    pub globals: IndexVec<GlobalId, Global>,
    /// Functions, including closures and handlers.
    pub funcs: IndexVec<FuncId, Func>,
    /// Everything with instances.
    pub comps: IndexVec<CompId, Component>,
    /// Service interfaces.
    pub services: IndexVec<ServiceId, Service>,
    /// Contexts.
    pub contexts: IndexVec<ContextId, Context>,
    /// Tokens. Every theme has a value for each.
    pub tokens: IndexVec<TokenId, Token>,
    /// Themes that can be used at run time.
    pub themes: IndexVec<ThemeId, Theme>,
    /// Those of them that count without an [`App`].
    pub usual: Usual,
    /// Those that the library has for itself, such as the ones of its tests. No program can name them, so nothing of a program is ever in one.
    pub hidden_themes: Vec<ThemeId>,
    /// What themes make of each other where one lies on another, sorted. Only where that isn't the upper one as a whole: see [`stacks`].
    pub laid: Vec<Laid>,
    /// `Plain`, if [`mono`] may leave it out. The checker needs it for the tokens that every program has.
    pub plain_theme: Option<ThemeId>,
    /// Foreign libraries.
    pub externs: IndexVec<ExternId, Extern>,
    /// Kernels.
    pub kernels: IndexVec<KernelId, Kernel>,
    /// Tests.
    pub tests: Vec<Test>,
    /// Explorations.
    pub explores: Vec<Explore>,
    /// What to run.
    pub app: Option<App>,
    /// Types and functions the compiler or a runtime needs by name.
    pub lang: Lang,
    /// The languages that the program speaks, as tags such as `de-AT`. The first one is its own, the one that it is written in. None means
    /// [`locale::DEFAULT_LANGUAGE`].
    pub languages: Vec<Symbol>,
    /// Comments and defaults, for a program that reads its arguments. Not used after [`mono`].
    pub shown: shape::Sources,
}

/// A theme on another one. `true` or `false` beside a theme stands for its dark or light form, which only a running program makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Laid {
    /// The one around, with all that lie below it.
    pub around: (ThemeId, Option<bool>),
    /// The one of a `theme:`.
    pub theme: (ThemeId, Option<bool>),
    /// Everything that is in force then, as one theme.
    pub gives: ThemeId,
}

/// The themes of a program without an [`App`]. They are those of the library, whatever themes with the same names the program has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usual {
    /// For windows.
    pub light: ThemeId,
    /// For windows when dark colors are preferred. The same as `light` if there is none of its own.
    pub dark: ThemeId,
    /// For terminals.
    pub terminal: ThemeId,
    /// For terminals when dark colors are preferred.
    pub terminal_dark: ThemeId,
    /// The same as [`App::contrast_themes`]. `None` unless whoever builds the program wants them for views without a window, such as in pages of others.
    /// If there is an app, that says where they begin.
    pub contrast_themes: Option<u32>,
}

impl Default for Usual {
    /// The first theme for everything, as in a program with one.
    fn default() -> Self {
        let first = ThemeId(0);
        Self {
            light: first,
            dark: first,
            terminal: first,
            terminal_dark: first,
            contrast_themes: None,
        }
    }
}

impl Program {
    /// The service of the library with a name, which isn't one that the program itself calls so.
    pub fn library_service(&self, name: &str) -> Option<(ServiceId, &Service)> {
        let mut services = self.services.iter_enumerated();
        services.find(|(_, service)| service.is_library && service.name == name)
    }

    /// Where the themes for more contrast begin, if the optimizer has made them.
    pub fn contrast_themes(&self) -> Option<u32> {
        let app = self.app.as_ref();
        let begin = app.map_or(self.usual.contrast_themes, |app| app.contrast_themes);
        begin.filter(|begin| *begin > 0)
    }

    /// The theme that has the place of this one where the person wants more contrast, if the optimizer has made it.
    pub fn with_contrast(&self, theme: ThemeId) -> Option<ThemeId> {
        Some(ThemeId(theme.0 + self.contrast_themes()?))
    }
}

/// Well-known declarations of the standard library, by name: `Result`, `Load`, `Font`, `Pointer`, …
#[derive(Clone, Debug, Default)]
pub struct Lang {
    /// Structs by name.
    pub structs: Vec<(Symbol, StructId)>,
    /// Enums by name.
    pub enums: Vec<(Symbol, EnumId)>,
}

impl Lang {
    /// What all blocks of a text in Markdown get. It is in [`Self::structs`] only if a program uses it.
    pub const MARKDOWN_STYLE: &str = "MarkdownStyle";
}

/// A module-level constant.
#[derive(Clone, Debug)]
pub struct Global {
    /// Its name.
    pub name: Symbol,
    /// Its type.
    pub ty: TyId,
    /// Its value. [`opt`] replaces it with [`ExprKind::Const`]-only trees where it can.
    pub value: Code,
    /// Where it is declared.
    pub span: Span,
}

/// A function, method, closure or event handler.
#[derive(Clone, Debug)]
pub struct Func {
    /// Its name; closures and handlers get a descriptive one such as `Counter.on_click`.
    pub name: Symbol,
    /// Where it is declared.
    pub span: Span,
    /// The instance it runs in, and the block whose cells it can also read.
    pub owner: Option<(CompId, BlockId)>,
    /// Type parameters, with trait bounds. Empty after [`mono`].
    pub generics: Vec<GenericParam>,
    /// Every local. The first ones are the captures, then the parameters.
    pub locals: IndexVec<LocalId, Local>,
    /// How many of the first locals are captured values.
    pub captures: u32,
    /// How many locals after the captures are parameters.
    pub params: u32,
    /// Default values of parameters, indexed like parameters. Calls already include them; kept for tools.
    pub defaults: Vec<Option<Code>>,
    /// The first parameter (after captures) is `self`, changed in place: its last value is stored back where it came from.
    pub inout_self: bool,
    /// Result type.
    pub ret: TyId,
    /// Can wait. Calling one gives a task; [`ExprKind::Await`] waits for it.
    pub is_async: bool,
    /// What runs.
    pub body: FuncBody,
    /// Services it uses, directly or through calls.
    pub needs: Vec<ServiceId>,
    /// Cells of its owner it reads, directly or through calls and computed cells.
    pub reads: mosaic_base::BitSet,
    /// Cells of its owner it may write, directly or through calls.
    pub writes: mosaic_base::BitSet,
    /// Has no effects: same result for the same arguments and cells.
    pub is_pure: bool,
}

/// Where a function's behavior comes from.
#[derive(Clone, Debug)]
pub enum FuncBody {
    /// Written in Mosaic.
    Expr(Expr),
    /// Implemented by each backend, named `type.function` in lower case, such as `list.push`. [`intrinsics`] lists them.
    ///
    /// Two have no declaration in the standard library and are made by the checker for reading by position and by key: `list.at`, a
    /// `func at<T>(self: List<T>, index: int) -> T` that stops when `index` is out of range, for `xs[i]`; and `map.get`, a
    /// `func get<K, V>(self: Map<K, V>, key: K) -> V?`, for `m[key]`.
    Intrinsic(Symbol),
    /// In a foreign library.
    Extern(ExternId, u32),
    /// A kernel: the reference is an ordinary function, versions are chosen by the backend.
    Kernel(KernelId),
    /// Interface of a service or trait; has no behavior.
    None,
}

/// A type parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenericParam {
    /// Its name.
    pub name: Symbol,
    /// Traits it must implement, with their type arguments.
    pub bounds: Vec<(TraitId, Vec<TyId>)>,
    /// Whether it is written or stands for a type of a trait.
    pub origin: Origin,
}

impl GenericParam {
    /// One that is written.
    pub fn written(name: Symbol, bounds: Vec<(TraitId, Vec<TyId>)>) -> Self {
        Self {
            name,
            bounds,
            origin: Origin::Written,
        }
    }

    /// Whether it stands in the `< >` of its declaration.
    pub fn is_written(&self) -> bool {
        self.origin == Origin::Written
    }
}

/// Where a type parameter comes from. Those that aren't written stand behind those that are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// It stands in the `< >`.
    Written,
    /// `type Item` of the trait that has it. Implementations say what it is.
    Own,
    /// `S.Item`, which follows from what `S` is.
    Of {
        /// The number of `S`.
        param: u32,
        /// The trait that has the type.
        of: TraitId,
        /// Its place among the type arguments of the trait.
        index: u32,
    },
}

/// A local variable.
#[derive(Clone, Debug)]
pub struct Local {
    /// Its name; compiler-made ones are empty.
    pub name: Symbol,
    /// Its type.
    pub ty: TyId,
    /// `var`
    pub mutable: bool,
    /// Where it is declared.
    pub span: Span,
}

/// A service interface.
#[derive(Clone, Debug)]
pub struct Service {
    /// Its name.
    pub name: Symbol,
    /// Where it is declared.
    pub span: Span,
    /// The library declares it.
    pub is_library: bool,
    /// Functions callers can use. Bodies are [`FuncBody::None`].
    pub methods: Vec<FuncId>,
    /// `state` and `computed` that consumers can read.
    pub cells: Vec<(Symbol, TyId)>,
    /// The implementation used when nothing provides another.
    pub default: Option<CompId>,
}

/// How a component implements a service.
#[derive(Clone, Debug)]
pub struct Implements {
    /// The service.
    pub service: ServiceId,
    /// The function for each [`Service::methods`] entry.
    pub methods: Vec<FuncId>,
    /// The cell for each [`Service::cells`] entry.
    pub cells: Vec<CellId>,
}

/// A context.
#[derive(Clone, Debug)]
pub struct Context {
    /// Its name.
    pub name: Symbol,
    /// Its type.
    pub ty: TyId,
    /// The value outside any `provide`.
    pub default: Code,
    /// Where it is declared.
    pub span: Span,
}

impl Context {
    /// Whether it has no value of its own, so that something has to provide it. A program stops where nothing does.
    pub fn is_required(&self) -> bool {
        let mut value = &self.default.expr;
        while let ExprKind::Convert(_, inner) = &value.kind {
            value = inner;
        }
        matches!(value.kind, ExprKind::Panic(_))
    }

    /// The setting of the window that a test gives with this one, such as `dark`. A context that a program declares can have the same name, and then
    /// it is only that: those for settings stand nowhere in the source.
    pub fn setting(&self) -> Option<&'static str> {
        const SETTINGS: [&str; 6] = [
            "dark",
            "motion",
            "reduced_motion",
            "can_hover",
            "direction",
            "theme",
        ];
        if self.span.start != self.span.end {
            return None;
        }
        SETTINGS.into_iter().find(|name| self.name == *name)
    }
}

/// A theme token, or a pure expression over tokens such as `color.accent.lighter(0.05)`.
#[derive(Clone, Debug)]
pub struct Token {
    /// `color.accent`; derived ones have a made-up unique name. `kit/color.accent` is one that a package has beside that of the library.
    pub name: Symbol,
    /// Its type.
    pub ty: TyId,
    /// The expression, for derived tokens.
    pub derived: Option<Expr>,
}

impl Token {
    /// Its name as code writes it, without the package.
    pub fn written(&self) -> &'static str {
        let name = self.name.as_str();
        name.split_once('/').map_or(name, |(_, name)| name)
    }
}

/// A theme.
#[derive(Clone, Debug)]
pub struct Theme {
    /// Its name.
    pub name: Symbol,
    /// Values, indexed by [`TokenId`].
    pub values: IndexVec<TokenId, Expr>,
    /// Where each value is written.
    pub spans: IndexVec<TokenId, Span>,
    /// Where it is declared.
    pub span: Span,
}

/// A foreign library.
#[derive(Clone, Debug)]
pub struct Extern {
    /// `c`, `rust`, `js`, `swift`, `kotlin`, `wasm`.
    pub lang: Symbol,
    /// Header, crate or package.
    pub source: String,
    /// `version`, `link`, `sandbox` and other options as text.
    pub options: Vec<(Symbol, String)>,
    /// Its functions.
    pub funcs: Vec<ExternFunc>,
    /// Where it is declared.
    pub span: Span,
}

/// A function in a foreign library.
#[derive(Clone, Debug)]
pub struct ExternFunc {
    /// Its [`Func`].
    pub func: FuncId,
    /// Foreign spelling, when it differs from the name.
    pub foreign: Option<String>,
    /// For each foreign argument, whether it is an `out` parameter. `out` values are part of the result.
    pub outs: Vec<bool>,
    /// What is known about memory that C gives: for the result, if there is one, and then for each `out` parameter. Empty when nothing is
    /// known about any of them.
    pub memory: Vec<Memory>,
    /// For each foreign argument, whether C goes on using its memory, or the function, after the call: until all handles are closed that the call
    /// gives, or if it never gives any, the first one that it gets. Empty when nothing is kept.
    pub keeps: Vec<bool>,
    /// Whether it reads a constant of the library, which is there without a call. It has no parameters then. Where a library takes an
    /// expression, `foreign` is one that gives a function, as for others.
    pub is_const: bool,
}

/// What a program has to know about memory that a function in C gives, to copy it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Memory {
    /// How many items there are, or bytes of a text. A text without a count ends with a zero.
    pub count: Option<Count>,
    /// The name of the function in C that frees the memory.
    pub free: Option<String>,
}

/// How many items C gives. It is worked out in C, right after the call and on its thread, so it isn't an [`Expr`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Count {
    /// The value of a parameter, also of an `out` one, by its place among all of them.
    Param(u32),
    /// How many items a list has that C gets, by the place of the parameter.
    Items(u32),
    /// `4`
    Number(i64),
    /// A constant of the library, by its name in C.
    Const(String),
    /// `+`, `-`, `*` or `/`
    Binary(BinaryOp, Box<Count>, Box<Count>),
    /// Another function of the library, by its name in C. Its arguments are the first four of these.
    Call(String, Vec<Count>),
}

/// A kernel.
#[derive(Clone, Debug)]
pub struct Kernel {
    /// The function callers see, whose body is this kernel.
    pub func: FuncId,
    /// The definition.
    pub reference: FuncId,
    /// Target-specific versions: `avx2`, `neon`, …
    pub impls: Vec<(Symbol, FuncId)>,
    /// `impl gpu`: a graphics card can compute it for many values at once, from the reference.
    pub card: Option<OnCard>,
    /// How versions are checked.
    pub verify: Verify,
    /// Whether a version is worth having: a function that gets its speedup, a `Ratio`, and gives a `bool`. `None` keeps all.
    pub keep: Option<FuncId>,
}

/// `impl gpu` of a kernel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnCard {
    /// The word `gpu`.
    pub span: Span,
    /// How many units in the last place of a `float32` a number of the result may be off, as cards don't all round in the same way. Without it, results
    /// have to be the same.
    pub within: Option<u32>,
}

/// How kernel versions are checked against the reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verify {
    /// Every input.
    Exhaustive,
    /// A bit-vector proof.
    Solver,
    /// This many random inputs; reported as tested, not proved.
    Sampled(u64),
}

/// A test.
#[derive(Clone, Debug)]
pub struct Test {
    /// Its name.
    pub name: String,
    /// An async function. Its parameters are what stands in for services: the implementations of those in `services` that have the same type.
    pub func: FuncId,
    /// What `with` gives in place of services, evaluated once before the function is called: those that the function uses itself, and those
    /// of what it renders.
    pub services: Vec<(ServiceId, Code)>,
    /// What `with` gives as contexts, evaluated after the services.
    pub contexts: Vec<(ContextId, Code)>,
    /// Where it is.
    pub span: Span,
}

/// An exploration.
#[derive(Clone, Debug)]
pub struct Explore {
    /// What to render.
    pub comp: CompId,
    /// Things that make a new variant.
    pub vary: Vec<Dimension>,
    /// Conditions every variant is shown under.
    pub across: Vec<Dimension>,
    /// What to rank by: `contrast`, `alignment`, `rhythm`, `hierarchy`, `balance`, `density`.
    pub judge: Vec<Symbol>,
    /// Where it is.
    pub span: Span,
}

/// One `vary` or `across` line.
#[derive(Clone, Debug)]
pub struct Dimension {
    /// What changes.
    pub what: DimensionKind,
    /// A list of values.
    pub values: Code,
}

/// What an exploration changes.
#[derive(Clone, Debug)]
pub enum DimensionKind {
    /// The whole theme.
    Theme,
    /// One token, or every token of a group.
    Token(Symbol),
    /// The width given to the component.
    Width,
    /// The height given to the component.
    Height,
    /// Whether dark colors are preferred.
    Dark,
    /// The direction of text.
    Direction,
    /// Whether less motion is preferred.
    ReducedMotion,
    /// Whether the main pointer can hover.
    CanHover,
    /// A property.
    Property(CellId),
}

/// The program's entry point.
#[derive(Clone, Debug)]
pub struct App {
    /// Its name.
    pub name: Symbol,
    /// Reverse-DNS identifier.
    pub id: String,
    /// Title for people.
    pub title: String,
    /// The title in other languages of the program, by their tags, where it is another one.
    pub titles: Vec<(Symbol, String)>,
    /// Version for people.
    pub version: String,
    /// Icon, as a path to an image.
    pub icon: Option<String>,
    /// Names of the targets it supports; empty is all.
    pub targets: Vec<Symbol>,
    /// Light theme.
    pub theme: ThemeId,
    /// Dark theme.
    pub dark_theme: ThemeId,
    /// Theme for terminals with a light background.
    pub terminal_theme: ThemeId,
    /// Theme for terminals with a dark background.
    pub terminal_dark_theme: ThemeId,
    /// Fonts and controls follow the size of text that the person has chosen, unless the program says `text_scale = 1`.
    pub follows_text_size: bool,
    /// How many themes there are for one size of text, if [`opt::OptOptions::sizes`] has made them for all: those of the next step of
    /// [`mosaic_abi::TEXT_SIZES`] come behind them, in the same order. Otherwise 0.
    pub size_themes: u32,
    /// Where the themes for more contrast begin, if the optimizer has made them: behind all others, once more in the same order. 0 if it hasn't. `None`
    /// if the target has no such setting.
    pub contrast_themes: Option<u32>,
    /// How alike targets must be.
    pub fidelity: Fidelity,
    /// What release builds favor.
    pub optimize: Optimize,
    /// A component without required properties holding the whole interface, one per window. The first is the main one.
    pub windows: Vec<Window>,
    /// Which component is shown at which places. The first one that fits counts.
    pub routes: Vec<Route>,
    /// What the program has at other places: texts and bytes. Only programs for the web have them here; elsewhere `http.get` asks a function.
    pub files: Vec<OwnFile>,
    /// The function that answers with what is in these files, which programs for the web don't need. It is only there until the program is made for a target.
    pub own_answer: Option<FuncId>,
    /// Where it is on the web, as `https://example.com`, without a `/` at the end.
    pub site: Option<String>,
    /// How its own addresses begin, as `todo` for `todo:/lists/7`. The system opens them with the program.
    pub schemes: Vec<String>,
    /// The kinds of files that the system opens with it.
    pub file_types: Vec<FileType>,
    /// Whether starting it again shows the one that runs, if the program says so. See [`App::is_once`].
    pub once: Option<bool>,
    /// Why it wants what the system asks people about, as far as it says so.
    pub reasons: Vec<Reason>,
    /// Service implementations for the whole app, as calls that make instances.
    pub provides: Vec<(ServiceId, Provided)>,
    /// Values for contexts wherever nothing nearer provides them. Tests go without them. There are none after [`crate::mono`], which puts them in
    /// the place of the declared ones.
    pub contexts: Vec<(ContextId, Code)>,
    /// `on stop(problem) { … }`: a function that gets a `Problem`, and runs once when the program has stopped.
    pub on_stop: Option<FuncId>,
    /// `run = main`: a program for the command line. Its first window shows nothing. It calls the function when it opens, and ends the program
    /// with `cli.finish`. There is a second one if the program shows views below the prompt: it opens for each `cli.screen`.
    pub is_command: bool,
    /// Where it is.
    pub span: Span,
}

impl App {
    /// Whether it is there only once at a time. A program with addresses of its own is, unless it says something else: an answer to somebody who
    /// signs in would start a second one.
    pub fn is_once(&self) -> bool {
        self.once.unwrap_or(!self.schemes.is_empty())
    }

    /// The place that one of the program's own addresses leads to: `/lists/7` for `todo:/lists/7`. It is always one of
    /// [`mosaic_abi::Address::Inside`].
    pub fn place_of(&self, address: &str) -> Option<String> {
        let schemes = self.schemes.iter().map(String::as_str);
        let place = mosaic_abi::Address::of_program(address, schemes)?;
        Some(format!("/{place}"))
    }

    /// The numbers that a theme has, one for each size of text that the program has its themes for, and for each of these with more contrast.
    pub fn in_each_size(&self, theme: ThemeId) -> impl Iterator<Item = ThemeId> + use<> {
        let count = self.size_themes;
        let steps = if count == 0 {
            1
        } else {
            mosaic_abi::TEXT_SIZES.len() as u32
        };
        let more = self.contrast_themes.filter(|more| *more > 0);
        let sets = std::iter::once(0).chain(more);
        sets.flat_map(move |set| (0..steps).map(move |step| ThemeId(theme.0 + set + step * count)))
    }
}

/// `location_reason = "To show the weather where you are."`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reason {
    /// What it is about.
    pub ask: &'static Ask,
    /// The sentence for people.
    pub text: String,
    /// The same in other languages of the program, by their tags, where it is another one.
    pub others: Vec<(Symbol, String)>,
}

/// `FileType("To-do list", endings: ["todo"], mime: "application/x-todo")`: a kind of file that a program opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileType {
    /// What people call it.
    pub name: String,
    /// The endings of its names, without the dot.
    pub endings: Vec<String>,
    /// Its MIME type.
    pub mime: String,
    /// The program has invented it.
    pub is_own: bool,
}

/// `route "/notes/:id" => Note(id: route.id)`, or one in a `for`, which is a place for each item.
#[derive(Clone, Debug)]
pub struct Route {
    /// Its pattern as it is written, for messages.
    pub pattern: String,
    /// The patterns that places are held against: one, or in a `for` one for each item. A `%` in a fixed part begins a character in the
    /// form that it has in addresses.
    pub places: Vec<String>,
    /// What is shown. Its string properties are the names in the pattern.
    pub comp: CompId,
    /// It is in a `for`, and the first property of the component is the number of the item.
    pub is_many: bool,
    /// In a `for`: the constant with everything that it goes through. It is only there until the program is made for a target.
    pub items: Option<GlobalId>,
}

impl Route {
    /// The names in the pattern, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let parts = self.places.first().map_or("", |place| place).split('/');
        parts.filter_map(|part| part.strip_prefix([':', '*']))
    }

    /// Whether every place with this pattern is one that the program knows.
    pub fn is_fixed(&self) -> bool {
        self.names().next().is_none()
    }
}

/// `route "/feed.xml" => feed(posts)`: files with a text or bytes that the program has when it is built.
#[derive(Clone, Debug)]
pub struct OwnFile {
    /// Their addresses: one, or in a `for` one for each item.
    pub places: Vec<String>,
    /// What is in it, or a list of that in a `for`.
    pub content: GlobalId,
    /// It is in a `for`.
    pub is_list: bool,
    /// Where its route is.
    pub span: Span,
}

/// A window.
#[derive(Clone, Debug)]
pub struct Window {
    /// Its name.
    pub name: Symbol,
    /// Its content.
    pub comp: CompId,
    /// `title`, `width`, `min_width`, … as constant expressions.
    pub args: Vec<(Symbol, Expr)>,
    /// The title in other languages of the program, by their tags, where it is another one.
    pub titles: Vec<(Symbol, String)>,
}

/// How alike targets must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Fidelity {
    /// Follow each platform.
    Native,
    /// Same theme and layout, platform text rendering.
    #[default]
    Balanced,
    /// Same pixels.
    Exact,
}

/// What release builds favor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Optimize {
    /// A bit of everything.
    #[default]
    Balanced,
    /// Running speed.
    Speed,
    /// Size of the program.
    Size,
    /// Memory while running.
    Memory,
}
