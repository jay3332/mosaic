//! `pixel` of a drawing: the shader for a graphics card, and the same function for processors.
//!
//! Both come from `mosaic_shader`. The function for processors is its text for CUDA with a few words replaced, so it computes with the numbers
//! that a card gets, says where it stops in the same way, and never touches the instance. The library can call it later and on several
//! threads at once.

use std::collections::BTreeSet;

use mosaic_ir::{Component, FuncId, Ty, TyId};
use mosaic_shader::{Language, Module, OnStop, Pixel, Source, Stopped, Type, translate_pixel};

use super::frame::Writer;
use super::site::Site;
use super::text::Text;
use crate::code::constant::{named_text, quoted};
use crate::code::function::mentions;
use crate::code::value::Own;
use crate::items::Item;
use crate::target::System;

/// Functions that CUDA has, and what they are called in C.
const NATIVE: &[(&str, &str)] = &[
    ("__float_as_uint", "mos_f32_bits"),
    ("__fsqrt_rn", "sqrtf"),
    ("__mulhi", "mos_mul_high"),
    ("__uint_as_float", "mos_f32_from_bits"),
    ("fmaf", "mos_fmaf"),
];

/// What a shader asks for with `run`, and which function of the library gives it.
const SIGHT: &[(&str, &str, &str)] = &[
    ("mo_behind", "uint32_t", "float x, float y"),
    (
        "mo_picture",
        "uint32_t",
        "uint32_t number, float x, float y, bool is_smooth",
    ),
    (
        "mo_value",
        "float",
        "uint32_t number, float x, float y, bool is_smooth",
    ),
];

