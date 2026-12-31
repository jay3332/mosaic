//! The types of `mosaic.h`, as Rust sees them. `tests/layout.rs` compares sizes and places of fields with what a C compiler makes of the
//! header.

use std::ffi::{c_char, c_void};
use std::mem::offset_of;
use std::ptr;

/// The number of the interface that this library speaks: `MOS_INTERFACE`.
pub const INTERFACE: u32 = 72;

/// How many owners a block has that is never counted or freed: `MOS_STATIC`.
pub const STATIC: u32 = u32::MAX;

/// `none` of an optional enum without payloads: `MOS_NO_CASE`.
pub const NO_CASE: u8 = u8::MAX;

/// `mos_text`: the bytes follow.
#[repr(C)]
pub struct Text {
    /// How many owners.
    pub owners: u32,
    /// Length in bytes.
    pub bytes: u32,
    /// Length in characters.
    pub chars: u32,
}

/// `mos_str`
pub type TextRef = *mut Text;

/// The bytes of a string that the program lends.
///
/// # Safety
/// `text` is a string of the program, or null, which is the empty one. The program keeps it while the result is used.
pub unsafe fn borrow<'a>(text: TextRef) -> &'a str {
    if text.is_null() {
        return "";
    }
    // SAFETY: as many bytes as it says follow the header, and strings of programs are UTF-8.
    unsafe {
        let bytes = std::slice::from_raw_parts(text.add(1).cast::<u8>(), (*text).bytes as usize);
        std::str::from_utf8_unchecked(bytes)
    }
}

/// `mos_list`: the items follow.
#[repr(C)]
pub struct List<T> {
    /// How many owners.
    pub owners: u32,
    /// How many items.
    pub count: u32,
    /// How many fit.
    pub room: u32,
    /// Always 0.
    pub unused: u32,
    /// The items start here.
    pub at: [T; 0],
}

impl<T> List<T> {
    /// The items of a list that a program lends.
    ///
    /// # Safety
    /// `list` points to a list of the program whose items are of this type. It isn't changed as long as the result is used.
    pub unsafe fn items<'a>(list: *const Self) -> &'a [T] {
        // SAFETY: as many items as `count` says follow the header. The empty list is only a header, for items of every type, so it can be at a
        // place where such items can't be.
        unsafe {
            let count = list.byte_add(offset_of!(Self, count)).cast::<u32>().read() as usize;
            if count == 0 {
                return &[];
            }
            std::slice::from_raw_parts((&raw const (*list).at).cast::<T>(), count)
        }
    }
}

/// `mos_map`: the entries follow.
#[repr(C)]
pub struct Map<E> {
    /// How many owners.
    pub owners: u32,
    /// How many entries.
    pub count: u32,
    /// The same with gaps, where an entry was removed.
    pub used: u32,
    /// How many fit.
    pub room: u32,
    /// Size of the table less one, or 0 without a table.
    pub mask: u32,
    /// Always 0.
    pub unused: u32,
    /// The entries start here.
    pub at: [E; 0],
}

/// `mos_dict_entry`
#[repr(C)]
pub struct DictEntry {
    /// 0 is a gap.
    pub hash: u32,
    /// The key.
    pub key: TextRef,
    /// The value.
    pub value: TextRef,
}

/// `mos_dict`, a `Map<string, string>`
pub type Dict = *mut Map<DictEntry>;

/// `mos_type`: how a list or map handles its items.
#[repr(C)]
pub struct Type {
    /// Size of one.
    pub size: u32,
    /// Adds an owner to each of some neighbors.
    pub keep: Option<unsafe extern "C" fn(items: *const c_void, count: u32)>,
    /// Takes one away.
    pub drop: Option<unsafe extern "C" fn(items: *mut c_void, count: u32)>,
}

/// `mos_opt_f64`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OptF64 {
    /// Without meaning if there is none.
    pub value: f64,
    /// Whether there is one.
    pub has: bool,
}

impl OptF64 {
    /// As the scene takes it.
    pub fn get(self) -> Option<f32> {
        self.has.then_some(self.value as f32)
    }
}

/// `mos_point`
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// To the right.
    pub x: f64,
    /// Down.
    pub y: f64,
}

