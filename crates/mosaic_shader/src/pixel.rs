//! Whole shaders for `mosaic_gpu`: a rectangle whose pixels a function paints.

use mosaic_base::Diagnostic;
use mosaic_ir::{FuncId, Program};

use crate::{Input, Language, MOST_ROUNDS, Module, Stopped, Type, lower, translate_for};

/// Numbers that a device gives a shader, in groups of four: `u` in both languages.
const MOST_NUMBERS: usize = 64;

/// The first ones: a [`Frame`], without and with a [`Backdrop`].
const FRAME_NUMBERS: usize = 15;
const BACKDROP_NUMBERS: usize = 10;

/// A shader that paints a rectangle with a function `(at: Point, size: Size) -> Color`, or with an effect, which gets a `Layer` as well.
///
/// `glsl` and `metal` are what `mosaic_gpu::device::Shader` takes. It is drawn as a strip of four vertices without attributes, gives
/// premultiplied colors that replace what is there, and gets its numbers from [`numbers`](Self::numbers). An effect sees the pixels behind it in
/// the first texture.
#[derive(Clone, Debug)]
pub struct Pixel {
    /// For vertices, and for pixels.
    pub glsl: [String; 2],
    /// With `vertex_main` and `fragment_main`.
    pub metal: String,
    /// What the function reads besides its arguments, such as the parameters of a `draw`.
    pub inputs: Vec<Input>,
    /// Whether it is an effect.
    pub is_effect: bool,
    /// How many pictures it reads: those among the [`inputs`](Self::inputs), in their order. They are in the textures after the first.
    pub pictures: usize,
    module: Module,
}

/// What a pixel shows for which the function stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnStop {
    /// A color that nobody mistakes for a picture, while developing.
    Magenta,
    /// Nothing, in a finished program.
    Clear,
}

/// Where a shader paints.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame {
    /// The pixels of the target that are painted: left, top, right and bottom.
    pub pixels: [f32; 4],
    /// Gives the position in the view for the middle of a pixel: `x * m[0] + y * m[2] + m[4]` and `x * m[1] + y * m[3] + m[5]`. Pixels around the
    /// view get the position at its edge.
    pub to_view: [f32; 6],
    /// Width and height of the view in `px`.
    pub size: [f32; 2],
    /// 1 for painting. With a larger number, each pixel of the target stands for a square with so many pixels to a side, starting with that at
    /// 0, and gets the first [stop](Pixel::stop) of one of them, or 0: the bits of a color are those of the number, the uppermost in red.
    pub step: f32,
    /// The middle of the last pixel that such squares may have. The others are left out.
    pub last: [f32; 2],
    /// What is behind an effect.
    pub behind: Option<Backdrop>,
}