/// The function whose reads decide when a drawing is painted again. That for `paint` says nothing about an effect.
pub(super) fn looks_with(comp: &Component, paint: FuncId) -> FuncId {
    comp.pixel.map_or(paint, |pixel| pixel.func)
}

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    /// Writes the shader of a drawing, and lets `body` paint with it. False if it has none.
    pub(super) fn shade(&mut self, body: &mut Text<'v, 'c, 'p>) -> bool {
        let cx = self.views.cx;
        let Some(of) = self.plan.comp.pixel else {
            return false;
        };
        let on_stop = if cx.options.develop {
            OnStop::Magenta
        } else {
            OnStop::Clear
        };
        // The checker has said why, if there is a reason.
        let Ok(pixel) = Pixel::new(cx.program, of.func, on_stop) else {
            return false;
        };
        let Ok(module) = translate_pixel(cx.program, of.func, Language::Cuda) else {
            return false;
        };
        let (own, shader) = (self.named("pixel"), self.named("shader"));

        let mut text = in_c(&module, &own);
        text += &entry(&module, &own, on_stop);
        let sites = cx.options.develop.then(|| self.stops(&pixel, &shader));
        let texts = [
            ("vertex", &pixel.glsl[0], true),
            ("fragment", &pixel.glsl[1], true),
            ("metal", &pixel.metal, false),
        ];
        let is_apple = matches!(cx.options.target.system, System::MacOs | System::Ios { .. });
        let mut fields = String::new();
        for (part, code, is_glsl) in texts {
            // Metal is all that there is on systems of Apple, and it is nowhere else.
            if is_glsl != is_apple {
                text += &named_text(&format!("{shader}_{part}"), code);
                fields += &format!("  .{part} = (mos_str)&{shader}_{part},\n");
            }
        }
        if let Some((table, count)) = sites {
            text += &table;
            fields += &format!("  .stops = {shader}_stops,\n  .stop_count = {count},\n");
        }
        let numbers = pixel
            .inputs
            .iter()
            .map(|input| size(&input.ty))
            .sum::<usize>();
        // The library compares shaders by this. Everything that makes a difference is in these texts.
        let key = crate::names::hash(&format!("{}{}", pixel.glsl[1], pixel.metal));
        text += &format!(
            "static const mos_shader {shader} = {{\n{fields}  .color = {own},\n  .key = UINT64_C({key}),\n  .numbers = {numbers},\n  .pictures = {},\n  .is_effect = {},\n}};\n",
            pixel.pictures, pixel.is_effect
        );
        self.before.push_str(&text);

        let mut gather = Gather {
            numbers: Vec::new(),
            pictures: Vec::new(),
        };
        let mut dropped = Vec::new();
        for (i, input) in pixel.inputs.iter().enumerate() {
            let (val, ty) = match input.source {
                Source::Cell(_, cell) => {
                    let val = Site::new(self.views, self.plan, self.at).read(&mut body.needs, cell);
                    (val, self.plan.comp.cells[cell].ty)
                }
                Source::Token(token) => {
                    body.need(Item::Token(token));
                    let around = self.plan.around(self.spot);
                    let val = self.views.token_value(token, &around);
                    (val, cx.program.tokens[token].ty)
                }
            };
            let name = format!("given{i}");
            let c_type = body.ty(ty);
            body.line(&format!("{c_type}{name} = {};", val.text));
            if val.own == Own::Given {
                dropped.extend(cx.drop(&mut body.needs, ty, &name));
            }
            self.gather(&input.ty, ty, &name, &mut gather);
        }
        let mut list = |c_type: &str, name: &str, items: &[String]| {
            if items.is_empty() {
                return "NULL";
            }
            body.line(&format!(
                "const {c_type} {name}[] = {{{}}};",
                items.join(", ")
            ));
            if name == "numbers" {
                "numbers"
            } else {
                "pictures"
            }
        };
        let numbers = list("float", "numbers", &gather.numbers);
        let pictures = list("mos_image", "pictures", &gather.pictures);
        body.line(&format!(
            "mos_canvas_pixels(canvas, &{shader}, size, {numbers}, {pictures});"
        ));
        for line in dropped {
            body.line(&format!("{line};"));
        }
        true
    }

    /// The parts of a value in the order of [`Pixel::values`]: whole numbers and colors as two halves.
    fn gather(&self, ty: &Type, of: TyId, place: &str, all: &mut Gather) {
        let layouts = &self.views.cx.layouts;
        match ty {
            Type::Void | Type::Layer | Type::Buffer { .. } | Type::List { .. } => {}
            Type::Bool | Type::Float => all.numbers.push(format!("(float){place}")),
            Type::Int(_) | Type::Color | Type::Case => {
                all.numbers
                    .push(format!("(float)((uint32_t){place} & 65535)"));
                all.numbers
                    .push(format!("(float)((uint32_t){place} >> 16)"));
            }
            Type::Picture => all.pictures.push(place.to_owned()),
            Type::Struct { fields, .. } => {
                let of = layouts.base(of);
                for (i, (_, ty)) in fields.iter().enumerate() {
                    let (name, part) = match self.views.cx.program.types.get(of) {
                        Ty::Struct(id, _) => (
                            layouts.field_name(*id, i as u32).to_owned(),
                            self.views.cx.program.structs[*id].fields[i].ty,
                        ),
                        Ty::Tuple(parts) => (format!("_{i}"), parts[i]),
                        _ => continue,
                    };
                    self.gather(ty, part, &format!("{place}.{name}"), all);
                }
            }
        }
    }

    /// A table with where the function can stop, by the number of the place, and how many there are.
    fn stops(&self, pixel: &Pixel, shader: &str) -> (String, usize) {
        let cx = self.views.cx;
        let sites: Vec<Stopped> = (0..).map_while(|site| pixel.stop(site << 3 | 1)).collect();
        let lines: Vec<_> = sites
            .iter()
            .map(|site| {
                let message = match site.message {
                    Some(message) => quoted(message.as_str()),
                    None => "NULL".into(),
                };
                let (file, line) = match cx.line(site.span) {
                    Some((file, line)) => (
                        quoted(&cx.sources.file(mosaic_base::FileId(file)).path),
                        line,
                    ),
                    None => ("NULL".into(), 0),
                };
                format!("  {{{file}, {message}, {line}}},\n")
            })
            .collect();
        // C has no empty arrays.
        let lines = if lines.is_empty() {
            "  {NULL, NULL, 0},\n".into()
        } else {
            lines.concat()
        };
        (
            format!("static const mos_shader_stop {shader}_stops[] = {{\n{lines}}};\n"),
            sites.len(),
        )
    }
}

