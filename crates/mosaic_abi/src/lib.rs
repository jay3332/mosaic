//! Node kinds, properties, events and value encodings shared by the compiler and every runtime.
//!
//! This crate is the contract between generated code and the scene. It has no dependencies and no allocation,
//! so the runtime can use it without growing. Numbers assigned here appear in compiled programs: append, never reorder.
#![no_std]
#![forbid(unsafe_code)]

mod address;
mod day;
mod location;
mod space;
mod text_size;

pub use address::Address;
pub use day::Day;
pub use location::{NoLocation, Place};
pub use space::{Around, Between, File, Kept, Met, Pixels, Shot, Space, Spot, Take};
pub use text_size::{
    MORE_CONTRAST, TEXT_SIZES, follows_text, font_scale, font_sized, has_contrast, has_text_sizes,
    sized, text_step,
};

/// Declares a C-like enum with names, lookup by name, and lookup by number.
macro_rules! named_enum {
    ($(#[$meta:meta])* $vis:vis enum $name:ident { $($(#[$vmeta:meta])* $variant:ident = $text:literal,)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
        #[repr(u8)]
        $vis enum $name { $($(#[$vmeta])* $variant,)* }
        impl $name {
            /// Every value in numeric order.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];
            /// The name used in Mosaic source.
            pub const fn name(self) -> &'static str {
                match self { $(Self::$variant => $text,)* }
            }
            /// Finds a value by its Mosaic name.
            pub fn from_name(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.name() == name)
            }
            /// Finds a value by its number.
            pub fn from_u8(n: u8) -> Option<Self> {
                Self::ALL.get(n as usize).copied()
            }
        }
    };
}

named_enum! {
    /// Views implemented by the runtime rather than written in Mosaic.
    pub enum NodeKind {
        /// Horizontal container.
        Row = "Row",
        /// Vertical container.
        Column = "Column",
        /// Layered container.
        Box = "Box",
        /// Two-dimensional container.
        Grid = "Grid",
        /// Wrapping container.
        Flow = "Flow",
        /// Scrolling viewport.
        Scroll = "Scroll",
        /// Paragraph of text. Children are only [`NodeKind::Span`]s.
        Text = "Text",
        /// Styled run inside a text.
        Span = "Span",
        /// Editable text.
        TextInput = "TextInput",
        /// Picture.
        Image = "Image",
        /// Vector icon.
        Icon = "Icon",
        /// Content above everything else, placed by its anchor.
        Layer = "Layer",
        /// Painted by a `draw`.
        Canvas = "Canvas",
        /// Children placed by a `layout`.
        Custom = "Custom",
        /// A native view.
        Platform = "Platform",
        /// The picture of things in space. Children are only things.
        SceneView = "SceneView",
        /// Things in space that belong together.
        Group = "Group",
        /// A shape in space, made of a material.
        Mesh = "Mesh",
        /// A light in space.
        Lamp = "Lamp",
        /// A line in space.
        Stroke = "Stroke",
        /// Flat views at a place in space, as large as they are.
        Pin = "Pin",
        /// Flat views as large as a scene, behind all things in it.
        Backdrop = "Backdrop",
        /// A model from a file, with things in it.
        Figure = "Figure",
        /// A part of the model that it is in, with what the file has in it.
        Limb = "Limb",
    }
}

impl NodeKind {
    /// Whether it is a thing in space. Those stand only in a [`NodeKind::SceneView`] and in each other, and layout
    /// doesn't know them.
    pub const fn is_thing(self) -> bool {
        matches!(
            self,
            Self::Group
                | Self::Mesh
                | Self::Lamp
                | Self::Stroke
                | Self::Pin
                | Self::Backdrop
                | Self::Figure
                | Self::Limb
        )
    }

    /// Whether it isn't laid out with what is around it, but by itself: a layer, or flat views in a scene.
    pub const fn is_laid_out_alone(self) -> bool {
        matches!(self, Self::Layer | Self::Pin | Self::Backdrop)
    }
}

/// How a property's value is encoded when it reaches the scene.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum ValueKind {
    /// A number: lengths in px, angles in degrees, ratios and weights. Unset is NaN.
    F32,
    /// A signed integer.
    I32,
    /// 0 or 1.
    Bool,
    /// The number of an enum value declared in this crate.
    Enum,
    /// `0xRRGGBBAA`
    Color,
    /// An [`Extent`].
    Extent,
    /// Text.
    Str,
    /// The standard library's `Font` struct.
    Font,
    /// The standard library's `Paint` enum.
    Paint,
    /// The standard library's `Shadow` struct.
    Shadow,
    /// The standard library's `Motions` struct, or the `Motion` enum when all parts move the same way.
    Motion,
    /// The standard library's `Transition` struct.
    Transition,
    /// The standard library's `Tracks` enum.
    Tracks,
    /// An `image`.
    Image,
    /// The standard library's `IconData` struct.
    Icon,
    /// The standard library's `Loop` struct.
    Loop,
    /// Any value in which there are only numbers, as a list of `f32`: the parts of a struct one after the other, the
    /// number of a case before its parts, and the length of a list before its items. A color is red, green, blue and
    /// opacity from 0 to 1, an angle is in degrees, and `false` is 0.
    Numbers,
}

/// What a property belongs to when each part of a view has a motion of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Part {
    /// Where it is painted, how large and how it is turned, without a change of the layout.
    Place,
    /// What layout works with, and the corners.
    Size,
    /// What it is filled and drawn with.
    Color,
    /// How much of it, and of what is behind it, can be seen.
    Opacity,
}

impl Part {
    /// Every part, in the order of the fields of `Motions`.
    pub const ALL: [Self; 4] = [Self::Place, Self::Size, Self::Color, Self::Opacity];

    /// The name of its field.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Place => "place",
            Self::Size => "size",
            Self::Color => "color",
            Self::Opacity => "opacity",
        }
    }
}