/// A copy of what is behind an effect, in a texture.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Backdrop {
    /// Gives the place in the texture for a position in the view, in the same way as [`Frame::to_view`].
    pub to_texture: [f32; 6],
    /// The first and the last texel that belong to it. The outermost ones go on beyond its edges.
    pub texels: [f32; 4],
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
        Type::Void | Type::Picture => 0,
        Type::Bool | Type::Float => 1,
        Type::Int(_) | Type::Color | Type::Case => 2,
        // Nobody can give one.
        Type::Layer | Type::Buffer { .. } => MOST_NUMBERS,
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
    pub fn new(program: &Program, func: FuncId, on_stop: OnStop) -> Result<Self, Vec<Diagnostic>> {
        let is_effect = program.funcs[func].params > 2;
        let translated = |language| {
            let sight = |text: &str, inputs: &[Input]| sight(language, is_effect, text, inputs);
            translate_for(program, &[func], language, MOST_ROUNDS, Some(&sight), false)
        };
        let module = translated(Language::Glsl)?;
        let function = &module.functions[0];
        let decl = &program.funcs[func];
        let refuse = |why: &str| {
            let what = format!("`{}` as a shader", decl.name);
            Err(vec![lower::unsupported(decl.span, &what, why)])
        };
        let has_form = match &function.params[..] {
            [at, size] | [at, size, Type::Layer] => is_pair(at) && is_pair(size),
            _ => false,
        };
        if !has_form || function.result != Type::Color {
            return refuse(FORMS);
        }
        let pictures = all_pictures(&module.inputs);
        if pictures > MOST_PICTURES {
            return refuse(&format!(
                "It reads {pictures} pictures, and there is room for {MOST_PICTURES}."
            ));
        }
        let numbers: usize = module.inputs.iter().map(|input| size(&input.ty)).sum();
        let most = MOST_NUMBERS - first_input(is_effect) - pictures * PICTURE_NUMBERS;
        if numbers > most {
            return refuse(&format!(
                "It reads {numbers} numbers besides its arguments, and there is room for {most}. A color or an integer takes two."
            ));
        }
        let metal = translated(Language::Metal)?;
        let (mut metal_textures, mut metal_run) = (String::new(), String::new());
        for i in 0..=pictures {
            if metal.text.contains(&format!(" mo_t{i};")) {
                metal_textures += &format!(", texture2d<float> t{i} [[texture({i})]]");
                metal_run += &format!("  run.mo_t{i} = t{i};\n");
            }
        }
        if !metal_run.is_empty() {
            metal_run += "  run.mo_u = n.u;\n";
        }
        Ok(Self {
            glsl: [
                "void main() {\n  gl_Position = place(mix(u[0].xy, u[0].zw, vec2(gl_VertexID & 1, gl_VertexID >> 1)));\n}\n".into(),
                format!(
                    "{}out vec4 mo_color;\nvoid main() {{\n  vec2 at = pixel();\n{}  mo_color = vec4(red, green, blue, alpha);\n}}\n",
                    module.text,
                    main(&module, Language::Glsl, on_stop)
                ),
            ],
            metal: format!(
                "{}vertex float4 vertex_main(uint i [[vertex_id]], constant Numbers& n [[buffer(0)]]) {{\n  return n.place(mix(n.u[0].xy, n.u[0].zw, float2(i & 1, i >> 1)));\n}}\nfragment float4 fragment_main(float4 at [[position]], constant Numbers& n [[buffer(0)]]{metal_textures}) {{\n  mo_Run run;\n{metal_run}{}  return float4(red, green, blue, alpha);\n}}\n",
                metal.text,
                main(&metal, Language::Metal, on_stop)
            ),
            inputs: module.inputs.clone(),
            is_effect,
            pictures,
            module,
        })
    }

    /// What the number means that a stop gives with a large [`Frame::step`]. Nothing for 0.
    pub fn stop(&self, number: u32) -> Option<Stopped> {
        self.module.stop(number)
    }

    /// The numbers for a draw: those of the frame, width and height for each picture, and then the [`values`](Self::values), padded to groups
    /// of four. The size of a picture that isn't there is 0. The height of a picture with numbers is negative, and each of its texels has four of them.
    ///
    /// # Panics
    /// If there is a backdrop for something that isn't an effect, or none for an effect, or another number of pictures.
    pub fn numbers(&self, frame: &Frame, pictures: &[[f32; 2]], values: &[f32]) -> Vec<[f32; 4]> {
        assert_eq!(pictures.len(), self.pictures);
        assert_eq!(frame.behind.is_some(), self.is_effect);
        let mut all = Vec::with_capacity(MOST_NUMBERS);
        all.extend(frame.pixels);
        all.extend(frame.to_view);
        all.extend(frame.size);
        all.push(frame.step);
        all.extend(frame.last);
        if let Some(behind) = &frame.behind {
            all.extend(behind.to_texture);
            all.extend(behind.texels);
        }
        all.extend(pictures.as_flattened());
        all.extend(values);
        all.resize(all.len().next_multiple_of(4), 0.0);
        let (groups, _) = all.as_chunks();
        groups.to_vec()
    }

    /// The numbers for the [`inputs`](Self::inputs). `values` are given in their order, each field and item of them one after the other. Nothing if they
    /// don't fit the inputs.
    pub fn values(&self, values: &[Number]) -> Option<Vec<f32>> {
        let mut all = Vec::new();
        let mut values = values.iter();
        for input in &self.inputs {
            put(&input.ty, &mut values, &mut all)?;
        }
        values.next().is_none().then_some(all)
    }
}

