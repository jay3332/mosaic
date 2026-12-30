//! What a C file is made of, and what each piece needs before it.
//!
//! Generating the text for something adds the [`Item`]s to a [`Needs`] that this text uses. A file has its functions, and everything
//! that follows from their needs, and nothing else.

use crate::maps::HashSet;

use mosaic_base::Symbol;
use mosaic_ir::style::StyleId;
use mosaic_ir::{
    CellId, CompId, ContextId, EnumId, FuncId, GlobalId, KernelId, OpaqueId, RefinedId, ServiceId,
    StructId, TokenId, TyId,
};

/// Something that is made for every type that needs it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Op {
    /// Adds an owner to every part.
    Keep,
    /// Takes an owner from every part.
    Drop,
    /// `==`
    Eq,
    /// Is the same key: like `==`, but NaN is the same as NaN.
    SameKey,
    /// Is exactly the same, as cells are compared: the order in maps and the sign of zero count too. A function is another one each time,
    /// because what it reads can be different now.
    Same,
    /// The same for what an `async computed` depends on, for which a function never counts as changed.
    Unchanged,
    /// The hash of a key.
    Hash,
    /// Comes before or after: -1, 0, 1, or 2 when neither is true.
    Order,
    /// Writes JSON.
    Write,
    /// Reads JSON.
    Read,
    /// Writes a key of an object in JSON.
    WriteKey,
    /// Reads a key of an object in JSON.
    ReadKey,
    /// Writes the entries of a map as a part of an object: those of a `Rest`.
    WriteRest,
    /// Reads such an entry into the map.
    ReadRest,
    /// Reads a whole text, and gives a `Result`.
    Decode,
    /// Packs a value for a function in Rust or JavaScript.
    Pack,
    /// Takes a value that such a function gives.
    Unpack,
    /// Writes a value for people who look for mistakes. For tests of this crate.
    Show,
    /// Writes a value as a program would, for `expect` in tests.
    Tell,
    /// Shows what a value owns, for finding circles.
    See,
    /// Marks what a value owns, before another thread gets it.
    Mark,
    /// Gives the scene all numbers in a value.
    Numbers,
}

impl Op {
    /// As in `Point_eq`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Drop => "drop",
            Self::Eq => "eq",
            Self::SameKey => "same_key",
            Self::Same => "same",
            Self::Unchanged => "unchanged",
            Self::Hash => "hash",
            Self::Order => "order",
            Self::Write => "write",
            Self::Read => "read",
            Self::WriteKey => "write_key",
            Self::ReadKey => "read_key",
            Self::WriteRest => "write_rest",
            Self::ReadRest => "read_rest",
            Self::Decode => "decode",
            Self::Pack => "pack",
            Self::Unpack => "unpack",
            Self::Show => "show",
            Self::Tell => "tell",
            Self::See => "see",
            Self::Mark => "mark",
            Self::Numbers => "numbers",
        }
    }
}

