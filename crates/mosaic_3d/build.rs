//! Makes shaders shorter, because programs contain them as text, and translates them for Metal.
//!
//! Metal has no global variables, so both parts of a shader become structures with everything else as their members. The
//! crate `mosaic_gpu` does the same with its shaders.

use std::fmt::Write;
use std::path::Path;
use std::{env, fs};

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Without comments, and with spaces only between words, and between signs that would become another one.
fn shorter(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or_default().trim();
        if line.starts_with('#') {
            // For the preprocessor, which needs lines of their own.
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        for word in line.split_whitespace() {
            if let (Some(a), Some(b)) = (out.chars().next_back(), word.chars().next())
                && (is_word(a) && is_word(b) || a == b && "+-&|<>=".contains(a))
            {
                out.push(' ');
            }
            out.push_str(word);
        }
    }
    out
}

/// What GLSL calls differently than Metal, or has and Metal doesn't.
const GLSL: &str = "
#define vec2 float2
#define vec3 float3
#define vec4 float4
#define ivec2 int2
#define uvec2 uint2
#define main run
#define discard discard_fragment()
#define dFdx dfdx
#define dFdy dfdy
#define inversesqrt rsqrt
#define uintBitsToFloat(v) as_type<float>(v)
struct sampler2D { texture2d<float> t; sampler s; };
float4 texture(sampler2D t, float2 p) { return t.t.sample(t.s, p); }
float4 textureLod(sampler2D t, float2 p, float l) { return t.t.sample(t.s, p, level(l)); }
float4 texelFetch(sampler2D t, int2 p, int l) { return t.t.read(uint2(p), l); }
int2 textureSize(sampler2D t, int l) { return int2(t.t.get_width(l), t.t.get_height(l)); }
";

/// Attributes that are whole numbers of 16 bits, which stay whole in Metal.
const SHORT: [&str; 3] = ["normal", "tangent", "color"];

/// A value that a shader gets or gives.
struct Value<'a> {
    /// `flat`, `centroid` or nothing.
    between: &'a str,
    kind: &'a str,
    name: &'a str,
}

/// One of the two parts of a shader: what it gets, what it gives, and everything else.
#[derive(Default)]
struct Part<'a> {
    inputs: Vec<Value<'a>>,
    outputs: Vec<Value<'a>>,
    rest: String,
}

impl<'a> Part<'a> {
    /// Expects declarations at the start of a line, one in each, and attributes in the order of their locations.
    fn read(text: &'a str) -> Self {
        let mut part = Self::default();
        for line in text.lines() {
            let code = line.split("//").next().unwrap_or_default().trim_end();
            let words: Vec<&str> = code.trim_end_matches(';').split(' ').collect();
            let (between, words) = match words[..] {
                [first @ ("flat" | "centroid"), ref rest @ ..] => (first, rest),
                ["layout(location", "=", _, ref rest @ ..] => ("", rest),
                ref all => ("", all),
            };
            match *words {
                ["in", kind, name] => part.inputs.push(Value {
                    between,
                    kind,
                    name,
                }),
                ["out", kind, name] => part.outputs.push(Value {
                    between,
                    kind,
                    name,
                }),
                _ => {
                    part.rest.push_str(code);
                    part.rest.push('\n');
                }
            }
        }
        part
    }

    /// A structure with the code as its functions.
    fn structure(&self, name: &str, more: &str) -> String {
        let values = self.inputs.iter().chain(&self.outputs);
        let values: String = values
            .map(|v| format!("{} {};\n", v.kind, v.name))
            .collect();
        format!(
            "struct {name} {{\nconstant Numbers& numbers;\nconstant float4* u;\n{more}{values}{}}};\n",
            self.rest
        )
    }
}

