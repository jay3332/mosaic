//! Lets the C compiler judge declarations: it gets a call of each function with the types that chapter 18 gives them, in
//! the same way as in the code that `mosaic_c` writes. A program in C can use these calls as one in Mosaic would.

use super::left_out;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use mosaic_bind::model::{Const, Func, ItemKind, Library, Origin, Param, Pass, Struct, Type};

/// As in `mosaic_c`: a signature that doesn't agree is an error, except for `const` and the sign of `char`.
const HEAD: &str = "#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#if defined(__clang__)
#pragma clang diagnostic error \"-Wconversion\"
#pragma clang diagnostic error \"-Wincompatible-pointer-types\"
#pragma clang diagnostic error \"-Wint-conversion\"
#pragma clang diagnostic error \"-Wimplicit-function-declaration\"
#pragma clang diagnostic ignored \"-Wincompatible-pointer-types-discards-qualifiers\"
#pragma clang diagnostic ignored \"-Wpointer-sign\"
#elif defined(__GNUC__)
#pragma GCC diagnostic error \"-Wconversion\"
#pragma GCC diagnostic error \"-Wincompatible-pointer-types\"
#pragma GCC diagnostic error \"-Wint-conversion\"
#pragma GCC diagnostic error \"-Wimplicit-function-declaration\"
#pragma GCC diagnostic ignored \"-Wdiscarded-qualifiers\"
#pragma GCC diagnostic ignored \"-Wpointer-sign\"
#endif
";

/// The C compilers that are there, of the ones that the pragmas are for.
pub fn compilers() -> Vec<&'static str> {
    let is_there = |name: &&str| {
        Command::new(name)
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    };
    ["gcc", "clang"].into_iter().filter(is_there).collect()
}

/// Says what is wrong with the declarations of a header, for one of the [`compilers`]. `more` are arguments for it.
pub fn problems(
    library: &Library,
    compiler: &str,
    folder: &Path,
    more: &[String],
) -> Option<String> {
    let mut child = Command::new(compiler)
        .args([
            "-std=gnu11",
            "-fsyntax-only",
            "-Wno-deprecated-declarations",
        ])
        .args(more)
        .args(["-x", "c", "-"])
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let text = code(library);
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    (!output.status.success()).then_some(said)
}

/// Compiles a program that uses the library, and runs it with one argument: a file that it can write. Gives what it prints, or
/// `None` if the library can't be linked. The program has a function for each declaration: `m_name` calls a function,
/// `c_NAME` gives a constant, and `close_Name` closes a handle, each with the types that the compiler of Mosaic uses. Only
/// what the program uses has to be in the library: headers declare more than some are built with.
pub fn run(
    library: &Library,
    program: &str,
    compiler: &str,
    headers: &Path,
    name: &str,
) -> Option<String> {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{compiler}"));
    _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let source = folder.join("main.c");
    std::fs::write(
        &source,
        format!("{}\n#line 1 \"{name}.c\"\n{program}", code(library)),
    )
    .unwrap();
    let Origin::C { link, .. } = &library.origin else {
        panic!("not for C")
    };
    let binary = folder.join("main");
    let build = |sanitize: &[&str]| {
        Command::new(compiler)
            .args(["-std=gnu11", "-g", "-Wno-deprecated-declarations"])
            .args(sanitize)
            .arg("-iquote")
            .arg(headers)
            .arg(&source)
            .arg("-o")
            .arg(&binary)
            .args(link.iter().map(|it| format!("-l{it}")))
            .output()
            .unwrap()
    };
    // What the sanitizers need isn't there with each compiler.
    let sanitize = ["-fsanitize=address,undefined", "-fno-sanitize-recover=all"];
    if !build(&sanitize).status.success() {
        let output = build(&[]);
        let said = String::from_utf8_lossy(&output.stderr);
        if said.contains("cannot find -l") || said.contains("unable to find library") {
            left_out(format_args!("the library of {name} isn't there"));
            return None;
        }
        assert!(output.status.success(), "{name}: {compiler} says\n{said}");
        eprintln!("{name}: run without sanitizers by {compiler}");
    }
    let output = Command::new(&binary)
        .arg(folder.join("file"))
        .env("SDL_VIDEODRIVER", "dummy")
        .env("SDL_AUDIODRIVER", "dummy")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{name} with {compiler}: {}\n{printed}{said}",
        output.status
    );
    Some(printed)
}

