//! What graphics interfaces have in common.
//!
//! [`Device`] is as small as painting, shaders and 3D views allow, and shaped so that Vulkan, Metal and Direct3D 12 fit
//! under it as well as OpenGL: all state is in pipelines and passes, nothing is read back or changed while a pass uses it,
//! and small values that change with every draw are given with it.
//!
//! Positions are pixels from the top left corner, for windows and for textures: the first row is the upper one.

use std::num::NonZeroU32;

use mosaic_paint::IRect;

/// Declares names for things that a device made.
macro_rules! names {
    ($($(#[$doc:meta])* $name:ident)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub struct $name(pub NonZeroU32);
    )*};
}

names! {
    /// Memory for vertices or indices.
    Buffer
    /// A picture on the device, or room for one.
    Texture
    /// Shaders and everything about them that doesn't change between draws.
    Pipeline
}

/// What a program should know about the graphics processor.
#[derive(Clone, Debug, Default)]
pub struct Info {
    /// What the driver calls it.
    pub name: String,
    /// Who made the driver, and its version.
    pub driver: String,
    /// Whether it is no graphics processor at all but a program that does its work. `mosaic_paint` is faster then.
    pub software: bool,
    /// The longest side of a texture.
    pub max_texture: u32,
    /// Whether [`Format::Rgba16f`] can be painted on.
    pub float_targets: bool,
    /// The most samples per pixel.
    pub max_samples: u32,
    /// What the pixels of the window are made of.
    pub window: Format,
}

/// What a buffer is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BufferKind {
    /// Vertices or instances that stay the same for long.
    Vertices,
    /// Vertices or instances that are written for every frame.
    Stream,
    /// Indices of vertices, 16 or 32 bits each.
    Indices,
}

/// What a pixel is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Format {
    /// Coverage, one byte.
    R8,
    /// Color, one byte per channel, premultiplied.
    #[default]
    Rgba8,
    /// Color with a large range.
    Rgba16f,
    /// Numbers for shaders. Can neither be painted on nor interpolated.
    Rgba32f,
    /// Distance from the viewer.
    Depth,
}

/// How a texture is looked at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    /// The nearest pixel.
    Nearest,
    /// Between the four nearest pixels.
    Linear,
    /// Also between two of its smaller versions.
    Mipmaps,
}

/// What shaders find beyond the edges of a texture.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Edge {
    /// The outermost pixels continue.
    Hold,
    /// It begins again.
    Repeat,
    /// It goes back, and then begins again.
    Mirror,
}

/// A texture to make.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TextureInfo {
    /// Pixels per row.
    pub width: u32,
    /// Number of rows.
    pub height: u32,
    /// What pixels are made of.
    pub format: Format,
    /// How shaders look at it.
    pub filter: Filter,
    /// What is beyond its edges: to the sides, and above and below.
    pub edges: [Edge; 2],
    /// Number of versions, each half as large as the one before.
    pub levels: u32,
    /// More than 1 for one that is only painted on, with several samples per pixel. See [`Pass::resolve`].
    pub samples: u32,
}

impl TextureInfo {
    /// One version, interpolated.
    pub const fn new(width: u32, height: u32, format: Format) -> Self {
        Self {
            width,
            height,
            format,
            filter: Filter::Linear,
            edges: [Edge::Hold; 2],
            levels: 1,
            samples: 1,
        }
    }
}

/// Type of a vertex attribute.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Attribute {
    /// So many 32-bit floating-point numbers.
    Float(u8),
    /// So many 16-bit whole numbers, which the shader sees as floating-point numbers.
    Short(u8),
    /// Four bytes, which stand for `0.0..=1.0`.
    Color,
    /// So many 32-bit whole numbers.
    Uint(u8),
}

/// The attributes in one buffer. Those of all buffers of a pipeline are numbered one after the other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Layout<'a> {
    /// Bytes from one vertex to the next.
    pub stride: u32,
    /// Whether attributes change from instance to instance instead of from vertex to vertex.
    pub instances: bool,
    /// Types, and offsets in bytes.
    pub attributes: &'a [(Attribute, u32)],
}

/// How new colors, which are premultiplied, combine with those that are there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mix {
    /// They replace them.
    Replace,
    /// They go in front of them.
    Over,
    /// Both are added.
    Plus,
    /// The inverse of the product of their inverses.
    Screen,
    /// Both are multiplied, as if light went through the new ones. Only their opacity goes in front of the old one.
    Times,
}

/// Which vertices belong together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Primitive {
    /// Three each.
    Triangles,
    /// Every one with the two before it.
    Strip,
    /// Two each.
    Lines,
}

/// Which sides of triangles are left out. Fronts are those whose corners go around counterclockwise as seen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cull {
    /// None.
    None,
    /// Those that show their back.
    Back,
    /// Those that show their front.
    Front,
}