/// `mos_size`, and `mos_limits`
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// Width in px.
    pub width: f64,
    /// Height in px.
    pub height: f64,
}

/// `mos_rect`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rect {
    /// Left side.
    pub x: f64,
    /// Upper side.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

/// `mos_extent`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Extent {
    /// `auto`, `hug`, a weight, a length or a part.
    pub tag: u8,
    /// How much.
    pub value: f64,
}

/// `mos_text_size`
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextSize {
    /// The width of the widest line in px.
    pub width: f64,
    /// The height of all lines.
    pub height: f64,
    /// How many there are.
    pub lines: i32,
}

/// `mos_font`
#[repr(C)]
pub struct Font {
    /// Family name.
    pub family: TextRef,
    /// Size in px.
    pub size: f64,
    /// Height of a line.
    pub line: f64,
    /// 100 to 900.
    pub weight: i32,
    /// Extra space between characters.
    pub tracking: f64,
    /// Slanted.
    pub italic: bool,
    /// Digits of equal width.
    pub tabular: bool,
    /// Letters and signs that are drawn as one.
    pub ligatures: bool,
}

/// `mos_stop_at`
#[repr(C)]
pub struct Stop {
    /// `0xRRGGBBAA`
    pub color: u32,
    /// From 0 to 1.
    pub at: f64,
}

/// `mos_paint`
#[repr(C)]
pub struct Paint {
    /// Which part of `value` counts.
    pub tag: u8,
    /// The payload.
    pub value: PaintValue,
}

/// The payload of a [`Paint`].
#[repr(C)]
pub union PaintValue {
    /// Tag 0.
    pub solid: u32,
    /// Tag 1.
    pub linear: Linear,
    /// Tags 2 and 3.
    pub round: Round,
    /// Tag 4.
    pub layers: *const List<Paint>,
    /// Tag 5.
    pub picture: *mut Image,
}

/// `.linear`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Linear {
    /// In degrees.
    pub angle: f64,
    /// Colors on the way.
    pub stops: *const List<Stop>,
}

/// `.radial` and `.conic`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Round {
    /// Center.
    pub x: f64,
    /// Center.
    pub y: f64,
    /// Radius or angle.
    pub reach: f64,
    /// Colors on the way.
    pub stops: *const List<Stop>,
}

/// `mos_shadow_layer`
#[repr(C)]
pub struct ShadowLayer {
    /// To the right.
    pub x: f64,
    /// Down.
    pub y: f64,
    /// How soft.
    pub blur: f64,
    /// How much larger than the box.
    pub spread: f64,
    /// `0xRRGGBBAA`
    pub color: u32,
    /// Inside of the box.
    pub inset: bool,
}

/// `mos_shadow`
#[repr(C)]
pub struct Shadow {
    /// The first one is on top.
    pub layers: *const List<ShadowLayer>,
}

/// `mos_motion`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Motion {
    /// Which part of `value` counts. 0 is `instant`, without any.
    pub tag: u8,
    /// The payload.
    pub value: MotionValue,
}

/// The payload of [`Motion`].
#[repr(C)]
#[derive(Clone, Copy)]
pub union MotionValue {
    /// Tag 1: duration, x1, y1, x2, y2, delay.
    pub curve: [f64; 6],
    /// Tag 2: stiffness, damping, mass, delay.
    pub spring: [f64; 4],
    /// Tag 3.
    pub steps: Steps,
}

/// `steps` of [`Motion`].
#[repr(C)]
#[derive(Clone, Copy)]
#[allow(missing_docs)] // As in `std/core/style.mos`.
pub struct Steps {
    pub count: i32,
    pub duration: f64,
    pub delay: f64,
}

/// `T?`, for types without a spare value.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Opt<T> {
    /// Only means something if there is one.
    pub value: T,
    /// Whether there is one.
    pub has: bool,
}

impl<T> Opt<T> {
    /// The value, if there is one.
    pub const fn get(&self) -> Option<&T> {
        if self.has { Some(&self.value) } else { None }
    }
}

/// `mos_motions`
#[repr(C)]
#[derive(Clone, Copy)]
#[allow(missing_docs)] // As in `std/core/style.mos`.
pub struct Motions {
    pub all: Opt<Motion>,
    pub place: Opt<Motion>,
    pub size: Opt<Motion>,
    pub color: Opt<Motion>,
    pub opacity: Opt<Motion>,
}

