//! Whole shaders for `mosaic_gpu`: a rectangle whose pixels a function paints.

use mosaic_base::Diagnostic;
use mosaic_ir::{FuncId, Program};

use crate::{Function, Input, Language, Module, Type, lower, translate};

/// Numbers that a device gives a shader, in groups of four: `u` in both languages.
const MOST_NUMBERS: usize = 64;

/// The first ones: a [`Frame`].
const FRAME_NUMBERS: usize = 10;

/// What a pixel shows for which the function stopped, not premultiplied: a color that nobody mistakes for a picture.
const STOPPED: &str = "4278255615u";

/// A shader that paints a rectangle with a function `(at: Point, size: Size) -> Color`.
///
/// `glsl` and `metal` are what `mosaic_gpu::device::Shader` takes. It is drawn as a strip of four vertices without attributes, gives
/// premultiplied colors and gets its numbers from [`numbers`](Self::numbers).
///
/// A pixel for which the function stops is magenta.
#[derive(Clone, Debug)]
pub struct Pixel {
    /// For vertices, and for pixels.
    pub glsl: [String; 2],
    /// With `vertex_main` and `fragment_main`.
    pub metal: String,
    /// What the function reads besides its arguments, such as the parameters of a `draw`.
    pub inputs: Vec<Input>,
}

/// Where a shader paints.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame {
    /// The pixels of the target that are painted: left, top, right and bottom. It can be less than the view.
    pub pixels: [f32; 4],
    /// The pixel at which the view starts: `at` is 0 there.
    pub origin: [f32; 2],
    /// Pixels per `px`.
    pub scale: f32,
    /// What the color is multiplied with, from 0 to 1.
    pub opacity: f32,
    /// Width and height of the view in `px`.
    pub size: [f32; 2],
}

/// A value for a part of an [`Input`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Number {
    /// `bool`
    Bool(bool),
    /// An integer with at most 32 bits.
    Int(i64),
    /// `float`, `float32` and dimensions.
    Float(f32),
    /// `0xRRGGBBAA`
    Color(u32),
    /// The number of a case of an enum.
    Case(u32),
}

/// How many floating-point numbers hold a value. 32 bits of an integer take two, because the bits of a number may change on the way, for
/// example if they mean NaN.
fn size(ty: &Type) -> usize {
    match ty {
        Type::Void => 0,
        Type::Bool | Type::Float => 1,
        Type::Int(_) | Type::Color | Type::Case => 2,
        Type::Struct { fields, .. } => fields.iter().map(|(_, ty)| size(ty)).sum(),
        Type::List { item, count, .. } => size(item).saturating_mul(*count as usize),
    }
}

/// Whether it is a struct of two numbers, such as `Point` and `Size`.
fn is_pair(ty: &Type) -> bool {
    matches!(ty, Type::Struct { fields, .. } if fields.len() == 2 && fields.iter().all(|(_, ty)| *ty == Type::Float))
}

impl Pixel {
    /// Makes the shader for a function.
    ///
    /// # Errors
    /// What [`check`](crate::check) says about the function, or that it isn't one from a position and a size to a color, or that it reads
    /// more than a shader is given.
    pub fn new(program: &Program, func: FuncId) -> Result<Self, Vec<Diagnostic>> {
        let module = translate(program, &[func], Language::Glsl)?;
        let function = &module.functions[0];
        let decl = &program.funcs[func];
        let refuse = |why: &str| {
            let what = format!("`{}` as a shader", decl.name);
            Err(vec![lower::unsupported(decl.span, &what, why)])
        };
        if !(function.params.len() == 2
            && function.params.iter().all(is_pair)
            && function.result == Type::Color)
        {
            return refuse("A shader is a function like `pixel(at: Point, size: Size) -> Color`.");
        }
        let numbers: usize = module.inputs.iter().map(|input| size(&input.ty)).sum();
        let most = MOST_NUMBERS - FRAME_NUMBERS;
        if numbers > most {
            return refuse(&format!(
                "It reads {numbers} numbers besides its arguments, and there is room for {most}. A color or an integer takes two."
            ));
        }
        let metal = translate(program, &[func], Language::Metal)?;
        Ok(Self {
            glsl: [
                "void main() {\n  gl_Position = place(mix(u[0].xy, u[0].zw, vec2(gl_VertexID & 1, gl_VertexID >> 1)));\n}\n".into(),
                format!(
                    "{}out vec4 mo_color;\nvoid main() {{\n  vec2 at = pixel();\n{}  mo_color = vec4(red, green, blue, alpha);\n}}\n",
                    module.text,
                    main(&module, Language::Glsl)
                ),
            ],
            metal: format!(
                "{}vertex float4 vertex_main(uint i [[vertex_id]], constant Numbers& n [[buffer(0)]]) {{\n  return n.place(mix(n.u[0].xy, n.u[0].zw, float2(i & 1, i >> 1)));\n}}\nfragment float4 fragment_main(float4 at [[position]], constant Numbers& n [[buffer(0)]]) {{\n  mo_Run run;\n{}  return float4(red, green, blue, alpha);\n}}\n",
                metal.text,
                main(&metal, Language::Metal)
            ),
            inputs: module.inputs,
        })
    }

