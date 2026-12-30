//! Writes whole scripts, and their source maps.

use std::collections::HashMap;

use mosaic_base::{FileId, SourceMap, Span, obj};

use super::Script;
use super::names::Names;
use super::print::{Mapping, Printer};
use super::tree::{Expr, FuncKind};

/// How a script is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Style {
    /// For people: with spaces, and names as in the source.
    pub is_readable: bool,
    /// Gives our properties short names too. Everything that sees the same objects has to be in the same script then.
    pub shortens_properties: bool,
    /// Collects what a source map needs.
    pub maps: bool,
}

/// A script as text.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// The script.
    pub code: String,
    /// Where its parts come from.
    pub mappings: Vec<Mapping>,
}

/// Stands before what comes from the runtime, in a script for people.
pub const RUNTIME: &str = "// The runtime";
/// Stands before the program itself.
pub const PROGRAM: &str = "// The program";

/// Writes a script.
pub fn write(script: &Script, style: Style) -> Text {
    write_with(script, style, &names_of(script, style))
}

/// Writes a script and that for its workers, if it has one. They give the same names to properties, because they send values to each other.
pub fn write_both(script: &Script, style: Style) -> (Text, Option<Text>) {
    let names = names_of(script, style);
    let text = write_with(script, style, &names);
    let worker = script.worker.as_ref().map(|worker| {
        let own = match style.shortens_properties && !style.is_readable {
            true => names.short_beside(worker),
            false => names_of(worker, style),
        };
        let mut text = write_with(
            worker,
            Style {
                maps: false,
                ..style
            },
            &own,
        );
        // Modules have this by themselves, and this isn't one: not all browsers have workers that are.
        text.code = format!("'use strict';{{{}}}\n", text.code.trim_end());
        text
    });
    (text, worker)
}

fn names_of(script: &Script, style: Style) -> Names {
    if style.is_readable {
        Names::readable(script)
    } else {
        Names::short(script, style.shortens_properties)
    }
}

fn write_with(script: &Script, style: Style, names: &Names) -> Text {
    let mut p = Printer::new(names, style.is_readable, style.maps);
    for (var, from) in &script.imports {
        p.raw("import");
        p.raw(if style.is_readable { " * as " } else { "*as " });
        p.var(*var);
        p.raw(if style.is_readable { " from " } else { " from" });
        p.expr(&Expr::Str(*from), 0);
        p.raw(";");
        p.new_line();
    }
    let is_function = |value: &Expr| matches!(value, Expr::Func(f) if f.kind != FuncKind::Arrow);
    if style.is_readable {
        let mut before = false;
        for (i, item) in script.items.iter().enumerate() {
            if script.of_runtime > 0 && (i == 0 || i == script.of_runtime) {
                p.new_line();
                p.raw(if i == 0 { RUNTIME } else { PROGRAM });
                p.new_line();
                before = false;
            }
            // Constants of one line stand together.
            let is_long = matches!(&item.value, Expr::Func(f) if f.body.len() > 1);
            if before || is_long && !p.is_empty() {
                p.new_line();
            }
            before = is_long;
            p.item(item.var, &item.value, item.at);
            p.new_line();
        }
    } else {
        // Functions of this kind can be used before they are made.
        for item in script.items.iter().filter(|item| is_function(&item.value)) {
            p.item(item.var, &item.value, item.at);
        }
        let mut first = true;
        for item in script.items.iter().filter(|item| !is_function(&item.value)) {
            p.joined_item(item.var, &item.value, item.at, first);
            first = false;
        }
        if !first {
            p.raw(";");
        }
    }
    p.stmts(&script.start);
    if !script.exports.is_empty() {
        if !script.start.is_empty() && !style.is_readable {
            p.raw(";");
        }
        p.new_line();
        p.raw("export");
        p.raw(if style.is_readable { " { " } else { "{" });
        for (i, (var, name)) in script.exports.iter().enumerate() {
            if i > 0 {
                p.raw(if style.is_readable { ", " } else { "," });
            }
            p.var(*var);
            if names.var(*var) != name.as_str() {
                p.raw(" as ");
                p.raw(name.as_str());
            }
        }
        p.raw(if style.is_readable { " };" } else { "}" });
    }
    p.new_line();
    let (code, mappings) = p.finish();
    Text { code, mappings }
}

/// A source map in the usual form, version 3. `file` is the name of the script.
pub fn source_map(text: &Text, file: &str, sources: &SourceMap) -> String {
    let mut files: Vec<FileId> = Vec::new();
    let mut place_of: HashMap<FileId, usize> = HashMap::new();
    let mut mappings = String::new();
    let mut line = 0;
    let mut before = [0_i64; 4];
    let mut is_first = true;
    for mapping in &text.mappings {
        while line < mapping.line {
            mappings.push(';');
            line += 1;
            before[0] = 0;
            is_first = true;
        }
        if !is_first {
            mappings.push(',');
        }
        is_first = false;
        number(&mut mappings, i64::from(mapping.column) - before[0]);
        before[0] = mapping.column.into();
        let Some(Span { file, start, .. }) = mapping.from else {
            continue;
        };
        let at = *place_of.entry(file).or_insert_with(|| {
            files.push(file);
            files.len() - 1
        });
        let source = sources.file(file);
        let place = source.line_index(start);
        let column = source.text[source.line_start(place) as usize..start as usize]
            .chars()
            .map(char::len_utf16)
            .sum::<usize>();
        let now = [at as i64, place as i64, column as i64];
        for (now, before) in now.into_iter().zip(&mut before[1..]) {
            number(&mut mappings, now - *before);
            *before = now;
        }
    }
    let paths: Vec<&str> = (files.iter().map(|id| &*sources.file(*id).path)).collect();
    let texts: Vec<&str> = (files.iter().map(|id| &*sources.file(*id).text)).collect();
    obj! {
        "version" => 3,
        "file" => file,
        "sources" => paths,
        "sourcesContent" => texts,
        "names" => Vec::<&str>::new(),
        "mappings" => mappings,
    }
    .to_string()
}

/// A number in the form of source maps: 5 bits in each letter, the lowest first, and the sign in front of them.
fn number(out: &mut String, value: i64) {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut left = value.unsigned_abs() << 1 | u64::from(value < 0);
    loop {
        let more = left > 31;
        out.push(LETTERS[(left & 31) as usize + if more { 32 } else { 0 }] as char);
        left >>= 5;
        if !more {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_source_maps() {
        let text = |value| {
            let mut out = String::new();
            number(&mut out, value);
            out
        };
        assert_eq!(text(0), "A");
        assert_eq!(text(1), "C");
        assert_eq!(text(-1), "D");
        assert_eq!(text(16), "gB");
        assert_eq!(text(-511), "/f");
    }
}