/// A piece of a C file outside of the functions of the program.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Item {
    /// The type itself, with `T_keep`, `T_drop`, `T_copy` and `T_set`.
    Type(TyId),
    /// The box of a type.
    Box(TyId),
    /// `T_type`: how a collection handles its items.
    Kind(TyId),
    /// `T_keep_some` and the others for an optional pointer, given its type without the `?`.
    Some(TyId),
    /// `T_eq` and the like.
    Op(TyId, Op),
    /// The same for two pointers to values, for macros of the core.
    At(TyId, Op),
    /// `T_drop_result`, for the results of tasks that nobody takes.
    ResultDrop(TyId),
    /// `T_keys`, `T_values` and `T_list` of a map or set, with the type of the list.
    MapList(TyId, MapPart, TyId),
    /// The value that a field gets when a JSON object doesn't have it.
    Default(StructId, u32),
    /// The same for a part of a case, with the numbers of both.
    PartDefault(EnumId, u32, u32),
    /// Constants for the cases of an enum.
    Cases(EnumId),
    /// A string that is written in the program.
    Text(Symbol),
    /// The tables of the program's languages.
    Languages,
    /// The function that gives the locale of the person, a `Locale` of the library.
    LocaleHere(TyId),
    /// A function.
    Func(FuncId),
    /// A function as a value without captures.
    FuncValue(FuncId),
    /// The struct of a function value with captures.
    Closure(FuncId),
    /// How to end a function value with captures that is kept.
    ClosureKind(FuncId),
    /// A constant of the program.
    Global(GlobalId),
    /// A kernel for many values at once. The bits say which parameters are lists.
    Kernel(KernelId, u32),
    /// The version of a function on lanes for processors with registers of 32 bytes.
    Wide(FuncId),
    /// The function that asks whether a value is of a refinement type whose condition can stop.
    Accepts(RefinedId),
    /// The function that calls a foreign one.
    Extern(FuncId),
    /// The function that foreign code calls for function values of this type.
    Callback(TyId),
    /// The functions that close a handle, and end its calls.
    Close(OpaqueId),
    /// The kind of an operation of the platform that gives this type.
    Operation(TyId),
    /// How `map_async` calls a function of this type with items of a list.
    MapAsync(TyId),
    /// How `first` calls a function of this type.
    First(TyId),
    /// How a work in the background with a function of this type runs.
    Work(TyId),
    /// The function that marks what a work has captured, before another thread gets it.
    WorkMark(FuncId),
    /// The function that sorts a list of this type with a function value of that one, or just with this function.
    Sort(TyId, TyId, Option<FuncId>),
    /// How several threads do a loop, by the function that does a piece.
    Pieces(FuncId),
    /// The names of the structs of a component.
    InstName(CompId),
    /// The structs of a component: its instances and blocks.
    Inst(CompId),
    /// The functions of a component, or of the block of its views with this number.
    Frame(CompId, u32),
    /// The function that gives a computed cell.
    Computed(CompId, CellId),
    /// The function that gives a property of a component another value.
    Setter(CompId, CellId),
    /// The function that gives the value which a property has when nobody says one, where that needs more than an expression.
    Usual(CompId, CellId),
    /// How a block of the views of a component is shown as a view value: the names for the functions of the frame with this number.
    Shown(CompId, u32),
    /// The same block, which has no parameters, as a function that gives the view.
    Lazy(CompId, u32),
    /// The style of the box that stands in for the root view of a component while its size isn't known.
    StandIn(CompId),
    /// How a component is shown as a view value.
    Made(CompId),
    /// The services that a test gives to this component, which was made for a `render` or a `with`.
    Level(CompId),
    /// The function that finds a service for an instance, or makes the one of the whole program.
    Service(ServiceId),
    /// The functions of a service that has several implementations.
    Calls(ServiceId),
    /// The same as a table, for one implementation.
    Table(CompId),
    /// What is known about a context where it is used.
    Context(ContextId),
    /// A static style.
    Style(StyleId),
    /// The values of a token in every theme, for code.
    Token(TokenId),
    /// The description of the program for the library, and its `main`.
    App,
    /// The function that gives the view of a route.
    Routes,
    /// The numbers of the tokens that styles and nodes name.
    Tokens,
}

/// What a list is made of.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum MapPart {
    /// `m.keys`, or `s.to_list()`
    Keys,
    /// `m.values`
    Values,
}

/// Items in the order in which they were first needed.
#[derive(Clone, Default, Debug)]
pub struct Needs {
    list: Vec<Item>,
    seen: HashSet<Item>,
}

impl Needs {
    /// Something needs `item`.
    pub fn add(&mut self, item: Item) {
        if self.seen.insert(item) {
            self.list.push(item);
        }
    }
    /// Whether something needs `item` already.
    pub fn has(&self, item: Item) -> bool {
        self.seen.contains(&item)
    }
    /// Every item once.
    pub fn iter(&self) -> impl Iterator<Item = Item> + '_ {
        self.list.iter().copied()
    }
    /// Adds what others need.
    pub fn extend(&mut self, other: &Self) {
        for item in other.iter() {
            self.add(item);
        }
    }
}
