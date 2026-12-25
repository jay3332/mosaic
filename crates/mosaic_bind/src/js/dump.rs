//! Declarations as text, for the comparison with TypeScript: `tests/typescript.mjs` writes the same.

use std::fmt::Write as _;

use super::tree::{
    Body, Change, Decl, DeclKind, File, Generic, Key, Link, Member, MemberKind, Object, Path, Sig,
    Ty, Value,
};

/// Everything in a file, one declaration on each line.
pub(super) fn file(file: &File<'_>) -> String {
    let mut out = String::new();
    body(&mut out, &file.body, 0);
    for line in &file.unread {
        _ = writeln!(out, "unread {line}");
    }
    out
}

fn body(out: &mut String, it: &Body<'_>, indent: usize) {
    let mut line = |text: String| _ = writeln!(out, "{:indent$}{text}", "");
    for link in &it.links {
        line(match link {
            Link::Import { name, from, file } => format!("import {name} = {from} of {file}"),
            Link::Export {
                name,
                from,
                file,
                is_type,
            } => {
                let file = file.iter().map(|file| format!(" of {file}"));
                let what = if *is_type { "type " } else { "" };
                format!("export {what}{name} = {from}{}", file.collect::<String>())
            }
            Link::All { file, is_type } => {
                format!("export {}* of {file}", if *is_type { "type " } else { "" })
            }
            Link::Equals(it) => format!("export = {}", path(it)),
            Link::Default(it) => format!("export default {}", path(it)),
            Link::Run(file) => format!("import {file}"),
        });
    }
    for decl in &it.decls {
        self::decl(out, decl, indent);
    }
}

fn decl(out: &mut String, it: &Decl<'_>, indent: usize) {
    let export = if it.is_default {
        "export default "
    } else if it.is_exported {
        "export "
    } else {
        ""
    };
    let docs = if it.docs.is_empty() { "" } else { "/**/ " };
    let name = it.name;
    _ = write!(out, "{:indent$}{docs}{export}", "");
    let mut inner = None;
    let text = match &it.kind {
        DeclKind::Func(of) => format!("function {name}{}", sig(of)),
        DeclKind::Value(of) => format!("value {name}{}", typed(of.as_ref())),
        DeclKind::Alias(all, of) => format!("type {name}{} = {}", generics(all), ty(of)),
        DeclKind::Interface(of) => format!("interface {name}{}", object(of)),
        DeclKind::Class(of) => format!("class {name}{}", object(of)),
        DeclKind::Enum(cases, is_const) => {
            let cases = cases.iter().map(|case| {
                let value = match &case.value {
                    Value::Next => String::new(),
                    Value::Text(text) => format!(" = {}", quoted(text)),
                    Value::Number(text) => format!(" = {text}"),
                    Value::Other => " = ?".to_owned(),
                };
                format!("{}{value}", quoted(&case.name))
            });
            let cases = cases.collect::<Vec<_>>().join(", ");
            format!(
                "{}enum {name} {{{cases}}}",
                if *is_const { "const " } else { "" }
            )
        }
        DeclKind::Namespace(of) => {
            inner = Some(of);
            format!("namespace {name}")
        }
        DeclKind::Module(file, of) => {
            inner = Some(of);
            format!("module {file}")
        }
        DeclKind::Global(of) => {
            inner = Some(of);
            "global".to_owned()
        }
        DeclKind::Import(of) => format!("import {name} = {}", path(of)),
    };
    _ = writeln!(out, "{text}");
    if let Some(inner) = inner {
        body(out, inner, indent + 1);
    }
}

fn path(it: &Path<'_>) -> String {
    let mut out = it.first.to_owned();
    for part in &it.rest {
        out = out + "." + part;
    }
    out
}

fn typed(it: Option<&Ty<'_>>) -> String {
    it.map_or_else(String::new, |it| format!(": {}", ty(it)))
}