/// What the function gets of the values that it reads.
struct Gather {
    numbers: Vec<String>,
    pictures: Vec<String>,
}

/// How many numbers a value takes.
fn size(ty: &Type) -> usize {
    match ty {
        Type::Bool | Type::Float => 1,
        Type::Int(_) | Type::Color | Type::Case => 2,
        Type::Struct { fields, .. } => fields.iter().map(|(_, ty)| size(ty)).sum(),
        _ => 0,
    }
}

/// The function that the library calls: fills `run`, and gives the color.
fn entry(module: &Module, own: &str, on_stop: OnStop) -> String {
    let mut out = format!(
        "static mos_color {own}(const float *given, const mos_sight *sight, mos_point at, mos_size size, uint32_t *stop) {{
  MOS_UNUSED(given);
  {own}_mo_Run run;
  run.sight = sight;
  run.stop = 0;
  run.rounds = 0;
"
    );
    let (mut next, mut picture) = (0, 0);
    for input in &module.inputs {
        read(
            &input.ty,
            &format!("run.{}", input.name),
            [&mut next, &mut picture],
            &mut out,
        );
    }
    let function = &module.functions[0];
    let pair = |n: usize, x: &str, y: &str| {
        format!(
            "{own}_make_{}((float){x}, (float){y})",
            function.params[n].name()
        )
    };
    out += &format!(
        "  uint32_t color = {own}_{}({}{}, {}{});\n  *stop = run.stop;\n  return run.stop ? {} : color;\n}}\n",
        function.name,
        if function.takes_run { "&run, " } else { "" },
        pair(0, "at.x", "at.y"),
        pair(1, "size.width", "size.height"),
        if function.params.len() > 2 { ", 0" } else { "" },
        match on_stop {
            OnStop::Magenta => "0xFF00FFFFu",
            OnStop::Clear => "0u",
        }
    );
    out
}

