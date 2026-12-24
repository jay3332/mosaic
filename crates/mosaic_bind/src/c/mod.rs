//! C: from a header to a library.
//!
//! 1. [`compiler`] runs the preprocessor of the C compiler, which knows macros, folders and platforms.
//! 2. [`lexer`] and [`parse`] read what comes out into a [`tree`]. [`value`] computes constants.
//! 3. [`decide`] makes the [`Library`] that somebody would write who knows Mosaic. [`comments`] finds the documentation.

mod comments;
mod compiler;
mod decide;
mod family;
mod known;
mod lexer;
mod parse;
mod said;
mod spell;
#[cfg(test)]
mod tests;
mod tree;
mod value;
mod words;

use std::collections::HashSet;
use std::fmt::Write as _;

use crate::model::Library;
use crate::options::COptions;
use crate::problem::Problem;
use comments::Sources;
use lexer::Tokens;
use value::{Value, compute};

/// The name in front of each constant in [`constants`].
const MARK: &str = "mosaic_constant_";

/// Reads a header. Also gives what somebody should know who asked for it.
pub(crate) fn library(
    header: &str,
    options: &COptions,
) -> Result<(Library, Vec<Problem>), Problem> {
    let head = include(header);
    let (compiler, text) = compiler::include(header, &head, options)?;
    let read = Tokens::read(&text);
    let tree = parse::parse(&read);
    let mut sources = Sources::new(options.folder.clone());
    let own = family::own_files(&tree, &read.within, &mut sources);
    let is_all = options.wanted.only.is_empty();
    let is_ours = |name: &str| !is_all || !name.starts_with('_');
    // What a macro stands for is known once the preprocessor has put in all others.
    let placed = placed(&tree.macros);
    let macros: Vec<&lexer::Macro<'_>> = (tree.macros.iter())
        .filter(|it| own.contains(&it.at.file) && is_ours(it.name) && !it.value.is_empty())
        .collect();
    let plain = macros
        .iter()
        .filter(|it| !it.is_function && !placed.contains(it.name));
    let plain: Vec<_> = plain.map(|it| (it.name, it.at)).collect();
    let expanded =
        compiler.preprocess_macros(&with_marks(&head, plain.iter().map(|it| it.0)), options);
    let expanded = Tokens::read(&expanded);
    let mut values: Vec<_> = (plain.iter().zip(constants(&expanded, &tree, plain.len())))
        .filter_map(|((name, at), value)| Some((*name, *at, value?)))
        .collect();
    values.sort_by_key(|(_, at, _)| *at);
    let funcs: Vec<&tree::Func<'_>> = (tree.funcs.iter())
        .filter(|it| own.contains(&it.from.file) && is_ours(it.name))
        .collect();
    let known = known::all(&tree, &funcs, &mut sources);
    let names: HashSet<&str> = funcs.iter().map(|it| it.name).collect();
    // One in capital letters is for the preprocessor: `SQLITE_VERSION_CHECK(x)`.
    let callable = (macros.iter())
        .filter(|it| {
            it.is_function
                && !names.contains(it.name)
                && it.name.contains(|c: char| c.is_lowercase())
        })
        .map(|it| it.name)
        .collect();
    let input = decide::Input {
        header,
        options,
        tree: &tree,
        own: &own,
        known: &known,
        values,
        callable,
        sources,
    };
    Ok(decide::Decide::new(input).library())
}

/// The line that includes a header.
fn include(header: &str) -> String {
    if header.starts_with("./") {
        format!("#include \"{header}\"\n")
    } else {
        format!("#include <{header}>\n")
    }
}

/// A text in which the preprocessor puts in what macros stand for, each behind a mark.
fn with_marks<'a>(include: &str, names: impl Iterator<Item = &'a str>) -> String {
    let mut code = include.to_owned();
    for (i, name) in names.enumerate() {
        _ = writeln!(code, "{MARK}{i} {name}");
    }
    code
}

/// Macros whose value depends on where they stand, such as one for `__LINE__`.
fn placed<'a>(macros: &[lexer::Macro<'a>]) -> HashSet<&'a str> {
    const PLACED: &[&str] = &[
        "__LINE__",
        "__FILE__",
        "__DATE__",
        "__TIME__",
        "__TIMESTAMP__",
        "__COUNTER__",
    ];
    let mut out: HashSet<&str> = PLACED.iter().copied().collect();
    loop {
        let before = out.len();
        for it in macros {
            let mut words = it.value.split(|c: char| !c.is_alphanumeric() && c != '_');
            if !out.contains(it.name) && words.any(|word| out.contains(word)) {
                out.insert(it.name);
            }
        }
        if out.len() == before {
            return out;
        }
    }
}

/// The values of `count` macros behind their marks.
fn constants<'a>(
    read: &Tokens<'a>,
    tree: &tree::Header<'a>,
    count: usize,
) -> Vec<Option<Value<'a>>> {
    let mut out = vec![None; count];
    let mark = |t: &lexer::Token<'_>| t.text.strip_prefix(MARK)?.parse::<usize>().ok();
    let mut rest = read.tokens.as_slice();
    while let Some((at, number)) = rest
        .iter()
        .enumerate()
        .find_map(|(at, t)| Some((at, mark(t)?)))
    {
        rest = &rest[at + 1..];
        let end = rest
            .iter()
            .position(|t| mark(t).is_some())
            .unwrap_or(rest.len());
        if let Some(place) = out.get_mut(number) {
            *place = compute(&rest[..end], tree);
        }
        rest = &rest[end..];
    }
    out
}
