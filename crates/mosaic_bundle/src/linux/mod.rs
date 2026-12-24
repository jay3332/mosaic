//! Packages for Linux: Debian's, and AppImage.

mod needs;
mod runtime;
mod squashfs;
mod tar;

use crate::icon::Icon;
use crate::tree::Tree;
use crate::xml::escape;
use crate::zip::gzip;
use crate::{App, Arch, Error, Options, Package, Program};
use needs::Needs;
use std::path::Path;

/// What Mosaic loads when a program with a window runs, if it is there: for windows, for painting with a graphics card, for the network and for
/// messages. And letters, without which all text is boxes. A desktop has these, but not every small installation.
const LOADED: &str = "libwayland-client0, libwayland-cursor0, libxkbcommon0, libx11-6, libx11-xcb1, libxcb1, libxcb-present0, libxcursor1, \
                      libxext6, libxi6, libegl1, libgles2, libwayland-egl1, libdbus-1-3, \
                      libcurl4t64 | libcurl4 | libcurl3t64-gnutls | libcurl3-gnutls, fonts-dejavu-core | fonts-noto-core, xdg-desktop-portal";

/// Without one of these there is no window.
const WINDOWS: &str = "libx11-6 | libwayland-client0";

/// The name of the package. The command could be the name of one of Debian's own, which `apt` would then replace, or be replaced by.
fn package(app: &App) -> String {
    app.id.to_ascii_lowercase()
}

/// Where the program is.
fn place(app: &App) -> String {
    format!("usr/lib/{}/{}", package(app), app.command)
}

/// The folders of `/usr`: the program, its files, the entry in menus, icons and licenses.
fn usr(
    app: &App,
    files: &[(&str, Vec<u8>)],
    program: &Program,
    icon: Option<&Icon>,
    exec: &str,
) -> Result<Tree, Error> {
    let mut tree = Tree::default();
    // Files are beside the program, as on Windows.
    let folder = format!("usr/lib/{}", package(app));
    for (file, data) in files {
        tree.given(format!("{folder}/{file}"), data.clone());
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
    if let Some(types) = mime_types(app, icon.is_some()) {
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
fn mime_types(app: &App, has_icon: bool) -> Option<String> {
    let mut out = String::new();
    for kind in app.file_types.iter().filter(|t| t.is_own) {
        out.push_str(&format!(
            "  <mime-type type=\"{}\">\n    <comment>{}</comment>\n",
            escape(&kind.mime),
            escape(&kind.name)
        ));
        if has_icon {
            out.push_str(&format!("    <icon name=\"{}\"/>\n", app.id));
        }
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
    let files = app.read_files()?;
    let needs = programs.iter().map(|p| Needs::new(app, &files, p));
    let needs = needs.collect::<Result<Vec<_>, _>>()?;
    needs::check_entries(app, &needs)?;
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
        let mut tree = usr(
            app,
            &files,
            program,
            icon.as_ref(),
            &format!("/{}", place(app)),
        )?;
        let licenses = app.licenses();
        if !licenses.is_empty() {
            tree.file(format!("usr/share/doc/{name}/copyright"), licenses);
        }
        let parts = tree.parts();
        let size: u64 = parts.iter().map(|p| p.size).sum();
        let mut control = Tree::default();
        let mut depends = needs.depends(app)?;
        if !app.has_console && !depends.iter().any(|d| d == WINDOWS) {
            depends.push(WINDOWS.to_owned());
        }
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
    let files = app.read_files()?;
    let needs = Needs::new(app, &files, program)?;
    let mut tree = usr(app, &files, program, icon, &app.command)?;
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
    let (glibc, libraries) = (needs.glibc()?, needs.libraries());
    let package = Package {
        glibc,
        libraries,
        ..crate::write(path, &data, parts)?
    };
    crate::tree::make_program(&package.path, true).map_err(|e| Error::file(&package.path, e))?;
    Ok(package)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FileType;
    use crate::program::sample::Sample;
    use crate::tree::Node;

    #[test]
    fn menus_learn_what_it_opens() {
        let mut app = App::new("To-do", "com.example.todo", "1");
        assert!(desktop(&app, "to-do", true).contains("\nExec=to-do\nIcon=com.example.todo\n"));
        assert_eq!(mime_types(&app, true), None);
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
        let types = mime_types(&app, true).unwrap();
        assert!(types.contains("List &amp; more") && types.contains("*.todo"));
        let icon = "<icon name=\"com.example.todo\"/>";
        assert!(types.contains(icon));
        assert!(!mime_types(&app, false).unwrap().contains("<icon"));
        app.file_types[0].is_own = false;
        assert_eq!(mime_types(&app, true), None);
    }

    #[test]
    fn what_is_loaded_later_is_named_too() {
        let program = Program {
            path: "program".into(),
            system: crate::System::Linux,
            arch: Arch::X86_64,
            oldest: None,
            data: Sample::default().file(),
        };
        let folder = crate::tool::Folder::new().unwrap();
        for has_console in [false, true] {
            let app = App {
                email: "a@example.com".into(),
                has_console,
                ..App::new("Time", "com.example.time", "1")
            };
            let made = deb(&app, &[&program], &Options::default(), folder.path()).unwrap();
            let made = std::fs::read(&made[0].path).unwrap();
            // After the first member, and the heads of the second and of gzip.
            let control = miniz_oxide::inflate::decompress_to_vec(&made[8 + 64 + 60 + 10..]);
            let control = control.unwrap_or_else(|e| e.output);
            let control = String::from_utf8_lossy(&control);
            for field in [
                "\nDepends: libx11-6 | libwayland-client0\n",
                "\nRecommends: ",
                " fonts-dejavu-core | ",
                " libcurl4t64 | ",
            ] {
                assert_eq!(control.contains(field), !has_console, "{field}");
            }
        }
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
        let tree = usr(&app, &[], &program, None, &exec).unwrap();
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
        let tree = usr(&app, &[], &program, None, &exec).unwrap();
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
            data: Sample {
                libraries: &["libc.so.6", "libbz2.so.1.0"],
                versions: &[("libc.so.6", "GLIBC_2.39")],
                ..Sample::default()
            }
            .file(),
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
        assert_eq!(made.glibc, Some((2, 39)));
        assert_eq!(made.libraries, ["libbz2.so.1.0"]);
        assert_eq!((data, made.clone()), make());
        let notices =
            |p: &crate::Part| p.name == "usr/share/doc/com.example.todo/copyright-appimage";
        assert!(made.parts.iter().any(notices));
    }
}
