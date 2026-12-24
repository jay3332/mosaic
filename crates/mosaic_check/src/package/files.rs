//! The modules of a package.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use mosaic_base::{Diagnostic, FileId, Span};
use mosaic_syntax::token::TokenKind;

use super::manifest::snake_case;

/// A module of a package.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct ModuleFile {
    /// Below the source root, with `/`: `cards/track_row.mos`.
    pub path: String,
    pub place: PathBuf,
}

/// Every `.mos` file below a source root, sorted by path.
///
/// Hidden files and folders are left out, and folders with a `mosaic.toml`, which are other packages.
pub(super) fn find(root: &Path) -> io::Result<Vec<ModuleFile>> {
    let mut files = Vec::new();
    collect(root, "", &mut files)?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn collect(folder: &Path, prefix: &str, files: &mut Vec<ModuleFile>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        // A name that isn't Unicode can't be written in an import, but its file is there all the same.
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let place = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            if !place.join("mosaic.toml").exists() {
                collect(&place, &format!("{prefix}{name}/"), files)?;
            }
        // Links to files count, but links to folders could lead in a circle.
        } else if name.ends_with(".mos") && (kind.is_file() || place.is_file()) {
            files.push(ModuleFile {
                path: format!("{prefix}{name}"),
                place,
            });
        }
    }
    Ok(())
}

/// Whether a word can be a part of the path of a module: a name that starts with a lower-case letter.
pub(super) fn is_module_name(word: &str) -> bool {
    if !word.starts_with(|c: char| c.is_ascii_lowercase()) {
        return false;
    }
    let lexed = mosaic_syntax::lex(FileId(0), word);
    let mut tokens = lexed
        .tokens
        .iter()
        .filter(|token| token.kind != TokenKind::Eof);
    let is_name = tokens
        .next()
        .is_some_and(|token| token.kind.is_name() && token.span.len() as usize == word.len());
    is_name && tokens.next().is_none()
}

/// Reports files whose paths aren't those of modules.
pub(super) fn check_names(files: &[(String, FileId)]) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    let mut spellings: HashMap<String, (&str, FileId)> = HashMap::new();
    // A folder with a wrong name is reported once.
    let mut folders: Vec<&str> = Vec::new();
    for (path, file) in files {
        let start = Span::new(*file, 0, 0);
        let mut at = 0;
        for part in path.split('/') {
            let end = at + part.len();
            let is_file = end == path.len();
            let name = if is_file {
                part.trim_end_matches(".mos")
            } else {
                part
            };
            let whole = &path[..end];
            at = end + 1;
            if is_module_name(name) || !is_file && folders.contains(&whole) {
                continue;
            }
            if !is_file {
                folders.push(whole);
            }
            errors.push(wrong_name(start, name, is_file));
            break;
        }
        match spellings.get(&path.to_lowercase()) {
            Some((other, first)) if other != path => {
                let message = format!("`{path}` and `{other}` differ only in upper and lower case");
                let error = Diagnostic::error("module.name", start, message)
                    .label(Span::new(*first, 0, 0), "the other file")
                    .note("On some systems these are the same file.");
                errors.push(error);
            }
            _ => {
                spellings.insert(path.to_lowercase(), (path, *file));
            }
        }
    }
    errors
}

fn wrong_name(at: Span, name: &str, is_file: bool) -> Diagnostic {
    let (what, ending) = if is_file {
        ("module", ".mos")
    } else {
        ("folder of modules", "")
    };
    let is_word = name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    let message = if is_word {
        format!("`{name}` is a word of the language, so no {what} can have this name")
    } else {
        format!("`{name}` can't be the name of a {what}")
    };
    let mut error = Diagnostic::error("module.name", at, message);
    let mut better = snake_case(name);
    if is_word {
        better.push('s');
    }
    if !is_word {
        error = error.note(
            "Imports use the names of files and folders, which start with a lower-case letter.",
        );
    }
    if is_module_name(&better) {
        error = error.note(format!(
            "Rename `{name}{ending}`, for example to `{better}{ending}`."
        ));
    }
    error
}
