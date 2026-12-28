//! Declarations for foreign libraries: C headers and packages from npm. [`mosaic_bind`] reads them and writes the text.

#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Component, Path, PathBuf, absolute};

use mosaic_base::json::Json;
use mosaic_base::{FileId, obj};
use mosaic_bind::{Args, Bound, Problem};
use mosaic_check::{Project, add_import};

use crate::answer::{Answer, Failure};
use crate::files::{describe, shown};
use crate::style::{Style, printable, prose};

/// How many things to look at are shown. All of them have a comment in the text.
const MOST: usize = 10;

/// The declarations for a library.
#[derive(Clone, Debug)]
pub struct Declared {
    /// The library, as it was named.
    pub library: String,
    /// What was found.
    pub bound: Bound,
    /// The file that has them now, if they were written into one.
    pub place: Option<PathBuf>,
}

/// Makes the declarations that `words` ask for, as [`Args`] reads them, and writes them into a file if they name one.
pub fn bind(words: impl IntoIterator<Item = String>) -> Result<Declared, Failure> {
    let mut args = Args::read(words).map_err(|problem| Failure {
        hints: problem.hints,
        ..Failure::usage(problem.message)
    })?;
    if let Some(place) = &args.output {
        if place.extension().is_none_or(|end| end != "mos") {
            let message = format!("`{}` isn't a file for Mosaic", shown(place));
            return Err(Failure::usage(message).hint("Its name has to end with `.mos`."));
        }
        // Not only after a minute with a large library.
        if place.is_dir() {
            return Err(Failure::usage(format!("`{}` is a folder", shown(place))));
        }
    }
    let library = args.library.clone();
    find_header(&mut args);
    find_script(&mut args);
    let mut bound = args.bind().map_err(failure)?;
    if Project::new().has_small_prelude() {
        bound.text = with_imports(bound.text);
    }
    if let Some(place) = &args.output {
        write(place, &bound.text)?;
    }
    Ok(Declared {
        library,
        bound,
        place: args.output,
    })
}

/// Declarations with the import that they need. Of all names of the library in them, only `Bytes` isn't known everywhere, and nothing foreign
/// gets this name.
fn with_imports(mut text: String) -> String {
    let file = FileId::default();
    let parsed = mosaic_syntax::parse(file, &text);
    let mut names = parsed.tokens.iter().map(|token| token.span);
    if names.any(|name| &text[name.start as usize..name.end as usize] == "Bytes") {
        let edit = add_import(&text, &parsed, file, "std.binary", "Bytes");
        text.insert_str(edit.span.start as usize, &edit.text);
    }
    text
}

/// A header that is a file here, and not one of the system, is written relative to the module: `./native/tiny.h`.
fn find_header(args: &mut Args) {
    let header = Path::new(&args.library);
    if !args.library.ends_with(".h") || !header.is_file() {
        return;
    }
    let output = args.output.as_deref().unwrap_or(header);
    let (Ok(header), Ok(output)) = (absolute(header), absolute(output)) else {
        return;
    };
    let Some(folder) = output.parent() else {
        return;
    };
    if let Some(path) = relative(&header, folder) {
        args.library = format!("./{path}");
        args.c.folder = folder.to_owned();
    }
}

/// A script is found in the project, and is written relative to the module too: `./slider.js`.
fn find_script(args: &mut Args) {
    if args.library.ends_with(".h") || !args.library.starts_with("./") {
        return;
    }
    let script = absolute(args.js.project.join(&args.library));
    let (Ok(script), Some(Ok(output))) = (script, args.output.as_deref().map(absolute)) else {
        return;
    };
    let path = output.parent().and_then(|folder| relative(&script, folder));
    args.js.called = path.map(|path| format!("./{path}"));
}

/// The way from a folder to a file, with `/` on every system. `None` if they have nothing in common, as two drives.
fn relative(file: &Path, folder: &Path) -> Option<String> {
    let (file, folder) = (plain(file), plain(folder));
    let same = file.iter().zip(&folder).take_while(|(a, b)| a == b).count();
    if same == 0 {
        return None;
    }
    let up = folder[same..].iter().map(|_| "..");
    let path: Vec<&str> = up.chain(file[same..].iter().map(String::as_str)).collect();
    Some(path.join("/"))
}

/// The parts of an absolute path, without `.` and `..`.
fn plain(path: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            // Above the topmost folder there is nothing.
            Component::ParentDir => out.truncate((out.len() - 1).max(1)),
            other => out.push(other.as_os_str().to_string_lossy().into_owned()),
        }
    }
    out
}

