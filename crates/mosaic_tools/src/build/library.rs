//! A library for programs in C, and in everything else that can call C. For Android, one that apps in Java and Kotlin take in.

use std::path::Path;
use std::{env, fs};

use mosaic_base::Diagnostic;
use mosaic_base::progress::{self, What};
use mosaic_bundle::{AndroidLibrary, Program, android_library};
use mosaic_c::target::System;
use mosaic_c::whole::{self, Front, Whole};
use mosaic_c::{Exports, Linked, Options as How, java_package};
use mosaic_check::Checked;
use mosaic_check::package::Loader;

use super::folder::Folder;
use super::native::{
    NOTICES, Ready, goals, links, notices, put, refused, runtime, take_along, unwritable,
    uses_network, wrong,
};
use super::native_fonts::{How as Fonts, native_files};
use super::{Content, Options, Said, level};
use crate::answer::Failure;
use crate::workspace::{Workspace, check_all};

/// Builds what a package exports for a system: for this one, a library that is loaded, one that becomes a part of a program, and the header for both.
/// For Android, an `.aar`.
pub fn build(
    workspace: &Workspace,
    checked: &Checked,
    options: &Options,
    target: &str,
    place: &Path,
) -> Result<Said, Failure> {
    let found = mosaic_check::exports(workspace.project(), checked);
    if found.components.is_empty() && found.functions.is_empty() {
        let message = format!(
            "`{}` exports nothing that other programs can use",
            workspace.name()
        );
        return Err(Failure::usage(message).hint(
            "Write `export` in front of a component or a function. It can't have type parameters, and a function can't be `async` or use services.",
        ));
    }
    let name = name_in_c(&workspace.name());
    let is_android = target == "android";
    let exports = Exports {
        name: name.clone(),
        comps: found.components,
        funcs: found.functions,
        has_windows: !is_android,
        java: is_android.then(|| java_package(&name)),
    };
    let goals = goals(target, options.develop);
    let mut folder = Folder::new(place)?;
    let cache = Loader::default().cache.join("build");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // It is for this system.
    let ready = env::var_os("MOSAIC_EMBED_LIBRARY").filter(|name| !name.is_empty() && !is_android);
    let ready = ready.map(|named| Ready::named(named.into()));
    let library = runtime(ready.as_ref(), &source)?;
    let optimize = options.optimize.as_deref().map(level);
    let optimize = optimize.or(checked.program.app.as_ref().map(|app| app.optimize));
    // What isn't a part of the result until it is in a package.
    let work = is_android.then(|| folder.path().join(".library"));
    // The static one comes last, because its header says what a program with it is linked with too.
    let kinds: &[Linked] = match target {
        "android" => &[Linked::Shared],
        _ => &[Linked::Shared, Linked::Static],
    };
    // The windows of a phone belong to the app.
    let fronts: &[Front] = if is_android { &[] } else { &[Front::Window] };
    let (mut made, mut classes) = (Vec::new(), Vec::new());
    for goal in &goals {
        let links = links(workspace, *goal);
        let how = if options.develop {
            How::develop(*goal)
        } else {
            How::release(*goal, optimize.unwrap_or_default())
        };
        let to = match &work {
            Some(work) => work.join(goal.rust_name()),
            None => folder.path().to_owned(),
        };
        fs::create_dir_all(&to).map_err(|e| unwritable(place, &e))?;
        for linked in kinds {
            let how = How {
                library: Some(*linked),
                ..how.clone()
            };
            let file = to.join(file_name(&name, *linked, goal.system));
            let whole = Whole {
                options: &how,
                component: None,
                fronts,
                library,
                extra: &[],
                link: &[],
                links: &links,
                cache: &cache,
                program: &file,
            };
            let program = checked.program.clone();
            match whole::build_library(program, workspace.sources(), &whole, &exports) {
                Ok(built) => classes = built.classes,
                Err(error) => return wrong(error).map(Err),
            }
            made.push(file);
        }
    }
    // The program that calls it can give it any letters.
    let how = Fonts {
        develop: options.develop,
        ..Fonts::default()
    };
    let step = progress::begin(What::Assets);
    let taken = native_files(workspace, checked, how, &cache)?;
    drop(step);
    let mut content = Content {
        notes: taken.notes,
        ..Content::default()
    };
    if let Some(work) = work {
        let library = AndroidLibrary {
            package: java_package(&name),
            name,
            classes: classes.into_iter().map(|c| (c.name, c.text)).collect(),
            files: taken.all,
            uses_network: uses_network(checked, true),
        };
        let step = progress::begin(What::Packing);
        step.now(".aar");
        let programs = made.iter().map(|file| Program::read(file));
        let programs: Vec<_> = programs
            .collect::<Result<_, _>>()
            .map_err(|e| refused(&e))?;
        let made = android_library(&library, &programs, folder.path());
        put(made.map_err(|e| refused(&e))?, &mut folder, &mut content);
        fs::remove_dir_all(work).map_err(|e| unwritable(place, &e))?;
    } else {
        let made = fs::read_dir(folder.path()).map_err(|e| unwritable(place, &e))?;
        for file in made {
            let file = file.map_err(|e| unwritable(place, &e))?;
            let size = file.metadata().map_err(|e| unwritable(place, &e))?.len();
            folder.has(&file.file_name().to_string_lossy(), size);
        }
        if !taken.all.is_empty() {
            let note = "A program with this library looks for the files in `assets` beside itself.";
            content.notes.push(note.to_owned());
        }
        take_along(&taken.all, &mut folder)?;
    }
    let front = (!is_android).then_some(Front::Window);
    folder.write(
        NOTICES,
        notices(goals[0], front, [false; 2], &taken.notices).as_bytes(),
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