const FORMS: &str = "A shader is a function like `pixel(at: Point, size: Size) -> Color`, or for an effect `pixel(at: Point, size: Size, behind: Layer) -> Color`.";

fn first_input(is_effect: bool) -> usize {
    FRAME_NUMBERS + if is_effect { BACKDROP_NUMBERS } else { 0 }
}

/// How a number is read, if `u` has them.
fn number(u: &str, i: usize) -> String {
    format!("{u}[{}].{}", i / 4, ["x", "y", "z", "w"][i % 4])
}

/// The numbers of a picture: its width, and its height, which is negative if it has numbers and not colors.
const PICTURE_NUMBERS: usize = 2;

/// Pictures that a shader can read, besides what is behind it.
const MOST_PICTURES: usize = 4;

/// How many pictures a value has.
fn pictures(ty: &Type) -> usize {
    match ty {
        Type::Picture => 1,
        Type::Struct { fields, .. } => fields.iter().map(|(_, ty)| pictures(ty)).sum(),
        Type::List { item, count, .. } => pictures(item).saturating_mul(*count as usize),
        _ => 0,
    }
}

fn all_pictures(inputs: &[Input]) -> usize {
    let each = inputs.iter().map(|input| pictures(&input.ty));
    each.fold(0, usize::saturating_add)
}

/// What a language needs for `mo_behind`, which gives the color behind a position, and for `mo_picture` and `mo_value`, which read a picture: more
/// members of `mo_Run`, and the functions. They mix the four nearest texels themselves, because samplers only have 8 bits for where between them it
/// is.
fn sight(language: Language, is_effect: bool, text: &str, inputs: &[Input]) -> [String; 2] {
    let sees_behind = text.contains("mo_behind(");
    let reads = text.contains("mo_picture(") || text.contains("mo_value(");
    let count = all_pictures(inputs);
    if !sees_behind && !reads {
        return Default::default();
    }
    let is_metal = language == Language::Metal;
    let (params, run, u) = if is_metal {
        ("thread mo_Run& run, ", "run, ", "run.mo_u")
    } else {
        ("", "", "u")
    };
    let texel = |number: usize| {
        if is_metal {
            format!("run.mo_t{number}.read(uint2(p), 0)")
        } else {
            format!("texelFetch(t{number}, p, 0)")
        }
    };
    let mut members = String::new();
    if is_metal {
        members += "  constant float4* mo_u;\n";
        let all = usize::from(!sees_behind)..=if reads { count } else { 0 };
        members.extend(all.map(|number| format!("  texture2d<float> mo_t{number};\n")));
    }
    let mut text = String::from(
        "uint mo_straight(vec4 c) {
  float alpha = floor((c.w * 255.0) + 0.5);
  if (alpha <= 0.0) { return 0u; }
  vec4 v = floor((min(c / c.w, vec4(1.0)) * 255.0) + 0.5);
  return (uint(v.x) << 24u) | (uint(v.y) << 16u) | (uint(v.z) << 8u) | uint(alpha);
}
",
    );
    if sees_behind {
        text += &behind(params, run, u, &texel(0));
    }
    if reads {
        let first = first_input(is_effect);
        let mut sizes = String::new();
        let mut texels = String::new();
        for i in 0..count {
            let [width, height] = [0, 1].map(|k| number(u, first + i * PICTURE_NUMBERS + k));
            sizes += &format!("  if (n == {i}u) {{ return vec2({width}, {height}); }}\n");
            texels += &format!("  if (n == {i}u) {{ return {}; }}\n", texel(i + 1));
        }
        text += &format!(
            "vec2 mo_size_of({params}uint n) {{
{sizes}  return vec2(0.0);
}}
vec4 mo_load({params}uint n, ivec2 p) {{
{texels}  return vec4(0.0);
}}
float mo_number({params}uint n, ivec2 p) {{ return mo_load({run}n, ivec2(p.x >> 2, p.y))[p.x & 3]; }}
{}",
            PICTURES.replace("PARAMS", params).replace("RUN, ", run)
        );
    }
    if is_metal {
        text = text.replace("ivec2", "int2").replace("vec", "float");
    }
    [members, text]
}