/// Writes a new file. One that is there may have the answers to what had to be checked, so it stays.
fn write(place: &Path, text: &str) -> Result<(), Failure> {
    let name = shown(place);
    match fs::read(place) {
        Ok(before) if before == text.as_bytes() => return Ok(()),
        Ok(_) => {
            return Err(Failure::usage(format!(
                "`{name}` is there already, with something else in it"
            ))
            .hint("Somebody may have changed the declarations by hand, so they aren't replaced.")
            .hint("Give another name and compare both, or delete the old file first."));
        }
        Err(_) => {}
    }
    let folder = place.parent().map_or(Ok(()), fs::create_dir_all);
    folder
        .and_then(|()| fs::write(place, text))
        .map_err(|error| Failure::tool(format!("`{name}` can't be written: {}", describe(&error))))
}

/// Why there are no declarations.
pub(crate) fn failure(problem: Problem) -> Failure {
    let mut message = problem.message;
    if let Some(place) = &problem.place {
        message.push_str(&format!(", in line {} of `{}`", place.line, place.path));
    }
    Failure {
        hints: problem.hints,
        ..Failure::tool(message)
    }
}

fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

impl Declared {
    fn declarations(&self) -> usize {
        self.bound.library.items().count() + self.bound.library.enums.len()
    }
}

impl Answer for Declared {
    /// What somebody has to know about the declarations. The text itself isn't in it.
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for warning in &self.bound.warnings {
            let message = printable(&warning.message);
            out.push_str(&format!("{}: {message}\n", style.warning("warning")));
            for hint in &warning.hints {
                out.push_str(&format!("  {}\n", printable(hint)));
            }
        }
        let declared = count(self.declarations(), "declaration", "declarations");
        let file = match &self.place {
            Some(place) => shown(place),
            None => format!("{}.mos", self.bound.module),
        };
        let checks = self.bound.checks();
        let to_check = match checks.len() {
            0 => "nothing to check".to_owned(),
            number => format!("{number} to check"),
        };
        let line = match &self.place {
            Some(_) => format!("`{file}` has {declared} for `{}`, {to_check}", self.library),
            None => format!("{declared} for `{}`, {to_check}", self.library),
        };
        out.push_str(&format!("{}\n", prose(&line, style)));
        for check in checks.iter().take(MOST) {
            let name = check
                .name
                .map_or(String::new(), |name| format!("`{name}`: "));
            let line = format!("{file}:{} {name}{}", check.line, check.doubt.question);
            out.push_str(&format!("  {}\n", prose(&printable(&line), style)));
        }
        if checks.len() > MOST {
            let line = format!("and {} more: search for `// Check:`", checks.len() - MOST);
            out.push_str(&format!("  {}\n", prose(&line, style)));
        }
        let left_out = self.bound.library.left_out.len();
        if left_out > 0 {
            let line = format!(
                "{left_out} {} left out. The end of the text says why",
                if left_out == 1 { "is" } else { "are" }
            );
            out.push_str(&format!("{line}\n"));
        }
        if self.place.is_none() {
            let line = format!("`--out src/{file}` writes them into a file");
            out.push_str(&format!("{}\n", prose(&line, style)));
        }
        out
    }

    fn json(&self) -> Json {
        let texts = |all: &[String]| Json::Arr(all.iter().map(|t| t.as_str().into()).collect());
        let checks = self.bound.checks();
        let checks = checks.iter().map(|check| {
            obj! {
                "line" => check.line,
                "name" => check.name,
                "question" => check.doubt.question.as_str(),
                "reason" => check.doubt.reason.as_str(),
            }
        });
        let left_out = self.bound.library.left_out.iter();
        let left_out = left_out
            .map(|item| obj! { "name" => item.name.as_str(), "reason" => item.reason.as_str() });
        let warnings = self.bound.warnings.iter();
        let warnings = warnings.map(
            |warning| obj! { "message" => warning.message.as_str(), "hints" => texts(&warning.hints) },
        );
        let (field, value) = match &self.place {
            Some(place) => ("path", shown(place)),
            None => ("text", self.bound.text.clone()),
        };
        obj! {
            "ok" => true,
            "module" => self.bound.module.as_str(),
            "declarations" => self.declarations(),
            "checks" => Json::Arr(checks.collect()),
            "left_out" => Json::Arr(left_out.collect()),
            "warnings" => Json::Arr(warnings.collect()),
            field => value,
        }
    }
}
