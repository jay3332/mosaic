//! Packages for Linux: Debian's, and AppImage.

mod runtime;
mod squashfs;
mod tar;

use crate::icon::Icon;
use crate::program::{Elf, Needs};
use crate::tree::Tree;
use crate::xml::escape;
use crate::zip::gzip;
use crate::{App, Arch, Error, Options, Package, Program};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What the shell of Mosaic loads when it runs, if it is there. A desktop has these.
const LOADED: &str = "libwayland-client0, libwayland-cursor0, libxkbcommon0, libx11-6, libx11-xcb1, libxcb1, libxcb-present0, libxcursor1, \
                      libxext6, libxi6, xdg-desktop-portal";

/// Debian's packages of the libraries with which programs are linked most often.
const LIBRARIES: &[(&str, &str)] = &[
    ("libgcc_s.so.1", "libgcc-s1"),
    ("libstdc++.so.6", "libstdc++6"),
    ("libz.so.1", "zlib1g"),
    ("libX11.so.6", "libx11-6"),
    ("libxcb.so.1", "libxcb1"),
    ("libxkbcommon.so.0", "libxkbcommon0"),
    ("libwayland-client.so.0", "libwayland-client0"),
    ("libfontconfig.so.1", "libfontconfig1"),
    ("libfreetype.so.6", "libfreetype6"),
    ("libGL.so.1", "libgl1"),
    ("libEGL.so.1", "libegl1"),
    ("libasound.so.2", "libasound2t64 | libasound2"),
    ("libdbus-1.so.3", "libdbus-1-3"),
    ("libssl.so.3", "libssl3t64 | libssl3"),
    ("libcrypto.so.3", "libssl3t64 | libssl3"),
    ("libsqlite3.so.0", "libsqlite3-0"),
    ("libcurl.so.4", "libcurl4t64 | libcurl4"),
];

/// The name of the package. The command could be the name of one of Debian's own, which `apt` would then replace, or be replaced by.
fn package(app: &App) -> String {
    app.id.to_ascii_lowercase()
}

/// Where the program is.
fn place(app: &App) -> String {
    format!("usr/lib/{}/{}", package(app), app.command)
}

/// The folders of `/usr`: the program, its files, the entry in menus, icons and licenses.
fn usr(app: &App, program: &Program, icon: Option<&Icon>, exec: &str) -> Result<Tree, Error> {
    let mut tree = Tree::default();
    // Files are beside the program, as on Windows.
    let folder = format!("usr/lib/{}", package(app));
    for (file, data) in app.read_files()? {
        tree.given(format!("{folder}/{file}"), data);
    }
    tree.program(place(app), program.data.clone());
    // Another package can have the same name there, and then neither can be installed next to the other. So only what needs one has it.
    if app.has_console {
        let name = &app.command;
        let to = format!("../lib/{}/{name}", package(app));
        tree.link(format!("usr/bin/{name}"), to);
    }
    let share = "usr/share";
    // Named like the identifier, with which Wayland finds the icon of a window.
    let id = &app.id;
    tree.file(
        format!("{share}/applications/{id}.desktop"),
        desktop(app, exec, icon.is_some()),
    );
    if let Some(icon) = icon {
        for size in [16, 24, 32, 48, 64, 128, 256] {
            let path = format!("{share}/icons/hicolor/{size}x{size}/apps/{id}.png");
            tree.file(path, icon.png(size)?);
        }
        if let Some(svg) = icon.svg() {
            tree.file(format!("{share}/icons/hicolor/scalable/apps/{id}.svg"), svg);
        }
    }
    if let Some(types) = mime_types(app) {
        tree.file(format!("{share}/mime/packages/{id}.xml"), types);
    }
    Ok(tree)
}

