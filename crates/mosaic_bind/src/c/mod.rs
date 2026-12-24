//! C: from a header to a library.
//!
//! 1. [`compiler`] runs the preprocessor of the C compiler, which knows macros, folders and platforms.
//! 2. [`lexer`] and [`parse`] read what comes out into a [`tree`]. [`value`] computes constants.
//! 3. [`decide`] makes the [`Library`] that somebody would write who knows Mosaic. [`comments`] finds the documentation.

mod comments;
mod compiler;
mod decide;
mod lexer;
mod parse;
mod tree;
mod value;

use std::fmt::Write as _;

use crate::model::Library;
use crate::options::COptions;
use crate::problem::Problem;
use lexer::Tokens;
use value::{Value, compute};

/// The name in front of each constant in [`constants`].
const MARK: &str = "mosaic_constant_";

/// Reads a header. Also gives what somebody should know who asked for it.
pub(crate) fn library(
    header: &str,
    options: &COptions,
) -> Result<(Library, Vec<Problem>), Problem> {
    let include = if header.starts_with("./") {
        format!("#include \"{header}\"\n")
    } else {
        format!("#include <{header}>\n")
    };
    let (compiler, text) = compiler::include(header, &include, options)?;
    let read = Tokens::read(&text);
    let tree = parse::parse(&read);
    let own = decide::own_files(header, &tree.files);
    // What a macro stands for is known once the preprocessor has put in all others.
    let names: Vec<&str> = (tree.macros.iter())
        .filter(|it| own.contains(&it.at.file) && !it.is_function && !it.value.is_empty())
        .map(|it| it.name)
        .filter(|name| !name.starts_with('_') && options.wanted.wants(name))
        .collect();
    let mut code = include;
    for (i, name) in names.iter().enumerate() {
        _ = writeln!(code, "{MARK}{i} {name}");
    }
    let expanded = compiler
        .preprocess(&code, options)
        .map_err(|_| Problem::new(format!("the C compiler reads `{header}` only once")))?;
    let values = constants(&Tokens::read(&expanded), &tree);
    let macros = names.into_iter().zip(values).collect();
    let decided = decide::Decide::new(header, options, &tree, own, macros).library();
    Ok(decided)
}

/// The values of macros behind their marks, in order.
fn constants(read: &Tokens<'_>, tree: &tree::Header<'_>) -> Vec<Option<Value>> {
    let is_mark = |t: &lexer::Token<'_>| t.text.starts_with(MARK);
    let Some(first) = read.tokens.iter().position(is_mark) else {
        return Vec::new();
    };
    let mut rest = &read.tokens[first + 1..];
    let mut out = Vec::new();
    loop {
        let end = rest.iter().position(is_mark);
        let tokens = &rest[..end.unwrap_or(rest.len())];
        out.push(compute(tokens, &|name| tree.values.get(name).copied()));
        match end {
            Some(end) => rest = &rest[end + 1..],
            None => return out,
        }
    }
}
