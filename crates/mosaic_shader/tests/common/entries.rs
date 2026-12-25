//! Whole shaders around functions, which read arguments and write results as words.

use std::fmt::Write;

use mosaic_shader::{Language, Module};

use super::{Case, call, size};

/// How many words a row of a texture has.
pub const TEXTURE_WIDTH: usize = 1024;

/// Words that a run writes.
pub fn results(module: &Module, i: usize) -> usize {
    1 + size(&module.functions[i].result)
}

/// A shader for pixels, without the version: every run has a pixel for each four words, one after the other. Arguments are in a texture
/// with a word per pixel, and both textures have rows of [`TEXTURE_WIDTH`].
pub fn glsl(module: &Module, i: usize, case: &Case) -> String {
    let columns = case.inputs[0].len();
    let groups = results(module, i).div_ceil(4);
    let mut text =
        String::from("precision highp float;\nprecision highp int;\nprecision highp usampler2D;\n");
    text += &module.text;
    let body = call(
        module,
        i,
        &|k| format!("word_at(row * {columns} + {k})"),
        &|k, word| format!("words[{k}] = {word};\n"),
    );
    write!(
        text,
        "uniform usampler2D arguments;
out uvec4 mo_result;
uint word_at(int i) {{ return texelFetch(arguments, ivec2(i % {TEXTURE_WIDTH}, i / {TEXTURE_WIDTH}), 0).x; }}
void main() {{
int i = int(gl_FragCoord.y) * {TEXTURE_WIDTH} + int(gl_FragCoord.x);
int row = i / {groups};
int first = (i % {groups}) * 4;
if (row >= {rows}) {{ mo_result = uvec4(0u); return; }}
uint words[{all}];
{body}mo_result = uvec4(words[first], words[first + 1], words[first + 2], words[first + 3]);
}}
",
        rows = case.inputs.len(),
        all = groups * 4,
        body = Language::Glsl.spell(&body),
    )
    .unwrap();
    text
}

/// Covers everything with one triangle.
pub const GLSL_VERTEX: &str = "void main() { gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0); }\n";

/// The words of the results from the pixels of [`glsl`].
pub fn from_pixels(module: &Module, i: usize, case: &Case, pixels: &[u32]) -> Vec<u32> {
    let results = results(module, i);
    let runs = pixels
        .chunks(results.div_ceil(4) * 4)
        .take(case.inputs.len());
    runs.flat_map(|run| run[..results].to_vec()).collect()
}

/// A compute shader with buffers for arguments and results.
pub fn wgsl(module: &Module, i: usize, case: &Case) -> String {
    let (columns, results) = (case.inputs[0].len(), results(module, i));
    let body = call(
        module,
        i,
        &|k| format!("arguments[row * {columns}u + {k}u]"),
        &|k, word| format!("results[row * {results}u + {k}u] = {word};\n"),
    );
    format!(
        "{}@group(0) @binding(0) var<storage, read> arguments: array<u32>;
@group(0) @binding(1) var<storage, read_write> results: array<u32>;
fn mo_zero() -> u32 {{ return select(0u, 4294967295u, arrayLength(&results) == 0u); }}
fn mo_keep() {{ if (mo_zero() != 0u) {{ results[0] = 0u; }} }}
@compute @workgroup_size(32) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{
let row = id.x;
if (row >= {rows}u) {{ return; }}
{body}}}
",
        module.text,
        rows = case.inputs.len(),
        body = Language::Wgsl.spell(&body),
    )
}

/// A compute shader for the only function of a module, whose arguments have so many words. The registers and the numbers for all items are those of a
/// `mosaic_shader::Kernel`, but no item says that it stopped.
pub fn hlsl(module: &Module, columns: usize) -> String {
    let results = results(module, 0);
    let body = call(
        module,
        0,
        &|k| format!("mo_l0[row * {columns}u + {k}u]"),
        &|k, word| format!("mo_o[row * {results}u + {k}u] = {word};\n"),
    );
    format!(
        "{}cbuffer mo_Numbers : register(b0) {{ uint4 mo_c; }};
RWStructuredBuffer<uint> mo_o : register(u1);
StructuredBuffer<uint> mo_l0 : register(t0);
[numthreads(64, 1, 1)] void mo_main(uint3 mo_g : SV_DispatchThreadID) {{
if (mo_g.x >= mo_c.y) {{ return; }}
uint row = mo_c.x + mo_g.x;
{body}}}
",
        module.text,
        body = Language::Hlsl.spell(&body),
    )
}