/// What must be redone when a property changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Affects {
    /// Sizes and positions, and then painting.
    Layout,
    /// Painting only.
    Paint,
    /// Accessibility, focus or behavior only.
    Meaning,
}

macro_rules! props {
    ($($(#[$meta:meta])* $variant:ident = $text:literal : $kind:ident, $affects:ident $(, $flag:ident)*;)*) => {
        named_enum! {
            /// Properties of scene nodes. Compound source arguments such as `pad`, `radius` and `border` are split into these.
            pub enum PropId { $($(#[$meta])* $variant = $text,)* }
        }
        impl PropId {
            /// How its value is encoded.
            pub const fn kind(self) -> ValueKind {
                match self { $(Self::$variant => ValueKind::$kind,)* }
            }
            /// What changing it affects.
            pub const fn affects(self) -> Affects {
                match self { $(Self::$variant => Affects::$affects,)* }
            }
            /// True when `animate` can move it gradually.
            pub const fn animatable(self) -> bool {
                match self { $(Self::$variant => props!(@has animatable $($flag)*),)* }
            }
            /// True when children use the parent's value unless they set their own.
            pub const fn inherited(self) -> bool {
                match self { $(Self::$variant => props!(@has inherited $($flag)*),)* }
            }
        }
    };
    (@has $want:ident) => { false };
    (@has animatable animatable $($rest:ident)*) => { true };
    (@has inherited inherited $($rest:ident)*) => { true };
    (@has $want:ident $other:ident $($rest:ident)*) => { props!(@has $want $($rest)*) };
}

props! {
    // Size
    /// Width.
    Width = "width": Extent, Layout, animatable;
    /// Height.
    Height = "height": Extent, Layout, animatable;
    /// Least width.
    MinWidth = "min_width": F32, Layout, animatable;
    /// Greatest width.
    MaxWidth = "max_width": F32, Layout, animatable;
    /// Least height.
    MinHeight = "min_height": F32, Layout, animatable;
    /// Greatest height.
    MaxHeight = "max_height": F32, Layout, animatable;
    /// Weight for filling the parent's main axis; 0 is off.
    Fill = "fill": F32, Layout;
    /// Width divided by height.
    Aspect = "aspect": F32, Layout;
    // Place in parent
    /// Overrides the parent's `align` for this view. An [`Align`].
    AlignSelf = "align_self": Enum, Layout;
    /// Moves toward the end without affecting layout.
    OffsetX = "offset_x": F32, Paint, animatable;
    /// Moves down without affecting layout.
    OffsetY = "offset_y": F32, Paint, animatable;
    /// Paint order among siblings; higher is in front.
    Z = "z": I32, Paint;
    /// Grid columns covered. Any number larger than there can be is all of them.
    ColumnSpan = "column_span": I32, Layout;
    /// Grid rows covered.
    RowSpan = "row_span": I32, Layout;
    /// Edge of the enclosing scroll to stick to. A [`Sticky`].
    Sticky = "sticky": Enum, Layout;
    // Container
    /// Space inside the top edge.
    PadTop = "pad_top": F32, Layout, animatable;
    /// Space inside the end edge.
    PadEnd = "pad_end": F32, Layout, animatable;
    /// Space inside the bottom edge.
    PadBottom = "pad_bottom": F32, Layout, animatable;
    /// Space inside the start edge.
    PadStart = "pad_start": F32, Layout, animatable;
    /// Space between children.
    Gap = "gap": F32, Layout, animatable;
    /// Space between lines of a `Flow` or rows of a `Grid`; NaN uses `gap`.
    LineGap = "line_gap": F32, Layout, animatable;
    /// Placement across the main axis, or both ways in a `Box`. An [`Align`].
    Align = "align": Enum, Layout;
    /// Placement along the main axis. A [`Justify`].
    Justify = "justify": Enum, Layout;
    /// Grid columns.
    Columns = "columns": Tracks, Layout;
    /// Scroll direction, or a layer's. An [`Axis`].
    Axis = "axis": Enum, Layout;
    /// Creates children only when they are near the visible part.
    Lazy = "lazy": Bool, Layout;
    // Look
    /// Fill behind the content.
    Background = "background": Paint, Paint, animatable;
    /// Border thickness at the top.
    BorderTop = "border_top_width": F32, Layout, animatable;
    /// Border thickness at the end.
    BorderEnd = "border_end_width": F32, Layout, animatable;
    /// Border thickness at the bottom.
    BorderBottom = "border_bottom_width": F32, Layout, animatable;
    /// Border thickness at the start.
    BorderStart = "border_start_width": F32, Layout, animatable;
    /// Color of the border at the top.
    BorderTopColor = "border_top_color": Color, Paint, animatable;
    /// Line of the border at the top. A [`LineStyle`].
    BorderTopStyle = "border_top_style": Enum, Paint;
    /// Corner radius.
    RadiusTopStart = "radius_top_start": F32, Paint, animatable;
    /// Corner radius.
    RadiusTopEnd = "radius_top_end": F32, Paint, animatable;
    /// Corner radius.
    RadiusBottomEnd = "radius_bottom_end": F32, Paint, animatable;
    /// Corner radius.
    RadiusBottomStart = "radius_bottom_start": F32, Paint, animatable;
    /// Shadow layers.
    Shadow = "shadow": Shadow, Paint, animatable;
    /// 0 is invisible, 1 is solid.
    Opacity = "opacity": F32, Paint, animatable;
    /// Blurs the view.
    Blur = "blur": F32, Paint, animatable;
    /// Blurs what is behind the view.
    BackdropBlur = "backdrop_blur": F32, Paint, animatable;
    /// Cuts content at the (rounded) edge.
    Clip = "clip": Bool, Layout;
    /// Pointer shape. A [`Cursor`].
    Cursor = "cursor": Enum, Meaning;
    /// A [`Blend`].
    Blend = "blend": Enum, Paint;
    /// Size multiplier when painted.
    Scale = "scale": F32, Paint, animatable;
    /// Turn when painted, in degrees.
    Rotate = "rotate": F32, Paint, animatable;
    /// Point that scale and rotate keep still. An [`Align`].
    TransformOrigin = "transform_origin": Enum, Paint;
    // Text
    /// Text and icon color.
    Color = "color": Color, Paint, animatable, inherited;
    /// Font.
    Font = "font": Font, Layout, inherited;
    /// Line placement. A [`TextAlign`].
    TextAlign = "text_align": Enum, Layout, inherited;
    /// The characters of a `Text` or `Span`.
    Text = "text": Str, Layout;
    /// A [`Overflow`].
    Overflow = "overflow": Enum, Layout;
    /// Greatest number of lines; 0 is unlimited.
    MaxLines = "max_lines": I32, Layout;
    /// Has a line under it.
    Underline = "underline": Bool, Paint;
    /// Has a line through it.
    Strikethrough = "strikethrough": Bool, Paint;
    /// Can be selected and copied.
    Selectable = "selectable": Bool, Meaning;
    // Motion
    /// How changes to other properties move.
    Animate = "animate": Motion, Meaning;
    /// How the view appears.
    Enter = "enter": Transition, Meaning;
    /// How the view goes away.
    Exit = "exit": Transition, Meaning;
    /// Name that links two places of the same view.
    Shared = "shared": Str, Meaning;
    // Meaning
    /// A [`Role`].
    Role = "role": Enum, Meaning;
    /// Name read by assistive technology.
    Label = "label": Str, Meaning;
    /// Extra description.
    Hint = "hint": Str, Meaning;
    /// Value in words.
    ValueText = "value_text": Str, Meaning;
    /// Current value of a slider or progress bar.
    ValueNow = "value_now": F32, Meaning;
    /// Least value.
    ValueMin = "value_min": F32, Meaning;
    /// Greatest value.
    ValueMax = "value_max": F32, Meaning;
    /// Heading or tree level.
    Level = "level": I32, Meaning;
    /// A [`Tristate`].
    Checked = "checked": Enum, Meaning;
    /// Is the chosen item.
    Selected = "selected": Bool, Meaning;
    /// A [`Tristate`]: whether what it controls is open. Unset means it opens nothing.
    Expanded = "expanded": Enum, Meaning;
    /// Can't be used now.
    Disabled = "disabled": Bool, Meaning;
    /// A [`Live`].
    Live = "live": Enum, Meaning;
    /// Not shown to assistive technology.
    Hidden = "hidden": Bool, Meaning;
    /// Where a link goes.
    Href = "href": Str, Meaning;
    // Focus
    /// Can take the keyboard focus.
    Focusable = "focusable": Bool, Meaning;
    /// Takes the focus when it appears.
    Autofocus = "autofocus": Bool, Meaning;
    /// Order among focusable views; 0 is tree order.
    TabIndex = "tab_index": I32, Meaning;
    /// Arrow keys along this axis move focus inside; the group is one tab stop. An [`Axis`].
    FocusGroup = "focus_group": Enum, Meaning;
    // Tooling
    /// Name for tests and tools.
    Id = "id": Str, Meaning;
    // TextInput
    /// Text being edited.
    Value = "value": Str, Layout;
    /// Shown while empty.
    Placeholder = "placeholder": Str, Layout;
    /// Allows line breaks.
    Multiline = "multiline": Bool, Layout;
    /// Hides characters.
    Secure = "secure": Bool, Layout;
    /// A [`InputKind`].
    Input = "input": Enum, Meaning;
    /// Shows text but doesn't accept changes.
    ReadOnly = "read_only": Bool, Meaning;
    /// Greatest number of characters; 0 is unlimited.
    MaxLength = "max_length": I32, Meaning;
    /// Color of the caret; transparent uses the text color.
    CaretColor = "caret_color": Color, Paint;
    /// Color behind selected text.
    SelectionColor = "selection_color": Color, Paint;
    /// Color of the placeholder.
    PlaceholderColor = "placeholder_color": Color, Paint;
    // Image and Icon
    /// The picture.
    Source = "source": Image, Layout;
    /// A [`Fit`].
    Fit = "fit": Enum, Paint;
    /// The icon.
    Data = "data": Icon, Layout;
    /// Line thickness of a stroked icon at its own size.
    StrokeWidth = "stroke_width": F32, Paint;
    // Layer
    /// A [`Anchor`].
    Anchor = "anchor": Enum, Layout;
    /// Blocks and dims what is behind, and keeps focus inside.
    Modal = "modal": Bool, Meaning;
    /// Color between a modal layer and what is behind it.
    Scrim = "scrim": Paint, Paint;
    // Added later
    /// Color of the ring around what has keyboard focus; transparent is none.
    FocusRing = "focus_ring": Color, Paint, inherited;
    /// A layer shown only while the pointer rests on its anchor, or after a key has brought the focus there.
    HoverOnly = "hover_only": Bool, Meaning;
    /// A scroll that follows new content while it is at the end.
    StickToEnd = "stick_to_end": Bool, Meaning;
    /// It and everything in it can only be seen: no presses, no focus, and not there for assistive technology.
    Inert = "inert": Bool, Meaning;
    /// Color of the border at the end.
    BorderEndColor = "border_end_color": Color, Paint, animatable;
    /// Color of the border at the bottom.
    BorderBottomColor = "border_bottom_color": Color, Paint, animatable;
    /// Color of the border at the start.
    BorderStartColor = "border_start_color": Color, Paint, animatable;
    /// Line of the border at the end. A [`LineStyle`].
    BorderEndStyle = "border_end_style": Enum, Paint;
    /// Line of the border at the bottom. A [`LineStyle`].
    BorderBottomStyle = "border_bottom_style": Enum, Paint;
    /// Line of the border at the start. A [`LineStyle`].
    BorderStartStyle = "border_start_style": Enum, Paint;
    /// The number of a theme of the program, from which the view and everything inside take their tokens. It isn't a part of styles: programs
    /// give it to the scene by itself.
    Theme = "theme": Enum, Layout, inherited;
    /// Which way the lines of this text are read, whatever is in them. A [`TextDirection`]; unset, its letters decide.
    TextDirection = "text_direction": Enum, Layout;
    /// Where the lines of a text, or of a part of it, can break. A [`TextWrap`].
    Wrap = "wrap": Enum, Layout;
    /// How far a part of a text stands above its line, without making the line higher. In px, negative for below.
    Raise = "raise": F32, Layout;
    /// Whether an icon that points sideways is shown the other way round where the layout runs from right to left. It is unless
    /// this is false.
    Mirror = "mirror": Bool, Paint;
    /// A least width that isn't a length: a part of the parent, or as wide as the content. It counts where `MinWidth` is NaN.
    MinWidthSize = "min_width_size": Extent, Layout;
    /// A greatest width that isn't a length. It counts where `MaxWidth` is NaN.
    MaxWidthSize = "max_width_size": Extent, Layout;
    /// A least height that isn't a length. It counts where `MinHeight` is NaN.
    MinHeightSize = "min_height_size": Extent, Layout;
    /// A greatest height that isn't a length. It counts where `MaxHeight` is NaN.
    MaxHeightSize = "max_height_size": Extent, Layout;
    /// The first rows of a `Grid`, as `Tracks.list`. The others hug.
    Rows = "rows": Tracks, Layout;
    /// Which way everything in this view runs, whatever the language is: a [`TextDirection`]. Its own `pad_start`, `offset_x` and so on go by
    /// it too, but not where the view itself stands.
    Direction = "direction": Enum, Layout, inherited;
    /// What goes on and on.
    Loop = "loop": Loop, Meaning;
    /// How much later each view inside comes or goes than the one before, in ms.
    Stagger = "stagger": F32, Meaning;
    /// The place in the program of a `shared` name with nothing worked out in it, 0 for any other. Compilers set it.
    SharedAt = "shared_at": I32, Meaning;
    /// A part of the view's own width that is added to `OffsetX`: 1 moves it by all of it.
    OffsetXPart = "offset_x_part": F32, Paint, animatable;
    /// A part of the view's own height that is added to `OffsetY`.
    OffsetYPart = "offset_y_part": F32, Paint, animatable;
    /// What the `position` of a scroll is about: a [`ScrollGoal`]. Unset, the program leaves the place to others.
    ScrollGoal = "scroll_goal": Enum, Meaning;
    /// How far that is from the start side.
    ScrollX = "scroll_x": F32, Meaning;
    /// How far that is from the top.
    ScrollY = "scroll_y": F32, Meaning;
    /// The `id` of the view that it is about.
    ScrollName = "scroll_name": Str, Meaning;
    /// Where that view goes: a [`ScrollAlign`].
    ScrollAlign = "scroll_align": Enum, Meaning;
    /// The number that the compiler gives the type of what the view carries, 0 for nothing.
    Carry = "carry": I32, Meaning;
    /// A press on it picks up the innermost view around it that carries something.
    Grip = "grip": Bool, Meaning;
    /// The keys of its command for assistive technology, as `Mod+Shift+S`: `Mod` is the shortcut key, Command on Apple's systems and Control
    /// elsewhere. `""` is a command without keys. Unset, the view has no command.
    CommandKeys = "command_keys": Str, Meaning;
    /// Its command can't be done now, which also makes the view `disabled`. The keys of the command do nothing then, and nobody else gets them.
    CommandOff = "command_off": Bool, Meaning;
    // Things in space. `Space::between` says which of their numbers move.
    /// Where a thing is, in what it is in.
    At = "at": Numbers, Paint, animatable;
    /// Turns the front of a thing to the right side, or the camera around what it looks at.
    Turn = "turn": Numbers, Paint, animatable;
    /// Raises the front of a thing, or the camera.
    Tilt = "tilt": Numbers, Paint, animatable;
    /// Turns a thing clockwise, as seen from its front.
    Roll = "roll": Numbers, Paint, animatable;
    /// The point of a shape that lies at its place. An [`Align`], or none.
    Origin = "origin": Numbers, Paint;
    /// What shape a thing has.
    Shape = "shape": Numbers, Paint, animatable;
    /// What it is made of.
    Material = "material": Numbers, Paint, animatable;
    /// The place in the middle of the picture, or the one that a lamp shines to.
    Middle = "middle": Numbers, Paint, animatable;
    /// How far away the camera is from there.
    Distance = "distance": Numbers, Paint, animatable;
    /// Whether far things are as large as near ones.
    Parallel = "parallel": Numbers, Paint;
    /// The light from all around.
    Environment = "environment": Numbers, Paint, animatable;
    /// Which light a lamp gives. Its color is that of its material.
    Beam = "beam": Numbers, Paint, animatable;
    /// How wide a line is, in px, and the places that it goes along: how many, and the three numbers of each.
    Path = "path": Numbers, Paint, animatable;
    /// What lies on a mesh, multiplied with the color of its material. For a figure, the file of the model.
    Picture = "picture": Image, Paint;
    /// The `id` of the thing that the camera goes along with. Its middle counts from there.
    Follow = "follow": Str, Paint;
    /// Whether a pin is shown also if something hides its place.
    InFront = "in_front": Numbers, Paint;
    // Names in these are lists of letters: how many, and the code of each.
    /// The box around a model while nothing in it moves: the corner with the smallest places, and the other one.
    Room = "room": Numbers, Paint;
    /// The clip of a model that runs again and again: how much of it there is, and its name. Without letters none runs.
    Playing = "playing": Numbers, Paint, animatable;
    /// The clips that stand still, each with its name and the moment, from 0 to 1.
    Poses = "poses": Numbers, Paint, animatable;
    /// The materials of a model that have another color, each with its name.
    Tints = "tints": Numbers, Paint, animatable;
    /// The materials of a model that are others, each with its name.
    Materials = "materials": Numbers, Paint, animatable;
    /// What the file calls the part of a model.
    Called = "called": Numbers, Paint;
    // TextInput
    /// Where what is selected begins, in characters. Unset, the field keeps the selection itself.
    SelectionStart = "selection_start": I32, Meaning;
    /// And where it ends.
    SelectionEnd = "selection_end": I32, Meaning;
    /// The caret is at its start.
    CaretFirst = "caret_first": Bool, Meaning;
    /// Enter submits a field with many lines, and Shift with Enter begins a new one.
    EnterSubmits = "enter_submits": Bool, Meaning;
    /// This view is the text field in it for whoever wrote its handler for `key`: with that one too, a key that types text comes to the handler
    /// first and then to the text. Compilers set it.
    FieldKeys = "field_keys": Bool, Meaning;
}

impl PropId {
    /// The part of a view that it belongs to, if [`PropId::animatable`].
    pub const fn part(self) -> Option<Part> {
        Some(match self {
            Self::OffsetX
            | Self::OffsetY
            | Self::OffsetXPart
            | Self::OffsetYPart
            | Self::Scale
            | Self::Rotate
            | Self::At
            | Self::Turn
            | Self::Tilt
            | Self::Roll
            | Self::Middle
            | Self::Distance
            | Self::Poses => Part::Place,
            Self::Width
            | Self::Height
            | Self::MinWidth
            | Self::MaxWidth
            | Self::MinHeight
            | Self::MaxHeight
            | Self::PadTop
            | Self::PadEnd
            | Self::PadBottom
            | Self::PadStart
            | Self::Gap
            | Self::LineGap
            | Self::BorderTop
            | Self::BorderEnd
            | Self::BorderBottom
            | Self::BorderStart
            | Self::RadiusTopStart
            | Self::RadiusTopEnd
            | Self::RadiusBottomEnd
            | Self::RadiusBottomStart
            | Self::Shape
            | Self::Beam
            | Self::Path => Part::Size,
            Self::Background
            | Self::BorderTopColor
            | Self::BorderEndColor
            | Self::BorderBottomColor
            | Self::BorderStartColor
            | Self::Shadow
            | Self::Color
            | Self::Material
            | Self::Tints
            | Self::Materials
            | Self::Environment => Part::Color,
            Self::Opacity | Self::Blur | Self::BackdropBlur | Self::Playing => Part::Opacity,
            _ => return None,
        })
    }
}

named_enum! {
    /// What a tap of the device says: `std/core/haptics.mos`.
    pub enum Tap {
        /// Another value is chosen.
        Selection = "selection",
        /// Something has met something.
        Impact = "impact",
        /// It has worked.
        Success = "success",
        /// It has worked, but somebody should look.
        Warning = "warning",
        /// It hasn't worked.
        Error = "error",
    }
}

named_enum! {
    /// What became of a text that was to be read aloud: `Spoken` in `std/core/speech.mos`.
    pub enum Spoken {
        /// It was read to its end.
        Done = "done",
        /// Nothing here can speak.
        Unsupported = "unsupported",
        /// The system doesn't want to.
        Refused = "refused",
        /// There is no voice for the language.
        NoVoice = "no_voice",
        /// Something else is wrong.
        Failed = "failed",
    }
}

named_enum! {
    /// Events the runtime sends to handlers.
    pub enum EventId {
        /// Pressed and released, Enter, Space if it is no link, or activated by assistive technology.
        Click = "click",
        /// Two clicks in quick succession.
        DoubleClick = "double_click",
        /// Held down.
        LongPress = "long_press",
        /// Secondary click or its equivalent.
        ContextMenu = "context_menu",
        /// The pointer entered or left.
        Hover = "hover",
        /// Pointer pressed.
        PointerDown = "pointer_down",
        /// Pointer moved over the view, or anywhere while captured.
        PointerMove = "pointer_move",
        /// Pointer released.
        PointerUp = "pointer_up",
        /// Pointer taken away, as by a scroll.
        PointerCancel = "pointer_cancel",
        /// Pressed and moved.
        Drag = "drag",
        /// Wheel or trackpad scroll not used by a `Scroll`.
        Wheel = "wheel",
        /// Key pressed while the view or something inside has focus.
        Key = "key",
        /// Got the keyboard focus.
        Focus = "focus",
        /// Lost the keyboard focus.
        Blur = "blur",
        /// Added to the screen.
        Appear = "appear",
        /// Removed from the screen.
        Disappear = "disappear",
        /// Size changed.
        Resize = "resize",
        /// Scroll position changed.
        Scroll = "scroll",
        /// Something was dropped on it.
        Drop = "drop",
        /// Text edited.
        Change = "change",
        /// Enter pressed in a one-line input.
        Submit = "submit",
        /// Asked to close: Escape, or a click outside a layer.
        Dismiss = "dismiss",
        /// Assistive technology asked for the next value.
        Increment = "increment",
        /// Assistive technology asked for the previous value.
        Decrement = "decrement",
        /// A key that a handler of the view has used was let go, or doesn't go to the view any longer.
        KeyUp = "key_up",
        /// A finger pulls a scroll beyond its start, or lets go of it there.
        Pull = "pull",
        /// A key that nothing else has used, for the commands of the view. Programs write `command` and `commands` for it.
        Shortcut = "shortcut",
        /// Asks whether [`Self::Shortcut`] would find a command for a key, and does nothing. A text field commits what was typed in between.
        HasShortcut = "has_shortcut",
        /// A scene has another size, or what is in it takes more room or less.
        Measure = "measure",
        /// Something else is selected in a text field, or its caret is elsewhere. Typing tells it together with [`Self::Change`].
        SelectionChange = "selection_change",
        /// Files, a picture or a text were pasted.
        Paste = "paste",
    }
}

impl EventId {
    /// Whether handlers answer if they have used it, and the others only get it if they haven't.
    pub const fn is_answered(self) -> bool {
        matches!(
            self,
            Self::Wheel | Self::Key | Self::Shortcut | Self::HasShortcut
        )
    }

    /// Whether a handler that gives no answer has used it.
    pub const fn is_used_silently(self) -> bool {
        matches!(self, Self::Wheel)
    }
}

named_enum! {
    /// Placement across an axis, or in both directions in a `Box`.
    pub enum Align {
        /// Start edge (top in a `Row`).
        Start = "start",
        /// Middle.
        Center = "center",
        /// End edge (bottom in a `Row`).
        End = "end",
        /// As large as the container.
        Stretch = "stretch",
        /// First text baselines line up.
        Baseline = "baseline",
        /// Top edge, start corner.
        TopStart = "top_start",
        /// Top edge, middle.
        Top = "top",
        /// Top edge, end corner.
        TopEnd = "top_end",
        /// Bottom edge, start corner.
        BottomStart = "bottom_start",
        /// Bottom edge, middle.
        Bottom = "bottom",
        /// Bottom edge, end corner.
        BottomEnd = "bottom_end",
    }
}

named_enum! {
    /// Placement along the main axis.
    pub enum Justify {
        /// Together at the start.
        Start = "start",
        /// Together in the middle.
        Center = "center",
        /// Together at the end.
        End = "end",
        /// Free space between children.
        Between = "between",
        /// Equal space around each child.
        Around = "around",
        /// Equal space between and at both ends.
        Evenly = "evenly",
    }
}

named_enum! {
    /// A direction of layout or scrolling.
    pub enum Axis {
        /// Up and down.
        Vertical = "vertical",
        /// Side to side.
        Horizontal = "horizontal",
        /// Both.
        Both = "both",
    }
}

named_enum! {
    /// Which edge of a scroll a view sticks to.
    pub enum Sticky {
        /// Scrolls normally.
        Off = "off",
        /// Stays at the top edge.
        Top = "top",
        /// Stays at the bottom edge.
        Bottom = "bottom",
        /// Stays at the start edge.
        Start = "start",
        /// Stays at the end edge.
        End = "end",
    }
}

named_enum! {
    /// What a `ScrollPosition` is about.
    pub enum ScrollGoal {
        /// Nothing: a scroll has told where it is.
        Nowhere = "nowhere",
        /// The start.
        Start = "start",
        /// The end.
        End = "end",
        /// A distance.
        At = "at",
        /// A view.
        Item = "item",
    }
}

named_enum! {
    /// Where a view goes that a scroll moves to.
    pub enum ScrollAlign {
        /// As little as needed, so that all of it can be seen.
        Nearest = "nearest",
        /// To the start of the visible part.
        Start = "start",
        /// To its middle.
        Center = "center",
        /// To its end.
        End = "end",
    }
}

named_enum! {
    /// What happens to text that doesn't fit.
    pub enum Overflow {
        /// Continues on the next line.
        Wrap = "wrap",
        /// Cut with "…" after `max_lines`, or after one line without it.
        Ellipsis = "ellipsis",
        /// Cut at the edge, on one line.
        Clip = "clip",
    }
}

named_enum! {
    /// Where the lines of a text can break.
    pub enum TextWrap {
        /// Wherever its language allows it, once a line is full.
        Auto = "auto",
        /// The same, but so that a few lines are about equally long, as in a title.
        Balance = "balance",
        /// Only where the text has a line break.
        Off = "off",
    }
}

named_enum! {
    /// Which way lines of text are read.
    pub enum TextDirection {
        /// As in English.
        LeftToRight = "left_to_right",
        /// As in Arabic.
        RightToLeft = "right_to_left",
    }
}

named_enum! {
    /// Placement of lines in a paragraph.
    pub enum TextAlign {
        /// Start edge.
        Start = "start",
        /// Middle.
        Center = "center",
        /// End edge.
        End = "end",
        /// Both edges.
        Justify = "justify",
    }
}

named_enum! {
    /// Whether an `enter` transition runs again.
    pub enum Repeat {
        /// Runs once.
        Once = "once",
        /// Starts over.
        Forever = "forever",
        /// Returns to where it began, then starts over.
        BackAndForth = "back_and_forth",
    }
}

named_enum! {
    /// When a transition runs.
    pub enum Cue {
        /// When the view comes or goes and what is around it stays.
        Alone = "alone",
        /// Also when it comes or goes together with its surroundings.
        WithParent = "with_parent",
        /// When it can be seen for the first time.
        InSight = "in_sight",
        /// Not in time: how far it is depends on how far it is scrolled into sight.
        ByScroll = "by_scroll",
    }
}

named_enum! {
    /// How a border is drawn.
    pub enum LineStyle {
        /// Continuous.
        Solid = "solid",
        /// Dashes.
        Dashed = "dashed",
        /// Dots.
        Dotted = "dotted",
    }
}

named_enum! {
    /// Pointer shapes.
    pub enum Cursor {
        /// The usual arrow, or a hand over controls.
        Auto = "auto",
        /// Arrow.
        Arrow = "arrow",
        /// Hand.
        Pointer = "pointer",
        /// Text caret.
        Text = "text",
        /// Open hand.
        Grab = "grab",
        /// Closed hand.
        Grabbing = "grabbing",
        /// Crosshair.
        Crosshair = "crosshair",
        /// Move in any direction.
        Move = "move",
        /// Resize sideways.
        ResizeHorizontal = "resize_horizontal",
        /// Resize up and down.
        ResizeVertical = "resize_vertical",
        /// Resize from the bottom left or top right corner.
        ResizeDiagonalUp = "resize_diagonal_up",
        /// Resize from the top left or bottom right corner.
        ResizeDiagonalDown = "resize_diagonal_down",
        /// Not possible.
        NotAllowed = "not_allowed",
        /// Busy.
        Wait = "wait",
        /// Hidden.
        Hidden = "hidden",
    }
}

named_enum! {
    /// How a view's colors combine with what is behind it.
    pub enum Blend {
        /// Covers it.
        Normal = "normal",
        /// Multiplies.
        Multiply = "multiply",
        /// Inverse multiplies.
        Screen = "screen",
        /// Multiply or screen, by the color behind.
        Overlay = "overlay",
        /// Darker of both.
        Darken = "darken",
        /// Lighter of both.
        Lighten = "lighten",
        /// Adds.
        Plus = "plus",
        /// Absolute difference.
        Difference = "difference",
    }
}

named_enum! {
    /// How a picture fills its box.
    pub enum Fit {
        /// Covers the box, cutting what sticks out.
        Cover = "cover",
        /// Fits inside, leaving space.
        Contain = "contain",
        /// Stretches.
        Fill = "fill",
        /// Its own size, centered.
        None = "natural",
    }
}

named_enum! {
    /// Where a layer goes, relative to its parent or the window.
    pub enum Anchor {
        /// Middle of the window.
        Window = "window",
        /// Top edge of the window.
        WindowTop = "window_top",
        /// Bottom edge of the window.
        WindowBottom = "window_bottom",
        /// Start edge of the window.
        WindowStart = "window_start",
        /// End edge of the window.
        WindowEnd = "window_end",
        /// Bottom end corner of the window.
        WindowBottomEnd = "window_bottom_end",
        /// Top end corner of the window.
        WindowTopEnd = "window_top_end",
        /// Below the parent, start edges lined up. Flips above when there is no room.
        Below = "below",
        /// Below the parent, end edges lined up.
        BelowEnd = "below_end",
        /// Below the parent, centered.
        BelowCenter = "below_center",
        /// Above the parent, start edges lined up. Flips below when there is no room.
        Above = "above",
        /// Above the parent, centered.
        AboveCenter = "above_center",
        /// Beside the parent, after it. Flips when there is no room.
        After = "after",
        /// Beside the parent, before it.
        Before = "before",
        /// At the pointer.
        Pointer = "pointer",
        /// Top start corner of the window.
        WindowTopStart = "window_top_start",
        /// Bottom start corner of the window.
        WindowBottomStart = "window_bottom_start",
        /// Below the line with the caret of the text field that has the focus. Without one, like [`Self::Below`].
        Caret = "caret",
    }
}

named_enum! {
    /// What a view is to assistive technology, tests and tools.
    pub enum Role {
        /// Nothing special.
        None = "generic",
        /// Does something when activated.
        Button = "button",
        /// Goes somewhere.
        Link = "link",
        /// Heading; see `level`.
        Heading = "heading",
        /// Text.
        Text = "text",
        /// Picture.
        Image = "image",
        /// One-line or multi-line text entry.
        TextField = "text_field",
        /// Text entry for searching.
        SearchField = "search_field",
        /// On, off or mixed.
        Checkbox = "checkbox",
        /// On or off.
        Switch = "switch",
        /// One of a group.
        Radio = "radio",
        /// Holds radios.
        RadioGroup = "radio_group",
        /// Value on a track.
        Slider = "slider",
        /// Number with steps.
        Stepper = "stepper",
        /// Shows how far something is.
        Progress = "progress",
        /// Opens a list to choose from.
        ComboBox = "combo_box",
        /// Options to choose from.
        ListBox = "list_box",
        /// One option.
        Option = "option",
        /// List.
        List = "list",
        /// List item.
        ListItem = "list_item",
        /// Tree.
        Tree = "tree",
        /// Tree item; see `level`.
        TreeItem = "tree_item",
        /// Table.
        Table = "table",
        /// Table row.
        TableRow = "table_row",
        /// Table cell.
        Cell = "cell",
        /// Table header cell.
        ColumnHeader = "column_header",
        /// Holds tabs.
        TabList = "tab_list",
        /// One tab.
        Tab = "tab",
        /// Content of a tab.
        TabPanel = "tab_panel",
        /// Menu.
        Menu = "menu",
        /// Row of menus.
        MenuBar = "menu_bar",
        /// Menu item.
        MenuItem = "menu_item",
        /// Needs an answer before going on.
        Dialog = "dialog",
        /// Urgent dialog.
        AlertDialog = "alert_dialog",
        /// Urgent message.
        Alert = "alert",
        /// Message that isn't urgent.
        Status = "status",
        /// Short help for a control.
        Tooltip = "tooltip",
        /// Related controls.
        Group = "group",
        /// Row of tools.
        Toolbar = "toolbar",
        /// Fields sent together.
        Form = "form",
        /// Line between things.
        Separator = "separator",
        /// Main content.
        Main = "main",
        /// Links to other places.
        Navigation = "navigation",
        /// Header of the page.
        Banner = "banner",
        /// Footer of the page.
        Footer = "footer",
        /// Beside the main content.
        Aside = "aside",
        /// Self-contained piece.
        Article = "article",
        /// Named part of the page.
        Region = "region",
        /// Search controls.
        Search = "search",
    }
}

named_enum! {
    /// Yes, no, both, or doesn't apply.
    pub enum Tristate {
        /// Doesn't apply.
        Unset = "unset",
        /// No.
        Off = "off",
        /// Yes.
        On = "on",
        /// Some of each.
        Mixed = "mixed",
    }
}

named_enum! {
    /// Whether changes are read out.
    pub enum Live {
        /// Not read.
        Off = "off",
        /// Read when idle.
        Polite = "polite",
        /// Read at once.
        Assertive = "assertive",
    }
}

named_enum! {
    /// What a text input is for, which picks the on-screen keyboard and autofill.
    pub enum InputKind {
        /// Any text.
        Text = "text",
        /// Email address.
        Email = "email",
        /// Web address.
        Url = "url",
        /// Phone number.
        Phone = "phone",
        /// Whole number.
        Number = "number",
        /// Number with decimals.
        Decimal = "decimal",
        /// Search.
        Search = "search",
        /// Current password.
        Password = "password",
        /// New password.
        NewPassword = "new_password",
        /// One-time code.
        OneTimeCode = "one_time_code",
        /// Person's name.
        Name = "name",
        /// Name for signing in.
        Username = "username",
        /// First name.
        GivenName = "given_name",
        /// Last name.
        FamilyName = "family_name",
        /// Company.
        Organization = "organization",
        /// Street and number.
        Street = "street",
        /// Town.
        City = "city",
        /// State or province.
        Region = "region",
        /// Postal code.
        PostalCode = "postal_code",
        /// Country.
        Country = "country",
        /// Name on a card.
        CardName = "card_name",
        /// Number of a card.
        CardNumber = "card_number",
        /// When a card ends.
        CardExpiry = "card_expiry",
        /// Digits on the back of a card.
        CardCode = "card_code",
    }
}

named_enum! {
    /// Conditions a runtime can check for `when` rules without running program code.
    pub enum Interaction {
        /// The pointer is over it.
        Hovered = "hovered",
        /// Pressed.
        Pressed = "pressed",
        /// It or something inside has the focus.
        Focused = "focused",
        /// It has the focus and the keyboard was used last.
        FocusVisible = "focus_visible",
        /// `disabled` is set on it or around it.
        Disabled = "disabled",
        /// `selected` is set.
        Selected = "selected",
        /// `checked` is on.
        Checked = "checked",
        /// It is being carried to another place.
        Carried = "carried",
        /// What is being carried would go to it now, also files from another program.
        Targeted = "targeted",
    }
}

/// How large a view is along one axis.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Extent {
    /// Content size, stretched when the parent stretches.
    #[default]
    Auto,
    /// Content size.
    Hug,
    /// Share of the free space.
    Fill(f32),
    /// Fixed.
    Px(f32),
    /// Part of the parent's content box; 1.0 is all of it.
    Ratio(f32),
}

impl Extent {
    /// Packs into 64 bits: the case number above, the `f32` bits below.
    pub const fn encode(self) -> u64 {
        let (tag, v) = match self {
            Self::Auto => (0, 0.0),
            Self::Hug => (1, 0.0),
            Self::Fill(v) => (2, v),
            Self::Px(v) => (3, v),
            Self::Ratio(v) => (4, v),
        };
        (tag << 32) | v.to_bits() as u64
    }
    /// Unpacks [`Extent::encode`]. Unknown cases become `Auto`.
    #[allow(clippy::cast_possible_truncation)]
    pub const fn decode(bits: u64) -> Self {
        let v = f32::from_bits(bits as u32);
        match bits >> 32 {
            1 => Self::Hug,
            2 => Self::Fill(v),
            3 => Self::Px(v),
            4 => Self::Ratio(v),
            _ => Self::Auto,
        }
    }
}

/// The properties of a border, in the order top, end, bottom, start.
impl PropId {
    /// How thick each edge is.
    pub const BORDER_WIDTHS: [Self; 4] = [
        Self::BorderTop,
        Self::BorderEnd,
        Self::BorderBottom,
        Self::BorderStart,
    ];
    /// The color of each edge.
    pub const BORDER_COLORS: [Self; 4] = [
        Self::BorderTopColor,
        Self::BorderEndColor,
        Self::BorderBottomColor,
        Self::BorderStartColor,
    ];
    /// The [`LineStyle`] of each edge.
    pub const BORDER_STYLES: [Self; 4] = [
        Self::BorderTopStyle,
        Self::BorderEndStyle,
        Self::BorderBottomStyle,
        Self::BorderStartStyle,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique() {
        for (i, a) in PropId::ALL.iter().enumerate() {
            assert_eq!(PropId::from_name(a.name()), Some(*a), "{}", a.name());
            assert_eq!(PropId::from_u8(i as u8), Some(*a));
        }
        for a in EventId::ALL {
            assert_eq!(EventId::from_name(a.name()), Some(*a));
        }
        for a in Role::ALL {
            assert_eq!(Role::from_name(a.name()), Some(*a));
        }
    }

    #[test]
    fn flags() {
        assert!(PropId::Color.inherited() && PropId::Color.animatable());
        assert!(PropId::Font.inherited() && !PropId::Font.animatable());
        assert!(!PropId::Width.inherited() && PropId::Width.animatable());
    }

    #[test]
    fn what_moves_belongs_to_a_part() {
        for prop in PropId::ALL {
            assert_eq!(prop.part().is_some(), prop.animatable(), "{}", prop.name());
        }
    }

    /// They are in programs that are built already.
    #[test]
    fn numbers_stay() {
        let new = [
            PropId::Loop,
            PropId::Stagger,
            PropId::SharedAt,
            PropId::OffsetXPart,
            PropId::OffsetYPart,
        ];
        let after = new.map(|prop| prop as u8 - PropId::Mirror as u8);
        assert_eq!(after, [7, 8, 9, 10, 11]);
        let scroll = [PropId::ScrollGoal, PropId::ScrollAlign];
        let after = scroll.map(|prop| prop as u8 - PropId::OffsetYPart as u8);
        assert_eq!(after, [1, 5]);
        let cues = [Cue::Alone, Cue::WithParent, Cue::InSight, Cue::ByScroll];
        assert_eq!(cues.map(|cue| cue as u8), [0, 1, 2, 3]);
    }

    #[test]
    fn extent_round_trip() {
        for e in [
            Extent::Auto,
            Extent::Hug,
            Extent::Fill(2.0),
            Extent::Px(-1.5),
            Extent::Ratio(0.5),
        ] {
            assert_eq!(Extent::decode(e.encode()), e);
        }
    }
}
