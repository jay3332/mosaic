//! `mosaic build --quick`: a program for the command line without a C compiler. `mosaic_cranelift` makes the machine code, and a linker puts it
//! together with the core, which was compiled with this command, and `mosaic_rt`.

use mosaic_base::progress::{self, What};
use mosaic_base::{Diagnostic, FileId, Span};
use mosaic_c::whole::{self, Error, Line, Whole};
use mosaic_c::{Cx, Target};
use mosaic_check::Checked;
use mosaic_cranelift::program::{self, About, IS_POSSIBLE, LinkError};
use mosaic_low::Missing;

use super::native;
use crate::answer::Failure;
use crate::workspace::Workspace;

/// Builds the program, or says what machine code can't have yet.
pub fn build(
    workspace: &Workspace,
    checked: &Checked,
    whole: &Whole,
) -> Result<Result<(), Vec<Diagnostic>>, Failure> {
    let without = "Without `--quick`, it is built through C.";
    if !IS_POSSIBLE || whole.options.target != Target::host() {
        let message = "`--quick` only works on Linux, for programs that run on the same computer";
        return Err(Failure::usage(message).hint(without));
    }
    let sources = workspace.sources();
    let refused = |span: Span, what: &str| {
        let message = format!("machine code can't have this yet: {what}");
        Diagnostic::error("program.unsupported", span, message).note(without)
    };
    let step = progress::begin(What::Optimizing);
    let line = match Line::of(checked.program.clone(), whole.options) {
        Ok(line) => line,
        Err(Error::Problems(problems)) => {
            let found = problems.into_iter().map(|p| refused(p.span, &p.text));
            return Ok(Err(found.collect()));
        }
        Err(error) => return native::wrong(error).map(Err),
    };
    drop(step);
    let step = progress::begin(What::Generating);
    let cx = Cx::new(&line.program, sources, whole.options);
    let (module, missing) = mosaic_low::lower(&cx, &[line.main]);
    if let Some(Missing { what, at, .. }) = missing.into_iter().next() {
        return Ok(Err(vec![refused(place(workspace, at), &what)]));
    }
    let app = &line.app;
    let about = About {
        id: app.id.clone(),
        name: app.name.to_string(),
        title: app.title.clone(),
        version: app.version.clone(),
        files: (sources.iter())
            .map(|(_, file)| file.path.to_string())
            .collect(),
    };
    let object = program::object(&module, module.of[&line.main], &about)
        .map_err(|error| Failure::tool(format!("the machine code can't be made: {error}")))?;
    drop(step);
    let library = match whole::library(whole) {
        Ok(library) => library,
        Err(error) => return native::wrong(error).map(Err),
    };
    let _step = progress::begin(What::Linking);
    program::link(&object, &library, whole.program, whole.cache).map_err(|error| {
        let mut text = error.to_string();
        let rest = text.find('\n').map(|at| text.split_off(at));
        let failure = Failure::tool(text.trim_end_matches(':'));
        match (&error, rest) {
            (LinkError::NoLinker(_), _) => failure.hint(
                "`apt install binutils` or `dnf install binutils` installs one without a C compiler. `MOSAIC_LINKER` names another one.",
            ),
            (_, Some(rest)) => failure.hint(rest.trim()),
            _ => failure,
        }
    })?;
    Ok(Ok(()))
}

/// The line that a `mos_at` stands for.
fn place(workspace: &Workspace, at: u32) -> Span {
    let id = FileId(at >> 20);
    let line = (at & 0xf_ffff) as usize;
    let mut all = workspace.sources().iter();
    let file = all.find(|(found, _)| *found == id).map(|(_, file)| file);
    let Some((file, line)) = file.zip(line.checked_sub(1)) else {
        return Span::default();
    };
    if line >= file.line_count() {
        return Span::default();
    }
    let text = file.line_text(line);
    let start = file.line_start(line) + (text.len() - text.trim_start().len()) as u32;
    Span {
        file: id,
        start,
        end: start + text.trim().len() as u32,
    }
}