fn code(library: &Library) -> String {
    let Origin::C { header, .. } = &library.origin else {
        panic!("not for C")
    };
    let include = if header.starts_with("./") {
        format!("\"{header}\"")
    } else {
        format!("<{header}>")
    };
    let mut out = format!("#include {include}\n{HEAD}");
    for item in library.items() {
        match &item.kind {
            ItemKind::Handle(it) => {
                let name = &it.name;
                // This finds mistakes in a type that nobody uses.
                _ = writeln!(
                    out,
                    "static inline void *h_{name}(void) {{ return (void *)({})0; }}",
                    it.foreign
                );
                let is_close = |func: &&Func| Some(&func.name) == it.close.as_ref();
                if let Some(close) = library
                    .items()
                    .filter_map(|item| match &item.kind {
                        ItemKind::Func(func) => Some(func),
                        _ => None,
                    })
                    .find(is_close)
                {
                    let close = close.foreign.as_ref().unwrap_or(&close.name);
                    _ = writeln!(
                        out,
                        "static inline void close_{name}(void *it) {{ (void){close}(({})it); }}",
                        it.foreign
                    );
                }
            }
            ItemKind::Struct(it) => fields(library, it, &mut out),
            ItemKind::Const(Const { name, ty }) => {
                let (ty, result) = match handle(library, ty) {
                    Some(_) => ("void *".to_owned(), format!("(void *){name}")),
                    None => (ours(library, ty), name.clone()),
                };
                _ = writeln!(
                    out,
                    "static inline {ty} c_{name}(void) {{ {ty} given = {result}; return given; }}"
                );
            }
            ItemKind::Enum(it) => {
                for case in &it.cases {
                    _ = writeln!(
                        out,
                        "static inline {0} e_{1}_{2}(void) {{ return {3}; }}",
                        it.foreign, it.name, case.name, case.foreign
                    );
                }
            }
            ItemKind::Func(it) => func(library, it, &mut out),
        }
    }
    out
}

/// Each field goes both ways.
fn fields(library: &Library, it: &Struct, out: &mut String) {
    for field in &it.fields {
        let (ty, field) = (ours(library, &field.ty), &field.name);
        _ = writeln!(
            out,
            "static inline void s_{0}_{field}({0} *it, {ty} *value) {{ it->{field} = *value; *value = it->{field}; }}",
            it.name
        );
    }
}

fn func(library: &Library, it: &Func, out: &mut String) {
    let c_name = it.foreign.as_ref().unwrap_or(&it.name);
    let (mut params, mut args) = (Vec::new(), Vec::new());
    let (mut before, mut after) = (String::new(), String::new());
    for (n, Param { ty, pass, .. }) in it.params.iter().enumerate() {
        let c_ty = ours(library, ty);
        match (ty, handle(library, ty)) {
            (_, Some(foreign)) if *pass == Pass::Out => {
                params.push(format!("void **a{n}"));
                args.push(format!("&a{n}_c"));
                _ = write!(before, " {foreign} a{n}_c = 0;");
                _ = write!(after, " *a{n} = (void *)a{n}_c;");
            }
            (_, Some(foreign)) => {
                params.push(format!("void *a{n}"));
                args.push(format!("({foreign})a{n}"));
            }
            _ if *pass == Pass::Out => {
                params.push(format!("{c_ty} *a{n}"));
                args.push(format!("a{n}"));
            }
            (Type::Bytes | Type::List(_), _) => {
                params.push(format!("const {c_ty} *a{n}, uint32_t n{n}"));
                args.push(format!("a{n}, n{n} & 0x7fffffff"));
            }
            _ => {
                params.push(format!("{c_ty} a{n}"));
                args.push(format!("a{n}"));
            }
        }
    }
    let params = if params.is_empty() {
        "void".to_owned()
    } else {
        params.join(", ")
    };
    let call = format!("{c_name}({})", args.join(", "));
    let (ty, call, result) = match (&it.result, handle(library, &it.result)) {
        (Type::Void, _) => ("void".to_owned(), call, String::new()),
        (_, Some(foreign)) => (
            "void *".to_owned(),
            format!("{foreign} given = {call}"),
            " return (void *)given;".to_owned(),
        ),
        (ty, None) => (
            ours(library, ty),
            format!("{} given = {call}", ours(library, ty)),
            " return given;".to_owned(),
        ),
    };
    _ = writeln!(
        out,
        "static inline {ty} m_{}({params}) {{{before} {call};{after}{result} }}",
        it.name
    );
}

/// The foreign name of a handle.
fn handle<'l>(library: &'l Library, ty: &Type) -> Option<&'l str> {
    let name = match ty {
        Type::Named(name) => name,
        Type::Optional(of) => return handle(library, of),
        _ => return None,
    };
    library.items().find_map(|item| match &item.kind {
        ItemKind::Handle(it) if it.name == *name => Some(it.foreign.as_str()),
        _ => None,
    })
}

/// The table of chapter 18.
fn ours(library: &Library, ty: &Type) -> String {
    match ty {
        Type::Bool => "bool".into(),
        Type::Int(int) => match int.name() {
            "int" => "int32_t".into(),
            name => format!("{name}_t"),
        },
        Type::Float => "double".into(),
        Type::Float32 => "float".into(),
        Type::Char => "uint32_t".into(),
        Type::String => "const char *".into(),
        Type::Bytes => "uint8_t".into(),
        Type::List(of) => ours(library, of),
        Type::Optional(of) => ours(library, of),
        Type::Named(name) => {
            let foreign = library.items().find_map(|item| match &item.kind {
                ItemKind::Enum(it) if it.name == *name => Some(it.foreign.as_str()),
                _ => None,
            });
            (foreign.or(handle(library, ty)).unwrap_or(name)).to_owned()
        }
        _ => panic!("{ty:?} can't cross the border to C"),
    }
}
