//! Whole programs for `mosaic_compute`: a function that runs for every item of lists.
//!
//! All of them work alike. Values are words with 32 bits, those of an item one after the other. A run that stops writes why in place of the
//! first word of its result. Where there are buffers, the least position of an item that stopped is kept in one; in textures, every pixel
//! of another one says whether its item did.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{FuncId, IntTy, Program};

use crate::{
    Function, Language, MOST_CARD_ROUNDS, Module, Stopped, Type, is_exact_with_cuda, lower,
    translate_for,
};

/// Words that a kernel can be given for the parameters that are the same for all items.
const MOST_WORDS: usize = 60;
/// Before them: the first item to compute, how many, a zero that compilers don't know, and one that is free.
const RANGE_WORDS: usize = 4;
/// Buffers that every device has room for: 8, without those for results and stops.
const MOST_LISTS: usize = 6;
/// How many items a graphics card starts at a time.
const GROUP: u32 = 64;
/// Items in a row of a texture. Every device can have such textures.
const ROW: u32 = 2048;

/// A function that runs for every item of lists, in every form that `mosaic_compute` can use.
///
/// - `metal` has the kernel `mo_main`. Buffer 0 has the numbers: the first item, how many there are, two words that are 0, and then the
///   [parameters](Self::params) that are the same for all, padded to four words. Buffer 1 is the least position that stopped, 2 the result,
///   and the lists follow in their order.
/// - `compute` is GLSL 4.30 and ES 3.10 without the line with the version. The numbers are the uniform `mo_c`, and the bindings 0, 1 and
///   so on are those of Metal from 1 on.
/// - `wgsl` has the entry point `mo_main`, with the bindings of Metal in group 0.
/// - `cuda` is C++ with the kernel `mo_main`. It takes the numbers as a structure of so many words, and then the addresses of what Metal has
///   in the buffers from 1 on. It doesn't matter how many items are in a block. Compile it with [`CUDA_OPTIONS`](crate::CUDA_OPTIONS).
///   Positions have 32 bits, so neither a list nor the result may have more than 2^32 words. Other languages have smaller limits of their own.
/// - `hlsl` has the entry point `mo_main` for shader model 5.0 and later. The numbers are the constant buffer `b0`. `u0` and `u1` are the least
///   position and the result, and the lists are `t0`, `t1` and so on: structured buffers of `uint`.
/// - `pixels` is GLSL ES 3.00 for the pixels of textures with rows of 2048 items. Each takes as many textures as its words need, with
///   four in each, but one or two if that is all. Those of the lists are `mo_t0`, `mo_t1` and so on. Those of the result are painted in the same
///   order, and then comes one with a word that says why an item stopped. The first item has to begin a row.
///
/// With buffers, [groups](Self::group) of items start together, so more may run than there are items. They do nothing.
#[derive(Clone, Debug)]
pub struct Kernel {
    /// For macOS and iOS.
    pub metal: String,
    /// For OpenGL with compute shaders.
    pub compute: String,
    /// For WebGPU.
    pub wgsl: String,
    /// For WebGL 2.
    pub pixels: String,
    /// For cards of NVIDIA.
    pub cuda: String,
    /// For Direct3D.
    pub hlsl: String,
    /// The parameters.
    pub params: Vec<Param>,
    /// What it gives for each item.
    pub result: Type,
    /// Whether it has no floating-point numbers. Then results are the same as on the processor, to the last bit.
    pub exact: bool,
    /// Whether [results with CUDA](crate::is_exact_with_cuda) are the same as on the processor, to the last bit. It can have a `float32` then.
    pub exact_with_cuda: bool,
    module: Module,
}

/// A parameter of a [`Kernel`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Param {
    /// The type of a value.
    pub ty: Type,
    /// Whether there is a value for each item. Otherwise there is one for all, which is a list of any length for a [`Type::Buffer`].
    pub each: bool,
}

/// How many words hold a value.
fn size(ty: &Type) -> usize {
    match ty {
        Type::Void => 0,
        Type::Struct { fields, .. } => fields.iter().map(|(_, ty)| size(ty)).sum(),
        Type::List { item, count, .. } => size(item).saturating_mul(*count as usize),
        Type::Buffer { item } => size(item),
        _ => 1,
    }
}

impl Param {
    /// How many words a value has, and an item of a [`Type::Buffer`].
    pub fn words(&self) -> usize {
        size(&self.ty)
    }

