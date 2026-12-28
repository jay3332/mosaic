//! Turns functions of Mosaic into shaders, and says which ones can't be.
//!
//! The input is a [`Program`] after [`mono`](mosaic_ir::mono), best with [`OptLevel::Dev`](mosaic_ir::opt::OptLevel): functions such as
//! `float.sin` are recognized by their names, so they must not have been put in place of their calls.
//!
//! - [`check`] gives an error `gpu.unsupported` for everything in a function, and in what it calls, that graphics cards can't do.
//! - [`translate`] writes functions in one of the [`Language`]s.
//! - [`Kernel`] is a whole program that runs a function for every item of lists, for `mosaic_compute`.
//! - [`Pixel`] is a whole shader for the devices of `mosaic_gpu`, made of a function from a position to a color.
//!
//! The check is the translation without its result, so what passes it can be translated, into every language. Only a `Layer` and pictures pass it
//! and are for a [`Pixel`] alone.
//!
//! # What is the same as in the interpreter
//!
//! - Integers of up to 32 bits, bit for bit, and whether, why and where something stops the program. A graphics card can't stop, so the
//!   first stop is noted in `run.stop`, and what is computed after that doesn't count. [`Module::stop`] says what the number means.
//! - `bool`, structures, tuples, lists whose count is known when translating, and enums whose cases hold nothing.
//! - The order in which things happen, as far as it can be noticed.
//!
//! # What isn't
//!
//! - `float` has 32 bits there. So has everything that is stored like one: lengths, times, angles, shares. Only what is made of constants alone is
//!   computed with 64, when translating.
//! - `float32` is what the language says with Metal and CUDA, whose `+ - * /` follow IEEE 754 if the compiler isn't told otherwise. GLSL and
//!   WGSL let the compiler compute `a * b + c` with one rounding instead of two and divide by multiplying, and have no way to forbid it, so
//!   the last digits can differ, and dividing by more than 8e37 can give 0. HLSL has a way for the first, `/Gis`, but Direct3D also divides by
//!   multiplying. `%` is exact everywhere.
//! - GLSL and WGSL let the compiler assume that arithmetic never gives NaN, and GLSL has 0 without a sign. So `0.0 / 0.0`, the difference of
//!   two infinities and the root of a negative number can be any number there, and so can what comes of them, such as a color that is
//!   mixed with them. What is NaN is compared as everywhere, also by `min`, `max`, `clamp`, `match` and `is_nan`.
//! - Numbers below about 1.2e-38 can be taken for 0, but not with CUDA. Direct3D does so if its compiler isn't asked for something else.
//! - Because of this, something in the middle of a calculation can be too large or too small for a number with 32 bits where the processor,
//!   which computes `float` with 64, has no such trouble: `(x * x + y * y).sqrt()` is infinite from about 1.8e19.
//! - `sin`, `pow` and the like are those of the graphics card. Colors are mixed with these, so a channel can be off by one. The sine of numbers with
//!   many digits before the point can be anything from -1 to 1.
//! - With CUDA, though, `float32.sin`, `exp` and `pow` give the same bits as on the processor. They take two to seven times as long as the
//!   card's, and up to 1.8 times in a kernel that does nothing else with its lists. An exponent has all of its digits only if it is a constant or
//!   a `float32`. So a function whose floating-point numbers are all `float32` gives the same with CUDA, and [`is_exact_with_cuda`] finds these.
//! - A run stops with [`Stop::TooLong`] if its loops take more than [`MOST_ROUNDS`] rounds together, and for an item of a [`Kernel`]
//!   more than [`MOST_CARD_ROUNDS`]. Otherwise it could hang the graphics card, and the screen with it. The processor may go on for an item
//!   until [`MOST_KERNEL_ROUNDS`]. Every round counts that has begun, also in loops in loops, in functions that are called, and in what makes a
//!   constant list. It may be noticed up to about 2,000 rounds late. If something else stops in between, or in the same function or round,
//!   either of the two can be what is told.
#![forbid(unsafe_code)]

mod branches;
mod dialect;
mod exact;
mod kernel;
mod library;
mod lower;
mod pixel;
mod shape;

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{CellId, CompId, FuncId, IntTy, Program, TokenId};

pub use dialect::{CUDA_OPTIONS, Language};
pub use exact::is_exact_with_cuda;
pub use kernel::{Kernel, Param};
pub use pixel::{Backdrop, Frame, Number, OnStop, Pixel};

/// How many rounds the loops of one run can take together.
pub const MOST_ROUNDS: u32 = 65_536;

/// The same for an item of a [`Kernel`], which may go through a long list.
pub const MOST_KERNEL_ROUNDS: u32 = 16_777_216;