/// How a pipeline uses distances from the viewer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Depth {
    /// Not at all.
    Ignore,
    /// Only what is nearer than all before is painted, and remembered.
    Nearer,
    /// Only what is nearer is painted, but not remembered: for things that can be seen through.
    Test,
}

/// A shader in the words of SPIR-V, which Vulkan takes. Both functions are called `main`.
///
/// The descriptor set 0 has at binding 0 what is `target` and `u` in GLSL, 17 times four numbers, and at the bindings 1 to 5 the textures `t0` to
/// `t4`, together with their samplers. Positions are those of Metal: y goes up, and z from 0 to w. Attributes of type [`Attribute::Short`] come as
/// whole numbers.
#[derive(Clone, Copy, Debug, Default)]
pub enum Spirv<'a> {
    /// There is none, so Vulkan refuses the shader.
    #[default]
    None,
    /// For vertices, and for pixels, as `mosaic_spirv` writes them.
    Words([&'a [u32]; 2]),
    /// A file of `ci/spirv.py`, and which of its modules are for vertices and for pixels. Where only distances are painted, nothing has to be there
    /// for pixels.
    Packed(&'a [u8], usize, Option<usize>),
}

impl Spirv<'_> {
    /// Whether this program has a device that takes them. Files don't have to be in it otherwise.
    pub const ARE_USED: bool = cfg!(all(
        feature = "vulkan",
        not(any(target_arch = "wasm32", target_vendor = "apple"))
    ));
}

/// Both parts of a shader in the languages of the devices, which use the one they know. Direct3D will add its own here.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shader<'a> {
    /// GLSL ES 3.00 that is also GLSL 3.30, without the line with the version: for vertices, and for pixels.
    ///
    /// The device puts these declarations before it:
    /// - `uniform vec4 target` with `vec4 place(vec2 pixel)`, which gives `gl_Position` for a pixel, and
    ///   `vec2 pixel()` for the pixel being painted, both counted from the top left corner. Shaders that compute
    ///   `gl_Position` themselves have to multiply its y, which goes up, by `-target.z`.
    /// - `uniform vec4 u[16]`, the numbers in [`Draw::uniforms`].
    /// - `uniform sampler2D t0`, `t1` and so on, up to `t4`, for [`Draw::textures`].
    pub glsl: [&'a str; 2],
    /// Metal's language, in pieces that follow each other, with the functions `vertex_main` and `fragment_main`.
    ///
    /// The device puts `struct Numbers` before it, which both functions get as `constant Numbers& n [[buffer(0)]]`:
    /// - `float4 place(float2 pixel)` gives the position for a pixel, counted from the top left corner. Shaders that
    ///   compute positions themselves have y going up, and z from 0 to w. The position that `fragment_main` gets is the
    ///   pixel being painted.
    /// - `float4 u[16]` are the numbers in [`Draw::uniforms`], and `float4 target` has the size of the target in `zw`.
    ///
    /// Attributes come as `[[stage_in]]` with their number as `[[attribute(0)]]` and so on, those of type
    /// [`Attribute::Short`] as `short`. [`Draw::textures`] are at `[[texture(0)]]` with their `[[sampler(0)]]`, and so on.
    pub metal: &'a [&'a str],
    /// The words for Vulkan.
    pub spirv: Spirv<'a>,
}

/// A pipeline to make.
#[derive(Clone, Copy, Debug)]
pub struct PipelineInfo<'a> {
    /// The program.
    pub shader: Shader<'a>,
    /// What is in the buffers.
    pub layouts: &'a [Layout<'a>],
    /// What is drawn.
    pub primitive: Primitive,
    /// How colors combine.
    pub mix: Mix,
    /// Use of distances. What ignores them can only be drawn in passes without them, and everything else only in passes with them.
    pub depth: Depth,
    /// Which sides are left out.
    pub cull: Cull,
    /// What it paints on. Nothing for passes that only have distances, where the colors of the shader are ignored.
    pub format: Option<Format>,
    /// Samples per pixel of what it paints on.
    pub samples: u32,
}

/// What is painted on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    /// The window, or whatever else the device was made for, with its width and height.
    Window(u32, u32),
    /// A texture.
    Texture(Texture),
}

/// What is there when a pass begins.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Load {
    /// What was there before.
    Keep,
    /// One premultiplied color.
    Clear([f32; 4]),
    /// It doesn't matter, because all of it will be painted.
    Discard,
}