    /// Whether it is a list in the memory of the card.
    pub fn is_list(&self) -> bool {
        self.each || self.is_whole()
    }

    /// Whether every item can read all of this list.
    pub fn is_whole(&self) -> bool {
        matches!(self.ty, Type::Buffer { .. })
    }

    /// How many of the numbers that are the same for all items it needs.
    fn numbers(&self) -> usize {
        match () {
            () if self.each => 0,
            // The count.
            () if self.is_whole() => 1,
            () => self.words(),
        }
    }
}

/// What a kernel has in common.
fn common(params: &[Param]) -> usize {
    params.iter().map(Param::numbers).sum()
}

impl Kernel {
    /// How many items start together.
    pub const fn group() -> u32 {
        GROUP
    }

    /// Makes the program for a kernel or another function. `each` says which parameters have a value for each item.
    ///
    /// # Errors
    /// What [`check`](crate::check) says about the function, or that it takes or gives more than there is room for.
    ///
    /// # Panics
    /// If `each` has another length than the parameters.
    pub fn new(program: &Program, func: FuncId, each: &[bool]) -> Result<Self, Vec<Diagnostic>> {
        let translated =
            |language| translate_for(program, &[func], language, MOST_CARD_ROUNDS, None, true);
        let module = translated(Language::Metal)?;
        let function = &module.functions[0];
        let decl = &program.funcs[func];
        let refuse = |why: &str| {
            let what = format!("`{}` as a kernel for many values", decl.name);
            Err(vec![lower::unsupported(decl.span, &what, why)])
        };
        assert_eq!(
            function.params.len(),
            each.len(),
            "parameters of {}",
            decl.name
        );
        let params: Vec<_> = function
            .params
            .iter()
            .zip(each)
            .map(|(ty, each)| Param {
                ty: ty.clone(),
                each: *each,
            })
            .collect();
        if !module.inputs.is_empty() {
            return refuse("It reads something that isn't a parameter.");
        }
        if params.iter().any(|p| p.each && p.is_whole()) {
            return refuse("The items of a list can't be lists.");
        }
        if matches!(function.result, Type::Buffer { .. }) {
            return refuse(
                "It has no memory that grows, so a result can't be a list of any length.",
            );
        }
        if size(&function.result) == 0 || params.iter().any(|p| p.is_list() && p.words() == 0) {
            return refuse("Every item and every result needs at least one number.");
        }
        let common = common(&params);
        if common > MOST_WORDS {
            return refuse(&format!(
                "The values that are the same for all items have {common} numbers, and there is room for {MOST_WORDS}."
            ));
        }
        if list_count(&params) > MOST_LISTS {
            return refuse(&format!("There is room for {MOST_LISTS} lists."));
        }
        let glsl = translated(Language::Glsl)?;
        let wgsl = translated(Language::Wgsl)?;
        let cuda = translated(Language::Cuda)?;
        let hlsl = translated(Language::Hlsl)?;
        // `stop` looks up in one list what any of them writes.
        for other in [&glsl, &wgsl, &cuda, &hlsl] {
            debug_assert_eq!(other.sites, module.sites, "{}", decl.name);
        }
        let result = function.result.clone();
        // Every number of this kind is made or read somewhere in the text.
        let exact = !glsl
            .text
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|word| word == "float");
        Ok(Self {
            metal: metal(&module, &params),
            compute: compute(&glsl, &params),
            wgsl: web(&wgsl, &params),
            // Textures would have to be read in rows, and WebGL 2 has nothing else.
            pixels: if params.iter().any(Param::is_whole) {
                String::new()
            } else {
                pixels(&glsl, &params)
            },
            cuda: self::cuda(&cuda, &params),
            hlsl: self::hlsl(&hlsl, &params),
            params,
            result,
            exact,
            exact_with_cuda: exact || is_exact_with_cuda(program, func),
            module,
        })
    }

    /// How many words a result has.
    pub fn words(&self) -> usize {
        size(&self.result)
    }

    /// What the word means that a run writes when it stops. Nothing if it isn't one.
    pub fn stop(&self, word: u32) -> Option<Stopped> {
        self.module.stop(word)
    }

    /// Where runs may stop, and what `panic` is given there: to find in a finished program what a word means, whose last three bits are
    /// a [`Stop`](crate::Stop) and the others a position in this.
    pub fn sites(&self) -> impl Iterator<Item = (Span, Option<Symbol>)> {
        self.module
            .sites
            .iter()
            .map(|site| (site.span, site.message))
    }
}

