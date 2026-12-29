//! What a type looks like on the command line: `cli.parse<Options>(args)` reads its arguments by that.
//!
//! It is the JSON of the `Shape` in `core/cli_options.mos`, which has all rules for the words themselves. [`crate::mono`] puts it in the place of
//! `shape_of<Options>()`, so no backend knows of it. Every field of a `Shape` is in it, because the defaults of the library's own types aren't kept
//! for reading.

use std::collections::HashMap;

use mosaic_base::Symbol;
use mosaic_base::json::write_text;

use crate::json::{JsonForm, JsonForms};
use crate::{EnumId, Program, RefinedId, StructId, Ty, TyId};

/// The function of the library that gives it.
pub const SHAPE_OF: &str = "shape_of";

/// Comments and defaults as they stand in the source. Only a program that calls [`SHAPE_OF`] has them, and nothing after `mono`.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    /// By struct. The parts are its fields.
    pub structs: HashMap<StructId, Source>,
    /// By enum. The parts are its cases, whose parts are those of their payloads.
    pub enums: HashMap<EnumId, Source>,
}

/// What stands in the source of a type, a field, a case or a part of one.
#[derive(Clone, Debug, Default)]
pub struct Source {
    /// The comment before it.
    pub docs: String,
    /// Its default: `None` without one, and an empty text if nobody would understand it.
    pub default: Option<String>,
    /// What is in it, in order.
    pub parts: Vec<Self>,
}

/// Why a type can't be read from a command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfit {
    /// The struct or enum with the part that is wrong, and that part.
    pub part: Option<(Symbol, Symbol)>,
    /// What is wrong with it, as the end of a sentence.
    pub why: String,
}

/// How deeply subcommands can have subcommands.
const DEEP: usize = 16;

/// The shape of a type of the program before `mono`, as JSON.
///
/// # Errors
///
/// When it has something that nobody can write as a word.
pub fn shape_of(program: &Program, ty: &Ty) -> Result<String, Unfit> {
    let forms = JsonForms::of(program);
    let mut shapes = Shapes {
        program,
        forms,
        depth: 0,
    };
    let is_whole = match ty {
        Ty::Struct(..) => forms.form(ty) == JsonForm::Parts,
        Ty::Enum(id, _) => shapes.has_values(*id),
        _ => false,
    };
    if !is_whole {
        return Err(Unfit {
            part: None,
            why: "isn't a struct, or an enum with values in its cases".to_owned(),
        });
    }
    shapes.whole(ty, "")
}

struct Shapes<'a> {
    program: &'a Program,
    forms: JsonForms,
    depth: usize,
}

/// A field, or a part of a case.
struct Part<'a> {
    of: Symbol,
    name: Symbol,
    ty: TyId,
    source: Option<&'a Source>,
}

impl<'a> Shapes<'a> {
    fn has_values(&self, id: EnumId) -> bool {
        let cases = &self.program.enums[id].cases;
        cases.iter().any(|case| !case.payload.is_empty())
            && self.forms.form(&Ty::Enum(id, Vec::new())) == JsonForm::Parts
    }