/// How many of these a graphics card does. An item can't be cut into pieces, and while it runs, the screen stands still. So the processor
/// has to compute a kernel for which a card says [`Stop::TooLong`].
pub const MOST_CARD_ROUNDS: u32 = 1_048_576;

/// Why a run stopped. The number is what `run.stop` has in its last three bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u32)]
pub enum Stop {
    /// The result of integer arithmetic doesn't fit its type.
    Overflow = 1,
    /// An integer was divided by zero.
    DivideByZero = 2,
    /// A shift by a negative number of bits or by too many.
    Shift = 3,
    /// Rounding gave a number that isn't an `int`.
    FloatToInt = 4,
    /// A position that the list doesn't have.
    ListIndex = 5,
    /// `panic`
    Panic = 6,
    /// More than [`MOST_ROUNDS`] or [`MOST_CARD_ROUNDS`]. The only reason that the processor doesn't have.
    TooLong = 7,
}

impl Stop {
    const ALL: [Self; 7] = [
        Self::Overflow,
        Self::DivideByZero,
        Self::Shift,
        Self::FloatToInt,
        Self::ListIndex,
        Self::Panic,
        Self::TooLong,
    ];

    /// The code as shown to people, the same as in appendix E of the specification: `int.overflow`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Overflow => "int.overflow",
            Self::DivideByZero => "int.divide_by_zero",
            Self::Shift => "int.shift",
            Self::FloatToInt => "float.to_int",
            Self::ListIndex => "list.index",
            Self::Panic => "program.panic",
            Self::TooLong => "gpu.too_long",
        }
    }
}

/// A stop of a run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stopped {
    /// Why.
    pub reason: Stop,
    /// Where in the source.
    pub span: Span,
    /// What `panic` was given.
    pub message: Option<Symbol>,
}

/// Somewhere that a run can stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Site {
    pub span: Span,
    pub message: Option<Symbol>,
}

/// Functions in some language.
#[derive(Clone, Debug)]
pub struct Module {
    /// Types, the variable or type `run`, helpers and functions, each after everything that it uses. Entry points go after it.
    ///
    /// In WGSL, functions may call `mo_zero()` and `mo_keep()`, so that NVIDIA's compiler for Vulkan computes their products and branches right. Who
    /// writes the shader around them has to give these too. The first one is a number that is always 0, which compilers must not know, and the
    /// second one writes something to a buffer if it isn't: `fn mo_zero() -> u32 { return uniforms.zero; }` and
    /// `fn mo_keep() { if (uniforms.zero != 0u) { results[0] = 0u; } }`. Whole numbers among the arguments have to be as they were read from a
    /// buffer, or the number of the item, and not something that the shader adds constants to.
    ///
    /// GLSL for pictures may call `mo_zero()` too, for Vulkan. It is the constant 0 there if nothing in front of the text defines it.
    pub text: String,
    /// The functions that were asked for, in that order.
    pub functions: Vec<Function>,
    /// Values that all runs have in common, which functions read from their instance or from the theme. They are members of `run`.
    pub inputs: Vec<Input>,
    sites: Vec<Site>,
}

impl Module {
    /// What the number in `run.stop` means. Nothing if it is 0: then the run went to its end.
    pub fn stop(&self, stop: u32) -> Option<Stopped> {
        let reason = *Stop::ALL.get((stop & 7).checked_sub(1)? as usize)?;
        let site = self.sites.get((stop >> 3) as usize)?;
        Some(Stopped {
            reason,
            span: site.span,
            message: site.message,
        })
    }
}

/// A function in a [`Module`].
#[derive(Clone, Debug)]
pub struct Function {
    /// What it is called there.
    pub name: String,
    /// Whether it takes `run` first: `RUN` in the [dialect](Language::spell). `run.stop` and `run.rounds` have to be 0 before the
    /// first call, and `run.stop` says after it whether the result counts.
    pub takes_run: bool,
    /// Types of the parameters.
    pub params: Vec<Type>,
    /// Type of the result. A function that changes its first parameter gives a structure with its last value and the result, or only that
    /// value if there is no result.
    pub result: Type,
}

/// Something that a function reads and that isn't an argument.
#[derive(Clone, Debug)]
pub struct Input {
    /// The member of `run`.
    pub name: String,
    /// Its type.
    pub ty: Type,
    /// Where it comes from.
    pub source: Source,
}

/// Where an [`Input`] comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Source {
    /// A cell of the instance: for a `draw`, one of its parameters.
    Cell(CompId, CellId),
    /// A token of the theme.
    Token(TokenId),
}