/// How many numbers there are in all, in groups of four.
fn groups(params: &[Param]) -> usize {
    (RANGE_WORDS + common(params)).div_ceil(4)
}

/// How a word of the numbers is read.
fn number(language: Language, i: usize) -> String {
    match language {
        // A parameter can't be an array there, but a structure with one.
        Language::Cuda => format!("mo_c.at[{i}]"),
        _ => format!("mo_c[{}].{}", i / 4, ["x", "y", "z", "w"][i % 4]),
    }
}

/// A value from its words, in the dialect.
pub(crate) fn get(ty: &Type, word: &mut dyn FnMut() -> String) -> String {
    match ty {
        Type::Struct { name, fields } => {
            let parts: Vec<_> = fields.iter().map(|(_, ty)| get(ty, word)).collect();
            format!("make_{name}({})", parts.join(", "))
        }
        Type::Bool => format!("({} != 0u)", word()),
        Type::Int(IntTy::U32) | Type::Color | Type::Case | Type::Layer | Type::Picture => word(),
        Type::Int(_) => format!("int({})", word()),
        Type::Float => format!("native_as_float({})", word()),
        // Parameters have no lists but these.
        Type::Buffer { .. } => "0u".into(),
        Type::Void | Type::List { .. } => String::new(),
    }
}

/// The words of a value, in the dialect. `flags` counts variables for those of type `bool`, which `out` declares.
fn put(ty: &Type, value: &str, out: &mut String, flags: &mut usize, words: &mut Vec<String>) {
    match ty {
        Type::Void | Type::Buffer { .. } => {}
        Type::Bool => {
            let name = format!("mo_b{flags}");
            *flags += 1;
            *out += &format!("uint {name} = 0u;\nif ({value}) {{ {name} = 1u; }}\n");
            words.push(name);
        }
        Type::Int(IntTy::U32) | Type::Color | Type::Case | Type::Layer | Type::Picture => {
            words.push(value.into())
        }
        Type::Int(_) => words.push(format!("uint({value})")),
        Type::Float => words.push(format!("native_as_uint({value})")),
        Type::Struct { fields, .. } => {
            for (name, ty) in fields {
                put(ty, &format!("{value}.{name}"), out, flags, words);
            }
        }
        Type::List { item, count, .. } => {
            for i in 0..*count {
                put(item, &format!("{value}.at[{i}]"), out, flags, words);
            }
        }
    }
}

/// Statements in the dialect that run the function and leave its result in `mo_r`, and the words of that. `item` gives a word of a list.
fn call(
    function: &Function,
    params: &[Param],
    language: Language,
    item: &dyn Fn(usize, usize) -> String,
) -> (String, Vec<String>) {
    let mut args = Vec::new();
    if function.takes_run {
        args.push(String::from("RUN"));
    }
    let (mut next, mut list, mut whole) = (RANGE_WORDS, 0, 0);
    let mut counts = String::new();
    for param in params {
        if param.each {
            let mut k = 0;
            args.push(get(&param.ty, &mut || {
                k += 1;
                item(list, k - 1)
            }));
            list += 1;
        } else if param.is_whole() {
            counts += &format!("run.mo_n{whole} = {};\n", number(language, next));
            args.push("0u".into());
            next += 1;
            whole += 1;
        } else {
            args.push(get(&param.ty, &mut || {
                next += 1;
                number(language, next - 1)
            }));
        }
    }
    let mut out = format!(
        "run.stop = 0u;\nrun.rounds = 0u;\n{counts}{} mo_r = {}({});\n",
        function.result.name(),
        function.name,
        args.join(", ")
    );
    let mut words = Vec::new();
    put(&function.result, "mo_r", &mut out, &mut 0, &mut words);
    (out, words)
}

