//! The values of `Base`. The checker doesn't compile themes yet, so this makes functions of the tokens in `std/ui/theme.mos`, and of
//! those of `Plain` in `std/core/style.mos`, and calls them. It does nothing for programs that have themes.

use std::cell::RefCell;
use std::path::Path;

use mosaic_check::{Project, imports_for};
use mosaic_interp::data::Data;
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime};
use mosaic_ir::Program;

type Tokens = Vec<(String, Data)>;

/// The values of all tokens of `Base`, light or dark, for [`mosaic_interp::tools::Setup::tokens`].
pub fn tokens(program: &Program, dark: bool) -> Tokens {
    thread_local! { static KNOWN: RefCell<[Option<Tokens>; 2]> = const { RefCell::new([None, None]) } }
    if !program.themes.is_empty() {
        return Vec::new();
    }
    KNOWN.with(|known| {
        known.borrow_mut()[usize::from(dark)]
            .get_or_insert_with(|| compute(dark))
            .clone()
    })
}

/// A token, and what follows its name in the source.
struct Token {
    group: String,
    name: String,
    /// `: Color = …`, maybe on several lines.
    rest: String,
}

fn compute(dark: bool) -> Tokens {
    let std = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std");
    let theme = |file: &str, head: &str| {
        let source = std::fs::read_to_string(std.join(file)).unwrap();
        let from = source.find(head).expect("a theme of the library");
        let body = source[from..].lines().skip(1);
        let body = body.take_while(|line| *line != "}").map(str::to_owned);
        body.collect::<Vec<String>>()
    };
    let plain = theme("core/style.mos", "export theme Plain {");
    let base = theme("ui/theme.mos", "export theme Base: Plain {");
    let (mut tokens, mut functions) = (Vec::<Token>::new(), String::new());
    let mut group = String::new();
    // The token that the next lines go on with.
    let mut last = 0;
    for line in plain.iter().chain(&base) {
        let depth = line.len() - line.trim_start().len();
        let text = line.trim();
        if text.starts_with("//") {
            continue;
        }
        if !functions.is_empty() || text.starts_with("func ") {
            functions += &format!("{line}\n");
        } else if let (2, Some(name)) = (depth, text.strip_suffix(" {")) {
            group = name.to_owned();
        } else if depth == 4 && text.starts_with(char::is_alphabetic) {
            let end = text.find([':', ' ']).expect("a token has a value");
            let (name, rest) = text.split_at(end);
            if let Some(rest) = rest.strip_prefix(": ") {
                last = tokens.len();
                tokens.push(Token {
                    group: group.clone(),
                    name: name.to_owned(),
                    rest: rest.to_owned(),
                });
            } else {
                // `Base` gives a token of `Plain` another value.
                let mut known = tokens.iter();
                let known = known.position(|token| token.group == group && token.name == name);
                last = known.expect("a token of `Plain`");
                let token = &mut tokens[last];
                let (ty, _) = token.rest.split_once('=').expect("a token has a value");
                token.rest = format!("{ty}{}", rest.trim_start());
            }
        } else if depth >= 4 {
            tokens[last].rest += &format!("\n{line}");
        }
    }
    let mut code = functions;
    for Token { group, name, rest } in &tokens {
        let (ty, value) = rest.split_once('=').expect("a token has a value");
        let value = match (group.as_str(), name.as_str()) {
            ("look", "dark") => dark.to_string(),
            _ => value.to_owned(),
        };
        code += &format!("func {group}_{name}() -> {ty} = {value}\n");
    }
    for Token { group, name, .. } in &tokens {
        code = call_instead(
            &code,
            &format!("{group}.{name}"),
            &format!("{group}_{name}()"),
        );
    }

    code += &imports_for(&code);
    let project = Project::single("tokens.mos", code);
    let program = super::compile(&project);
    let platform = Box::new(Memory::default());
    let mut runtime = Runtime::new(program.clone(), platform, Options::default());
    let value = |Token { group, name, .. }: &Token| {
        let wanted = format!("{group}_{name}");
        let mut funcs = program.funcs.iter_enumerated();
        let func = funcs.find(|(_, func)| {
            func.span.file == project.find("tokens.mos").unwrap()
                && func.name.as_str().rsplit('.').next() == Some(&wanted)
        });
        let (id, func) = func.expect("it is in the source");
        let value = runtime.call(id, &mut []).expect("a token has a value");
        let value = Data::of(&program, func.ret, &value).expect("tokens are data");
        (format!("{group}.{name}"), value)
    };
    tokens.iter().map(value).collect()
}

/// Replaces a name wherever it is a whole word.
fn call_instead(code: &str, name: &str, call: &str) -> String {
    let mut out = String::new();
    let mut rest = code;
    while let Some(at) = rest.find(name) {
        let after = &rest[at + name.len()..];
        let goes_on = after.starts_with(|c: char| c.is_alphanumeric() || c == '_');
        out += &rest[..at];
        out += if goes_on { name } else { call };
        rest = after;
    }
    out + rest
}