/// Reads pictures. Four numbers are in one texel.
const PICTURES: &str = "vec3 mo_around(float v, float size, bool is_smooth) {
  if (is_smooth == false) {
    float one = floor(clamp(v * size, 0.0, size - 1.0));
    return vec3(one, one, 0.0);
  }
  float q = floor((clamp((v * size) - 0.5, 0.0, size - 1.0) * 256.0) + 0.5) / 256.0;
  float first = floor(q);
  return vec3(first, min(first + 1.0, size - 1.0), q - first);
}
float mo_height(PARAMSuint n, vec2 size, float x, float y, bool is_smooth) {
  vec3 across = mo_around(x, size.x, is_smooth);
  vec3 down = mo_around(y, size.y, is_smooth);
  float a = mo_number(RUN, n, ivec2(vec2(across.x, down.x)));
  float b = mo_number(RUN, n, ivec2(vec2(across.y, down.x)));
  float c = mo_number(RUN, n, ivec2(vec2(across.x, down.y)));
  float d = mo_number(RUN, n, ivec2(vec2(across.y, down.y)));
  float above = a + ((b - a) * across.z);
  float below = c + ((d - c) * across.z);
  return above + ((below - above) * down.z);
}
uint mo_picture(PARAMSuint n, float x, float y, bool is_smooth) {
  vec2 size = mo_size_of(RUN, n);
  if (size.x <= 0.0) { return 0u; }
  if (size.y < 0.0) {
    float v = mo_height(RUN, n, vec2(size.x, -size.y), x, y, is_smooth);
    float light = 0.0;
    if (v > 0.0) { light = min(v, 1.0); }
    uint gray = uint(floor((light * 255.0) + 0.5));
    return (gray << 24u) | (gray << 16u) | (gray << 8u) | 255u;
  }
  vec3 across = mo_around(x, size.x, is_smooth);
  vec3 down = mo_around(y, size.y, is_smooth);
  vec4 a = mo_load(RUN, n, ivec2(vec2(across.x, down.x)));
  vec4 b = mo_load(RUN, n, ivec2(vec2(across.y, down.x)));
  vec4 c = mo_load(RUN, n, ivec2(vec2(across.x, down.y)));
  vec4 d = mo_load(RUN, n, ivec2(vec2(across.y, down.y)));
  return mo_straight(mix(mix(a, b, across.z), mix(c, d, across.z), down.z));
}
float mo_value(PARAMSuint n, float x, float y, bool is_smooth) {
  vec2 size = mo_size_of(RUN, n);
  if (size.x <= 0.0) { return 0.0; }
  if (size.y < 0.0) { return mo_height(RUN, n, vec2(size.x, -size.y), x, y, is_smooth); }
  return float(mo_picture(RUN, n, x, y, is_smooth) >> 24u) / 255.0;
}
";

/// `mo_behind`.
fn behind(params: &str, run: &str, u: &str, texel: &str) -> String {
    let n = |i: usize| number(u, FRAME_NUMBERS + i);
    // The place is rounded a little, so that the middle of a texel gives this texel alone.
    let axis = |x: usize| {
        format!(
            "floor(clamp((x * {}) + (y * {}) + {} - 0.5, {}, {}) * 256.0 + 0.5) / 256.0",
            n(x),
            n(x + 2),
            n(x + 4),
            n(x + 6),
            n(x + 8)
        )
    };
    format!(
        "vec4 mo_texel({params}ivec2 p) {{ return {texel}; }}
uint mo_behind({params}float x, float y) {{
  vec2 q = vec2({}, {});
  vec2 part = q - floor(q);
  ivec2 a = ivec2(floor(q));
  ivec2 b = min(a + 1, ivec2(vec2({}, {})));
  vec4 above = mix(mo_texel({run}a), mo_texel({run}ivec2(b.x, a.y)), part.x);
  vec4 below = mix(mo_texel({run}ivec2(a.x, b.y)), mo_texel({run}b), part.x);
  return mo_straight(mix(above, below, part.y));
}}
",
        axis(0),
        axis(1),
        n(8),
        n(9)
    )
}