/// What languages with buffers have in common. `min` keeps the least position.
fn buffers(module: &Module, params: &[Param], language: Language, min: &str) -> String {
    let lists: Vec<_> = params.iter().filter(|p| p.each).map(Param::words).collect();
    let (mut body, words) = call(&module.functions[0], params, language, &|list, k| {
        format!("mo_l{list}[(mo_i * {}u) + {k}u]", lists[list])
    });
    let count = words.len();
    body += "if (run.stop != 0u) {\n";
    body += &format!("mo_o[mo_i * {count}u] = run.stop;\n{min}\nreturn;\n}}\n");
    for (k, word) in words.iter().enumerate() {
        body += &format!("mo_o[(mo_i * {count}u) + {k}u] = {word};\n");
    }
    let body = format!(
        "if (mo_id >= {}) {{ return; }}\nuint mo_i = {} + mo_id;\n{body}",
        number(language, 1),
        number(language, 0)
    );
    let text = language.spell(&body);
    text.lines().map(|line| format!("  {line}\n")).collect()
}

fn list_count(params: &[Param]) -> usize {
    params.iter().filter(|p| p.is_list()).count()
}

/// What the lists are called: `mo_l0` and so on with a value for each item, and `mo_w0` and so on for those that every item reads.
fn lists(params: &[Param]) -> impl Iterator<Item = (usize, String)> {
    let (mut each, mut whole) = (0, 0);
    let names = params.iter().filter(|p| p.is_list()).map(move |param| {
        let (letter, next) = if param.each {
            ('l', &mut each)
        } else {
            ('w', &mut whole)
        };
        *next += 1;
        format!("mo_{letter}{}", *next - 1)
    });
    names.enumerate()
}

/// Statements that give `run` the addresses of the lists that every item can read, for languages that pass it on.
fn whole(params: &[Param]) -> String {
    (0..params.iter().filter(|p| p.is_whole()).count())
        .map(|k| format!("  run.mo_w{k} = mo_w{k};\n"))
        .collect()
}

fn metal(module: &Module, params: &[Param]) -> String {
    let whole = whole(params);
    let lists: String = lists(params)
        .map(|(k, name)| format!("device const uint* {name} [[buffer({})]], ", k + 3))
        .collect();
    let min = "atomic_fetch_min_explicit(mo_least, mo_i, memory_order_relaxed);";
    format!(
        "#include <metal_stdlib>\nusing namespace metal;\n{}kernel void mo_main(constant uint4* mo_c [[buffer(0)]], device atomic_uint* mo_least [[buffer(1)]], device uint* mo_o [[buffer(2)]], {lists}uint mo_id [[thread_position_in_grid]]) {{\n  mo_Run run;\n{whole}{}}}\n",
        module.text,
        buffers(module, params, Language::Metal, min)
    )
}

fn cuda(module: &Module, params: &[Param]) -> String {
    let lists: String = lists(params)
        .map(|(_, name)| format!(", const uint* {name}"))
        .collect();
    format!(
        "{}struct mo_Numbers {{\n  uint at[{}];\n}};\nextern \"C\" __global__ void mo_main(mo_Numbers mo_c, uint* mo_least, uint* mo_o{lists}) {{\n  uint mo_id = (blockIdx.x * blockDim.x) + threadIdx.x;\n  mo_Run run;\n{}{}}}\n",
        module.text,
        groups(params) * 4,
        whole(params),
        buffers(module, params, Language::Cuda, "atomicMin(mo_least, mo_i);")
    )
}

fn hlsl(module: &Module, params: &[Param]) -> String {
    // In front of the functions, because some of them read lists.
    let lists: String = lists(params)
        .map(|(k, name)| format!("StructuredBuffer<uint> {name} : register(t{k});\n"))
        .collect();
    format!(
        "{lists}{}cbuffer mo_Numbers : register(b0) {{ uint4 mo_c[{}]; }};\nRWStructuredBuffer<uint> mo_least : register(u0);\nRWStructuredBuffer<uint> mo_o : register(u1);\n[numthreads({GROUP}, 1, 1)] void mo_main(uint3 mo_g : SV_DispatchThreadID) {{\n  uint mo_id = mo_g.x;\n{}}}\n",
        module.text,
        groups(params),
        buffers(
            module,
            params,
            Language::Hlsl,
            "InterlockedMin(mo_least[0], mo_i);"
        )
    )
}

