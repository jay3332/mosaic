//! Functions that a package gives. Those without a result, and those that somebody promises to be `pure`, are values like others. Calling
//! another function value with a result never counts as an effect in Mosaic, and nobody promises that these have none. So each kind of them
//! is a handle, with a function that calls it:
//!
//! ```mosaic-part
//! type FloatToString = "Function"
//! func interpolateRgb(a: string, b: string) -> FloatToString
//! func float_to_string_call(it: FloatToString, value: float) -> string = "(it, value) => it(value)"
//! ```

use crate::model::{Effect, Func, Handle, Item, ItemKind, Library, Param, Pass, Type};
use crate::names::{self, Names};

/// The function that a result is, also one that can be missing or that can fail.
fn given(result: &Type) -> Option<&Type> {
    match result {
        Type::Func(..) => Some(result),
        Type::Optional(of) | Type::Result(of) => given(of),
        _ => None,
    }
}

/// The function that a result is, if it has a result itself and nobody promises that it has no effects.
pub(crate) fn unsure<'a>(result: &'a Type, effect: &Effect) -> Option<&'a Type> {
    given(result).filter(|ty| {
        matches!(ty, Type::Func(_, gives) if **gives != Type::Void) && *effect != Effect::Pure
    })
}

/// The same result with something else in place of the function.
fn with(result: &Type, held: Type) -> Type {
    match result {
        Type::Optional(of) => Type::Optional(Box::new(with(of, held))),
        Type::Result(of) => Type::Result(Box::new(with(of, held))),
        _ => held,
    }
}

/// Changes all functions whose result is such a function.
pub(super) fn hold(library: &mut Library, names: &mut Names) {
    let gives = |item: &Item| match &item.kind {
        ItemKind::Func(it) => {
            unsure(&it.result, &it.effect).map(|ty| (ty.clone(), it.name.clone()))
        }
        _ => None,
    };
    // Each kind, the first function that gives it, and whether there are more.
    let mut kinds: Vec<(Type, String, bool)> = Vec::new();
    for (ty, first) in library.items().filter_map(gives) {
        match kinds.iter_mut().find(|it| it.0 == ty) {
            Some(known) => known.2 = true,
            None => kinds.push((ty, first, false)),
        }
    }
    let mut handles = Vec::new();
    for (ty, first, has_more) in kinds {
        let wish = (signature(&ty).filter(|_| has_more))
            .unwrap_or_else(|| format!("{}Function", names::upper_camel(&first)));
        let handle = names.ty(&wish);
        let call = names.function(&format!("{}_call", names::snake(&handle)));
        let mut call = Some(calls(&ty, &handle, call));
        for group in &mut library.groups {
            let mut at = 0;
            while at < group.items.len() {
                at += 1;
                let ItemKind::Func(func) = &mut group.items[at - 1].kind else {
                    continue;
                };
                if unsure(&func.result, &func.effect) == Some(&ty) {
                    func.result = with(&func.result, Type::Named(handle.clone()));
                    // Next to the first one that gives it.
                    if let Some(call) = call.take() {
                        group.items.insert(at, call.item());
                    }
                }
            }
        }
        let foreign = "Function".into();
        let close = None;
        handles.push(
            ItemKind::Handle(Handle {
                name: handle,
                foreign,
                close,
            })
            .item(),
        );
    }
    if let Some(types) = library.groups.first_mut() {
        types.items.extend(handles);
    }
}

/// `func float_to_string_call(it: FloatToString, value: float) -> string = "(it, value) => it(value)"`
fn calls(ty: &Type, handle: &str, name: String) -> ItemKind {
    let Type::Func(params, result) = ty else {
        unreachable!("the type of a function");
    };
    let letter = |i: usize| match params.len() {
        1 => "value".to_owned(),
        _ => format!("{}", char::from(b'a' + i as u8 % 26)),
    };
    let args: Vec<String> = (0..params.len()).map(letter).collect();
    let all = std::iter::once((String::from("it"), Type::Named(handle.into())))
        .chain(args.iter().cloned().zip(params.iter().cloned()));
    let all: Vec<Param> = all
        .map(|(name, ty)| Param {
            name,
            ty,
            pass: Pass::In,
        })
        .collect();
    let listed: Vec<&str> = all.iter().map(|it| it.name.as_str()).collect();
    let foreign = format!("({}) => it({})", listed.join(", "), args.join(", "));
    ItemKind::Func(Func {
        name,
        foreign: Some(foreign),
        params: all,
        result: (**result).clone(),
        effect: Effect::UNKNOWN,
    })
}

/// A type as a part of a name, if it is a simple one.
fn word(ty: &Type) -> Option<String> {
    match ty {
        Type::Bool => Some("Bool".into()),
        Type::Int(crate::model::Int::Int32) => Some("Int".into()),
        Type::Float => Some("Float".into()),
        Type::String => Some("String".into()),
        Type::Named(name) => Some(name.clone()),
        Type::List(of) => Some(format!("{}List", word(of)?)),
        Type::Tuple(parts) if parts.len() == 2 && parts[0] == parts[1] => {
            Some(format!("{}Pair", word(&parts[0])?))
        }
        _ => None,
    }
}

/// A name for what several functions give, if that is short: `FloatToString`.
fn signature(ty: &Type) -> Option<String> {
    let Type::Func(params, result) = ty else {
        return None;
    };
    let params: Vec<String> = params.iter().map(word).collect::<Option<_>>()?;
    let from = params.concat();
    match (params.len(), &**result) {
        (0, Type::Void) => Some("Action".into()),
        (0, result) => Some(format!("{}Source", word(result)?)),
        (1 | 2, Type::Void) => Some(format!("{from}Action")),
        (1 | 2, result) => Some(format!("{from}To{}", word(result)?)),
        _ => None,
    }
}