/// The entry in menus.
fn desktop(app: &App, exec: &str, has_icon: bool) -> String {
    let mut out = String::from("[Desktop Entry]\nType=Application\n");
    let mut line = |key: &str, value: &str| {
        if !value.is_empty() {
            out.push_str(&format!("{key}={}\n", value.replace('\\', "\\\\")));
        }
    };
    line("Name", app.name.trim());
    line("Comment", app.summary.trim());
    let mut types: Vec<String> = app.file_types.iter().map(|t| t.mime.clone()).collect();
    let schemes = app.url_schemes.iter();
    types.extend(schemes.map(|s| format!("x-scheme-handler/{s}")));
    let opens = if types.is_empty() { "" } else { " %U" };
    line("Exec", &format!("{exec}{opens}"));
    if has_icon {
        line("Icon", &app.id);
    }
    line("Terminal", if app.has_console { "true" } else { "false" });
    line("Categories", app.category.names().1);
    line("StartupWMClass", &app.id);
    if !types.is_empty() {
        line("MimeType", &(types.join(";") + ";"));
    }
    out
}

/// The kinds of files that the app has invented.
fn mime_types(app: &App) -> Option<String> {
    let mut out = String::new();
    for kind in app.file_types.iter().filter(|t| t.is_own) {
        out.push_str(&format!(
            "  <mime-type type=\"{}\">\n    <comment>{}</comment>\n",
            escape(&kind.mime),
            escape(&kind.name)
        ));
        for extension in &kind.extensions {
            out.push_str(&format!("    <glob pattern=\"*.{extension}\"/>\n"));
        }
        out.push_str("  </mime-type>\n");
    }
    (!out.is_empty()).then(|| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n{out}</mime-info>\n"
        )
    })
}

pub(crate) fn deb(
    app: &App,
    programs: &[&Program],
    options: &Options,
    out: &Path,
) -> Result<Vec<Package>, Error> {
    let name = package(app);
    let needs = programs.iter().map(|p| {
        let needs = Elf::new(&p.data).and_then(|e| e.needs());
        needs.ok_or_else(|| Error::program(&p.path, "is damaged"))
    });
    let needs = needs.collect::<Result<Vec<_>, _>>()?;
    let named = app.debian_depends.iter().filter_map(|d| entry(d).0);
    for library in named {
        if !needs
            .iter()
            .any(|n| n.libraries.iter().any(|l| l == library))
        {
            let why = format!("names {library}, with which the program isn't linked");
            return Err(Error::invalid("debian_depends", &why));
        }
    }
    if app.email.is_empty() {
        let why = "is empty, and packages for Debian have to name an address";
        return Err(Error::invalid("email", why));
    }
    let icon = Icon::new(app)?;
    let mut all = Vec::new();
    for (program, needs) in programs.iter().zip(needs) {
        let arch = match program.arch {
            Arch::X86 => "i386",
            Arch::X86_64 => "amd64",
            Arch::Arm => "armhf",
            Arch::Arm64 => "arm64",
        };
        let mut tree = usr(app, program, icon.as_ref(), &format!("/{}", place(app)))?;
        let licenses = app.licenses();
        if !licenses.is_empty() {
            tree.file(format!("usr/share/doc/{name}/copyright"), licenses);
        }
        let parts = tree.parts();
        let size: u64 = parts.iter().map(|p| p.size).sum();
        let mut control = Tree::default();
        let depends = depends(app, program, &needs)?;
        control.file("control", control_file(app, &name, arch, &depends, size));

        let mut data = b"!<arch>\n".to_vec();
        for (member, content) in [
            ("debian-binary", b"2.0\n".to_vec()),
            (
                "control.tar.gz",
                gzip(&tar::archive(&control, options.time)),
            ),
            ("data.tar.gz", gzip(&tar::archive(&tree, options.time))),
        ] {
            let time = options.time;
            let length = content.len();
            let head = format!(
                "{member:<16}{time:<12}{:<6}{:<6}{:<8}{length:<10}`\n",
                0, 0, 100644
            );
            data.extend(head.as_bytes());
            data.extend(content);
            data.resize(data.len().next_multiple_of(2), b'\n');
        }
        let path = out.join(format!("{name}_{}_{arch}.deb", app.version));
        all.push(crate::write(path, &data, parts)?);
    }
    Ok(all)
}