    /// The numbers for a draw. `values` are those of the [`inputs`](Self::inputs) in their order, each field and item of them one after
    /// the other. Nothing if they don't fit the inputs.
    pub fn numbers(&self, frame: &Frame, values: &[Number]) -> Option<Vec<[f32; 4]>> {
        let mut all = Vec::with_capacity(MOST_NUMBERS);
        all.extend(frame.pixels);
        all.extend(frame.origin);
        all.extend([frame.scale, frame.opacity]);
        all.extend(frame.size);
        let mut values = values.iter();
        for input in &self.inputs {
            put(&input.ty, &mut values, &mut all)?;
        }
        if values.next().is_some() {
            return None;
        }
        all.resize(all.len().next_multiple_of(4), 0.0);
        let (groups, _) = all.as_chunks();
        Some(groups.to_vec())
    }
}

fn put(ty: &Type, values: &mut std::slice::Iter<'_, Number>, all: &mut Vec<f32>) -> Option<()> {
    let bits = match (ty, values.as_slice().first()) {
        (Type::Void, _) => return Some(()),
        (Type::Struct { fields, .. }, _) => {
            return fields.iter().try_for_each(|(_, ty)| put(ty, values, all));
        }
        (Type::List { item, count, .. }, _) => {
            return (0..*count).try_for_each(|_| put(item, values, all));
        }
        (Type::Bool, Some(Number::Bool(value))) => {
            all.push((*value).into());
            None
        }
        (Type::Float, Some(Number::Float(value))) => {
            all.push(*value);
            None
        }
        (Type::Int(int), Some(Number::Int(value))) => {
            let (least, most) = int.range();
            if !(least..=most).contains(&i128::from(*value)) {
                return None;
            }
            // The low 32 bits, whatever the sign.
            Some(*value as u32)
        }
        (Type::Color, Some(Number::Color(value))) | (Type::Case, Some(Number::Case(value))) => {
            Some(*value)
        }
        _ => return None,
    };
    if let Some(bits) = bits {
        all.extend([bits & 0xffff, bits >> 16].map(|half| half as f32));
    }
    values.next();
    Some(())
}

/// Reads the inputs, runs the function for the pixel `at` and leaves `red`, `green`, `blue` and `alpha`.
fn main(module: &Module, language: Language) -> String {
    let u = if language == Language::Metal {
        "n.u"
    } else {
        "u"
    };
    let number = |i: usize| format!("{u}[{}].{}", i / 4, ["x", "y", "z", "w"][i % 4]);
    let mut out = String::from("run.stop = 0u;\nrun.rounds = 0u;\n");
    let mut next = FRAME_NUMBERS;
    for input in &module.inputs {
        read(
            &input.ty,
            &format!("run.{}", input.name),
            &number,
            &mut next,
            &mut out,
        );
    }
    let Function {
        name,
        takes_run,
        params,
        ..
    } = &module.functions[0];
    out += &format!(
        "uint color = {name}({}make_{}((at.x - {}) / {scale}, (at.y - {}) / {scale}), make_{}({}, {}));\n",
        if *takes_run { "RUN, " } else { "" },
        params[0].name(),
        number(4),
        number(5),
        params[1].name(),
        number(8),
        number(9),
        scale = number(6),
    );
    out += &format!("if (run.stop != 0u) {{ color = {STOPPED}; }}\n");
    out += &format!(
        "float alpha = (float(color & 255u) / 255.0) * {};\n",
        number(7)
    );
    for (name, shift) in [("red", 24), ("green", 16), ("blue", 8)] {
        out += &format!("float {name} = (float((color >> {shift}u) & 255u) / 255.0) * alpha;\n");
    }
    let text = language.spell(&out);
    text.lines().map(|line| format!("  {line}\n")).collect()
}

fn read(
    ty: &Type,
    place: &str,
    number: &dyn Fn(usize) -> String,
    next: &mut usize,
    out: &mut String,
) {
    let first = *next;
    let word = || {
        format!(
            "((uint({}) << 16u) | uint({}))",
            number(first + 1),
            number(first)
        )
    };
    let value = match ty {
        Type::Void => return,
        Type::Struct { fields, .. } => {
            for (name, ty) in fields {
                read(ty, &format!("{place}.{name}"), number, next, out);
            }
            return;
        }
        Type::List { item, count, .. } => {
            for i in 0..*count {
                read(item, &format!("{place}.at[{i}]"), number, next, out);
            }
            return;
        }
        Type::Bool => format!("({} != 0.0)", number(first)),
        Type::Float => number(first),
        Type::Int(int) if int.range().0 < 0 || int.range().1 <= i128::from(i32::MAX) => {
            format!("int({})", word())
        }
        Type::Int(_) | Type::Color | Type::Case => word(),
    };
    *next += size(ty);
    *out += &format!("{place} = {value};\n");
}