fn put(ty: &Type, values: &mut std::slice::Iter<'_, Number>, all: &mut Vec<f32>) -> Option<()> {
    let bits = match (ty, values.as_slice().first()) {
        (Type::Void | Type::Picture, _) => return Some(()),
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
fn main(module: &Module, language: Language, on_stop: OnStop) -> String {
    let u = if language == Language::Metal {
        "n.u"
    } else {
        "u"
    };
    let number = |i: usize| number(u, i);
    let function = &module.functions[0];
    let is_effect = function.params.len() > 2;
    let mut out = String::from("run.stop = 0u;\n");
    let mut next = first_input(is_effect) + all_pictures(&module.inputs) * PICTURE_NUMBERS;
    let mut picture = 0;
    for input in &module.inputs {
        let place = format!("run.{}", input.name);
        read(
            &input.ty,
            &place,
            &number,
            [&mut next, &mut picture],
            &mut out,
        );
    }
    out += &format!(
        "int step = int({});\nuint color = 0u;\nfor (int i = 0; i < (step * step); i++) {{\nrun.rounds = 0u;\n",
        number(12)
    );
    // The middle of a pixel: its own if there is one.
    for (name, part) in [("x", "i % step"), ("y", "i / step")] {
        out +=
            &format!("float p{name} = (floor(at.{name}) * float(step)) + float({part}) + 0.5;\n");
    }
    for (i, name) in ["x", "y"].into_iter().enumerate() {
        out += &format!(
            "float {name} = clamp((px * {}) + (py * {}) + {}, 0.0, {});\n",
            number(4 + i),
            number(6 + i),
            number(8 + i),
            number(10 + i)
        );
    }
    out += &format!(
        "if ((px <= {}) && (py <= {})) {{\ncolor = {}({}make_{}(x, y), make_{}({}, {}){});\n}}\nif (run.stop != 0u) {{ break; }}\n}}\n",
        number(13),
        number(14),
        function.name,
        if function.takes_run { "RUN, " } else { "" },
        function.params[0].name(),
        function.params[1].name(),
        number(10),
        number(11),
        if is_effect { ", 0u" } else { "" }
    );
    let stopped = match on_stop {
        OnStop::Magenta => "4278255615u",
        OnStop::Clear => "0u",
    };
    out += &format!("if (run.stop != 0u) {{ color = {stopped}; }}\n");
    out += "float alpha = float(color & 255u) / 255.0;\nfloat share = alpha;\n";
    out += "if (step > 1) {\ncolor = run.stop;\nalpha = float(color & 255u) / 255.0;\nshare = 1.0;\n}\n";
    for (name, shift) in [("red", 24), ("green", 16), ("blue", 8)] {
        out += &format!("float {name} = (float((color >> {shift}u) & 255u) / 255.0) * share;\n");
    }
    let text = language.spell(&out);
    text.lines().map(|line| format!("  {line}\n")).collect()
}

fn read(
    ty: &Type,
    place: &str,
    number: &dyn Fn(usize) -> String,
    [next, picture]: [&mut usize; 2],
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
        Type::Void | Type::Layer | Type::Buffer { .. } => return,
        Type::Struct { fields, .. } => {
            for (name, ty) in fields {
                read(ty, &format!("{place}.{name}"), number, [next, picture], out);
            }
            return;
        }
        Type::List { item, count, .. } => {
            for i in 0..*count {
                read(
                    item,
                    &format!("{place}.at[{i}]"),
                    number,
                    [next, picture],
                    out,
                );
            }
            return;
        }
        Type::Picture => {
            *picture += 1;
            format!("{}u", *picture - 1)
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
