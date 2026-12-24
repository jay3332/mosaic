//! Makes shaders shorter, because programs contain them as text, and translates them for Metal.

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
#define uvec3 uint3
#define main run
struct sampler2D { texture2d<float> t; sampler s; };
float4 textureLod(sampler2D t, float2 p, float l) { return t.t.sample(t.s, p, level(l)); }
float4 texelFetch(sampler2D t, int2 p, int l) { return t.t.read(uint2(p), l); }
int2 textureSize(sampler2D t, int l) { return int2(t.t.get_width(l), t.t.get_height(l)); }
float2 mod(float2 a, float2 b) { return a - b * floor(a / b); }
float atan(float y, float x) { return atan2(y, x); }
float3 mix(float3 a, float3 b, bool3 c) { return select(a, b, c); }
bool4 notEqual(float4 a, float4 b) { return a != b; }
bool2 lessThan(float2 a, float2 b) { return a < b; }
bool3 lessThanEqual(float3 a, float3 b) { return a <= b; }
";

/// A value that a shader gets or gives.
struct Value<'a> {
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
            let words = match words[..] {
                ["flat", ref rest @ ..] => rest,
                [first, ref rest @ ..] if first.starts_with("layout(") => rest,
                ref all => all,
            };
            match *words {
                ["in", kind, name] => part.inputs.push(Value { kind, name }),
                ["out", kind, name] => part.outputs.push(Value { kind, name }),
                _ => {
                    part.rest.push_str(code);
                    part.rest.push('\n');
                }
            }
        }
        part
    }

    /// A structure with the code as its functions, since Metal has no global variables.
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
    // Whole numbers of 16 bits stay whole there.
    let kind = |v: &Value| match v.name {
        "area" => "short4".to_owned(),
        _ => v.kind.to_owned(),
    };
    let attributes = vertex.inputs.iter().enumerate();
    let attributes: String = attributes
        .map(|(i, v)| format!("{} {} [[attribute({i})]];\n", kind(v), v.name))
        .collect();
    let varyings: String = vertex
        .outputs
        .iter()
        .map(|v| format!("{} {} [[flat]];\n", v.kind, v.name))
        .collect();
    let copy = |values: &[Value], to: &str, from: &str| -> String {
        values
            .iter()
            .map(|v| format!("{to}.{0} = {1}({from}.{0});\n", v.name, v.kind))
            .collect()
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
            "float4 position;\nfloat2 pixel() {{ return position.xy; }}\n{}",
            list(&|i| format!("sampler2D t{i};\n"))
        ),
    );
    out += &format!("struct Varyings {{\nfloat4 position [[position]];\n{varyings}}};\n");
    let get = if vertex.inputs.is_empty() {
        ""
    } else {
        out += &format!("struct Attributes {{\n{attributes}}};\n");
        "Attributes in [[stage_in]], "
    };
    out += &format!(
        "vertex Varyings vertex_main({get}uint id [[vertex_id]], constant Numbers& n [[buffer(0)]]) {{
Vertex v {{ n, n.u, int(id) }};
{}v.run();
Varyings out;
out.position = v.gl_Position;
{}return out;
}}
",
        copy(&vertex.inputs, "v", "in"),
        copy(&vertex.outputs, "out", "v"),
    );
    out += &format!(
        "fragment float4 fragment_main(Varyings in [[stage_in]], constant Numbers& n [[buffer(0)]]{}) {{
Fragment f {{ n, n.u, in.position{} }};
{}f.run();
return f.{};
}}
",
        list(&|i| format!(", texture2d<float> t{i} [[texture({i})]], sampler s{i} [[sampler({i})]]")),
        list(&|i| format!(", {{ t{i}, s{i} }}")),
        copy(&fragment.inputs, "f", "in"),
        fragment.outputs[0].name,
    );
    out
}

fn main() {
    println!("cargo::rerun-if-changed=src/shaders");
    let out = env::var("OUT_DIR").expect("set by cargo");
    let write = |name: String, text: &str| {
        fs::write(Path::new(&out).join(name), shorter(text))
            .expect("a file in the build directory");
    };
    for name in ["quad", "blur"] {
        let [vertex, fragment] = ["vert", "frag"].map(|part| {
            fs::read_to_string(Path::new("src/shaders").join(name).with_extension(part))
                .expect("a shader")
        });
        write(format!("{name}.metal"), &metal(&vertex, &fragment));
        write(format!("{name}.vert"), &vertex);
        write(format!("{name}.frag"), &fragment);
    }
}