/// `mos_offset`
#[repr(C)]
#[derive(Clone, Copy)]
#[allow(missing_docs)] // As in `std/core/style.mos`.
pub struct Offset {
    pub length: f64,
    pub part: f64,
}

/// `mos_transition`
#[repr(C)]
#[allow(missing_docs)] // As in `std/core/style.mos`.
pub struct Transition {
    pub opacity: f64,
    pub offset_x: Offset,
    pub offset_y: Offset,
    pub scale: f64,
    pub rotate: f64,
    pub collapse: bool,
    pub motion: Opt<Motions>,
    pub delay: f64,
    pub repeats: u8,
    pub with_parent: bool,
}

/// `mos_tracks`
#[repr(C)]
pub struct Tracks {
    /// Which part of `value` counts.
    pub tag: u8,
    /// The payload.
    pub value: TracksValue,
}

/// The payload of [`Tracks`].
#[repr(C)]
pub union TracksValue {
    /// Tag 0.
    pub count: i32,
    /// Tag 1, and tag 3 when columns in which nothing stands are left out.
    pub fit: FitTracks,
    /// Tag 2.
    pub list: *const List<Extent>,
}

/// The columns of [`Tracks`] that are as many as fit.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FitTracks {
    /// Each is at least this wide.
    pub min: f64,
    /// There are never more; 0 or less is no limit.
    pub most: i32,
}

/// `mos_icon`
#[repr(C)]
pub struct Icon {
    /// For tools.
    pub name: TextRef,
    /// Side of its canvas.
    pub size: f64,
    /// SVG path data.
    pub path: TextRef,
    /// Thickness of lines; 0 fills the path.
    pub stroke: f64,
    /// `FillRule`: 1 is `even_odd`.
    pub fill_rule: u8,
    /// Shown the other way round where the layout runs from right to left.
    pub mirrored: bool,
}

/// `mos_image`: a picture, which the program only counts.
#[repr(C)]
pub struct Image {
    /// How many owners.
    pub owners: u32,
    /// Which one it is.
    pub number: u32,
}

/// `mos_modifiers`
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(missing_docs)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub meta: bool,
}

/// `mos_pointer`
#[repr(C)]
#[allow(missing_docs)] // As in `std/core/input.mos`.
pub struct Pointer {
    pub position: Point,
    pub window_position: Point,
    pub view_size: Size,
    pub kind: u8,
    pub button: u8,
    pub pressure: f64,
    pub modifiers: Modifiers,
    pub id: i32,
    pub clicks: i32,
}

/// `mos_drag`
#[repr(C)]
#[allow(missing_docs)]
pub struct Drag {
    pub phase: u8,
    pub start: Point,
    pub position: Point,
    pub offset: Point,
    pub delta: Point,
    pub velocity: Point,
    pub size: Size,
    pub claimed: bool,
}

/// `mos_numbers`
#[repr(C)]
#[allow(missing_docs)]
pub struct Numbers {
    pub at: *const f32,
    pub count: u32,
}

/// `mos_place`
#[repr(C)]
#[allow(missing_docs)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// `mos_hit`
#[repr(C)]
#[allow(missing_docs)]
pub struct Hit {
    pub at: Place,
    pub scene_at: Place,
    pub normal: Place,
    pub pointer: Pointer,
}

/// A hit, or none.
#[repr(C)]
#[allow(missing_docs)]
pub struct Over {
    pub value: Hit,
    pub has: bool,
}

/// `mos_space_drag`
#[repr(C)]
#[allow(missing_docs)]
pub struct SpaceDrag {
    pub pointer: Drag,
    pub over: Over,
    pub began: Place,
    pub taken: Place,
    pub eye: Place,
    pub way: Place,
}

/// `mos_seen`
#[repr(C)]
#[allow(missing_docs)]
pub struct Seen {
    pub size: Size,
    pub middle: Place,
    pub radius: f64,
    pub height: f64,
    pub in_scroll: bool,
}

