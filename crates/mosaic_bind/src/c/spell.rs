//! Writes types as C does, inside out: `int (*)(void *, int)`.

use super::tree::{Header, Kind, Sig, Ty};

/// A declaration of `name`, or only the type if that is empty.
pub(super) fn spell(header: &Header<'_>, ty: &Ty<'_>, name: &str) -> String {
    let mut out = name.to_owned();
    let mut ty = ty;
    loop {
        let qualifiers = qualifiers(ty);
        match &ty.kind {
            Kind::Pointer(of) => {
                let space = if qualifiers.is_empty() || out.is_empty() {
                    ""
                } else {
                    " "
                };
                out = format!("*{}{space}{out}", qualifiers.trim_end());
                if matches!(of.kind, Kind::Array(..) | Kind::Func(_)) {
                    out = format!("({out})");
                }
                ty = of;
            }
            Kind::Array(of, len) => {
                let len = len.map_or(String::new(), |len| len.to_string());
                out = format!("{out}[{len}]");
                ty = of;
            }
            Kind::Func(sig) => {
                out = format!("{out}({})", params(header, sig));
                ty = &sig.result;
            }
            _ => {
                let space = if out.is_empty() { "" } else { " " };
                return format!("{qualifiers}{}{space}{out}", word(header, &ty.kind));
            }
        }
    }
}

fn qualifiers(ty: &Ty<'_>) -> &'static str {
    match (ty.is_const, ty.is_volatile) {
        (false, false) => "",
        (true, false) => "const ",
        (false, true) => "volatile ",
        (true, true) => "const volatile ",
    }
}

fn params(header: &Header<'_>, sig: &Sig<'_>) -> String {
    let mut all: Vec<String> = (sig.params.iter())
        .map(|param| spell(header, &param.ty, ""))
        .collect();
    if sig.is_variadic {
        all.push("...".into());
    }
    if all.is_empty() && !sig.is_unsaid {
        all.push("void".into());
    }
    all.join(", ")
}

/// A type that is only words. One without a name is spelled by the name that a `typedef` gives it, or not at all.
fn word(header: &Header<'_>, kind: &Kind<'_>) -> String {
    let sign = |is_signed: bool| if is_signed { "" } else { "unsigned " };
    let tagged = |tag: &str, word: &str| {
        if !tag.is_empty() {
            return format!("{word} {tag}");
        }
        let named = header.typedefs.iter().find(|(_, (ty, _))| ty.kind == *kind);
        named.map_or("?".into(), |(name, _)| (*name).to_owned())
    };
    match kind {
        Kind::Void => "void".into(),
        Kind::Bool => "_Bool".into(),
        Kind::Char => "char".into(),
        Kind::Int { bits: 8, is_signed } => {
            format!("{}char", if *is_signed { "signed " } else { "unsigned " })
        }
        Kind::Int { bits, is_signed } => {
            let name = match bits {
                16 => "short",
                32 => "int",
                64 => "long long",
                _ => "__int128",
            };
            format!("{}{name}", sign(*is_signed))
        }
        Kind::Long { is_signed, .. } => format!("{}long", sign(*is_signed)),
        Kind::Float { bits: 32 } => "float".into(),
        Kind::Float { .. } => "double".into(),
        Kind::Record(id) => {
            let record = &header.records[*id];
            tagged(record.tag, if record.is_union { "union" } else { "struct" })
        }
        Kind::Enum(id) => tagged(header.enums[*id].tag, "enum"),
        Kind::Named(name) | Kind::Other(name) => (*name).to_owned(),
        Kind::Pointer(_) | Kind::Array(..) | Kind::Func(_) => {
            unreachable!("`spell` takes these apart")
        }
    }
}
