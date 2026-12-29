//! One text for all languages.
//!
//! Functions are translated into a dialect that looks like C, and [`Language::spell`] writes that in the words of each language. So there is
//! one translation and one library of helpers, and what differs between languages is in this file.
//!
//! What the dialect has:
//! - The types `bool`, `int`, `uint`, `float`, `void` and structures. A member can be an array: `float at[3];`.
//! - A declaration is a type, a name and maybe a value: `int x = 5;`. Every variable has a declaration of its own.
//! - Functions, `if`, `for`, `break`, `continue`, `return`, assignments and the operators of C on operands of the same type. The amount of a
//!   shift is a `uint`. Operators of different kinds are always in parentheses, because WGSL asks for them.
//! - A number with `d` at its end has the digits for 64 bits. Only CUDA gets such numbers, for what `cuda.txt` defines.
//! - `int(x)`, `uint(x)` and `float(x)` convert, and `native_…` are functions that every language has under some name.
//! - `RUN` as the first parameter and argument passes on `run`, the structure with everything that belongs to one run, such as whether it
//!   stopped. Metal and CUDA have no variables that each run has for itself, so they pass a reference. The others have one, and `RUN` is
//!   nothing.
//!
//! There is no `?:`, and `&&` and `||` have nothing on their right that does more than compute: in older HLSL both sides always run. For the same
//! reason, two loops of one function have variables with different names. Where NaN can be, `mo_less`, `mo_most` and `mo_same` compare numbers with
//! a point: see `mo_compared` in `library.txt`.

use std::collections::BTreeSet;

/// A language that graphics cards are programmed in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Language {
    /// GLSL ES 3.00 that is also GLSL 3.30, without the line with the version and without precisions: OpenGL, OpenGL ES and WebGL 2.
    Glsl,
    /// The language of WebGPU.
    Wgsl,
    /// Metal's language, version 2.0 and later, after `#include <metal_stdlib>` and `using namespace metal;`.
    Metal,
    /// The language of Direct3D, shader model 5.0 and later, for `fxc` and `dxc`. Compile it with `/Gis`, because otherwise the compiler may
    /// change what floating-point arithmetic gives.
    Hlsl,
    /// C++ for cards from NVIDIA. Compile it with [`CUDA_OPTIONS`].
    Cuda,
}

/// What NVRTC and `nvcc` have to be told so that numbers with 32 bits are computed as the language says. Without the first one, `a * b + c` is
/// rounded once and not twice. The others are so if nobody says anything else, but `nvcc` also takes options from the environment: numbers near
/// zero stay, and quotients are the nearest number. Clang does the same with `-ffp-contract=off`.
pub const CUDA_OPTIONS: &[&str] = &["-fmad=false", "-ftz=false", "-prec-div=true"];