/// Painting on one target without interruption.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pass {
    /// Where colors go. With nothing, only distances are painted, for shadows, and then there has to be a texture for them.
    pub target: Option<Target>,
    /// A texture for distances, of the same size. Shaders can look at them afterwards, unless they have several samples.
    /// The target is a texture then, too: with OpenGL, windows have no distances.
    pub depth: Option<Texture>,
    /// A texture that receives the average of all samples at the end.
    pub resolve: Option<Texture>,
    /// What is there first. Distances are always cleared, also outside of the area on some devices.
    pub load: Load,
    /// The part that is used. Nothing outside of it changes.
    pub area: IRect,
}

impl Pass {
    /// What says how large it is: where colors go, or else the distances.
    pub fn place(&self) -> Option<Target> {
        self.target.or(self.depth.map(Target::Texture))
    }
}

/// The number of values given with a draw.
pub const MAX_UNIFORMS: usize = 16;
/// The number of textures a draw can use.
pub const MAX_TEXTURES: usize = 5;

/// Something to draw.
#[derive(Clone, Copy, Debug)]
pub struct Draw<'a> {
    /// How.
    pub pipeline: Pipeline,
    /// Numbers for the shader, at most [`MAX_UNIFORMS`]. Those not given are undefined.
    pub uniforms: &'a [[f32; 4]],
    /// Textures for the shader, at most [`MAX_TEXTURES`].
    pub textures: &'a [Option<Texture>],
    /// One buffer for each layout, and where in it to start, in bytes.
    pub buffers: &'a [(Buffer, u32)],
    /// Indices of vertices, and where to start, in bytes. `true` if they have 32 bits. The largest number that they can have
    /// must not be a vertex, because Metal and WebGL 2 begin a new shape there.
    pub indices: Option<(Buffer, u32, bool)>,
    /// Nothing outside of this is painted.
    pub clip: IRect,
    /// Number of vertices, or of indices.
    pub count: u32,
    /// How often all of them are drawn.
    pub instances: u32,
}

/// Something that can run shaders. What it made goes away with it, unless it was freed before.
///
/// After the device is lost, for example because the driver was updated, the computer slept or there was no memory, calls do
/// nothing that anybody can count on, and [`Device::is_lost`] says so. Then everything has to be made again on a new device.
pub trait Device {
    /// What it is.
    fn info(&self) -> &Info;

    /// Whether everything on it is gone, or something was never there because there was no memory for it.
    fn is_lost(&mut self) -> bool;

    /// What was wrong with a call since this was asked last, for tests. There should never be anything.
    fn check(&mut self) -> Option<String>;

    /// Makes room for `size` bytes.
    fn buffer(&mut self, kind: BufferKind, size: u32) -> Buffer;

    /// Fills part of a buffer. A stream may be written once for each frame, from the start, and only if the last two frames
    /// didn't use it.
    fn write_buffer(&mut self, buffer: Buffer, offset: u32, data: &[u8]);

    /// Frees a buffer.
    fn free_buffer(&mut self, buffer: Buffer);

    /// Makes a texture whose pixels are undefined.
    fn texture(&mut self, info: &TextureInfo) -> Texture;

    /// Width and height of a texture. Nothing if it was freed.
    fn size(&mut self, texture: Texture) -> Option<(u32, u32)>;

    /// Fills part of a texture, outside of a pass. `data` has its rows without gaps, and `level` is 0 for the largest version.
    fn write_texture(&mut self, texture: Texture, level: u32, area: IRect, data: &[u8]);

    /// Computes the smaller versions from the largest, outside of a pass.
    fn make_mipmaps(&mut self, texture: Texture);

    /// Frees a texture.
    fn free_texture(&mut self, texture: Texture);

    /// Makes a pipeline.
    ///
    /// # Errors
    /// What the compiler says about the shader.
    fn pipeline(&mut self, info: &PipelineInfo) -> Result<Pipeline, String>;

    /// Frees a pipeline.
    fn free_pipeline(&mut self, pipeline: Pipeline);

    /// Starts painting.
    fn begin(&mut self, pass: &Pass);

    /// Draws something, within a pass.
    fn draw(&mut self, draw: &Draw);

    /// Ends a pass.
    fn end(&mut self);

    /// Copies pixels between targets that aren't the same, outside of a pass. `at` is where the upper left corner goes. Both
    /// have to have all of these pixels, and the same format.
    fn copy(&mut self, from: Target, area: IRect, to: Target, at: (i32, i32));

    /// Reads pixels of a target with [`Format::Rgba8`] or [`Format::R8`], `0xAABBGGRR`, row by row. This waits for everything
    /// before it.
    fn read(&mut self, from: Target, area: IRect) -> Vec<u32>;

    /// Sends everything on its way. Showing a window does that too.
    fn submit(&mut self);

    /// Nothing will be painted for a while: frees what is only needed for that, and makes sure that what was sent gets done
    /// even if the system stops the program.
    fn rest(&mut self) {}
}