/// Both parts of a shader in Metal's language.
fn metal(vertex: &str, fragment: &str) -> String {
    let (vertex, fragment) = (Part::read(vertex), Part::read(fragment));
    let mut attributes = String::new();
    for (i, v) in vertex.inputs.iter().enumerate() {
        let kind = if SHORT.contains(&v.name) {
            "short4"
        } else {
            v.kind
        };
        let _ = writeln!(attributes, "{kind} {} [[attribute({i})]];", v.name);
    }
    let mut varyings = String::new();
    for v in &vertex.outputs {
        let between = match v.between {
            "flat" => " [[flat]]",
            "centroid" => " [[centroid_perspective]]",
            _ => "",
        };
        let _ = writeln!(varyings, "{} {}{between};", v.kind, v.name);
    }
    let copy = |values: &[Value], to: &str, from: &str| -> String {
        let one = |v: &Value| format!("{to}.{0} = {1}({from}.{0});\n", v.name, v.kind);
        values.iter().map(one).collect()
    };
    let textures: Vec<usize> = (0..5)
        .filter(|i| fragment.rest.contains(&format!("t{i}")))
        .collect();
    let list = |f: &dyn Fn(&usize) -> String| textures.iter().map(f).collect::<String>();
    let mut out = GLSL.to_owned();
    out += &vertex.structure(
        "Vertex",
        "int gl_VertexID;\nfloat4 gl_Position;\nfloat4 place(float2 p) { return numbers.place(p); }\n",
    );
    out += &fragment.structure(
        "Fragment",
        &format!(
            "float4 position;\nbool gl_FrontFacing;\nfloat2 pixel() {{ return position.xy; }}\n{}",
            list(&|i| format!("sampler2D t{i};\n"))
        ),
    );
    let _ = writeln!(
        out,
        "struct Varyings {{\nfloat4 position [[position]];\n{varyings}}};"
    );
    let get = if vertex.inputs.is_empty() {
        ""
    } else {
        let _ = writeln!(out, "struct Attributes {{\n{attributes}}};");
        "Attributes in [[stage_in]], "
    };
    let _ = writeln!(
        out,
        "vertex Varyings vertex_main({get}uint id [[vertex_id]], constant Numbers& n [[buffer(0)]]) {{
Vertex v {{ n, n.u, int(id) }};
{}v.run();
Varyings out;
out.position = v.gl_Position;
{}return out;
}}",
        copy(&vertex.inputs, "v", "in"),
        copy(&vertex.outputs, "out", "v"),
    );
    let _ = writeln!(
        out,
        "fragment float4 fragment_main(Varyings in [[stage_in]], bool front [[front_facing]], constant Numbers& n [[buffer(0)]]{}) {{
Fragment f {{ n, n.u, in.position, front{} }};
{}f.run();
return f.{};
}}",
        list(&|i| format!(", texture2d<float> t{i} [[texture({i})]], sampler s{i} [[sampler({i})]]")),
        list(&|i| format!(", {{ t{i}, s{i} }}")),
        copy(&fragment.inputs, "f", "in"),
        fragment.outputs[0].name,
    );
    out
}

fn main() {
    println!("cargo::rerun-if-changed=src/gpu");
    println!("cargo::rerun-if-changed=build.rs");
    let out = env::var("OUT_DIR").expect("set by cargo");
    let write = |name: String, text: &str| {
        fs::write(Path::new(&out).join(name), shorter(text))
            .expect("a file in the build directory");
    };
    let read = |name: &str| fs::read_to_string(Path::new("src/gpu").join(name)).expect("a shader");
    // Values that a shader gets have to be declared before they are used, so its own file is taken apart.
    for (name, parts) in [
        ("scene", &["shade.glsl", "shadow.glsl"][..]),
        ("caster", &[]),
        ("behind", &["shade.glsl"]),
    ] {
        let vertex = read(&format!("{name}.vert"));
        let mut fragment: String = parts.iter().map(|p| read(p)).collect();
        fragment += &read(&format!("{name}.frag"));
        write(format!("{name}.metal"), &metal(&vertex, &fragment));
        write(format!("{name}.vert"), &format!("#define GL\n{vertex}"));
        write(format!("{name}.frag"), &fragment);
    }
}