/// A piece of text.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Token<'a> {
    Word(&'a str),
    Number(&'a str),
    Space(&'a str),
    Sign(&'a str),
}

fn tokens<'t>(mut text: &'t str) -> Vec<Token<'t>> {
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut all = Vec::new();
    while let Some(first) = text.chars().next() {
        let until = |end: &dyn Fn(char) -> bool| text.find(|c: char| end(c)).unwrap_or(text.len());
        let (length, kind): (usize, fn(&'t str) -> Token<'t>) = if first.is_ascii_digit() {
            let mut length = until(&|c| !is_word(c) && c != '.');
            // `1e-7`
            if text[..length].ends_with('e') && text[length..].starts_with('-') {
                let rest = &text[length + 1..];
                length += 1 + rest.find(|c: char| !is_word(c)).unwrap_or(rest.len());
            }
            (length, Token::Number)
        } else if is_word(first) {
            (until(&|c| !is_word(c)), Token::Word)
        } else if first.is_whitespace() {
            (until(&|c| !c.is_whitespace()), Token::Space)
        } else {
            (first.len_utf8(), Token::Sign)
        };
        let (token, rest) = text.split_at(length);
        all.push(kind(token));
        text = rest;
    }
    all
}

/// The variables of a function in which an item changes at a computed position. The function begins with its `{`, and others may follow.
fn changed_at_positions<'t>(function: &[Token<'t>]) -> BTreeSet<&'t str> {
    let mut depth = 0;
    let end = function.iter().position(|token| {
        match token {
            Token::Sign("{") => depth += 1,
            Token::Sign("}") => depth -= 1,
            _ => {}
        }
        depth == 0
    });
    let statements = function[..end.unwrap_or(function.len())]
        .split(|token| matches!(token, Token::Sign("{" | "}" | ";")));
    let (mut declared, mut changed) = (BTreeSet::new(), BTreeSet::new());
    for mut statement in statements {
        while let [Token::Space(_), rest @ ..] = statement {
            statement = rest;
        }
        match statement {
            [Token::Word(_), Token::Space(_), Token::Word(name), ..] => {
                declared.insert(*name);
            }
            // Only an assignment begins like this.
            [Token::Word(name), path @ ..] if matches!(path[..], [Token::Sign("." | "["), ..]) => {
                let mut path = path.split(|token| *token == Token::Sign("="));
                let path = path.next().unwrap_or_default();
                let is_computed = path
                    .windows(2)
                    .any(|two| two[0] == Token::Sign("[") && !matches!(two[1], Token::Number(_)));
                // Lists in the memory of the card are no variables.
                if is_computed && declared.contains(name) {
                    changed.insert(*name);
                }
            }
            _ => {}
        }
    }
    changed
}

impl Language {
    /// Every language.
    pub const ALL: [Self; 5] = [Self::Glsl, Self::Wgsl, Self::Metal, Self::Hlsl, Self::Cuda];

