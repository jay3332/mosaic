//! Values of running programs.
//!
//! A [`Value`] takes 16 bytes. Large ones are shared and copied when they are changed while shared, so cloning is always
//! cheap. A value says what it is, but not its exact type: `px` and `float` are both [`Value::Float`], and a tuple is a
//! struct without names. Code that has to know gets the type from the program.
//!
//! | Mosaic | Here |
//! |---|---|
//! | `void` | [`Value::Void`] |
//! | integers up to 64 bits with a sign, `ByteSize` | [`Value::Int`] |
//! | `uint64` | [`Value::UInt64`] |
//! | `float`, `float32`, other dimensions | [`Value::Float`] |
//! | `T?` | [`Value::None`], or the value itself; [`Value::Some`] only around another empty optional |
//! | tuples, structs | [`Value::Struct`] with the parts in the order of their declaration |
//! | enums | [`Value::Enum`] with the number of the case |
//! | `Lanes<T>` | [`Value::List`] |

mod compare;
mod differs;
mod fields;
mod func;
mod list;
mod map;
mod show;

use std::fmt;
use std::rc::Rc;

use mosaic_ir::ThemeId;
use mosaic_scene::{NodeId, Str};

pub use compare::{compare, equal, hash, identical, same_key, unchanged};
pub(crate) use compare::{
    equal_or_shared, float_bits, identical_at_a_look, identical_in, same_image,
};
pub use differs::{Difference, Differs, differs};
pub use fields::Fields;
pub use func::{Block, Callee, Closure, View};
pub use list::{List, ListIter, MOST_BYTES, MOST_ITEMS, room_for};
pub use map::{Map, Set};
pub use show::show;

use crate::instance::Scope;
use crate::task::Task;

/// A value.
#[derive(Clone, Default)]
pub enum Value {
    /// `void`
    #[default]
    Void,
    /// `none`
    None,
    /// `bool`
    Bool(bool),
    /// Every integer type except `uint64`, and `ByteSize`.
    Int(i64),
    /// `uint64`
    UInt64(u64),
    /// `float`, `float32` and every dimension except `ByteSize`.
    Float(f64),
    /// `char`
    Char(char),
    /// `0xRRGGBBAA`
    Color(u32),
    /// `string`
    Str(Str),
    /// An optional that holds a value that is itself an empty optional: `some(none)`, `some(some(none))`. Use
    /// [`Value::some`] and [`Value::into_option`], which know when it is needed.
    Some(Rc<Value>),
    /// A struct or tuple.
    Struct(Fields),
    /// An enum: the number of its case, and the payload.
    Enum(u32, Fields),
    /// `List<T>`
    List(List),
    /// `Map<K, V>`
    Map(Map),
    /// `Set<T>`
    Set(Set),
    /// A function.
    Func(Rc<Closure>),
    /// `View`
    View(Rc<View>),
    /// `image`
    Image(Rc<Image>),
    /// `Theme`
    Theme(Theme),
    /// A task.
    Task(Rc<Task>),
    /// An instance of a service.
    Service(Rc<Scope>),
    /// A value of a type that only the library can look into, or a foreign one.
    Handle(Rc<Handle>),
}

/// Something of a type that programs can't look into.
#[derive(Clone, Debug, PartialEq)]
pub enum Handle {
    /// The `Canvas` of the `draw` that runs; see [`crate::Cx::canvas`].
    Canvas,
    /// A `Child` of the `layout` that runs, by position; see [`crate::Cx::children`].
    Child(ChildHandle),
    /// `Layer`: what is behind the effect whose `pixel` runs; see [`crate::Cx::behind`].
    Behind,
    /// `TestView`: the number of the window, which is another one after a `restart`.
    TestView(std::cell::Cell<u32>),
    /// `Found`: a node of the window of a test.
    Found {
        /// Number of the window.
        window: u32,
        /// The node.
        node: NodeId,
    },
    /// What a foreign function gave: an address or number that means something to it, and whether it is still open.
    Extern {
        /// As the foreign side knows it.
        raw: u64,
        /// It wasn't closed yet.
        open: std::cell::Cell<bool>,
    },
}

/// A child of a `layout`.
#[derive(Clone, Debug, PartialEq)]
pub struct ChildHandle {
    /// Which of the children.
    pub index: u32,
    /// Its size after `place`, in px.
    pub size: std::cell::Cell<(f64, f64)>,
}

/// A look: a theme, seen as light or dark.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Theme {
    /// Which.
    pub id: ThemeId,
    /// `theme.dark` and `theme.light`; otherwise what the theme says itself.
    pub dark: Option<bool>,
}