/// An entry of `debian_depends`: a package, and the library that is in it if it names one.
fn entry(text: &str) -> (Option<&str>, &str) {
    match text.split_once('=') {
        // Versions have a `=` too: `foo (= 1.2)`.
        Some((library, package)) if library.contains(".so") && !library.trim().contains(' ') => {
            (Some(library.trim()), package.trim())
        }
        _ => (None, text.trim()),
    }
}

/// The package that has this version of a library, and since when. `None` when all have it that are still in use. For a version that isn't
/// known, nobody can say on which systems the program starts.
#[allow(clippy::type_complexity)]
fn since(version: &str) -> Option<Option<(&'static str, (u32, u32))>> {
    let (library, version) = version.split_once('_')?;
    let mut numbers = version.split('.').map_while(|n| n.parse().ok());
    let (first, second) = (numbers.next(), numbers.next());
    let third: u32 = numbers.next().unwrap_or(0);
    // GCC's manual has both lists, in "ABI Policy and Guidelines".
    Some(match (library, first, second) {
        ("GLIBC", Some(major), Some(minor)) => Some(("libc6", (major, minor))),
        ("GLIBC", ..) => match version {
            "PRIVATE" => None,
            // Relocations in a shorter form, which older ones can't read.
            "ABI_DT_RELR" => Some(("libc6", (2, 36))),
            _ => return None,
        },
        ("GLIBCXX", Some(3), Some(4)) => {
            let gcc = match third {
                ..29 => return Some(None),
                29 => (11, 0),
                30 => (12, 0),
                31 => (13, 0),
                32 => (13, 1),
                33 => (14, 0),
                34 => (15, 0),
                _ => return None,
            };
            Some(("libstdc++6", gcc))
        }
        ("CXXABI", Some(1), Some(3)) => {
            let gcc = match third {
                ..13 => return Some(None),
                13 => (11, 0),
                14 => (13, 0),
                15 => (14, 0),
                16 => (15, 0),
                17 => (16, 0),
                _ => return None,
            };
            Some(("libstdc++6", gcc))
        }
        ("GLIBCXX" | "CXXABI", Some(_), _) => return None,
        // The library of GCC itself counts like GCC.
        ("GCC", Some(major @ 11..), _) => Some(("libgcc-s1", (major, 0))),
        _ => None,
    })
}

fn depends(app: &App, program: &Program, needs: &Needs) -> Result<Vec<String>, Error> {
    let mut depends = Vec::new();
    let mut oldest = BTreeMap::new();
    for (library, version) in &needs.versions {
        let since = since(version).ok_or_else(|| {
            let why = format!("needs {version} of {library}, which is newer than what Mosaic knows. Build it on an older system");
            Error::program(&program.path, why)
        })?;
        if let Some((package, version)) = since {
            let known = oldest.entry(package).or_insert(version);
            *known = version.max(*known);
        }
    }
    if let Some((major, minor)) = oldest.get("libc6") {
        depends.push(format!("libc6 (>= {major}.{minor})"));
    }
    for library in &needs.libraries {
        // Parts of glibc.
        let base = library.split(".so").next().unwrap_or("");
        if matches!(base, "libc" | "libm" | "libdl" | "libpthread" | "librt")
            || base.starts_with("ld-")
        {
            continue;
        }
        let mut by_hand = app.debian_depends.iter().map(|d| entry(d));
        let by_hand = by_hand.find(|e| e.0 == Some(library)).map(|e| e.1);
        let known = || LIBRARIES.iter().find(|l| l.0 == library).map(|l| l.1);
        let Some(package) = by_hand.or_else(known) else {
            let why = format!(
                "is linked with {library}. Name the package of Debian that has it in `debian_depends`: `{library}=…`"
            );
            return Err(Error::program(&program.path, why));
        };
        depends.push(match oldest.get(package) {
            Some((major, 0)) => format!("{package} (>= {major})"),
            Some((major, minor)) => format!("{package} (>= {major}.{minor})"),
            None => package.to_owned(),
        });
    }
    let others = app.debian_depends.iter().map(|d| entry(d));
    depends.extend(others.filter(|e| e.0.is_none()).map(|e| e.1.to_owned()));
    let mut known = BTreeSet::new();
    depends.retain(|d| known.insert(d.clone()));
    Ok(depends)
}

