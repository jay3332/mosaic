//! Which types can cross the border to which language.

use mosaic_ir::{EnumId, IntTy, StructId, Ty, TyId, TypeTable};

use super::Lang;
use crate::checker::Checker;
use crate::hash::Set;

/// Where a value crosses the border.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum At {
    /// The type of a parameter, or a parameter of an event.
    Argument,
    Result,
    /// A field of a struct in an `extern` block.
    Field,
    /// A property of a platform view.
    Property,
    /// What C gives to a function of the program.
    Called,
    /// Inside of something else, such as a list.
    Inside,
}

/// The structs and enums of a block.
#[derive(Clone, Copy)]
pub(crate) struct Own<'k> {
    pub structs: &'k [StructId],
    pub enums: &'k [EnumId],
}

/// What a language knows: the types of a block, or `None` for all.
type Known<'k> = Option<Own<'k>>;

/// Why a type can't cross the border.
pub(crate) struct Refused {
    /// The part that can't, which can be the type itself.
    pub part: TyId,
    pub why: String,
}

impl Checker<'_> {
    /// Whether values of a type can cross the border to a language, and if not, why.
    pub fn crosses(&self, lang: Lang, ty: TyId, at: At, known: Known) -> Result<(), Refused> {
        self.crosses_inside(lang, ty, at, known, &mut Set::default())
    }

    fn crosses_inside(
        &self,
        lang: Lang,
        ty: TyId,
        at: At,
        known: Known,
        seen: &mut Set<TyId>,
    ) -> Result<(), Refused> {
        let ty = self.underlying(ty);
        let refused = |why: String| Err(Refused { part: ty, why });
        let name = lang.name();
        let has_more = matches!(lang, Lang::Js | Lang::Rust | Lang::Swift | Lang::Kotlin);
        let mut inside = |part: TyId| self.crosses_inside(lang, part, At::Inside, known, seen);
        match self.kind(ty) {
            Ty::Error | Ty::Bool | Ty::Str | Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) => {
                Ok(())
            }
            Ty::Void if at == At::Result => Ok(()),
            Ty::Char | Ty::Color if lang != Lang::Wasm => Ok(()),
            Ty::Char | Ty::Color | Ty::Opaque(_) if lang == Lang::Wasm => refused(
                "functions in WebAssembly only know numbers, `bool`, `string` and `Bytes`".into(),
            ),
            Ty::List(item) => {
                let item = *item;
                if lang == Lang::Wasm {
                    let is_bytes = *self.kind(item) == Ty::Int(IntTy::U8);
                    return match is_bytes {
                        true => Ok(()),
                        false => refused("the only lists that WebAssembly gets are `Bytes`".into()),
                    };
                }
                if lang != Lang::C {
                    return inside(item);
                }
                let is_number = matches!(
                    self.kind(self.underlying(item)),
                    Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) | Ty::Error
                );
                if !is_number {
                    return refused(
                        "C gets lists of numbers only, as an address and a count".into(),
                    );
                }
                match at {
                    At::Argument | At::Called => Ok(()),
                    _ => refused(
                        "C sees a list as an address and a count, so only a parameter can be one"
                            .into(),
                    ),
                }
            }
            Ty::Map(key, value) if lang == Lang::Js => {
                let (key, value) = (*key, *value);
                inside(key)?;
                inside(value)
            }
            Ty::Set(item) if lang == Lang::Js => inside(*item),
            Ty::Tuple(parts) if has_more => parts.clone().into_iter().try_for_each(inside),
            Ty::Optional(inner) => {
                let inner = *inner;
                match lang {
                    Lang::C => match self.kind(self.underlying(inner)) {
                        Ty::Str | Ty::Error => Ok(()),
                        Ty::Opaque(_) => inside(inner),
                        // A number that no case has.
                        Ty::Enum(id, _) if self.program.enums[*id].foreign.is_some() => match at {
                            At::Result | At::Called => inside(inner),
                            _ => refused(
                                "`none` stands for a number that no case has, so only C can give it".into(),
                            ),
                        },
                        _ => refused("in C, only a handle and a `string` can be missing".into()),
                    },
                    Lang::Wasm => refused("WebAssembly has no value for `none`".into()),
                    // `visit: ((int) -> void)? = none`: libraries for JavaScript have many of these.
                    Lang::Js if matches!(self.kind(inner), Ty::Func { .. }) => {
                        self.crosses_inside(lang, inner, at, known, seen)
                    }
                    _ => inside(inner),
                }
            }
            Ty::Struct(id, args) => {
                let id = *id;
                if lang == Lang::Wasm {
                    return refused("WebAssembly has no structs".into());
                }
                if at == At::Called {
                    return refused(
                        "C gives such a function numbers, `bool`, `char`, texts, lists of numbers, handles and enums".into(),
                    );
                }
                let is_known = known.is_none_or(|known| known.structs.contains(&id));
                if !is_known && lang != Lang::Js {
                    return refused(format!(
                        "{name} only knows the structs that are declared in this `extern` block"
                    ));
                }
                if !seen.insert(ty) {
                    return Ok(());
                }
                // Those of a block are looked at where they are declared.
                if known.is_some_and(|known| known.structs.contains(&id)) {
                    return Ok(());
                }
                if !args.is_empty() {
                    return refused(
                        "a struct with type arguments isn't one type for others".into(),
                    );
                }
                let fields = &self.program.structs[id].fields;
                fields.iter().try_for_each(|field| {
                    self.crosses_inside(lang, field.ty, At::Inside, known, seen)
                })
            }
            Ty::Enum(id, args) => {
                let is_result = self.lang.result == Some(*id);
                if let ([ok, error], true, true) = (&args[..], is_result, has_more) {
                    let (ok, error) = (*ok, *error);
                    if *self.kind(self.underlying(error)) != Ty::Str {
                        return refused(format!(
                            "an error from {name} is a text, so this has to be a `Result<…, string>`"
                        ));
                    }
                    if at != At::Result {
                        return refused("a `Result` is only for what a function gives back".into());
                    }
                    if ok == TypeTable::VOID {
                        return Ok(());
                    }
                    return inside(ok);
                }
                if lang == Lang::C && is_result {
                    return refused(
                        "C has no `Result`: take the number that says what went wrong, and make one of it in a function around this"
                            .into(),
                    );
                }
                let cases = &self.program.enums[*id].cases;
                let has_payload = cases.iter().any(|case| !case.payload.is_empty());
                match lang {
                    Lang::Js if !has_payload => Ok(()),
                    Lang::Js => {
                        refused("JavaScript gets the names of cases, but not what they hold".into())
                    }
                    Lang::C if known.is_some_and(|known| known.enums.contains(id)) => Ok(()),
                    Lang::C if known.is_some() => refused(
                        "C only knows the enums that are declared in this `extern` block: `enum answer = \"int\" { case ok = \"SQLITE_OK\" }`".into(),
                    ),
                    _ => refused(format!(
                        "{name} has nothing that corresponds to an enum of Mosaic"
                    )),
                }
            }
            Ty::Func {
                is_async,
                params,
                ret,
            } => {
                // What such a function gives is looked at where it is declared.
                if lang == Lang::C && known.is_some() {
                    if at != At::Argument {
                        return refused("a function can only be given as an argument".into());
                    }
                    if *is_async {
                        return refused("nothing in C waits for an `async` function".into());
                    }
                    return params.iter().try_for_each(|param| {
                        self.crosses_inside(lang, *param, At::Called, known, seen)
                    });
                }
                if !has_more {
                    return refused(format!("{name} can't call functions of a Mosaic program"));
                }
                if at != At::Argument {
                    return refused(match lang {
                        Lang::Js if at != At::Property => {
                            "a function can only be an argument or a result, not a part of something"
                                .into()
                        }
                        _ => "a function can only be given as an argument".into(),
                    });
                }
                let (params, ret) = (params.clone(), *ret);
                params.into_iter().try_for_each(&mut inside)?;
                match ret {
                    TypeTable::VOID => Ok(()),
                    ret => inside(ret),
                }
            }
            Ty::Opaque(id) => {
                let decl = self.opaques[*id].0;
                match self.opaque_decls[decl].library {
                    Some(library) if self.externs[library].lang == Some(lang) => Ok(()),
                    Some(library) => {
                        let other = self.externs[library].lang.map_or("", Lang::name);
                        refused(format!("it is a handle of a library for {other}"))
                    }
                    None => refused(format!("{name} has nothing that corresponds to it")),
                }
            }
            Ty::Void | Ty::Never => refused("it has no values".into()),
            Ty::Map(..) => refused(format!("{name} has no map that is the same as this one")),
            Ty::Set(_) => refused(format!("{name} has no set that is the same as this one")),
            Ty::Tuple(_) => refused(format!(
                "{name} has no tuples; a struct in this block gives the parts names"
            )),
            Ty::View | Ty::ScenePart => refused("views only exist in the program itself".into()),
            _ => refused(format!("{name} has nothing that corresponds to it")),
        }
    }
}