/// A picture.
#[derive(Clone)]
pub enum Image {
    /// `image.url`
    Url(Str),
    /// `image.bytes`
    Bytes(List),
    /// `image.pixels`: how many are in a row, and their colors.
    Pixels(i32, List),
    /// `image.values`: how many are in a row, and all of them.
    Values(i32, List),
    /// `asset`: a file of the program.
    Asset(Str),
    /// What a player with this number shows, or the camera for [`Image::CAMERA`]. It is the same picture while it moves.
    Live(i32),
}

impl Image {
    /// What the camera sees. Players begin with 1.
    pub const CAMERA: i32 = 0;
}

/// What is shared, for changing it. The same as [`Rc::make_mut`], but nothing here has weak references, and copying is out of the way.
#[inline]
fn own<T: Clone>(shared: &mut Rc<T>) -> &mut T {
    #[cold]
    #[inline(never)]
    fn copy<T: Clone>(shared: &mut Rc<T>) {
        *shared = Rc::new(T::clone(shared));
    }
    if Rc::get_mut(shared).is_none() {
        copy(shared);
    }
    Rc::get_mut(shared).expect("a copy belongs to nobody else")
}

impl Value {
    /// Text.
    pub fn str(text: &str) -> Self {
        Self::Str(Str::new(text))
    }

    /// `some(value)`
    pub fn some(value: Self) -> Self {
        match value {
            Self::None | Self::Some(_) => Self::Some(Rc::new(value)),
            value => value,
        }
    }

    /// An optional of a type that isn't one itself, or of one.
    pub fn option(value: Option<Self>) -> Self {
        value.map_or(Self::None, Self::some)
    }

    /// The value in an optional.
    pub fn into_option(self) -> Option<Self> {
        match self {
            Self::None => None,
            Self::Some(inner) => Some(Rc::unwrap_or_clone(inner)),
            value => Some(value),
        }
    }

    /// A struct or tuple.
    pub fn structure<const N: usize>(parts: [Self; N]) -> Self {
        Self::Struct(Fields::from(parts))
    }

    /// Stands for a struct that nobody may hear of. No struct is an enum, so [`show`] and [`Data`](crate::data::Data) know it and write `•••`. It has
    /// the struct in it, so that two of them are only equal if nothing has changed.
    pub(crate) fn hidden(value: &Self) -> Self {
        Self::case(0, [value.clone()])
    }

    /// An enum case with a payload.
    pub fn case<const N: usize>(case: u32, payload: [Self; N]) -> Self {
        Self::Enum(case, Fields::from(payload))
    }

    /// `.ok(value)` of a `Result`. For a `Result<void, E>`, `value` is [`Value::Void`].
    pub fn ok(value: Self) -> Self {
        Self::case(0, [value])
    }

    /// `.error(error)` of a `Result`.
    pub fn error(error: Self) -> Self {
        Self::case(1, [error])
    }

    /// A list.
    pub fn list(items: Vec<Self>) -> Self {
        Self::List(List::from(items))
    }

    /// A list of `uint8`.
    pub fn bytes(bytes: Vec<u8>) -> Self {
        Self::List(List::from(bytes))
    }

    /// What it is, for messages about programs that aren't what the checker makes.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Void => "void",
            Self::None => "none",
            Self::Bool(_) => "a bool",
            Self::Int(_) | Self::UInt64(_) => "an integer",
            Self::Float(_) => "a float",
            Self::Char(_) => "a char",
            Self::Color(_) => "a color",
            Self::Str(_) => "a string",
            Self::Some(_) => "an optional",
            Self::Struct(_) => "a struct",
            Self::Enum(..) => "an enum",
            Self::List(_) => "a list",
            Self::Map(_) => "a map",
            Self::Set(_) => "a set",
            Self::Func(_) => "a function",
            Self::View(_) => "a view",
            Self::Image(_) => "an image",
            Self::Theme(_) => "a theme",
            Self::Task(_) => "a task",
            Self::Service(_) => "a service",
            Self::Handle(_) => "a handle",
        }
    }
}