/// `mos_wheel`
#[repr(C)]
#[allow(missing_docs)]
pub struct Wheel {
    pub delta: Point,
    pub modifiers: Modifiers,
    pub position: Point,
}

/// `mos_key`
#[repr(C)]
#[allow(missing_docs)]
pub struct Key {
    pub named: u8,
    pub text: TextRef,
    pub modifiers: Modifiers,
    pub repeated: bool,
    pub command: bool,
    pub base: TextRef,
}

/// `mos_scroll_position`
#[repr(C)]
#[allow(missing_docs)]
pub struct ScrollPosition {
    pub offset: Point,
    pub viewport: Size,
    pub content: Size,
    pub goal: u8,
    pub name: TextRef,
    pub align: u8,
}

/// `mos_text_range`
#[repr(C)]
#[allow(missing_docs)]
pub struct TextRange {
    pub start: i32,
    pub end: i32,
    pub caret_first: bool,
}

/// `mos_file`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct File {
    /// Where it is, for the functions of `files`.
    pub path: TextRef,
    /// The last part of the path.
    pub name: TextRef,
    /// In bytes.
    pub size: i64,
    /// In ms since 1970.
    pub changed: OptF64,
    /// Whether it is a folder.
    pub is_folder: bool,
}

/// `mos_pull`
#[repr(C)]
#[allow(missing_docs)]
pub struct Pull {
    pub distance: f64,
    pub let_go: bool,
}

/// `mos_drop_item`
#[repr(C)]
pub struct DropItem {
    /// 0 is text, 1 a file, 2 a picture.
    pub tag: u8,
    /// What it is.
    pub value: DropValue,
}

/// The payload of a [`DropItem`].
#[repr(C)]
#[derive(Clone, Copy)]
pub union DropValue {
    /// Tag 0.
    pub text: TextRef,
    /// Tag 1.
    pub file: File,
    /// Tag 2: a PNG file.
    pub picture: *mut List<u8>,
}

/// `mos_prop`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Prop {
    /// Which property.
    pub prop: u8,
    /// [`CONST`], …
    pub from: u8,
    /// Kind of an extent.
    pub tag: u8,
    /// 0
    pub more: u8,
    /// A `float`, an `int32_t` or a `uint32_t`.
    pub bits: u32,
}

/// The value of a [`Prop`] is in it.
pub const CONST: u8 = 0;
/// It is one of [`App::constants`].
pub const LARGE: u8 = 1;
/// It is that of a token.
pub const TOKEN: u8 = 2;
/// It is in a slot of the node.
pub const SLOT: u8 = 3;

/// `mos_cond`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Cond {
    /// Which kind.
    pub what: u8,
    /// Interaction, slot, or how many parts.
    pub which: u8,
    /// Least width.
    pub from: f32,
    /// First width that is too large.
    pub below: f32,
}

/// `mos_rule`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rule {
    /// A condition with its parts.
    pub cond: *const Cond,
    /// What it sets.
    pub props: *const Prop,
    /// How many.
    pub count: u16,
}

/// `mos_style`
#[repr(C)]
pub struct Style {
    /// Properties in order.
    pub props: *const Prop,
    /// Later ones win.
    pub rules: *const Rule,
    /// How many properties.
    pub prop_count: u16,
    /// How many rules.
    pub rule_count: u8,
    /// How many slots.
    pub slot_count: u8,
    /// The number that this library gave it, or 0.
    pub id: u32,
}

/// `mos_handler`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Handler {
    /// Which event.
    pub event: u32,
    /// What to call with the `cx` of the node and the data of the event.
    pub call: unsafe extern "C" fn(cx: *mut c_void, data: *const c_void) -> bool,
}

/// What [`Bring`] gives a value to, with the hash of its key.
pub type Brought = unsafe extern "C" fn(with: *mut c_void, value: *const c_void, hash: u32) -> bool;
/// `bring` of `mos_node_carry`
pub type Bring = unsafe extern "C" fn(cx: *mut c_void, to: Brought, with: *mut c_void) -> bool;

/// `mos_take`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Take {
    /// The number of the type of what is carried, or -1 for files and text from other programs.
    pub what: i32,
    /// That of the item behind the new place, or 0.
    pub before: i32,
    /// It has a condition.
    pub is_asked: bool,
    /// Runs it, or only `asks` whether its condition holds.
    pub call: unsafe extern "C" fn(
        cx: *mut c_void,
        value: *const c_void,
        before: *const c_void,
        asks: bool,
    ) -> bool,
}

