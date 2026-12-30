//! A library for programs in C, and in everything else that can call C. For phones, one that an app takes in with a view for each component.

use std::path::{Path, PathBuf};
use std::{env, fs};

use mosaic_base::Diagnostic;
use mosaic_base::progress::{self, What};
use mosaic_bundle::{AndroidLibrary, IosLibrary, Package, android_library, ios_library};
use mosaic_c::driver::Built;
use mosaic_c::target::{Arch, System};
use mosaic_c::whole::{self, Front, Whole};
use mosaic_c::{Exports, Linked, Options as How, Target, java_package};
use mosaic_check::Checked;
use mosaic_check::package::Loader;
use mosaic_ir::Program;
use mosaic_ir::mono::MonoOptions;

use super::folder::Folder;
use super::native::{
    NOTICES, Ready, Used, goals, links, notices, put, refused, runtime, take_along, unwritable,
    wrong,
};
use super::native_fonts::{How as Fonts, native_files};
use super::{Content, Options, Said, level, scene_in};
use crate::answer::Failure;
use crate::workspace::{Workspace, check_all};

/// Builds what a package exports for a system: for this one, a library that is loaded, one that becomes a part of a program, and the header for both.
/// For Android an `.aar`, and for iOS an `.xcframework`.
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
    let is_android = target == "android";
    let is_phone = is_android || target == "ios";
    let exports = Exports {
        name: name.clone(),
        comps: found.components,
        funcs: found.functions,
        has_windows: !is_phone,
        java: is_android.then(|| java_package(&name)),
    };
    let goals = goals(target, options.develop);
    let mut folder = Folder::new(place)?;
    let cache = Loader::default().cache.join("build");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // It is for this system.
    let ready = env::var_os("MOSAIC_EMBED_LIBRARY").filter(|name| !name.is_empty() && !is_phone);
    let ready = ready.map(|named| Ready::named(named.into()));
    let library = runtime(ready.as_ref(), &source)?;
    let optimize = options.optimize.as_deref().map(level);
    let optimize = optimize.or(checked.program.app.as_ref().map(|app| app.optimize));
    // What isn't a part of the result until it is in a package.
    let work = is_phone.then(|| folder.path().join(".library"));
    // The static one comes last, because its header says what a program with it is linked with too.
    let kinds: &[Linked] = match target {
        "android" => &[Linked::Shared],
        "ios" => &[Linked::Static],
        _ => &[Linked::Shared, Linked::Static],
    };
    // The windows of a phone belong to the app.
    let fronts: &[Front] = if is_phone { &[] } else { &[Front::Window] };
    let mut made = Vec::new();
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
                Ok(built) => made.push((*goal, file, built)),
                Err(error) => return wrong(error).map(Err),
            }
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
        let step = progress::begin(What::Packing);
        step.now(if is_android { ".aar" } else { ".xcframework" });
        let packed = if is_android {
            let used = Used::of(checked, target, true);
            for_android(name, made, taken.all, used, folder.path())
        } else {
            take_along(&taken.all, &mut folder)?;
            if !taken.all.is_empty() {
                let note =
                    "The app needs the files in `assets` too: add it to the project as a folder.";
                content.notes.push(note.to_owned());
            }
            for ask in Used::of(checked, target, true).asks {
                content.notes.push(format!(
                    "The `Info.plist` of the app has to say in `{}` why it wants the {}.",
                    ask.plist[0], ask.service
                ));
            }
            for_ios(name, made, folder.path())
        };
        put(packed.map_err(|e| refused(&e))?, &mut folder, &mut content);
        if !is_android {
            let view = folder.path().join(VIEW);
            let size = fs::metadata(view).map_err(|e| unwritable(place, &e))?.len();
            folder.has(VIEW, size);
        }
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
    let front = (!is_phone).then_some(Front::Window);
    folder.write(
        NOTICES,
        notices(goals[0], front, [false; 2], &taken.notices).as_bytes(),
    )?;
    content.files = folder.finish()?;
    Ok(Ok(content))
}

/// The view for all components that is beside a library for iOS.
const VIEW: &str = "MosaicView.swift";

/// Packs what was built for each processor, with the classes for Java.
fn for_android(
    name: String,
    made: Vec<(Target, PathBuf, Built)>,
    files: Vec<mosaic_bundle::File>,
    used: Used,
    out: &Path,
) -> Result<Package, mosaic_bundle::Error> {
    let programs = made
        .iter()
        .map(|(_, file, _)| mosaic_bundle::Program::read(file));
    let programs: Vec<_> = programs.collect::<Result<_, _>>()?;
    // They are the same for each processor.
    let classes = made.into_iter().next().map(|(_, _, built)| built.classes);
    let library = AndroidLibrary {
        package: java_package(&name),
        name,
        classes: (classes.into_iter().flatten())
            .map(|class| (class.name, class.text))
            .collect(),
        files,
        uses_network: used.network,
        asks: used.asks,
    };
    android_library(&library, &programs, out)
}

/// The same with the header, for Xcode.
fn for_ios(
    name: String,
    made: Vec<(Target, PathBuf, Built)>,
    out: &Path,
) -> Result<Package, mosaic_bundle::Error> {
    let mut library = IosLibrary {
        name,
        ..IosLibrary::default()
    };
    for (goal, file, built) in made {
        let system = match goal.system {
            System::Ios { simulator: true } => mosaic_bundle::System::IosSimulator,
            _ => mosaic_bundle::System::Ios,
        };
        let arch = match goal.arch {
            Arch::X64 => mosaic_bundle::Arch::X86_64,
            _ => mosaic_bundle::Arch::Arm64,
        };
        let header = file.with_file_name(format!("{}.h", library.name));
        library.header = fs::read_to_string(&header)
            .map_err(|error| mosaic_bundle::Error::File(header, error))?;
        library.needs = built.needs;
        library.archives.push((system, arch, file));
    }
    ios_library(&library, out)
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