fn compute(module: &Module, params: &[Param]) -> String {
    let lists: String = lists(params)
        .map(|(k, name)| {
            format!(
                "layout(std430, binding = {}) readonly buffer mo_L{k} {{ uint {name}[]; }};\n",
                k + 2
            )
        })
        .collect();
    format!(
        "precision highp float;\nprecision highp int;\n{lists}{}layout(local_size_x = {GROUP}) in;\nuniform uvec4 mo_c[{}];\nlayout(std430, binding = 0) buffer mo_Least {{ uint mo_least; }};\nlayout(std430, binding = 1) writeonly buffer mo_O {{ uint mo_o[]; }};\nvoid main() {{\n  uint mo_id = gl_GlobalInvocationID.x;\n{}}}\n",
        module.text,
        groups(params),
        buffers(module, params, Language::Glsl, "atomicMin(mo_least, mo_i);")
    )
}

fn web(module: &Module, params: &[Param]) -> String {
    let lists: String = lists(params)
        .map(|(k, name)| {
            format!(
                "@group(0) @binding({}) var<storage, read> {name}: array<u32>;\n",
                k + 3
            )
        })
        .collect();
    // What `Module.text` asks for. The third number is always 0.
    let zero = number(Language::Wgsl, 2);
    let given: String = [
        (
            "mo_zero()",
            format!("fn mo_zero() -> u32 {{ return {zero}; }}\n"),
        ),
        (
            "mo_keep()",
            format!("fn mo_keep() {{ if ({zero} != 0u) {{ mo_o[0] = 0u; }} }}\n"),
        ),
    ]
    .into_iter()
    .filter(|(call, _)| module.text.contains(call))
    .map(|(_, text)| text)
    .collect();
    format!(
        "{}{given}@group(0) @binding(0) var<uniform> mo_c: array<vec4<u32>, {}>;\n@group(0) @binding(1) var<storage, read_write> mo_least: atomic<u32>;\n@group(0) @binding(2) var<storage, read_write> mo_o: array<u32>;\n{lists}@compute @workgroup_size({GROUP}) fn mo_main(@builtin(global_invocation_id) mo_g: vec3<u32>) {{\n  let mo_id = mo_g.x;\n{}}}\n",
        module.text,
        groups(params),
        buffers(
            module,
            params,
            Language::Wgsl,
            "atomicMin(&mo_least, mo_i);"
        )
    )
}

fn pixels(module: &Module, params: &[Param]) -> String {
    // The number of the first texture of each list.
    let (mut first, mut textures) = (Vec::new(), 0);
    for param in params.iter().filter(|p| p.each) {
        first.push(textures);
        textures += param.words().div_ceil(4);
    }
    let channel = |k: usize| ["x", "y", "z", "w"][k % 4];
    let (body, words) = call(&module.functions[0], params, Language::Glsl, &|list, k| {
        format!("mo_v{}.{}", first[list] + k / 4, channel(k))
    });
    let planes = words.len().div_ceil(4);
    let mut out = format!(
        "precision highp float;\nprecision highp int;\nprecision highp usampler2D;\n{}uniform uvec4 mo_c[{}];\n",
        module.text,
        groups(params)
    );
    for i in 0..textures {
        out += &format!("uniform usampler2D mo_t{i};\n");
    }
    for i in 0..planes {
        out += &format!("layout(location = {i}) out uvec4 mo_o{i};\n");
    }
    out += &format!("layout(location = {planes}) out uvec4 mo_why;\nvoid main() {{\n");
    // GLSL leaves open what is in them otherwise.
    for i in 0..planes {
        out += &format!("  mo_o{i} = uvec4(0u);\n");
    }
    out += &format!(
        "  mo_why = uvec4(0u);\n  ivec2 mo_at = ivec2(gl_FragCoord.xy);\n  if ((uint((mo_at.y * {ROW}) + mo_at.x) - {}) >= {}) {{ return; }}\n",
        number(Language::Glsl, 0),
        number(Language::Glsl, 1)
    );
    for i in 0..textures {
        out += &format!("  uvec4 mo_v{i} = texelFetch(mo_t{i}, mo_at, 0);\n");
    }
    for line in Language::Glsl.spell(&body).lines() {
        out += &format!("  {line}\n");
    }
    out += "  if (run.stop != 0u) {\n    mo_why = uvec4(run.stop, 0u, 0u, 0u);\n    return;\n  }\n";
    for (k, word) in words.iter().enumerate() {
        let word = Language::Glsl.spell(word);
        out += &format!("  mo_o{}.{} = {word};\n", k / 4, channel(k));
    }
    out += "}\n";
    out
}
