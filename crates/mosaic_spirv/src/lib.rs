//! Translates the shaders that `mosaic_shader` writes into SPIR-V, the language of Vulkan.
//!
//! Only the tools need this. What programs get are the words, which every driver of Vulkan reads.
//!
//! Sums, differences and products are those of the processor, bit for bit, which other shaders don't promise. The one exception are numbers below
//! 2^-126: a card may take them for zero. Drivers would also join a product and a sum into one operation with a single rounding, so each of them is
//! marked. In kernels, NaN, infinities and the sign of zero stay, and results are rounded to the nearest. Not every card promises the last one, so it is
//! only asked for if something is rounded and everything in a kernel is exact: quotients, roots, sines and the like never are on cards, and drivers of
//! NVIDIA (580.159.04) end the program if they have to divide so, as they also do for a tangent.
//!
//! The same drivers compute wrong numbers in short branches, unless there is a barrier in them: see [`BARRIER`].

use std::collections::{BTreeSet, HashMap, HashSet};

use naga::back::spv;
use naga::front::{glsl, wgsl};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{Module, ShaderStage};

// Numbers from the specification of SPIR-V.
const HEADER: usize = 5;
const EXTENSION: u16 = 10;
const ENTRY_POINT: u16 = 15;
const EXECUTION_MODE: u16 = 16;
const CAPABILITY: u16 = 17;
const EXTENDED: u16 = 12;
const TYPE_INT: u16 = 21;
const TYPE_FLOAT: u16 = 22;
const TYPE_POINTER: u16 = 32;
const CONSTANT: u16 = 43;
const FUNCTION: u16 = 54;
const PARAMETER: u16 = 55;
const CALL: u16 = 57;
const VARIABLE: u16 = 59;
const STORE: u16 = 62;
const PART_OF_VARIABLE: u16 = 65;
const DECORATE: u16 = 71;
const MEMBER_DECORATE: u16 = 72;
/// Sums, differences and products of numbers and vectors, also in larger pieces.
const EXACT: [u16; 8] = [129, 131, 133, 142, 143, 144, 145, 146];
const DOT: u16 = 148;
/// Integers that become numbers with a point.
const CONVERSIONS: [u16; 2] = [111, 112];
/// The least of a number in memory and another one, which all items change together. No kernel has other operations of this kind.
const ATOMIC_LEAST: u16 = 237;
const LOOP: u16 = 246;
const SELECTION: u16 = 247;
const LABEL: u16 = 248;
const JUMP: u16 = 249;
const CHOICE: u16 = 250;
const SWITCH: u16 = 251;
const RETURN: u16 = 253;
const RETURN_VALUE: u16 = 254;
/// What drivers of NVIDIA need at the beginning of a branch that changes variables. They like to give each instruction of a short branch its condition
/// instead of jumping over all of them. Then they mix up old and new values: in `if c { s = s + z; y = s + 5 }`, `y` can get `z` twice. That happened in
/// up to 3 % of random functions with such branches, and in none with this, which keeps the jump. Drivers that are right can leave it out: no kernel has
/// another one.
pub const BARRIER: u16 = 225;
/// Its scope, and what it keeps in order: what was read and written in lists. With the workgroup as its scope it is faster, but doesn't always help.
const SUBGROUP: u32 = 3;
const LISTS: u32 = 0x48;
/// The ability that a module needs to speak of a subgroup. Every card has it from Vulkan 1.1 on.
pub const SUBGROUPS: u32 = 61;
/// Variables of a function, in the types of pointers.
const LOCAL: u32 = 7;
/// Quotients and remainders of numbers with a point.
const DIVISIONS: [u16; 3] = [136, 140, 141];
const NO_CONTRACTION: u32 = 42;
/// The abilities to keep NaN, infinities and the sign of zero, and to round to the nearest. The mode for each has a number that is less by this.
const KEEPS_ZERO_AND_NAN: u32 = 4466;
const ROUNDS_TO_NEAREST: u32 = 4467;
const FROM_ABILITY_TO_MODE: u32 = 5;

/// What stands before the shaders of pictures. The numbers of the device are at binding 0, and the textures from 1 on. They are only read texel by
/// texel, so there are no samplers. Positions are those of Metal: y goes up. That is what the third number of the target says, which is always -1 here.
/// Drivers don't know it, so it also gives the 0 that `mosaic_shader` hides factors with.
const GIVEN: &str = "#version 450
#define mo_zero() (floatBitsToUint(target.z) ^ 0xbf800000u)
#define gl_VertexID gl_VertexIndex
layout(set = 0, binding = 0) uniform Numbers { vec4 target; vec4 u[16]; };
layout(set = 0, binding = 1) uniform texture2D t0;
layout(set = 0, binding = 2) uniform texture2D t1;
layout(set = 0, binding = 3) uniform texture2D t2;
layout(set = 0, binding = 4) uniform texture2D t3;
layout(set = 0, binding = 5) uniform texture2D t4;
";
const PLACE: &str =
    "vec4 place(vec2 p) { return vec4(p.x * target.x - 1.0, 1.0 - p.y * target.y, 0.0, 1.0); }\n";