/// `mos_places`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Places {
    /// The numbers of a target.
    pub what: i32,
    /// See [`Take`].
    pub before: i32,
    /// The items carry it, and not only maybe.
    pub is_sure: bool,
}

/// `mos_item`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Item {
    /// The item.
    pub frame: *mut c_void,
    /// The frame that has the `for`.
    pub list: *mut c_void,
    /// The place of the `for` in it.
    pub pos: u32,
    /// Of the key, or 0.
    pub hash: u32,
    /// How many outermost nodes it has.
    pub nodes: u32,
    /// The last of them.
    pub node: u32,
}

impl Item {
    /// Before it is known.
    pub const NONE: Self = Self {
        frame: ptr::null_mut(),
        list: ptr::null_mut(),
        pos: 0,
        hash: 0,
        nodes: 0,
        node: 0,
    };
}

/// `mos_range`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Items {
    /// The first one.
    pub from: u32,
    /// The one after the last one.
    pub to: u32,
}

/// `items` of `mos_node_lazy`
pub type ItemsFn = unsafe extern "C" fn(cx: *mut c_void, ranges: *const Items, count: u32);
/// `paint` of `mos_node_draw`
pub type DrawFn =
    unsafe extern "C" fn(cx: *mut c_void, canvas: *mut crate::canvas::Canvas, size: Size);
/// `arrange` of `mos_node_arrange`
pub type ArrangeFn =
    unsafe extern "C" fn(cx: *mut c_void, children: *mut List<u32>, limits: Size) -> Size;

/// `mos_sight`: what a function for pixels sees. It only goes through the program.
#[repr(C)]
pub struct Sight {
    _private: [u8; 0],
}

/// `mos_shader_stop`: somewhere that a function for pixels can stop.
#[repr(C)]
pub struct ShaderStop {
    /// Name of the source file, or null.
    pub file: *const c_char,
    /// What `panic` was given, or null.
    pub message: *const c_char,
    /// The line there.
    pub line: u32,
}

/// `color` of `mos_shader`
pub type ColorFn = unsafe extern "C" fn(
    numbers: *const f32,
    sight: *const Sight,
    at: Point,
    size: Size,
    stop: *mut u32,
) -> u32;

/// `mos_shader`
#[repr(C)]
pub struct Shader {
    /// GLSL for vertices, or null.
    pub vertex: TextRef,
    /// GLSL for pixels, or null.
    pub fragment: TextRef,
    /// Metal, or null.
    pub metal: TextRef,
    /// The same function for processors.
    pub color: ColorFn,
    /// Where it can stop. Null in a finished program.
    pub stops: *const ShaderStop,
    /// A number that no other shader has.
    pub key: u64,
    /// How many `stops` there are.
    pub stop_count: u32,
    /// How many numbers the function reads.
    pub numbers: u32,
    /// How many pictures it reads.
    pub pictures: u32,
    /// Whether it sees what is behind it.
    pub is_effect: bool,
}

// SAFETY: it is a constant of the program, and so is everything that it points to.
unsafe impl Sync for Shader {}

/// `mos_path_command`
#[repr(C)]
pub struct PathCommand {
    /// Move, line, quad, cubic or close.
    pub tag: u8,
    /// As many as it needs.
    pub points: [Point; 3],
}

/// `mos_sprite`
#[repr(C)]
pub struct Sprite {
    /// Where it goes.
    pub rect: Rect,
    /// The part of the sheet, if it isn't all of it.
    pub part: Opt<Rect>,
    /// Whether left and right change places.
    pub mirrored: bool,
    /// Turned around its middle, in degrees.
    pub rotate: f64,
    /// `0.0..=1.0`
    pub opacity: f64,
    /// `0xRRGGBBAA`
    pub tint: u32,
}