/// How a type looks in a shader.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Type {
    /// No value.
    Void,
    /// `bool`
    Bool,
    /// `uint` for [`IntTy::U32`], and otherwise `int`.
    Int(IntTy),
    /// `float`: also `float32` and dimensions.
    Float,
    /// `0xRRGGBBAA` in a `uint`.
    Color,
    /// The number of a case in a `uint`.
    Case,
    /// What is behind an effect: a `uint` that says nothing.
    Layer,
    /// A struct or tuple.
    Struct {
        /// The type there. `make_` before it gives a function that takes a value for each field.
        name: String,
        /// Names and types of the fields.
        fields: Vec<(String, Self)>,
    },
    /// A picture to read, for a [`Pixel`]: a `uint` with its number.
    Picture,
    /// A list of any length in the memory of the card, for a parameter of a [`Kernel`] with one value for all items: a `uint` that says
    /// nothing.
    Buffer {
        /// Type of the items.
        item: Box<Self>,
    },
    /// A list.
    List {
        /// The type there: a structure with an array `at`. `make_` before it gives a function that fills it with one value.
        name: String,
        /// Type of the items.
        item: Box<Self>,
        /// How many there are.
        count: u32,
    },
}

impl Type {
    /// What it is called there.
    pub fn name(&self) -> &str {
        match self {
            Self::Void => "void",
            Self::Bool => "bool",
            Self::Int(IntTy::U32)
            | Self::Color
            | Self::Case
            | Self::Layer
            | Self::Picture
            | Self::Buffer { .. } => "uint",
            Self::Int(_) => "int",
            Self::Float => "float",
            Self::Struct { name, .. } | Self::List { name, .. } => name,
        }
    }
}

/// Says what in a function can't run on a graphics card, and why: errors with the code `gpu.unsupported`, none if it can.
///
/// Each names the construct and is where that is written, with the calls that lead there as labels.
///
/// A `Layer` and pictures are right here, because a [`Pixel`] can have them. Nothing else can, so for these there may still be an error later.
pub fn check(program: &Program, func: FuncId) -> Vec<Diagnostic> {
    let mut lower = lower::Lower::new(program, true);
    lower.entry(func);
    lower.problems
}

/// Writes functions in a language, with everything that they use.
///
/// # Errors
/// What [`check`] says about them, and that something has a `Layer` or a picture.
pub fn translate(
    program: &Program,
    funcs: &[FuncId],
    language: Language,
) -> Result<Module, Vec<Diagnostic>> {
    translate_for(program, funcs, language, MOST_ROUNDS, None, false)
}

/// The function of a [`Pixel`] by itself, for whoever computes it without a graphics card.
///
/// Its text calls `mo_behind(RUN, x, y)`, `mo_picture(RUN, number, x, y, is_smooth)` and `mo_value`, which takes the same, where the function
/// looks at what is behind it and at pictures. They have to be given. The inputs are those of the [`Pixel`], in the same order.
///
/// The text for CUDA has none of CUDA's own helpers here, unlike that of [`translate`]: `mosaic_c` makes C of it, for processors.
///
/// # Errors
/// What [`check`] says about it.
pub fn translate_pixel(
    program: &Program,
    func: FuncId,
    language: Language,
) -> Result<Module, Vec<Diagnostic>> {
    let nothing = |_: &str, _: &[Input]| Default::default();
    translate_for(
        program,
        &[func],
        language,
        MOST_ROUNDS,
        Some(&nothing),
        false,
    )
}

/// Like `translate`, with another number of rounds for all loops together, and for shaders with what [`lower::Lower::text`] needs to see
/// what is behind them and pictures. With `has_buffers`, parameters can be lists of any length.
fn translate_for(
    program: &Program,
    funcs: &[FuncId],
    language: Language,
    rounds: u32,
    sight: Option<lower::Sight>,
    has_buffers: bool,
) -> Result<Module, Vec<Diagnostic>> {
    let translated = |counts| {
        let mut lower = lower::Lower::new(program, sight.is_some());
        lower.has_buffers = has_buffers;
        // `mosaic_c` makes C of the text for a pixel, and C doesn't have what these helpers use.
        lower.has_own = language == Language::Cuda && sight.is_none();
        // GLSL for pictures becomes SPIR-V, too.
        lower.hides_factors =
            language.can_mix_up() || language == Language::Glsl && sight.is_some();
        lower.counts = counts;
        let functions: Vec<_> = funcs.iter().map(|func| lower.entry(*func)).collect();
        (lower, functions)
    };
    let (mut lower, mut functions) = translated(false);
    // Most shaders have few loops, and those need no count. Only now is that known.
    if lower.most > rounds {
        (lower, functions) = translated(true);
    }
    if !lower.problems.is_empty() {
        return Err(lower.problems);
    }
    Ok(Module {
        text: lower.text(language, rounds, sight),
        functions: functions
            .into_iter()
            .map(|f| f.expect("there are no problems"))
            .collect(),
        inputs: lower.inputs(),
        sites: lower.sites,
    })
}