fn control_file(app: &App, name: &str, arch: &str, depends: &[String], size: u64) -> String {
    let publisher = match app.publisher.trim() {
        "" => app.name.trim(),
        name => name,
    };
    let mut out = String::new();
    let mut line = |key: &str, value: &str| {
        if !value.is_empty() {
            out.push_str(&format!("{key}: {value}\n"));
        }
    };
    line("Package", name);
    line("Version", &app.version);
    line("Architecture", arch);
    line(
        "Maintainer",
        &format!("{} <{}>", publisher.replace(['<', '>'], ""), app.email),
    );
    line("Installed-Size", &size.div_ceil(1024).to_string());
    line("Depends", &depends.join(", "));
    if !app.has_console {
        line("Recommends", LOADED);
    }
    line(
        "Section",
        if app.category == crate::Category::Games {
            "games"
        } else {
            "utils"
        },
    );
    line("Priority", "optional");
    line("Homepage", &app.website);
    let summary = match app.summary.trim() {
        "" => app.name.trim(),
        text => text,
    };
    line("Description", summary);
    // More of it is indented by a space, and a dot stands for an empty line.
    for text in app.description.trim().lines().map(str::trim) {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        out.push_str(&format!(" {}\n", if text.is_empty() { "." } else { &text }));
    }
    out
}

pub(crate) fn appimage(
    app: &App,
    programs: &[&Program],
    options: &Options,
    out: &Path,
) -> Result<Vec<Package>, Error> {
    let icon = Icon::new(app)?;
    let mut all = Vec::new();
    for program in programs {
        let arch = match program.arch {
            Arch::X86 => "i686",
            Arch::X86_64 => "x86_64",
            Arch::Arm => "armhf",
            Arch::Arm64 => "aarch64",
        };
        let start = runtime::read(&options.appimage_runtimes, arch)?;
        all.push(image(
            app,
            program,
            icon.as_ref(),
            start,
            arch,
            options,
            out,
        )?);
    }
    Ok(all)
}