/// The opposite of [`Writer::gather`].
fn read(ty: &Type, place: &str, [next, picture]: [&mut usize; 2], out: &mut String) {
    let first = *next;
    let word = format!(
        "(uint32_t)given[{}] << 16 | (uint32_t)given[{first}]",
        first + 1
    );
    let value = match ty {
        Type::Void | Type::Layer | Type::Buffer { .. } | Type::List { .. } => return,
        Type::Struct { fields, .. } => {
            for (name, ty) in fields {
                read(ty, &format!("{place}.{name}"), [next, picture], out);
            }
            return;
        }
        Type::Picture => {
            *picture += 1;
            (*picture - 1).to_string()
        }
        Type::Bool => format!("given[{first}] != 0"),
        Type::Float => format!("given[{first}]"),
        Type::Color | Type::Case => word,
        Type::Int(_) => format!("(int32_t)({word})"),
    };
    *next += size(ty);
    *out += &format!("  {place} = {value};\n");
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Text for CUDA, which is C++ with little that C doesn't have, in C. Everything at the top gets a name that starts with `own`, because a
/// file can have several shaders.
fn in_c(module: &Module, own: &str) -> String {
    const HEAD: &str = "typedef unsigned int uint;\n";
    const FUNCTION: &str = "__device__ static inline ";
    let source = module.text.strip_prefix(HEAD).unwrap_or(&module.text);
    let word_at = |text: &str| text[..text.find(|c| !is_word(c)).unwrap_or(text.len())].to_owned();
    let mut names: BTreeSet<String> = SIGHT.iter().map(|(name, ..)| (*name).into()).collect();
    for line in source.lines() {
        if let Some(name) = line.strip_prefix("struct ") {
            names.insert(word_at(name));
        } else if let Some((_, name)) =
            (line.strip_prefix(FUNCTION)).and_then(|line| line.split_once(' '))
        {
            names.insert(word_at(name));
        }
    }
    let mut out = String::with_capacity(source.len() * 3 / 2);
    let mut in_run = false;
    let mut at = 0;
    for line in source.split_inclusive('\n') {
        at += line.len();
        if let Some(rest) = line.strip_prefix("struct ") {
            let name = word_at(rest);
            out += &format!("typedef struct {own}_{name} {own}_{name};\nstruct ");
            words(rest, &names, own, &mut out);
            in_run = name == "mo_Run";
            if in_run {
                out += "  const mos_sight *sight;\n";
            }
        } else if in_run && line.starts_with('}') {
            in_run = false;
            out += line;
            out += &sight(source, own);
        } else if let Some(rest) = line.strip_prefix(FUNCTION) {
            // Without `void` it would take any arguments.
            let rest = rest.replacen("() {", "(void) {", 1);
            out += "MOS_LOCAL ";
            words(&rest, &names, own, &mut out);
            let body = &source[at..];
            let body = &body[..body.find("\n}").unwrap_or(body.len())];
            for name in params(&rest).filter(|name| !mentions(body, name)) {
                out += &format!("  MOS_UNUSED({name});\n");
            }
        } else {
            words(line, &names, own, &mut out);
        }
    }
    out
}

/// The names of the parameters of a function whose body begins in the next line.
fn params(head: &str) -> impl Iterator<Item = &str> {
    let all = head.strip_suffix(") {\n").and_then(|h| h.split_once('('));
    let all = all.map_or("", |(_, all)| all).split(", ");
    all.filter_map(|param| Some(param.rsplit_once(' ')?.1))
}

/// How the functions of a shader ask the library for colors. Only those that it calls.
fn sight(source: &str, own: &str) -> String {
    let used = SIGHT
        .iter()
        .filter(|(name, ..)| source.contains(&format!("{name}(")));
    used.map(|(name, ret, params)| {
        let args: Vec<_> = params
            .split(", ")
            .filter_map(|param| param.rsplit(' ').next())
            .collect();
        format!(
            "MOS_LOCAL {ret} {own}_{name}({own}_mo_Run *run, {params}) {{ return mos_sight_{}(run->sight, {}); }}\n",
            name.trim_start_matches("mo_"),
            args.join(", ")
        )
    })
    .collect()
}

/// Replaces the words of a line that C doesn't know.
fn words(line: &str, names: &BTreeSet<String>, own: &str, out: &mut String) {
    let mut rest = line;
    while let Some(first) = rest.chars().next() {
        if !is_word(first) {
            out.push(first);
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let end = rest
            .find(|c| !is_word(c) && !(first.is_ascii_digit() && c == '.'))
            .unwrap_or(rest.len());
        let word = &rest[..end];
        rest = &rest[end..];
        let c_type = match word {
            "uint" => Some("uint32_t"),
            "int" => Some("int32_t"),
            "float" => Some("float"),
            _ => None,
        };
        if let Some(c_type) = c_type {
            // `uint(x)`
            if rest.starts_with('(') {
                out.push_str(&format!("({c_type})"));
            } else {
                out.push_str(c_type);
            }
        } else if word == "run" {
            out.push_str("run");
            if let Some(member) = rest.strip_prefix('.') {
                out.push_str("->");
                rest = member;
            }
        } else if let Some((_, name)) = NATIVE.iter().find(|(name, _)| *name == word) {
            out.push_str(name);
        } else if names.contains(word) {
            out.push_str(&format!("{own}_{word}"));
            if word == "mo_Run"
                && let Some(name) = rest.strip_prefix("& ")
            {
                out.push_str(" *");
                rest = name;
            }
        } else {
            out.push_str(word);
        }
    }
}