/// `mos_stroke`
#[repr(C)]
pub struct Stroke {
    /// Thickness.
    pub width: f64,
    /// `0xRRGGBBAA`
    pub color: u32,
    /// `butt`, `round` or `square`.
    pub cap: u8,
    /// `miter`, `round` or `bevel`.
    pub join: u8,
    /// Lengths of dashes and gaps.
    pub dash: *const List<f64>,
    /// Where in the pattern the line starts.
    pub dash_offset: f64,
}

/// `mos_op`: something that a task waits for.
#[repr(C)]
pub struct Op {
    _private: [u8; 0],
}

/// `mos_socket_news`
#[repr(C)]
pub struct SocketNews {
    /// Open, offline, refused, failed, impossible, text, bytes, closed.
    pub what: u8,
    /// The status of a server that refuses, or why it has closed.
    pub code: i32,
    /// A message, or why something isn't possible.
    pub text: TextRef,
    /// A message.
    pub data: *mut List<u8>,
}

/// `mos_tape_news`
#[repr(C)]
pub struct TapeNews {
    /// A case of `What` of the library.
    pub what: u8,
    /// The recording that it is about.
    pub number: i32,
    /// A length or a place in ms.
    pub place: f64,
    /// The size of the picture of a video.
    pub width: f64,
    /// See `width`.
    pub height: f64,
    /// In words of the system.
    pub text: TextRef,
}

/// `mos_heard`
#[repr(C)]
pub struct Heard {
    /// A case of `Sense` of the library.
    pub what: u8,
    /// How loud it is, from 0 to 1.
    pub level: f64,
    /// How long it is, in ms.
    pub place: f64,
    /// All of it, as a WAV file.
    pub data: *mut List<u8>,
    /// In words of the system.
    pub text: TextRef,
}

/// `mos_camera_sees`
#[repr(C)]
pub struct CameraSees {
    /// A case of `Seen` of the library.
    pub what: u8,
    /// The size of what it sees.
    pub width: f64,
    /// See `width`.
    pub height: f64,
    /// Whether it looks at the person.
    pub is_front: bool,
    /// Whether there is one that looks away from the person.
    pub has_back: bool,
    /// See `has_back`.
    pub has_front: bool,
    /// In words of the system.
    pub text: TextRef,
}

/// `mos_shot`
#[repr(C)]
pub struct Shot {
    /// A JPEG file, or nothing.
    pub data: *mut List<u8>,
    /// The size of the photo.
    pub width: f64,
    /// See `width`.
    pub height: f64,
    /// Why there is none, in words of the system.
    pub text: TextRef,
}

/// `mos_located`
#[repr(C)]
pub struct Located {
    /// 0 for a place, 1 refused, 2 unsupported, 3 unavailable.
    pub what: i32,
    /// Degrees to the north.
    pub latitude: f64,
    /// Degrees to the east.
    pub longitude: f64,
    /// Meters around it.
    pub accuracy: f64,
    /// When it was measured, in ms since 1970.
    pub at: f64,
}

/// `mos_pad_news`
#[repr(C)]
#[allow(missing_docs)] // As in the header.
pub struct PadNews {
    /// Came, gone, down, up, unsupported, refused.
    pub what: u8,
    pub pad: i32,
    /// The button, or the kind of the gamepad.
    pub code: i32,
    pub name: TextRef,
    pub can_rumble: bool,
}

/// `mos_pad_state`
#[repr(C)]
#[derive(Default)]
#[allow(missing_docs)] // As in the header.
pub struct PadState {
    pub sticks: [f64; 4],
    pub triggers: [f64; 2],
    pub held: i32,
}

/// `mos_secret_told`
#[repr(C)]
pub struct SecretTold {
    /// Done, a text, nothing, unsupported, locked, refused, failed.
    pub what: u8,
    /// The secret, or why it has failed.
    pub text: TextRef,
}

/// `mos_converted`
#[repr(C)]
pub struct Converted {
    /// Done, unknown, broken, too large.
    pub what: u8,
    /// How many pixels are in a row.
    pub width: i32,
    /// What is broken.
    pub why: TextRef,
    /// The pixels, or a file.
    pub data: *mut List<u8>,
}