const PIXEL: &str = "vec2 pixel() { return gl_FragCoord.xy; }\n";

/// Translates a kernel for Vulkan from 1.1 on: the text that `mosaic_shader::Kernel` has for WebGPU. Its function is still called `mo_main`.
///
/// # Errors
/// If it isn't right, with the place.
pub fn kernel(text: &str) -> Result<Vec<u32>, String> {
    let module = wgsl::parse_str(text).map_err(|e| e.emit_to_string(text))?;
    let words = words(&module, text)?;
    let mut abilities = Vec::new();
    if instructions(&words).any(|(op, _)| op == TYPE_FLOAT) {
        abilities.push(KEEPS_ZERO_AND_NAN);
        let mut all = instructions(&words);
        let some_round = all.any(|(op, instruction)| is_rounded(op, instruction));
        if some_round && instructions(&words).all(|(op, instruction)| is_exact(op, instruction)) {
            abilities.push(ROUNDS_TO_NEAREST);
        }
    }
    Ok(exactly(&words, &abilities))
}

/// Translates a shader for pictures: both texts that `mosaic_shader::Pixel` has for OpenGL, for corners and for pixels. Their functions are called
/// `main`. They ask for nothing that a card may not have, because a color that is a little different is better than none.
///
/// # Errors
/// If one of them isn't right, with the place.
pub fn pixel([corners, pixels]: [&str; 2]) -> Result<[Vec<u32>; 2], String> {
    let translate = |stage, help: &str, text: &str| {
        let text = [GIVEN, help, text].concat();
        let module = glsl::Frontend::default().parse(&glsl::Options::from(stage), &text);
        let module = module.map_err(|e| e.emit_to_string(&text))?;
        words(&module, &text).map(|words| exactly(&words, &[]))
    };
    Ok([
        translate(ShaderStage::Vertex, PLACE, corners)?,
        translate(ShaderStage::Fragment, PIXEL, pixels)?,
    ])
}

fn words(module: &Module, text: &str) -> Result<Vec<u32>, String> {
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(module)
        .map_err(|e| e.emit_to_string(text))?;
    let options = spv::Options {
        // What every Vulkan from 1.1 on reads.
        lang_version: (1, 3),
        flags: spv::WriterFlags::empty(),
        // Functions of Mosaic look at every index themselves, and may count for a long time.
        force_loop_bounding: false,
        ..Default::default()
    };
    spv::write_vec(module, &info, &options, None).map_err(|e| e.to_string())
}

/// The instructions of a module: the number of each, and all its words.
fn instructions(words: &[u32]) -> impl Iterator<Item = (u16, &[u32])> {
    let mut rest = &words[HEADER..];
    std::iter::from_fn(move || {
        let first = *rest.first()?;
        let (instruction, more) = rest.split_at((first >> 16) as usize);
        rest = more;
        Some((first as u16, instruction))
    })
}

/// Whether a card computes this as well as the processor. That is so for everything about integers, and for everything that only rounds, chooses,
/// or looks at bits.
fn is_exact(operation: u16, instruction: &[u32]) -> bool {
    match operation {
        // The others are roots, powers, angles and lengths, and what mixes values.
        EXTENDED => matches!(instruction[4], 1..=10 | 37..=45 | 48 | 54..=65 | 73..=81),
        _ => !DIVISIONS.contains(&operation),
    }
}

/// Whether the way to round matters for what [`is_exact`].
fn is_rounded(operation: u16, instruction: &[u32]) -> bool {
    match operation {
        // What is behind the point, and what packs numbers.
        EXTENDED => matches!(instruction[4], 10 | 54..=65),
        _ => EXACT.contains(&operation) || operation == DOT || CONVERSIONS.contains(&operation),
    }
}