    /// Its name, for people.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Glsl => "GLSL",
            Self::Wgsl => "WGSL",
            Self::Metal => "Metal",
            Self::Hlsl => "HLSL",
            Self::Cuda => "CUDA",
        }
    }

    /// Whether `run` is passed on from function to function.
    pub(crate) const fn passes_run(self) -> bool {
        matches!(self, Self::Metal | Self::Cuda)
    }

    /// Whether there is an instruction for the upper half of a product.
    pub(crate) const fn has_mulhi(self) -> bool {
        self.passes_run()
    }

    /// Whether `fma` rounds once. GLSL, WGSL and HLSL let it be a product and a sum.
    pub(crate) const fn has_fma(self) -> bool {
        self.passes_run()
    }

    /// Whether compilers keep to the rules for NaN when they rewrite comparisons: with the options above, and because the devices for Metal turn
    /// its fast arithmetic off. Those for HLSL say so with `-Gis`, but with Windows' own one it isn't so.
    pub(crate) const fn keeps_nan(self) -> bool {
        matches!(self, Self::Metal | Self::Cuda)
    }

    /// Whether a compiler reads it that mixes up values in short branches: see `branches.rs`. NVIDIA's compiler for Vulkan gets WGSL from
    /// browsers. GLSL is for OpenGL and WebGL, where it computes the same functions right, and where it becomes SPIR-V, `mosaic_spirv` helps.
    pub(crate) const fn can_mix_up(self) -> bool {
        matches!(self, Self::Wgsl)
    }

    /// What has to be in front of everything else.
    pub(crate) const fn head(self) -> &'static str {
        match self {
            // The device decides about the rest of the arithmetic, but this is part of what a function means.
            Self::Metal => "#pragma clang fp contract(off)\n",
            // Only some systems have it. It may be there more than once.
            Self::Cuda => "typedef unsigned int uint;\n",
            _ => "",
        }
    }

    /// The variable `run`, for languages that don't pass it on. Its type is `mo_Run`.
    pub(crate) const fn run(self) -> &'static str {
        match self {
            Self::Glsl => "mo_Run run;\n",
            Self::Wgsl => "var<private> run: mo_Run;\n",
            Self::Hlsl => "static mo_Run run;\n",
            Self::Metal | Self::Cuda => "",
        }
    }

    fn native(self, name: &str) -> String {
        match (self, name) {
            (Self::Glsl, "as_uint") => "floatBitsToUint".into(),
            (Self::Glsl, "as_float") => "uintBitsToFloat".into(),
            (Self::Wgsl, "as_uint") => "bitcast<u32>".into(),
            (Self::Wgsl, "as_float") => "bitcast<f32>".into(),
            (Self::Metal, "as_uint") => "as_type<uint>".into(),
            (Self::Metal, "as_float") => "as_type<float>".into(),
            (Self::Hlsl, "as_uint") => "asuint".into(),
            (Self::Hlsl, "as_float") => "asfloat".into(),
            (Self::Cuda, "as_uint") => "__float_as_uint".into(),
            (Self::Cuda, "as_float") => "__uint_as_float".into(),
            (Self::Metal, "mulhi") => "mulhi".into(),
            (Self::Cuda, "mulhi") => "__mulhi".into(),
            (Self::Metal, "fma") => "fma".into(),
            // Otherwise it depends on the options of the compiler how exact they are.
            (Self::Metal, name) => format!("precise::{name}"),
            (Self::Cuda, "abs") => "fabsf".into(),
            // `sqrtf` would be another option for `nvcc`, and one more that clang only knows by another name.
            (Self::Cuda, "sqrt") => "__fsqrt_rn".into(),
            (Self::Cuda, name) => format!("{name}f"),
            (_, name) => name.into(),
        }
    }

    fn word(self, word: &str) -> String {
        if let Some(name) = word.strip_prefix("native_") {
            return self.native(name);
        }
        match (self, word) {
            (Self::Wgsl, "int") => "i32".into(),
            (Self::Wgsl, "uint") => "u32".into(),
            (Self::Wgsl, "float") => "f32".into(),
            _ => word.into(),
        }
    }

    fn number(self, number: &str) -> String {
        if let Some(digits) = number.strip_suffix('d') {
            return digits.into();
        }
        let is_float = !number.ends_with('u') && number.contains(['.', 'e']);
        if is_float && matches!(self, Self::Metal | Self::Cuda) {
            format!("{number}f")
        } else if self == Self::Wgsl && !is_float && !number.ends_with('u') {
            // Without a type, `u32(-3)` is an error there.
            format!("{number}i")
        } else {
            number.into()
        }
    }

    /// Writes text of the [dialect](self) in this language. For entry points that are the same everywhere but for the words.
    ///
    /// In HLSL, a variable is an array of one if a function changes something in it at a computed position. Microsoft's older compiler keeps
    /// structures in registers, and those have no such positions: it refuses the text. An array is in memory that has them.
    pub fn spell(self, text: &str) -> String {
        let tokens = tokens(text);
        // The token after `i` that isn't space, and where it is.
        let next = |i: usize| {
            tokens[i + 1..]
                .iter()
                .enumerate()
                .find(|(_, t)| !matches!(t, Token::Space(_)))
                .map(|(after, t)| (i + 1 + after, *t))
        };
        let is_wgsl = self == Self::Wgsl;
        let mut out = String::with_capacity(text.len() * 5 / 4);
        let (mut depth, mut in_struct, mut in_header) = (0u32, false, false);
        // In WGSL, the type of the result comes after the parameters.
        let mut result = None;
        // The variables of a function in HLSL that are arrays of one.
        let mut arrays = BTreeSet::new();
        let mut i = 0;
        while i < tokens.len() {
            match tokens[i] {
                Token::Word("struct") => {
                    in_struct = true;
                    out.push_str("struct");
                }
                Token::Word("RUN") => {
                    if self.passes_run() {
                        out.push_str(match (in_header, self) {
                            (true, Self::Metal) => "thread mo_Run& run",
                            (true, _) => "mo_Run& run",
                            _ => "run",
                        });
                    } else if let Some((comma, Token::Sign(","))) = next(i) {
                        i = comma;
                        if let Some(Token::Space(_)) = tokens.get(i + 1) {
                            i += 1;
                        }
                    }
                }
                Token::Word(word) => {
                    // Two words after each other are a type and a name, but for these.
                    let declared = match next(i) {
                        Some((at, Token::Word(name))) if !matches!(word, "return" | "else") => {
                            Some((at, name))
                        }
                        _ => None,
                    };
                    let is_function = depth == 0
                        && !in_header
                        && declared
                            .is_some_and(|(at, _)| matches!(next(at), Some((_, Token::Sign("(")))));
                    in_header |= is_function;
                    match declared {
                        Some((at, name)) if is_wgsl => {
                            let ty = self.word(word);
                            i = at;
                            if is_function {
                                out.push_str(&format!("fn {name}"));
                                result = (ty != "void").then_some(ty);
                            } else if in_struct {
                                out.push_str(&self.member(name, &ty, &tokens[at + 1..]));
                                while tokens[i] != Token::Sign(";") {
                                    i += 1;
                                }
                            } else if in_header {
                                out.push_str(&format!("{name}: {ty}"));
                            } else {
                                out.push_str(&format!("var {name}: {ty}"));
                            }
                        }
                        Some((at, name)) if arrays.contains(name) => {
                            out.push_str(&format!("{word} {name}[1]"));
                            if let Some((_, Token::Sign("="))) = next(at) {
                                out.push_str(&format!("; {name}[0]"));
                            }
                            i = at;
                        }
                        _ => {
                            if is_function {
                                out.push_str(match self {
                                    Self::Metal => "static ",
                                    Self::Cuda => "__device__ static inline ",
                                    _ => "",
                                });
                            }
                            out.push_str(&self.word(word));
                            if arrays.contains(word) {
                                out.push_str("[0]");
                            }
                        }
                    }
                }
                Token::Number(number) => out.push_str(&self.number(number)),
                Token::Space(space) => out.push_str(space),
                Token::Sign(sign) => {
                    out.push_str(sign);
                    match sign {
                        "{" => {
                            if in_header {
                                in_header = false;
                                if self == Self::Hlsl {
                                    arrays = changed_at_positions(&tokens[i..]);
                                }
                            }
                            depth += 1;
                        }
                        "}" => {
                            depth -= 1;
                            if depth == 0 {
                                arrays.clear();
                            }
                            if in_struct {
                                in_struct = false;
                                // The semicolon after it.
                                i += usize::from(is_wgsl);
                            }
                        }
                        // Parameters have no parentheses inside.
                        ")" if in_header => {
                            if let Some(ty) = result.take() {
                                out.push_str(&format!(" -> {ty}"));
                            }
                        }
                        _ => {}
                    }
                }
            }
            i += 1;
        }
        out
    }

    /// A member of a structure in WGSL. `rest` is what follows its name.
    fn member(self, name: &str, ty: &str, rest: &[Token<'_>]) -> String {
        match rest {
            [Token::Sign("["), Token::Number(count), ..] => {
                format!("{name}: array<{ty}, {count}>,")
            }
            _ => format!("{name}: {ty},"),
        }
    }
}