fn list(all: &[Ty<'_>], between: &str) -> String {
    all.iter().map(ty).collect::<Vec<_>>().join(between)
}

fn args(all: &[Ty<'_>]) -> String {
    if all.is_empty() {
        String::new()
    } else {
        format!("<{}>", list(all, ", "))
    }
}

fn generics(all: &[Generic<'_>]) -> String {
    let shown = all.iter().map(|it| {
        let limit = it.limit.iter().map(|it| format!(" extends {}", ty(it)));
        let default = it.default.iter().map(|it| format!(" = {}", ty(it)));
        it.name.to_owned() + &limit.chain(default).collect::<String>()
    });
    if all.is_empty() {
        String::new()
    } else {
        format!("<{}>", shown.collect::<Vec<_>>().join(", "))
    }
}

fn sig(it: &Sig<'_>) -> String {
    let params = it.params.iter().map(|param| {
        let rest = if param.is_rest { "..." } else { "" };
        let optional = if param.is_optional { "?" } else { "" };
        format!("{rest}{}{optional}{}", param.name, typed(param.ty.as_ref()))
    });
    let params = params.collect::<Vec<_>>().join(", ");
    format!(
        "{}({params}){}",
        generics(&it.generics),
        typed(it.result.as_ref())
    )
}

fn object(it: &Object<'_>) -> String {
    let mut extends = String::new();
    for (word, all) in [("extends", &it.extends), ("implements", &it.implements)] {
        if !all.is_empty() {
            _ = write!(extends, " {word} {}", list(all, ", "));
        }
    }
    let what = if it.is_abstract { " abstract" } else { "" };
    format!(
        "{}{extends}{what} {}",
        generics(&it.generics),
        members(&it.members)
    )
}

fn members(all: &[Member<'_>]) -> String {
    let shown = all.iter().map(|it| {
        let mut out = String::new();
        for (is, word) in [
            (!it.docs.is_empty(), "/**/ "),
            (it.is_hidden, "private "),
            (it.is_static, "static "),
            (it.is_readonly, "readonly "),
        ] {
            out.push_str(if is { word } else { "" });
        }
        let mut name = match &it.key {
            Key::Name(name) => quoted(name),
            Key::Computed(of) => format!("[{}]", path(of)),
            Key::None => String::new(),
        };
        name.push_str(if it.is_optional { "?" } else { "" });
        out + &match &it.kind {
            MemberKind::Property(of) => name + &typed(of.as_ref()),
            MemberKind::Method(of) => name + &sig(of),
            MemberKind::Get(of) => format!("get {name}{}", typed(of.as_ref())),
            MemberKind::Set(of) => format!("set {name}{}", typed(of.as_ref())),
            MemberKind::New(of) => format!("new{}", sig(of)),
            MemberKind::Call(of) => format!("call{}", sig(of)),
            MemberKind::Index(from, to) => format!("[{}]: {}", ty(from), ty(to)),
        }
    });
    format!("{{{}}}", shown.collect::<Vec<_>>().join("; "))
}

/// A type.
pub(super) fn ty(it: &Ty<'_>) -> String {
    match it {
        Ty::Name(of, all) => path(of) + &args(all),
        Ty::Text(text) => quoted(text),
        Ty::Number(text) => text.clone().into_owned(),
        Ty::Template(_, all) => format!("template({})", list(all, ", ")),
        Ty::Array(of) => format!("[{}]", ty(of)),
        Ty::Tuple(parts) => {
            let parts = parts.iter().map(|part| {
                let rest = if part.is_rest { "..." } else { "" };
                let optional = if part.is_optional { "?" } else { "" };
                format!("{rest}{}{optional}: {}", part.name, ty(&part.ty))
            });
            format!("tuple({})", parts.collect::<Vec<_>>().join(", "))
        }
        Ty::Union(all) => format!("({})", list(all, " | ")),
        Ty::Intersection(all) => format!("({})", list(all, " & ")),
        Ty::Object(all) => members(all),
        Ty::Mapped(it) => {
            let change = |it: Change, word: &str| match it {
                Change::Keep => String::new(),
                Change::Add => format!("+{word}"),
                Change::Remove => format!("-{word}"),
            };
            let name = it.name.iter().map(|it| format!(" as {}", ty(it)));
            format!(
                "{{{}[{} in {}{}]{}{}}}",
                change(it.readonly, "readonly"),
                it.key,
                ty(&it.from),
                name.collect::<String>(),
                change(it.optional, "?"),
                typed(it.to.as_ref())
            )
        }
        Ty::Func(of) => format!("func{}", sig(of)),
        Ty::New(of) => format!("new{}", sig(of)),
        Ty::Keyof(of) => format!("keyof({})", ty(of)),
        Ty::Readonly(of) => format!("readonly({})", ty(of)),
        Ty::Unique => "unique(symbol)".into(),
        Ty::Infer(name, limit) => {
            let limit = limit.iter().map(|it| format!(" extends {}", ty(it)));
            format!("infer {name}{}", limit.collect::<String>())
        }
        Ty::Index(of, at) => format!("{}[{}]", ty(of), ty(at)),
        Ty::Conditional(all) => {
            let [a, b, c, d] = &**all;
            format!("({} extends {} ? {} : {})", ty(a), ty(b), ty(c), ty(d))
        }
        Ty::Typeof(of, all) => format!("typeof {}{}", path(of), args(all)),
        Ty::Import(file, of, all, is_typeof) => {
            let word = if *is_typeof { "typeof " } else { "" };
            format!("{word}import({file}).{}{}", path(of), args(all))
        }
        Ty::Is(name, of, asserts) => {
            let word = if *asserts { "asserts " } else { "" };
            let of = of.iter().map(|it| format!(" is {}", ty(it)));
            format!("{word}{name}{}", of.collect::<String>())
        }
    }
}

/// Only ASCII, so that both languages do the same.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            ' '..='~' if !matches!(c, '"' | '\\') => out.push(c),
            c => _ = write!(out, "\\{:x};", u32::from(c)),
        }
    }
    out.push('"');
    out
}