/// The labels where a [`BARRIER`] belongs: of branches that change something, and of what follows in a round of a loop behind something that may leave it.
/// A variable of the function counts, and what the function returns. Other branches only write constants, as the checks of sums do, and have nothing to
/// mix up.
fn risky(words: &[u32]) -> HashSet<u32> {
    let all: Vec<_> = instructions(words).collect();
    let (mut pointers, mut locals) = (HashSet::new(), HashSet::new());
    let (mut constants, mut places) = (HashSet::new(), HashMap::new());
    for (at, &(op, i)) in all.iter().enumerate() {
        match op {
            TYPE_POINTER if i[2] == LOCAL => _ = pointers.insert(i[1]),
            PARAMETER | VARIABLE | PART_OF_VARIABLE if pointers.contains(&i[1]) => {
                locals.insert(i[2]);
            }
            // From `true` to a list of zeros.
            41..=46 => _ = constants.insert(i[2]),
            LABEL => _ = places.insert(i[1], at),
            _ => {}
        }
    }
    let changes = |&(op, i): &(u16, &[u32])| match op {
        STORE => locals.contains(&i[1]),
        RETURN_VALUE => !constants.contains(&i[1]),
        CALL => i[4..].iter().any(|argument| locals.contains(argument)),
        _ => false,
    };
    // Where a jump can go. The second and every other word of a switch behind the first is a number.
    let targets = |&(op, i): &(u16, &[u32])| -> Vec<u32> {
        match op {
            JUMP => vec![i[1]],
            CHOICE => i[2..4].to_vec(),
            SWITCH => i[2..].iter().step_by(2).copied().collect(),
            _ => Vec::new(),
        }
    };
    let mut found = HashSet::new();
    // Where parts of what is around this end: branches, rounds and loops.
    let mut ends = BTreeSet::new();
    let end_behind = |ends: &BTreeSet<usize>, start: usize| {
        let next = ends.range(start + 1..).next();
        next.copied().unwrap_or(all.len())
    };
    let mut end_of_loops = 0;
    for (at, &(op, i)) in all.iter().enumerate() {
        if op == LOOP {
            ends.extend([places[&i[1]], places[&i[2]]]);
            end_of_loops = end_of_loops.max(places[&i[1]]);
        }
        if op != SELECTION {
            continue;
        }
        let after = places[&i[1]];
        let leaves = |jump: &(u16, &[u32])| {
            let is_inside = |label| (at..=after).contains(&places[label]);
            matches!(jump.0, RETURN | RETURN_VALUE) || !targets(jump).iter().all(is_inside)
        };
        if after < end_of_loops
            && all[at + 1..after].iter().any(leaves)
            && all[after..end_behind(&ends, after)].iter().any(changes)
        {
            found.insert(i[1]);
        }
        let branches = targets(&all[at + 1]);
        ends.extend(branches.iter().map(|label| places[label]));
        ends.insert(after);
        for label in branches.iter().filter(|label| **label != i[1]) {
            // Everything inside of a branch comes before the next one.
            let start = places[label];
            if all[start..end_behind(&ends, start)].iter().any(changes) {
                found.insert(*label);
            }
        }
    }
    found
}

/// Adds an instruction.
fn push(out: &mut Vec<u32>, operation: u16, operands: &[u32]) {
    out.push((operands.len() as u32 + 1) << 16 | u32::from(operation));
    out.extend(operands);
}

/// Asks for exact results and for these abilities, and corrects how memory is used and what drivers do with branches.
fn exactly(words: &[u32], abilities: &[u32]) -> Vec<u32> {
    let mut out = words[..HEADER].to_vec();
    // The numbers of new things, and how many there are now.
    let [zero, subgroup, lists, integer] = [0, 1, 2, 3].map(|i| words[3] + i);
    out[3] += 4;
    let mut all = instructions(words);
    let integers = all.find(|(op, i)| *op == TYPE_INT && i[2] == 32);
    let mut atomic = instructions(words).find(|(op, _)| *op == ATOMIC_LEAST);
    let risky = risky(words);
    if !risky.is_empty() {
        push(&mut out, CAPABILITY, &[SUBGROUPS]);
    }
    for &ability in abilities {
        push(&mut out, CAPABILITY, &[ability]);
    }
    let (mut needs_extension, mut needs_marks) = (!abilities.is_empty(), true);
    let mut needs_barriers = !risky.is_empty();
    for (op, instruction) in instructions(words) {
        if op != CAPABILITY && needs_extension {
            // A text ends with a zero byte, and fills whole words.
            let (name, _) = b"SPV_KHR_float_controls\0\0".as_chunks();
            let name: Vec<u32> = name.iter().map(|word| u32::from_le_bytes(*word)).collect();
            push(&mut out, EXTENSION, &name);
            needs_extension = false;
        }
        if matches!(op, DECORATE | MEMBER_DECORATE) && needs_marks {
            for (op, instruction) in instructions(words) {
                if EXACT.contains(&op) || op == DOT {
                    push(&mut out, DECORATE, &[instruction[2], NO_CONTRACTION]);
                }
            }
            needs_marks = false;
        }
        // Types and constants come before the first function.
        if op == FUNCTION
            && let Some((_, least)) = atomic.take()
        {
            push(&mut out, CONSTANT, &[least[1], zero, 0]);
        }
        if op == FUNCTION && needs_barriers {
            let integer = integers.map_or(integer, |(_, i)| i[1]);
            if integers.is_none() {
                push(&mut out, TYPE_INT, &[integer, 32, 0]);
            }
            push(&mut out, CONSTANT, &[integer, subgroup, SUBGROUP]);
            push(&mut out, CONSTANT, &[integer, lists, LISTS]);
            needs_barriers = false;
        }
        let at = out.len();
        out.extend(instruction);
        // `naga` says which memory this is about, but no order, which isn't allowed. Nothing has to wait for it, and that is said with 0.
        if op == ATOMIC_LEAST {
            out[at + 5] = zero;
        }
        if op == LABEL && risky.contains(&instruction[1]) {
            push(&mut out, BARRIER, &[subgroup, lists]);
        }
        // There is one entry point, which its modes follow.
        if op == ENTRY_POINT {
            for &ability in abilities {
                let mode = ability - FROM_ABILITY_TO_MODE;
                push(&mut out, EXECUTION_MODE, &[instruction[2], mode, 32]);
            }
        }
    }
    out
}