/// `mos_request`
#[repr(C)]
pub struct Request {
    /// The address.
    pub url: TextRef,
    /// GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS.
    pub method: u8,
    /// Names and values.
    pub headers: Dict,
    /// What is sent.
    pub body: *mut List<u8>,
    /// In ms.
    pub timeout: f64,
    /// Whether an answer that leads elsewhere is followed. The library only wants it in browsers.
    pub redirects: bool,
    /// How many bytes of the answer are wanted, at most 2^31 - 1.
    pub most: i32,
}

/// `mos_response`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Response {
    /// Any, or 0 for a redirect that a page isn't told more about.
    pub status: i32,
    /// Names in lower case, and values.
    pub headers: Dict,
    /// What came back.
    pub body: *mut List<u8>,
    /// The address that answered.
    pub url: TextRef,
    /// How long it was under way, in ms. In a browser it is 0.
    pub took: f64,
}

/// `mos_http_error`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HttpError {
    /// Offline, timeout, status, failed. Only the program itself makes a `status`.
    pub tag: u8,
    /// The payload.
    pub value: HttpErrorValue,
}

/// The payload of an [`HttpError`].
#[repr(C)]
#[derive(Clone, Copy)]
pub union HttpErrorValue {
    /// Tag 2.
    pub status: Status,
    /// Tag 3.
    pub failed: TextRef,
}

/// `.status(code, body)`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Status {
    /// The number.
    pub code: i32,
    /// What came with it.
    pub body: TextRef,
}

/// `mos_http_result`
#[repr(C)]
pub struct HttpResult {
    /// 0 is ok.
    pub tag: u8,
    /// The payload.
    pub value: HttpValue,
}

/// The payload of an [`HttpResult`].
#[repr(C)]
pub union HttpValue {
    /// Tag 0.
    pub ok: Response,
    /// Tag 1.
    pub error: HttpError,
}

/// `mos_http_part`
#[repr(C)]
pub struct HttpPart {
    /// 0 is ok.
    pub tag: u8,
    /// The payload.
    pub value: HttpPartValue,
}

/// The payload of an [`HttpPart`].
#[repr(C)]
pub union HttpPartValue {
    /// Tag 0.
    pub ok: *mut List<u8>,
    /// Tag 1.
    pub error: HttpError,
}

/// `mos_file_error`
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FileError {
    /// Not found, denied, failed, already exists.
    pub tag: u8,
    /// Why, for tag 2.
    pub failed: TextRef,
}

/// `mos_file_text`, `mos_file_bytes`, `mos_file_entries`: a result whose `ok` is one pointer.
#[repr(C)]
pub struct FileResult<T> {
    /// 0 is ok.
    pub tag: u8,
    /// The payload.
    pub value: FileValue<T>,
}

/// The payload of a [`FileResult`].
#[repr(C)]
pub union FileValue<T> {
    /// Tag 0.
    pub ok: *mut T,
    /// Tag 1.
    pub error: FileError,
}

/// `mos_file_entry`
#[repr(C)]
pub struct FileEntry {
    /// 0 is ok.
    pub tag: u8,
    /// The payload.
    pub value: FileEntryValue,
}

/// The payload of a [`FileEntry`].
#[repr(C)]
pub union FileEntryValue {
    /// Tag 0.
    pub ok: File,
    /// Tag 1.
    pub error: FileError,
}

/// `mos_file_done`
#[repr(C)]
pub struct FileDone {
    /// 0 is ok.
    pub tag: u8,
    /// Why not.
    pub error: FileError,
}

/// `mos_theme`
#[repr(C)]
pub struct Theme {
    /// For tools.
    pub name: *const c_char,
    /// Whether it is meant for dark surroundings.
    pub dark: bool,
    /// [`App::token_count`] of them.
    pub tokens: *const Prop,
}

/// `mos_laid`: what a theme makes of the one around it, where that isn't just the theme.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)] // As in the header.
pub struct Laid {
    pub around: u16,
    pub theme: u16,
    pub gives: u16,
}

/// `struct mos_frame`: a component that is shown.
#[repr(C)]
pub struct Frame {
    _private: [u8; 0],
}

/// `mos_window`
#[repr(C)]
#[allow(missing_docs)] // As in the header.
pub struct Window {
    pub name: *const c_char,
    pub open: Option<unsafe extern "C" fn(root: u32) -> *mut Frame>,
    pub title: TextRef,
    pub width: f64,
    pub height: f64,
    pub min_width: f64,
    pub min_height: f64,
    pub max_width: f64,
    pub max_height: f64,
}