/// Takes away parentheses around all of an expression.
fn bare(mut text: &str) -> &str {
    while let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        let mut open = 0i32;
        for c in inner.chars() {
            open += i32::from(c == '(') - i32::from(c == ')');
            if open < 0 {
                return text;
            }
        }
        text = inner;
    }
    text
}

/// Indents by braces, and leaves conditions with one pair of parentheses.
pub(crate) fn indented(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 5 / 4);
    let mut depth = 0usize;
    for line in text.lines().map(str::trim) {
        let inner = depth - usize::from(line.starts_with('}'));
        if !line.is_empty() {
            out.extend(std::iter::repeat_n("  ", inner));
            let condition = line
                .split_once("if ")
                .filter(|(before, _)| matches!(*before, "" | "} else "))
                .and_then(|(before, rest)| Some((before, rest.strip_suffix(" {")?)));
            match condition {
                Some((before, condition)) => {
                    out.extend([before, "if (", bare(condition), ") {"]);
                }
                None => out.push_str(line),
            }
        }
        out.push('\n');
        depth += line.matches('{').count();
        depth -= line.matches('}').count();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions() {
        let text = "if (((a == b))) {\n} else if ((a) == (b)) {\n}";
        assert_eq!(
            indented(text),
            "if (a == b) {\n} else if ((a) == (b)) {\n}\n"
        );
    }

    const TEXT: &str = "struct A { float x; int at[3]; };
int f(RUN, float a, A b) {
int x = int(native_floor(a));
for (uint i = 0u; i < 3u; i++) { x = g(RUN, x, 1.5) + g(RUN, 2, 1e-7); }
if (x > 1) { return x; } else { h(RUN); }
return b.at[1];
}
void h(RUN) { run.stop = native_as_uint(2.0); }
";

    #[test]
    fn wgsl() {
        assert_eq!(
            Language::Wgsl.spell(TEXT),
            "struct A { x: f32, at: array<i32, 3>, }
fn f(a: f32, b: A) -> i32 {
var x: i32 = i32(floor(a));
for (var i: u32 = 0u; i < 3u; i++) { x = g(x, 1.5) + g(2i, 1e-7); }
if (x > 1i) { return x; } else { h(); }
return b.at[1i];
}
fn h() { run.stop = bitcast<u32>(2.0); }
"
        );
    }

    #[test]
    fn languages_like_c() {
        assert_eq!(
            Language::Metal.spell(TEXT),
            "struct A { float x; int at[3]; };
static int f(thread mo_Run& run, float a, A b) {
int x = int(precise::floor(a));
for (uint i = 0u; i < 3u; i++) { x = g(run, x, 1.5f) + g(run, 2, 1e-7f); }
if (x > 1) { return x; } else { h(run); }
return b.at[1];
}
static void h(thread mo_Run& run) { run.stop = as_type<uint>(2.0f); }
"
        );
        let glsl = Language::Glsl.spell(TEXT);
        assert!(glsl.contains("int f(float a, A b) {\nint x = int(floor(a));"));
        assert!(glsl.contains("void h() { run.stop = floatBitsToUint(2.0); }"));
        let cuda = Language::Cuda.spell(TEXT);
        assert!(cuda.contains("__device__ static inline int f(mo_Run& run, float a, A b) {"));
        assert!(cuda.contains("int(floorf(a))"));
        assert_eq!(Language::Cuda.spell("native_sqrt(a)"), "__fsqrt_rn(a)");
    }

    #[test]
    fn items_that_change_in_hlsl() {
        let text = "L0 make_L0(int item) {
L0 r;
for (int i = 0; i < 3; i++) { r.at[i] = item; }
return r;
}
int f(L0 a, int i) {
L0 x = a;
L0 y = a;
S1 z;
y.at[2] = x.at[i];
z.b.at[0].at[i] = y.at[i];
if (same(z.b.at[i], a) == false) { z = g(y, z); }
x = z.b.at[1];
return z.b.at[0].at[2];
}
int h(L0 z) { return z.at[1]; }
";
        assert_eq!(
            Language::Hlsl.spell(text),
            "L0 make_L0(int item) {
L0 r[1];
for (int i = 0; i < 3; i++) { r[0].at[i] = item; }
return r[0];
}
int f(L0 a, int i) {
L0 x = a;
L0 y = a;
S1 z[1];
y.at[2] = x.at[i];
z[0].b.at[0].at[i] = y.at[i];
if (same(z[0].b.at[i], a) == false) { z[0] = g(y, z[0]); }
x = z[0].b.at[1];
return z[0].b.at[0].at[2];
}
int h(L0 z) { return z.at[1]; }
"
        );
        assert_eq!(
            Language::Hlsl.spell("void f(int i) { L0 x = y; x.at[i] = 1; mo_o[i] = x; }"),
            "void f(int i) { L0 x[1]; x[0] = y; x[0].at[i] = 1; mo_o[i] = x[0]; }"
        );
        assert_eq!(Language::Glsl.spell(text), text);
    }

    #[test]
    fn digits_for_64_bits() {
        let text = "f(x, 0.4166666666666667d, (-1e-7d))";
        assert_eq!(
            Language::Cuda.spell(text),
            "f(x, 0.4166666666666667, (-1e-7))"
        );
    }

    #[test]
    fn indents() {
        assert_eq!(
            indented("a {\nif (b) {\nc;\n} else {\nd;\n}\n}"),
            "a {\n  if (b) {\n    c;\n  } else {\n    d;\n  }\n}\n"
        );
    }
}
