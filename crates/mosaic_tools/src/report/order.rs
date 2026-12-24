//! Which problems to look at first.

use std::cmp::Reverse;

use mosaic_base::{Diagnostic, FileId, Severity, SourceMap};

/// Sorts problems by how basic they are, then by place.
pub fn sort(problems: &mut [&Diagnostic], sources: &SourceMap, first: Option<FileId>) {
    problems.sort_by_cached_key(|d| {
        let is_first = Some(d.span.file) == first;
        let path = &sources.file(d.span.file).path;
        (
            d.severity,
            Reverse(is_first),
            depth(d.code),
            path.clone(),
            d.span.start,
        )
    });
}

/// What has to be right before a problem of this kind means anything. Files that can't be read come first, then how they
/// are written, then what names stand for, and then everything else.
fn depth(code: &str) -> u8 {
    let area = code.split('.').next().unwrap_or(code);
    match (area, code) {
        ("package" | "module", _) | (_, "syntax.encoding" | "syntax.file_size") => 0,
        ("syntax", _) => 1,
        ("import", _) => 2,
        ("name", _) | (_, "type.unknown" | "naming.case") => 3,
        _ => 4,
    }
}

/// So that errors come before warnings.
const _: () = assert!((Severity::Error as u8) < (Severity::Warning as u8));