/// `mos_app`
#[repr(C)]
#[allow(missing_docs)] // As in the header.
pub struct App {
    pub interface: u32,
    pub id: *const c_char,
    pub name: *const c_char,
    pub title: *const c_char,
    pub version: *const c_char,
    pub files: *const *const c_char,
    pub constants: *const *const c_void,
    pub themes: *const Theme,
    pub windows: *const Window,
    pub constant_count: u16,
    pub theme_count: u16,
    pub token_count: u16,
    pub window_count: u16,
    pub light_theme: u16,
    pub dark_theme: u16,
    pub terminal_theme: u16,
    pub terminal_dark_theme: u16,
    pub fidelity: u8,
    pub optimize: u8,
    pub renderer: u8,
    pub enter_motion: u16,
    pub exit_motion: u16,
    pub surface_token: u16,
    pub settle_token: u16,
    pub color_token: u16,
    pub font_token: u16,
    pub focus_token: u16,
    pub push: Option<unsafe extern "C" fn(window: *mut Frame, path: TextRef)>,
    pub travelled: Option<unsafe extern "C" fn()>,
    pub right_to_left: Option<unsafe extern "C" fn() -> bool>,
    pub arrive: Option<unsafe extern "C" fn(window: *mut Frame, path: TextRef)>,
    pub arrive_files: Option<unsafe extern "C" fn(window: *mut Frame, paths: *mut List<TextRef>)>,
    pub schemes: *const *const c_char,
    pub once: bool,
    pub size_themes: u16,
    pub contrast_themes: u16,
    pub step_back: Option<unsafe extern "C" fn(window: *mut Frame, only_asks: bool) -> bool>,
    pub films: Option<unsafe extern "C" fn()>,
    pub laid: *const Laid,
    pub laid_count: u16,
}

impl App {
    /// How the addresses of the program begin.
    fn all_schemes(&self) -> impl Iterator<Item = &'static str> {
        let count = if self.schemes.is_null() {
            0
        } else {
            usize::MAX
        };
        (0..count).map_while(|at| {
            // SAFETY: a null ends the list, which nobody changes.
            let scheme = unsafe { *self.schemes.add(at) };
            // SAFETY: the others are texts of the program.
            (!scheme.is_null()).then(|| unsafe { c_text(scheme) })
        })
    }

    /// The first of them.
    pub fn scheme(&self) -> Option<&'static str> {
        self.all_schemes().next()
    }

    /// The place that an address with one of the schemes of the program leads to, without the `/` that it begins with.
    #[cfg(feature = "runtime")]
    pub fn place_of<'a>(&self, address: &'a str) -> Option<&'a str> {
        mosaic_abi::Address::of_program(address, self.all_schemes())
    }
}

/// `mos_surroundings`
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(missing_docs)] // As in the header.
pub struct Surroundings {
    pub window_width: f64,
    pub window_height: f64,
    pub dark: bool,
    pub reduced_motion: bool,
    pub right_to_left: bool,
    pub theme: u16,
    pub can_hover: bool,
    pub fonts: i32,
    pub storage_problem: u8,
    pub visible: bool,
    pub active: bool,
    pub typing: bool,
    pub full_screen: bool,
}

/// A slice for a pointer and a count, where null is fine without items.
///
/// # Safety
/// `count` items are at `at` for as long as the program runs.
pub unsafe fn slice<T>(at: *const T, count: usize) -> &'static [T] {
    if count == 0 || at.is_null() {
        return &[];
    }
    // SAFETY: the caller promises it.
    unsafe { std::slice::from_raw_parts(at, count) }
}

/// A text of C that lives as long as the program. Null is the empty one.
///
/// # Safety
/// `text` is null or ends with a 0, and never changes.
pub unsafe fn c_text(text: *const c_char) -> &'static str {
    if ptr::eq(text, ptr::null()) {
        return "";
    }
    // SAFETY: the caller promises it.
    let bytes = unsafe { std::ffi::CStr::from_ptr(text) }.to_bytes();
    std::str::from_utf8(bytes).unwrap_or("")
}