/// Declares functions that look into a value of a known type. They panic for others: the checker has made sure of types.
macro_rules! accessors {
    ($($(#[$meta:meta])* $name:ident: $pattern:pat => $result:expr, $ty:ty;)*) => {
        impl Value {
            $($(#[$meta])*
            ///
            /// # Panics
            /// When it is something else.
            #[inline]
            #[track_caller]
            pub fn $name(&self) -> $ty {
                match self {
                    $pattern => $result,
                    other => wrong(other, stringify!($name)),
                }
            })*
        }
    };
}

#[cold]
#[track_caller]
fn wrong(value: &Value, wanted: &str) -> ! {
    panic!(
        "{} instead of {}",
        value.kind(),
        wanted.trim_start_matches("as_")
    )
}

#[cold]
#[track_caller]
fn no_part(at: usize) -> ! {
    panic!("no part {at} in a struct")
}

accessors! {
    /// The value of a `bool`.
    as_bool: Value::Bool(v) => *v, bool;
    /// The value of an integer type other than `uint64`.
    as_int: Value::Int(v) => *v, i64;
    /// The value of a `uint64`.
    as_uint64: Value::UInt64(v) => *v, u64;
    /// The value of a `float` or dimension.
    as_float: Value::Float(v) => *v, f64;
    /// The value of a `char`.
    as_char: Value::Char(v) => *v, char;
    /// The value of a `Color`.
    as_color: Value::Color(v) => *v, u32;
    /// The text.
    as_str: Value::Str(v) => v, &Str;
    /// The parts of a struct or tuple.
    as_struct: Value::Struct(v) => v.as_slice(), &[Value];
    /// The number of an enum's case.
    as_case: Value::Enum(case, _) => *case, u32;
    /// The payload of an enum's case.
    as_payload: Value::Enum(_, payload) => payload.as_slice(), &[Value];
    /// The list.
    as_list: Value::List(v) => v, &List;
    /// The map.
    as_map: Value::Map(v) => v, &Map;
    /// The set.
    as_set: Value::Set(v) => v, &Set;
    /// The picture.
    as_image: Value::Image(v) => v, &Rc<Image>;
    /// The theme.
    as_theme: Value::Theme(v) => *v, Theme;
    /// The instance of a service.
    as_service: Value::Service(v) => v, &Rc<Scope>;
    /// The function.
    as_func: Value::Func(v) => v, &Rc<Closure>;
    /// The handle.
    as_handle: Value::Handle(v) => v, &Handle;
    /// A task.
    as_task: Value::Task(v) => v, &Rc<Task>;
}

impl Value {
    /// The list, for changing it.
    ///
    /// # Panics
    /// When it is something else.
    #[track_caller]
    pub fn list_mut(&mut self) -> &mut List {
        match self {
            Self::List(list) => list,
            other => wrong(other, "list"),
        }
    }

    /// The map, for changing it.
    ///
    /// # Panics
    /// When it is something else.
    #[track_caller]
    pub fn map_mut(&mut self) -> &mut Map {
        match self {
            Self::Map(map) => map,
            other => wrong(other, "map"),
        }
    }

    /// The set, for changing it.
    ///
    /// # Panics
    /// When it is something else.
    #[track_caller]
    pub fn set_mut(&mut self) -> &mut Set {
        match self {
            Self::Set(set) => set,
            other => wrong(other, "set"),
        }
    }

    /// Where the parts of the value are in memory and how many values share them, if there can be anything in them that refers to instances.
    pub(crate) fn shared(&self) -> Option<(usize, usize)> {
        fn at<T>(shared: &Rc<T>) -> (usize, usize) {
            (Rc::as_ptr(shared).addr(), Rc::strong_count(shared))
        }
        match self {
            Self::Some(inner) => Some(at(inner)),
            Self::Struct(parts) | Self::Enum(_, parts) => parts.shared(),
            Self::List(list) => list.shared(),
            Self::Map(map) => map.shared(),
            Self::Set(set) => set.shared(),
            Self::Func(closure) => Some(at(closure)),
            Self::View(view) => Some(at(view)),
            _ => None,
        }
    }

    /// A part of a struct or tuple.
    ///
    /// # Panics
    /// When it is something else, or has no such part.
    #[inline]
    #[track_caller]
    pub(crate) fn part(&self, at: usize) -> &Value {
        match self {
            Self::Struct(parts) => match parts.part(at) {
                Some(part) => part,
                None => no_part(at),
            },
            other => wrong(other, "struct"),
        }
    }

    /// The same for changing it. The parts are copied first if they are shared.
    ///
    /// # Panics
    /// When it is something else, or has no such part.
    #[inline]
    #[track_caller]
    pub(crate) fn part_mut(&mut self, at: usize) -> &mut Value {
        match self {
            Self::Struct(parts) => match parts.part_mut(at) {
                Some(part) => part,
                None => no_part(at),
            },
            other => wrong(other, "struct"),
        }
    }

    /// The parts of a struct or tuple, with perhaps [`Value::Void`] after the last one.
    ///
    /// # Panics
    /// When it is something else.
    #[inline]
    #[track_caller]
    pub(crate) fn places(&self) -> &[Self] {
        match self {
            Self::Struct(parts) => parts.places(),
            other => wrong(other, "struct"),
        }
    }

    /// The same for changing them. They are copied first if they are shared.
    ///
    /// # Panics
    /// When it is something else.
    #[inline]
    #[track_caller]
    pub(crate) fn places_mut(&mut self) -> &mut [Self] {
        match self {
            Self::Struct(parts) => parts.places_mut(),
            other => wrong(other, "struct"),
        }
    }

    /// Puts another value here. What was here is mostly something that nobody counts, and then there is nothing to let go of.
    #[inline]
    pub(crate) fn put(&mut self, value: Self) {
        match self {
            Self::Void
            | Self::None
            | Self::Bool(_)
            | Self::Int(_)
            | Self::UInt64(_)
            | Self::Float(_)
            | Self::Char(_)
            | Self::Color(_) => std::mem::forget(std::mem::replace(self, value)),
            _ => *self = value,
        }
    }

    /// Takes the value, leaving [`Value::Void`].
    #[inline]
    pub fn take(&mut self) -> Self {
        std::mem::take(self)
    }
}

macro_rules! from {
    ($($ty:ty => |$v:ident| $e:expr;)*) => {
        $(impl From<$ty> for Value {
            fn from($v: $ty) -> Self { $e }
        })*
    };
}
from! {
    bool => |v| Self::Bool(v);
    i32 => |v| Self::Int(v.into());
    i64 => |v| Self::Int(v);
    u8 => |v| Self::Int(v.into());
    u64 => |v| Self::UInt64(v);
    f64 => |v| Self::Float(v);
    char => |v| Self::Char(v);
    Str => |v| Self::Str(v);
    &str => |v| Self::str(v);
    String => |v| Self::Str(Str::from(v));
    List => |v| Self::List(v);
    Map => |v| Self::Map(v);
    Set => |v| Self::Set(v);
    Vec<Self> => |v| Self::list(v);
    Option<Self> => |v| Self::option(v);
}

/// The same as [`identical`], which is what tests want: NaN is itself, and `0.0` isn't `-0.0`.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        identical(self, other)
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Void => f.write_str("void"),
            Self::None => f.write_str("none"),
            Self::Bool(v) => v.fmt(f),
            Self::Int(v) => v.fmt(f),
            Self::UInt64(v) => v.fmt(f),
            Self::Float(v) => f.write_str(&mosaic_ir::const_intrinsics::float_to_string(*v)),
            Self::Char(v) => v.fmt(f),
            Self::Color(v) => f.write_str(&mosaic_ir::const_intrinsics::color_hex(*v)),
            Self::Str(v) => v.fmt(f),
            Self::Some(v) => write!(f, "some({v:?})"),
            Self::Struct(parts) => tuple(f, parts.as_slice()),
            Self::Enum(case, payload) => {
                write!(f, ".{case}")?;
                if payload.is_empty() {
                    Ok(())
                } else {
                    tuple(f, payload.as_slice())
                }
            }
            Self::List(list) => f.debug_list().entries(list.iter()).finish(),
            Self::Map(map) => f.debug_map().entries(map.iter()).finish(),
            Self::Set(set) => f.debug_set().entries(set.iter()).finish(),
            Self::Image(image) => match &**image {
                Image::Url(url) => write!(f, "image.url({url:?})"),
                Image::Bytes(bytes) => write!(f, "image.bytes({} bytes)", bytes.len()),
                Image::Pixels(width, colors) => {
                    write!(f, "image.pixels({} bytes, width: {width})", colors.len())
                }
                Image::Values(width, values) => {
                    write!(f, "image.values({} numbers, width: {width})", values.len())
                }
                Image::Asset(path) => write!(f, "asset({path:?})"),
                &Image::Live(Image::CAMERA) => write!(f, "camera.picture"),
                Image::Live(line) => write!(f, "the picture of player {line}"),
            },
            Self::Theme(theme) => theme.fmt(f),
            Self::Handle(handle) => handle.fmt(f),
            other => f.write_str(other.kind()),
        }
    }
}

fn tuple(f: &mut fmt::Formatter<'_>, parts: &[Value]) -> fmt::Result {
    let mut tuple = f.debug_tuple("");
    for part in parts {
        tuple.field(part);
    }
    tuple.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small() {
        assert_eq!(size_of::<Value>(), 16);
        assert_eq!(size_of::<Option<Value>>(), 16);
        assert_eq!(size_of::<Result<Value, crate::Trap>>(), 16);
    }

    #[test]
    fn optionals_of_optionals() {
        let none = Value::None;
        let some_none = Value::some(none.clone());
        let some_some_none = Value::some(some_none.clone());
        let some_some_1 = Value::some(Value::some(Value::Int(1)));
        assert!(!identical(&none, &some_none) && !identical(&some_none, &some_some_none));
        assert_eq!(some_some_none.into_option(), Some(some_none.clone()));
        assert_eq!(some_none.into_option(), Some(Value::None));
        assert_eq!(none.into_option(), None);
        assert_eq!(
            some_some_1.into_option().unwrap().into_option(),
            Some(Value::Int(1))
        );
    }
}