    fn base(&self, mut ty: TyId) -> &'a Ty {
        while let Ty::Refined(id) = self.program.types.get(ty) {
            let id: RefinedId = *id;
            ty = self.program.refined[id].base;
        }
        self.program.types.get(ty)
    }

    /// A struct or an enum with values. `docs` is what stands before the case that it is in, which says more than its own comment.
    fn whole(&mut self, ty: &Ty, docs: &str) -> Result<String, Unfit> {
        let of_type = |source: Option<&Source>| match (docs, source) {
            ("", Some(source)) => source.docs.clone(),
            _ => docs.to_owned(),
        };
        let mut out = String::from("{\"docs\":");
        match ty {
            Ty::Struct(id, args) => {
                let program = self.program;
                let declared = &program.structs[*id];
                if !args.is_empty() || !declared.generics.is_empty() {
                    return Err(unfit(declared.name, declared.name, "has type parameters"));
                }
                let source = program.shown.structs.get(id);
                write_text(&mut out, &of_type(source));
                let parts = declared.fields.iter().enumerate().map(|(i, field)| Part {
                    of: declared.name,
                    name: field.name,
                    ty: field.ty,
                    source: source.and_then(|s| s.parts.get(i)),
                });
                let parts: Vec<Part<'_>> = parts.collect();
                out += &format!(",\"fields\":{},\"commands\":[]", self.places(&parts)?);
            }
            Ty::Enum(id, args) => {
                let source = self.program.shown.enums.get(id);
                write_text(&mut out, &of_type(source));
                out += &format!(",\"fields\":[],\"commands\":{}", self.commands(*id, args)?);
            }
            _ => unreachable!("only structs and enums are asked for"),
        }
        out.push('}');
        Ok(out)
    }

    fn places(&mut self, parts: &[Part<'_>]) -> Result<String, Unfit> {
        let mut all = Vec::new();
        // The argument before that leaves no room for others, and why.
        let mut last: Option<(&str, bool)> = None;
        for part in parts {
            let place = self.place(part)?;
            if !place.is_option {
                if let Some((why, takes_all)) = last
                    && (takes_all || !place.may_be_missing())
                {
                    return Err(unfit(part.of, part.name, why));
                }
                last = match () {
                    () if place.is_many => {
                        Some(("comes after a list, which takes all arguments", true))
                    }
                    () if place.kind == "commands" => {
                        Some(("comes after a subcommand, which takes all arguments", true))
                    }
                    () if place.is_optional => Some((
                        "is always needed, and comes after an argument that may be missing",
                        false,
                    )),
                    () => None,
                };
            }
            all.push(place.json);
        }
        Ok(format!("[{}]", all.join(",")))
    }

    fn place(&mut self, part: &Part<'_>) -> Result<Place, Unfit> {
        let wrong = |why: &str| unfit(part.of, part.name, why);
        let default = part.source.and_then(|source| source.default.as_deref());
        let mut ty = self.base(part.ty);
        let is_optional = matches!(ty, Ty::Optional(_));
        if let Ty::Optional(inner) = ty {
            ty = self.base(*inner);
        }
        let is_many = matches!(ty, Ty::List(_) | Ty::Set(_));
        if let Ty::List(inner) | Ty::Set(inner) = ty {
            ty = self.base(*inner);
        }
        let form = match ty {
            Ty::Char => "character",
            Ty::Color => "color",
            _ => match self.forms.form(ty) {
                JsonForm::Instant => "moment",
                JsonForm::Date => "date",
                JsonForm::Time => "time",
                JsonForm::Parts | JsonForm::Any | JsonForm::Rest => "",
            },
        };
        let (mut choices, mut commands) = ("[]".to_owned(), "[]".to_owned());
        let kind = match ty {
            Ty::Bool => "flag",
            Ty::Int(_) => "whole",
            Ty::Float | Ty::Float32 => "number",
            Ty::Dim(crate::Dim::Duration) => "duration",
            Ty::Dim(_) => "number",
            Ty::Str | Ty::Char | Ty::Color => "text",
            Ty::Struct(..) if !matches!(self.forms.form(ty), JsonForm::Parts | JsonForm::Rest) => {
                "text"
            }
            Ty::Enum(id, _) if self.has_values(*id) => {
                let Ty::Enum(_, args) = ty else {
                    unreachable!("it was matched as one")
                };
                commands = self.commands(*id, args)?;
                "commands"
            }
            Ty::Enum(id, _) if self.forms.form(ty) == JsonForm::Parts => {
                let cases = self.program.enums[*id].cases.iter();
                let mut names = Vec::new();
                for case in cases {
                    let mut name = String::new();
                    write_text(&mut name, case.name.as_str());
                    names.push(name);
                }
                choices = format!("[{}]", names.join(","));
                "choice"
            }
            _ => return Err(wrong("has a type that can't be written as one word")),
        };
        if is_many && matches!(kind, "flag" | "commands") {
            return Err(wrong("is a list of something that can be there only once"));
        }
        // A subcommand is never an option. One with a default may be missing.
        let is_option = default.is_some() && kind != "commands";
        if is_option && part.name == "help" {
            return Err(wrong("would be `--help`, which shows the help"));
        }
        let is_optional = is_optional || (default.is_some() && kind == "commands");
        let mut json = String::from("{\"name\":");
        write_text(&mut json, part.name.as_str());
        json += ",\"docs\":";
        write_text(&mut json, part.source.map_or("", |source| &source.docs));
        json += ",\"usual\":";
        write_text(&mut json, default.unwrap_or_default());
        json += &format!(
            ",\"kind\":\"{kind}\",\"form\":\"{form}\",\"is_option\":{is_option},\"is_optional\":{is_optional},\"is_many\":{is_many},\
             \"choices\":{choices},\"commands\":{commands}}}"
        );
        Ok(Place {
            json,
            kind,
            is_option,
            is_optional,
            is_many,
        })
    }

    fn commands(&mut self, id: EnumId, args: &[TyId]) -> Result<String, Unfit> {
        let program = self.program;
        let declared = &program.enums[id];
        if !args.is_empty() || !declared.generics.is_empty() {
            return Err(unfit(declared.name, declared.name, "has type parameters"));
        }
        if self.depth == DEEP {
            return Err(unfit(
                declared.name,
                declared.name,
                "has itself as a subcommand",
            ));
        }
        self.depth += 1;
        let source = program.shown.enums.get(&id);
        let mut all = Vec::new();
        for (i, case) in declared.cases.iter().enumerate() {
            let source = source.and_then(|source| source.parts.get(i));
            let docs = source.map_or("", |source| &source.docs);
            let part = |(i, (name, ty)): (usize, &(Option<Symbol>, TyId))| Part {
                of: declared.name,
                name: name.unwrap_or_else(|| Symbol::new("value")),
                ty: *ty,
                source: source.and_then(|source| source.parts.get(i)),
            };
            let parts: Vec<Part<'_>> = case.payload.iter().enumerate().map(part).collect();
            let inner = match &case.payload[..] {
                [(None, ty)] => Some(self.base(*ty)).filter(|ty| match ty {
                    Ty::Struct(..) => self.forms.form(ty) == JsonForm::Parts,
                    Ty::Enum(id, _) => self.has_values(*id),
                    _ => false,
                }),
                _ => None,
            };
            let mut json = String::from("{\"name\":");
            write_text(&mut json, case.name.as_str());
            let form = match &case.payload[..] {
                [] => "alone",
                _ if inner.is_some() => "inner",
                [(None, _)] => "value",
                parts if parts.iter().any(|(name, _)| name.is_none()) => {
                    return Err(unfit(
                        declared.name,
                        case.name,
                        "has several values, which need names",
                    ));
                }
                _ => "parts",
            };
            let shape = match inner {
                Some(ty) => self.whole(ty, docs)?,
                None => {
                    let mut shape = String::from("{\"docs\":");
                    write_text(&mut shape, docs);
                    shape + &format!(",\"fields\":{},\"commands\":[]}}", self.places(&parts)?)
                }
            };
            json += &format!(",\"form\":\"{form}\",\"shape\":{shape}}}");
            all.push(json);
        }
        self.depth -= 1;
        Ok(format!("[{}]", all.join(",")))
    }
}

struct Place {
    json: String,
    kind: &'static str,
    is_option: bool,
    is_optional: bool,
    is_many: bool,
}

impl Place {
    fn may_be_missing(&self) -> bool {
        self.is_optional || self.is_many
    }
}

fn unfit(of: Symbol, part: Symbol, why: &str) -> Unfit {
    Unfit {
        part: Some((of, part)),
        why: why.to_owned(),
    }
}