/// An AppImage with the program with which it begins.
fn image(
    app: &App,
    program: &Program,
    icon: Option<&Icon>,
    start: Vec<u8>,
    arch: &str,
    options: &Options,
    out: &Path,
) -> Result<Package, Error> {
    let mut tree = usr(app, program, icon, &app.command)?;
    let id = &app.id;
    tree.link("AppRun", place(app));
    tree.file(
        format!("{id}.desktop"),
        desktop(app, &app.command, icon.is_some()),
    );
    if let Some(icon) = icon {
        tree.file(format!("{id}.png"), icon.png(256)?);
        tree.link(".DirIcon", format!("{id}.png"));
    }
    let folder = format!("usr/share/doc/{}", package(app));
    let licenses = app.licenses();
    if !licenses.is_empty() {
        tree.file(format!("{folder}/copyright"), licenses);
    }
    tree.file(format!("{folder}/copyright-appimage"), runtime::NOTICES);
    let mut parts = tree.parts();
    parts.push(crate::Part {
        name: "start of an AppImage".to_owned(),
        size: start.len() as u64,
    });
    let mut data = start;
    data.extend(
        squashfs::image(&tree, options.time)
            .ok_or_else(|| Error::invalid("files", "are too large for an AppImage"))?,
    );
    let path = out.join(format!("{}-{}-{arch}.AppImage", app.command, app.version));
    let package = crate::write(path, &data, parts)?;
    crate::tree::make_program(&package.path, true).map_err(|e| Error::file(&package.path, e))?;
    Ok(package)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FileType;
    use crate::program::sample::Sample;
    use crate::tree::Node;

    fn linux(data: Vec<u8>) -> Program {
        Program {
            path: "program".into(),
            system: crate::System::Linux,
            arch: Arch::X86_64,
            oldest: None,
            data,
        }
    }

    /// The field `Depends` of the package, or why there is none.
    fn depends_of(app: &App, sample: Sample) -> Result<String, String> {
        let folder = crate::tool::Folder::new().unwrap();
        let app = App {
            email: "a@example.com".into(),
            ..app.clone()
        };
        let program = linux(sample.file());
        let made = deb(&app, &[&program], &Options::default(), folder.path());
        let made = std::fs::read(&made.map_err(|e| e.to_string())?[0].path).unwrap();
        // After the first member with its 4 bytes and the head of the second.
        let control = miniz_oxide::inflate::decompress_to_vec(&made[8 + 64 + 60 + 10..]);
        let control = control.unwrap_or_else(|e| e.output);
        let text = String::from_utf8_lossy(&control);
        let line = text.lines().find_map(|l| l.strip_prefix("Depends: "));
        Ok(line.unwrap_or_default().to_owned())
    }

    #[test]
    fn versions_of_libraries_become_versions_of_packages() {
        let app = App::new("Time", "com.example.time", "1");
        let cpp = "libstdc++.so.6";
        let with = |versions: &[&str]| {
            let versions = versions.iter().map(|v| (cpp, *v));
            let versions: Vec<_> = versions.chain([("libc.so.6", "GLIBC_2.34")]).collect();
            let sample = Sample {
                libraries: &["libc.so.6", cpp, "libgcc_s.so.1"],
                versions: &versions,
            };
            depends_of(&app, sample)
        };
        for (versions, cpp, gcc) in [
            (
                &["GLIBCXX_3.4.32", "GLIBCXX_3.4.9", "CXXABI_1.3.13"][..],
                " (>= 13.1)",
                "",
            ),
            (&["GLIBCXX_3.4.28", "CXXABI_1.3.12", "GCC_3.0"], "", ""),
            (&["GLIBCXX_3.4", "CXXABI_1.3.15"], " (>= 14)", ""),
            (
                &["GLIBCXX_3.4.30", "CXXABI_FLOAT128", "GCC_12.0.0"],
                " (>= 12)",
                " (>= 12)",
            ),
        ] {
            let wanted = format!("libc6 (>= 2.34), libstdc++6{cpp}, libgcc-s1{gcc}");
            assert_eq!(with(versions), Ok(wanted), "{versions:?}");
        }
        for version in ["GLIBCXX_3.4.99", "CXXABI_1.3.99", "GLIBCXX_4.0"] {
            let why = with(&[version]).unwrap_err();
            assert!(why.contains(version), "{why}");
        }
    }

    #[test]
    fn names_of_versions_without_a_number_count_too() {
        let app = App::new("Time", "com.example.time", "1");
        let with = |versions: &[&str]| {
            let versions: Vec<_> = versions.iter().map(|v| ("libc.so.6", *v)).collect();
            let sample = Sample {
                versions: &versions,
                ..Sample::default()
            };
            depends_of(&app, sample)
        };
        let relr = "GLIBC_ABI_DT_RELR";
        assert_eq!(with(&["GLIBC_2.34", relr]), Ok("libc6 (>= 2.36)".into()));
        assert_eq!(with(&["GLIBC_2.39", relr]), Ok("libc6 (>= 2.39)".into()));
        assert_eq!(
            with(&["GLIBC_2.2.5", "GLIBC_PRIVATE"]),
            Ok("libc6 (>= 2.2)".into())
        );
        let why = with(&["GLIBC_2.34", "GLIBC_ABI_SOMETHING"]).unwrap_err();
        assert!(why.contains("GLIBC_ABI_SOMETHING"), "{why}");
    }

    #[test]
    fn an_unknown_library_needs_a_package_of_its_own() {
        let mut app = App::new("Time", "com.example.time", "1");
        let mut with = |entries: &[&str]| {
            app.debian_depends = entries.iter().map(|e| (*e).to_owned()).collect();
            let sample = Sample {
                libraries: &["libfoo.so.1", "libssl.so.3", "libcrypto.so.3"],
                ..Sample::default()
            };
            depends_of(&app, sample)
        };
        let ssl = "libssl3t64 | libssl3";
        for entries in [&[][..], &["xdg-utils"]] {
            let why = with(entries).unwrap_err();
            assert!(why.contains("`libfoo.so.1=…`"), "{why}");
        }
        let foo = "libfoo.so.1=libfoo1 | libfoo1t64";
        assert_eq!(with(&[foo]), Ok(format!("libfoo1 | libfoo1t64, {ssl}")));
        assert_eq!(
            with(&[foo, "foo (= 1.2)", ssl, "foo (= 1.2)"]),
            Ok(format!("libfoo1 | libfoo1t64, {ssl}, foo (= 1.2)"))
        );
        let why = with(&[foo, "libbar.so.2=libbar2"]).unwrap_err();
        assert!(why.contains("libbar.so.2"), "{why}");
    }

    #[test]
    fn menus_learn_what_it_opens() {
        let mut app = App::new("To-do", "com.example.todo", "1");
        assert!(desktop(&app, "to-do", true).contains("\nExec=to-do\nIcon=com.example.todo\n"));
        assert_eq!(mime_types(&app), None);
        app.url_schemes = vec!["todo".into()];
        app.file_types = vec![FileType {
            name: "List & more".into(),
            extensions: vec!["todo".into()],
            mime: "application/x-todo".into(),
            is_own: true,
            ..FileType::default()
        }];
        let text = desktop(&app, "to-do", false);
        assert!(text.contains("\nExec=to-do %U\n") && !text.contains("Icon"));
        assert!(text.contains("\nMimeType=application/x-todo;x-scheme-handler/todo;\n"));
        let types = mime_types(&app).unwrap();
        assert!(types.contains("List &amp; more") && types.contains("*.todo"));
    }

    #[test]
    fn packages_do_not_take_the_place_of_others() {
        let program = Program {
            path: "time".into(),
            system: crate::System::Linux,
            arch: Arch::X86_64,
            oldest: None,
            data: b"program".to_vec(),
        };
        let mut app = App {
            license: "Free".into(),
            ..App::new("Time", "com.example.Time", "2.0")
        };
        let lib = "usr/lib/com.example.time/time";
        assert_eq!(
            (package(&app).as_str(), &*place(&app)),
            ("com.example.time", lib)
        );
        let exec = format!("/{lib}");
        let tree = usr(&app, &program, None, &exec).unwrap();
        assert!(tree.0.contains_key(lib));
        assert!(!tree.0.keys().any(|p| p.starts_with("usr/bin")));
        let entry = &tree.0["usr/share/applications/com.example.Time.desktop"];
        let Node::File { data, .. } = entry else {
            panic!("a link");
        };
        assert!(
            str::from_utf8(data)
                .unwrap()
                .contains("\nExec=/usr/lib/com.example.time/time\n")
        );

        app.has_console = true;
        let tree = usr(&app, &program, None, &exec).unwrap();
        let Node::Link(to) = &tree.0["usr/bin/time"] else {
            panic!("a file");
        };
        assert_eq!(to, "../lib/com.example.time/time");
    }

    #[test]
    fn an_appimage_begins_with_a_program_and_has_its_notices() {
        let app = App::new("To-do", "com.example.todo", "1");
        let program = Program {
            path: "todo".into(),
            system: crate::System::Linux,
            arch: Arch::Arm64,
            oldest: None,
            data: b"program".to_vec(),
        };
        let folder = crate::tool::Folder::new().unwrap();
        let make = || {
            let options = Options::default();
            let start = b"start".to_vec();
            let made = image(
                &app,
                &program,
                None,
                start,
                "aarch64",
                &options,
                folder.path(),
            );
            let made = made.unwrap();
            (std::fs::read(&made.path).unwrap(), made)
        };
        let (data, made) = make();
        assert!(data.starts_with(b"starthsqs"));
        assert_eq!((data, made.clone()), make());
        let notices =
            |p: &crate::Part| p.name == "usr/share/doc/com.example.todo/copyright-appimage";
        assert!(made.parts.iter().any(notices));
    }
}
