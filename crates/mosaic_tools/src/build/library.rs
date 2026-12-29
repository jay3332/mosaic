//! A library for programs in C, and in everything else that can call C.

use std::path::Path;
use std::{env, fs};

use mosaic_base::Diagnostic;
use mosaic_base::progress::{self, What};
use mosaic_c::target::System;
use mosaic_c::whole::{self, Front, Whole};
use mosaic_c::{Exports, Linked, Options as How, Target};
use mosaic_check::Checked;
use mosaic_check::package::Loader;
use mosaic_ir::Program;
use mosaic_ir::mono::MonoOptions;

use super::folder::Folder;
use super::native::{NOTICES, Ready, links, notices, runtime, take_along, unwritable, wrong};
use super::native_fonts::{How as Fonts, native_files};
use super::{Content, Options, Said, level, scene_in};
use crate::answer::Failure;
use crate::workspace::{Workspace, check_all};

/// Builds what a package exports: a library that is loaded, one that becomes a part of a program, and the header for both.
pub fn build(
    workspace: &Workspace,
    checked: &Checked,
    options: &Options,
    place: &Path,
) -> Result<Said, Failure> {
    let found = mosaic_check::exports(workspace.project(), checked);
    if found.components.is_empty() && found.functions.is_empty() {
        let message = format!(
            "`{}` exports nothing that other programs can use",
            workspace.name()
        );
        return Err(Failure::usage(message).hint(
            "Write `export` in front of a component or a function. It can't have type parameters, a component can't be a thing in space, and a function can't be `async` or use services.",
        ));
    }
    // It has nothing of what the app shows.
    let alone = Program {
        app: None,
        ..checked.program.clone()
    };
    let paths = found.components.iter().map(|comp| alone.comps[*comp].path);
    let only = MonoOptions {
        roots: paths.collect(),
        ..MonoOptions::app()
    };
    if let Some(found) = scene_in(&alone, &only, "libraries") {
        return Ok(Err(vec![found]));
    }
    let name = name_in_c(&workspace.name());
    let exports = Exports {
        name: name.clone(),
        comps: found.components,
        funcs: found.functions,
        has_windows: true,
    };
    let host = Target::host();
    let mut folder = Folder::new(place)?;
    let links = links(workspace, host);
    let cache = Loader::default().cache.join("build");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ready = env::var_os("MOSAIC_EMBED_LIBRARY").filter(|name| !name.is_empty());
    let ready = ready.map(|named| Ready::named(named.into()));
    let library = runtime(ready.as_ref(), &source)?;
    let optimize = options.optimize.as_deref().map(level);
    let optimize = optimize.or(checked.program.app.as_ref().map(|app| app.optimize));
    let how = if options.develop {
        How::develop(host)
    } else {
        How::release(host, optimize.unwrap_or_default())
    };
    // The static one comes last, because its header says what a program with it is linked with too.
    for linked in [Linked::Shared, Linked::Static] {
        let how = How {
            library: Some(linked),
            ..how.clone()
        };
        let whole = Whole {
            options: &how,
            component: None,
            fronts: &[Front::Window],
            library,
            extra: &[],
            link: &[],
            links: &links,
            cache: &cache,
            program: &folder.path().join(file_name(&name, linked, host.system)),
        };
        let program = checked.program.clone();
        if let Err(error) = whole::build_library(program, workspace.sources(), &whole, &exports) {
            return wrong(error).map(Err);
        }
    }
    let made = fs::read_dir(folder.path()).map_err(|e| unwritable(place, &e))?;
    for file in made {
        let file = file.map_err(|e| unwritable(place, &e))?;
        let size = file.metadata().map_err(|e| unwritable(place, &e))?.len();
        folder.has(&file.file_name().to_string_lossy(), size);
    }
    // The program that calls it can give it any letters.
    let how = Fonts {
        develop: options.develop,
        ..Fonts::default()
    };
    let _step = progress::begin(What::Assets);
    let taken = native_files(workspace, checked, how, &cache)?;
    let mut content = Content {
        notes: taken.notes,
        ..Content::default()
    };
    if !taken.all.is_empty() {
        let note = "A program with this library looks for the files in `assets` beside itself.";
        content.notes.push(note.to_owned());
    }
    take_along(&taken.all, &mut folder)?;
    folder.write(
        NOTICES,
        notices(host, Front::Window, [false; 2], &taken.notices).as_bytes(),
    )?;
    content.files = folder.finish()?;
    Ok(Ok(content))
}

/// What is wrong with a library, which needs nothing that a program would begin with.
pub fn check(workspace: &Workspace) -> Result<Checked, Vec<Diagnostic>> {
    let checked = check_all(workspace.project());
    let errors = super::errors(workspace, &checked);
    if errors.is_empty() {
        Ok(checked)
    } else {
        Err(errors)
    }
}

/// A name that functions in C can begin with.
fn name_in_c(name: &str) -> String {
    let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let name: String = name.chars().map(plain).collect();
    let name = name.trim_matches('_');
    if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        name.to_owned()
    } else {
        format!("lib{name}")
    }
}

/// As the linker of the system looks for it.
fn file_name(name: &str, linked: Linked, system: System) -> String {
    match (system, linked) {
        (System::Windows { .. }, Linked::Shared) => format!("{name}.dll"),
        // `music.lib` is what a program is linked with that loads `music.dll`.
        (System::Windows { gnu: false }, Linked::Static) => format!("{name}_static.lib"),
        (_, Linked::Static) => format!("lib{name}.a"),
        (System::MacOs, Linked::Shared) => format!("lib{name}.dylib"),
        (_, Linked::Shared) => format!("lib{name}.so"),
    }
}

#[cfg(test)]
mod tests {
    use super::name_in_c;

    #[test]
    fn names() {
        for (name, in_c) in [
            ("music", "music"),
            ("my-music", "my_music"),
            ("3d tools", "lib3d_tools"),
            ("Äpfel", "pfel"),
            ("音", "lib"),
        ] {
            assert_eq!(name_in_c(name), in_c);
        }
    }
}
