//! What an app is, independent of the system.

use crate::Error;
use crate::decompose::decompose;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The description of an app. [`App::new`] fills in what most don't need.
#[derive(Clone, Debug, Default)]
pub struct App {
    /// The name that people see: `To-do`.
    pub name: String,
    /// The name by which systems know it, a domain backwards: `com.example.todo`. Packages with the same one replace each other. A hyphen
    /// becomes `_` on Android, which doesn't allow it.
    pub id: String,
    /// One to three numbers: `1.2.0`.
    pub version: String,
    /// Counts what is given to app stores, where every upload needs a higher number. At least 1.
    pub build: u32,
    /// The name of the program's file, without an ending. [`App::new`] makes it from the name. With `has_console`, a `.deb` makes it a command, and
    /// can't be installed next to a package that has the same one.
    pub command: String,
    /// What it is, in a few words, without a dot at the end.
    pub summary: String,
    /// What it is, in some sentences. The summary counts when this is empty.
    pub description: String,
    /// Who makes it. Windows and Debian show it.
    pub publisher: String,
    /// An address for mail, which packages for Debian have to name. Nothing is made up when it is empty.
    pub email: String,
    /// Its web site.
    pub website: String,
    /// `© 2026 Example`.
    pub copyright: String,
    /// Where menus and stores put it.
    pub category: Category,
    /// An SVG or PNG file, square, at best an SVG or with 1024 pixels. Text in an SVG has to be paths.
    pub icon: Option<Vec<u8>>,
    /// Red, green and blue behind the icon, for iOS and Android, whose icons have no transparent places. White without it, or the color of
    /// the icon's corner if that isn't transparent.
    pub icon_background: Option<[u8; 3]>,
    /// The languages of its interface, as in `en`, `de`, `pt-BR`. The first is the one that is used when none fits.
    pub languages: Vec<String>,
    /// Files that it opens.
    pub file_types: Vec<FileType>,
    /// Beginnings of addresses that it opens: `todo` for `todo:…`. For those that many programs open, such as `mailto`, people choose the app.
    pub url_schemes: Vec<String>,
    /// What it asks people for, each with the reason that they see. iOS and macOS show it, so it should be a sentence.
    pub permissions: Vec<(Permission, String)>,
    /// The license of the app itself. Part of every package, in front of the notices.
    pub license: String,
    /// The licenses of everything in the program that others have written.
    pub notices: String,
    /// Files that go with the program. Most programs need none, because Mosaic puts them into the program. Scripts and programs among them can be
    /// run on macOS and Linux.
    pub files: Vec<File>,
    /// Packages for Debian that it needs, apart from those whose libraries it is linked with. Those of common libraries are found by themselves,
    /// others get an entry with the name of the library: `libpng16.so.16=libpng16-16t64 | libpng16-16`.
    pub debian_depends: Vec<String>,
    /// Only for programs that work in a terminal. Windows and menus open one for it, and a `.deb` makes it a command.
    pub has_console: bool,
}

/// A file that goes with the program.
#[derive(Clone, Debug)]
pub struct File {
    /// Where it goes: a path with `/` below the program's folder on Windows and Linux, `Resources` on macOS, the app on iOS, and the assets on
    /// Android. All of them have to fit on every system, so upper and lower case don't make two names of one.
    pub name: String,
    /// Where it is now.
    pub path: PathBuf,
}

/// A kind of file that an app opens.
#[derive(Clone, Debug, Default)]
pub struct FileType {
    /// What people call it: `To-do list`.
    pub name: String,
    /// The endings of its names, without the dot.
    pub extensions: Vec<String>,
    /// Its MIME type: `application/x-todo`.
    pub mime: String,
    /// The app has invented it. Then the systems learn about it from the app, its icon is that of the app, and Windows opens it with the app for
    /// everybody. Said of a kind that others use too, such as `txt`, this takes it away from them, also when the app is removed.
    pub is_own: bool,
    /// Its Uniform Type Identifier, by which Apple's systems know it: `com.example.drawing`. Only iOS needs it, for what another app has
    /// invented. Common ones are known here. When it is empty, there is one that begins with that of this app.
    pub identifier: String,
}

/// Something for which an app needs the consent of the system or of the person who uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Permission {
    /// Reach other computers. Only Android wants to know.
    Internet,
    Camera,
    Microphone,
    /// The place of the device, as exact as it can.
    Location,
    Photos,
    Contacts,
    Calendars,
    Bluetooth,
    Notifications,
}

/// Where menus and stores put an app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Category {
    #[default]
    Utilities,
    Business,
    DeveloperTools,
    Education,
    Entertainment,
    Finance,
    Games,
    Graphics,
    Health,
    Music,
    News,
    Photography,
    Productivity,
    Reference,
    Social,
    Travel,
    Video,
    Weather,
}

impl Category {
    /// Its name for Apple's stores, and the categories of the menus of Linux.
    pub(crate) fn names(self) -> (&'static str, &'static str) {
        match self {
            Category::Utilities => ("utilities", "Utility;"),
            Category::Business => ("business", "Office;"),
            Category::DeveloperTools => ("developer-tools", "Development;"),
            Category::Education => ("education", "Education;"),
            Category::Entertainment => ("entertainment", "AudioVideo;Player;"),
            Category::Finance => ("finance", "Office;Finance;"),
            Category::Games => ("games", "Game;"),
            Category::Graphics => ("graphics-design", "Graphics;"),
            Category::Health => ("healthcare-fitness", "Utility;"),
            Category::Music => ("music", "AudioVideo;Audio;"),
            Category::News => ("news", "Network;News;"),
            Category::Photography => ("photography", "Graphics;Photography;"),
            Category::Productivity => ("productivity", "Office;"),
            Category::Reference => ("reference", "Education;Literature;"),
            Category::Social => ("social-networking", "Network;InstantMessaging;"),
            Category::Travel => ("travel", "Utility;Maps;"),
            Category::Video => ("video", "AudioVideo;Video;"),
            Category::Weather => ("weather", "Utility;"),
        }
    }

    /// Its number in Android's manifest, where there is one.
    pub(crate) fn android(self) -> Option<u32> {
        Some(match self {
            Category::Games => 0,
            Category::Music => 1,
            Category::Video | Category::Entertainment => 2,
            Category::Graphics | Category::Photography => 3,
            Category::Social => 4,
            Category::News => 5,
            Category::Travel => 6,
            Category::Productivity | Category::Business => 7,
            _ => return None,
        })
    }
}

impl App {
    /// An app with a command made from the name, in English, and everything else empty.
    pub fn new(name: &str, id: &str, version: &str) -> App {
        let mut command = String::new();
        let is_accent = |c: &char| ('\u{300}'..'\u{370}').contains(c);
        for c in decompose(name).chars().filter(|c| !is_accent(c)) {
            if c.is_ascii_alphanumeric() {
                command.push(c.to_ascii_lowercase());
            } else if !command.is_empty() && !command.ends_with('-') {
                command.push('-');
            }
        }
        let command = command.trim_end_matches('-');
        // Names in other scripts leave nothing.
        let command = match command.is_empty() {
            true => id.rsplit('.').next().unwrap_or("app").to_ascii_lowercase(),
            false => command.to_owned(),
        };
        App {
            name: name.to_owned(),
            id: id.to_owned(),
            version: version.to_owned(),
            build: 1,
            command,
            languages: vec!["en".to_owned()],
            ..App::default()
        }
    }

    /// The numbers of the version, zeros for those that aren't there.
    pub(crate) fn numbers(&self) -> [u16; 3] {
        let mut numbers = [0; 3];
        for (to, from) in numbers.iter_mut().zip(self.version.split('.')) {
            *to = from.parse().unwrap_or(0);
        }
        numbers
    }

    /// The license of the app and the notices of others in one text, empty when there are none.
    pub(crate) fn licenses(&self) -> String {
        let texts = [self.license.trim(), self.notices.trim()];
        let texts: Vec<&str> = texts.into_iter().filter(|t| !t.is_empty()).collect();
        match texts.is_empty() {
            true => String::new(),
            false => texts.join("\n\n----\n\n") + "\n",
        }
    }

    /// The name for files, where some signs aren't allowed.
    pub(crate) fn file_name(&self) -> String {
        let is_bad = |c: char| c.is_control() || "/\\:*?\"<>|".contains(c);
        let name: String = self
            .name
            .chars()
            .map(|c| if is_bad(c) { '-' } else { c })
            .collect();
        name.trim_matches([' ', '.']).to_owned()
    }

    /// Reads the files that go with it.
    pub(crate) fn read_files<'a>(&'a self) -> Result<Vec<(&'a str, Vec<u8>)>, Error> {
        let read = |f: &'a File| {
            let File { name, path } = f;
            let data = std::fs::read(path).map_err(|e| Error::file(path, e))?;
            Ok((name.as_str(), data))
        };
        self.files.iter().map(read).collect()
    }

    pub(crate) fn check(&self) -> Result<(), Error> {
        let wrong = |field, why: &str| Error::invalid(field, why);
        if self.file_name().is_empty() {
            return Err(wrong("name", "is empty"));
        }
        if self.name.chars().any(char::is_control) {
            return Err(wrong("name", "has signs that can't be shown"));
        }
        let is_part = |p: &str| {
            p.starts_with(|c: char| c.is_ascii_alphabetic())
                && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        };
        if !self.id.contains('.') || !self.id.split('.').all(is_part) || self.id.len() > 150 {
            let why = "has to be like `com.example.todo`: parts with dots between them, which begin with a letter and have only letters, digits \
                       and `-`";
            return Err(wrong("id", why));
        }
        let parts: Vec<&str> = self.version.split('.').collect();
        let is_number =
            |p: &&str| p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok();
        if parts.len() > 3 || !parts.iter().all(is_number) {
            let why = "has to be one to three numbers of at most 65535, like `1.2.0`";
            return Err(wrong("version", why));
        }
        if self.build == 0 || self.build > 2_100_000_000 {
            return Err(wrong("build", "has to be from 1 to 2100000000"));
        }
        let is_command = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
        if !self
            .command
            .starts_with(|c: char| c.is_ascii_alphanumeric())
            || !self.command.chars().all(is_command)
        {
            let why = "has to begin with a letter or digit and have only ASCII letters, digits, `-` and `_`";
            return Err(wrong("command", why));
        }
        // The start menu, the folder in which it is installed, and the program.
        for (field, name) in [
            ("name", self.file_name()),
            ("id", self.id.clone()),
            ("command", self.command.clone()),
        ] {
            if is_device(&name) {
                let made = match field {
                    "command" => ", which is made from the name if you don't give one",
                    _ => "",
                };
                let why = format!(
                    "is `{name}`{made}. That is a device on Windows, so no file can have this name"
                );
                return Err(wrong(field, &why));
            }
        }
        if self.command.len() > 100 {
            return Err(wrong("command", "has to have at most 100 letters"));
        }
        // These go into files where a line is a field.
        for (field, text) in [
            ("summary", &self.summary),
            ("publisher", &self.publisher),
            ("email", &self.email),
            ("website", &self.website),
            ("copyright", &self.copyright),
        ] {
            if text.chars().any(char::is_control) {
                return Err(wrong(field, "has to be one line"));
            }
        }
        if self.languages.is_empty() {
            return Err(wrong("languages", "is empty"));
        }
        let is_language = |l: &String| {
            let mut parts = l.split('-');
            let first = parts.next().unwrap_or("");
            (2..=3).contains(&first.len())
                && first.bytes().all(|b| b.is_ascii_lowercase())
                && parts.all(|p| {
                    (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric())
                })
        };
        if let Some(bad) = self.languages.iter().find(|l| !is_language(l)) {
            let why = format!("has `{bad}`, which isn't like `en` or `pt-BR`");
            return Err(wrong("languages", &why));
        }
        for kind in &self.file_types {
            let is_extension =
                |e: &String| !e.is_empty() && e.bytes().all(|b| b.is_ascii_alphanumeric());
            let is_mime = |c: char| c.is_ascii_alphanumeric() || "/.+-_".contains(c);
            if kind.extensions.is_empty() || !kind.extensions.iter().all(is_extension) {
                let why = "needs endings of letters and digits, without a dot";
                return Err(wrong("file_types", why));
            }
            if kind.mime.split('/').filter(|p| !p.is_empty()).count() != 2
                || !kind.mime.chars().all(is_mime)
            {
                let why = "needs a MIME type for each, like `application/x-todo`";
                return Err(wrong("file_types", why));
            }
            let is_part = |p: &str| {
                !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            };
            let identifier = &kind.identifier;
            if !identifier.is_empty()
                && !(identifier.contains('.') && identifier.split('.').all(is_part))
            {
                let why = "has an identifier that isn't like `com.example.drawing`";
                return Err(wrong("file_types", why));
            }
            if kind.name.trim().is_empty() || kind.name.chars().any(char::is_control) {
                return Err(wrong("file_types", "needs a name for each, in one line"));
            }
        }
        let is_scheme = |s: &String| {
            s.starts_with(|c: char| c.is_ascii_lowercase())
                && s.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+-.".contains(c))
        };
        if !self.url_schemes.iter().all(is_scheme) {
            let why =
                "has to have lower-case letters, digits, `+`, `-` and `.`, and begin with a letter";
            return Err(wrong("url_schemes", why));
        }
        // Names below which Windows keeps other things. The app would replace them for everybody.
        let is_class = |s: &String| s.ends_with("file") || CLASSES.contains(&s.as_str());
        if let Some(bad) = self.url_schemes.iter().find(|s| is_class(s)) {
            let why = format!("has `{bad}`, which means something else on Windows");
            return Err(wrong("url_schemes", &why));
        }
        let own = self.file_types.iter().filter(|t| t.is_own);
        let is_started = |e: &&String| STARTED.contains(&e.to_ascii_lowercase().as_str());
        if let Some(bad) = own.flat_map(|t| &t.extensions).find(is_started) {
            let why = format!(
                "says that the app has invented `{bad}`, which is a kind of program on Windows"
            );
            return Err(wrong("file_types", &why));
        }
        // What some systems take for the same: they don't tell apart upper and lower case, or two ways to write an accent.
        // Each letter for itself, because at the end of a word a sigma would become another one.
        let key = |path: &str| -> String {
            let path = decompose(path);
            path.chars().flat_map(char::to_lowercase).collect()
        };
        // What packages have at the place where the first part of a path is.
        let program = self.command.to_lowercase();
        let own = [
            &program,
            &format!("{program}.exe"),
            "licenses.txt",
            "appicon.icns",
            "assets.car",
            "info.plist",
            "pkginfo",
            "_codesignature",
            "embedded.mobileprovision",
        ];
        let mut known: BTreeMap<String, (&str, bool)> = BTreeMap::new();
        for file in &self.files {
            let is_good = |p: &str| {
                !p.is_empty()
                    && !p.starts_with('.')
                    && !p.ends_with(['.', ' '])
                    && !p.contains(|c: char| c.is_control() || "\\:*?\"<>|".contains(c))
                    // Linux takes 255 bytes, of which Debian's `dpkg` needs 9 while it installs.
                    && p.len() <= 246
            };
            if !file.name.split('/').all(is_good) {
                let why = format!(
                    "has `{}`, which isn't a path that every system allows",
                    file.name
                );
                return Err(wrong("files", &why));
            }
            if let Some(part) = file.name.split('/').find(|p| is_device(p)) {
                let why = format!("has `{}`, but `{part}` is a device on Windows", file.name);
                return Err(wrong("files", &why));
            }
            // An AppImage that unpacks itself has 1024 bytes for the path and the folder in front of it.
            if "usr/lib//".len() + self.id.len() + file.name.len() > 900 {
                let why = format!("has a path that is too long: `{}`", file.name);
                return Err(wrong("files", &why));
            }
            let first = file.name.split('/').next().unwrap_or_default();
            if own.contains(&key(first).as_str()) {
                let why = format!("has `{first}`, a name that packages need themselves");
                return Err(wrong("files", &why));
            }
            // The folders, and the file itself.
            let folders = file.name.match_indices('/').map(|(at, _)| (at, false));
            for (end, is_file) in folders.chain([(file.name.len(), true)]) {
                let path = &file.name[..end];
                let before = known.insert(key(path), (path, is_file));
                if let Some((other, was_file)) = before
                    && (is_file || was_file || other != path)
                {
                    let why = format!(
                        "has `{other}` and `{path}`, which can't be next to each other everywhere"
                    );
                    return Err(wrong("files", &why));
                }
            }
        }
        for one in &self.debian_depends {
            if one.trim().is_empty()
                || one.trim().ends_with('=')
                || one.contains(|c: char| c.is_control() || c == ',')
            {
                let why = "has to have one package in each entry";
                return Err(wrong("debian_depends", why));
            }
        }
        Ok(())
    }
}

const CLASSES: [&str; 17] = [
    "directory",
    "folder",
    "drive",
    "device",
    "applications",
    "appid",
    "clsid",
    "interface",
    "typelib",
    "installer",
    "mime",
    "protocols",
    "package",
    "unknown",
    "network",
    "wow6432node",
    "internetshortcut",
];

/// Endings of what Windows starts itself.
const STARTED: [&str; 10] = [
    "exe", "com", "bat", "cmd", "scr", "msi", "lnk", "reg", "pif", "dll",
];

/// Whether Windows takes this name of a file or folder for a device, with any ending. `mosaic_package` has the same rule.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let stem = stem.to_ascii_uppercase();
    let is_port = |port: &str| {
        let mut rest = stem.strip_prefix(port).unwrap_or_default().chars();
        let number = rest.next();
        number.is_some_and(|c| c.is_ascii_digit() || "¹²³".contains(c)) && rest.next().is_none()
    };
    ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&&*stem)
        || is_port("COM")
        || is_port("LPT")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_come_from_names() {
        let command = |name| App::new(name, "com.example.Thing", "1").command;
        assert_eq!(command("To-do List!"), "to-do-list");
        assert_eq!(command("Café Ü"), "cafe-u");
        assert_eq!(command("  A  "), "a");
        assert_eq!(command("予定"), "thing");
        App::new("予定", "com.example.Thing", "1.0")
            .check()
            .unwrap();
    }

    #[test]
    fn files_have_places_of_their_own() {
        let check = |names: &[&str]| {
            let file = |name: &&str| File {
                name: (*name).to_owned(),
                path: "x".into(),
            };
            let app = App {
                files: names.iter().map(file).collect(),
                ..App::new("To-do", "com.example.todo", "1.2.3")
            };
            match app.check() {
                Ok(()) => true,
                Err(Error::Invalid { field: "files", .. }) => false,
                other => panic!("{other:?}"),
            }
        };
        assert!(check(&[
            "a/x",
            "a/y",
            "ab",
            "data/Info.plist",
            "PrivacyInfo.xcprivacy",
            "con x.txt",
            "console.txt",
            "com10",
            "nullable/a"
        ]));
        // Bytes count, not letters.
        let long = |parts: usize, rest: usize| "x/".repeat(parts) + &"x".repeat(rest);
        let path = 900 - "usr/lib/com.example.todo/".len();
        assert!(check(&[&"x".repeat(246)]) && !check(&[&"x".repeat(247)]));
        assert!(check(&[&"予".repeat(82)]) && !check(&[&"予".repeat(83)]));
        assert!(check(&[&long(400, path - 800)]) && !check(&[&long(400, path - 799)]));
        for names in [
            ["a", "a"],
            ["ä.txt", "Ä.txt"],
            ["é.txt", "e\u{301}.txt"],
            ["data", "data/x.txt"],
            ["Data/a/x", "data/a"],
            ["ΟΔΟΣ.txt", "οδοσ.txt"],
            ["ΟΔΟΣ", "οδοσ"],
            ["Data/x.txt", "data/y.txt"],
            ["a/b/x", "a/B/y"],
        ] {
            assert!(!check(&names), "{names:?}");
            assert!(!check(&[names[1], names[0]]), "{names:?}");
        }
        for name in [
            "Licenses.txt",
            "To-Do",
            "to-do.exe",
            "to-do/x",
            "INFO.plist",
            "Assets.car/x",
            "CON",
            "con.txt",
            "a/nul/b.txt",
            "COM1",
            "lpt9.log",
            "COM¹",
            "CONIN$",
            "con .txt",
        ] {
            assert!(!check(&[name]), "{name}");
        }
    }

    #[test]
    fn what_no_package_can_hold_is_refused() {
        type Change = fn(&mut App);
        let cases: [(&str, Change); 23] = [
            ("name", |a| a.name = " . ".into()),
            ("id", |a| a.id = "todo".into()),
            ("id", |a| a.id = "com.1st.todo".into()),
            ("id", |a| a.id = "com.example.to\"do".into()),
            ("version", |a| a.version = "1.2-beta".into()),
            ("version", |a| a.version = "1.2.3.4".into()),
            ("version", |a| a.version = "+1".into()),
            ("version", |a| a.version = "70000".into()),
            ("build", |a| a.build = 0),
            ("command", |a| a.command = "../x".into()),
            ("name", |a| a.name = "nul".into()),
            ("id", |a| a.id = "aux.example.todo".into()),
            ("command", |a| a.command = "aux".into()),
            ("summary", |a| a.summary = "a\nDepends: b".into()),
            ("languages", |a| a.languages = vec!["English".into()]),
            ("url_schemes", |a| a.url_schemes = vec!["to do".into()]),
            ("url_schemes", |a| a.url_schemes = vec!["exefile".into()]),
            ("url_schemes", |a| a.url_schemes = vec!["clsid".into()]),
            ("file_types", |a| {
                a.file_types = vec![FileType {
                    name: "Program".into(),
                    extensions: vec!["EXE".into()],
                    mime: "application/x-a".into(),
                    is_own: true,
                    ..FileType::default()
                }]
            }),
            ("file_types", |a| a.file_types = vec![FileType::default()]),
            ("file_types", |a| {
                a.file_types = vec![FileType {
                    name: "Drawing".into(),
                    extensions: vec!["drawing".into()],
                    mime: "image/x-drawing".into(),
                    identifier: "a drawing".into(),
                    ..FileType::default()
                }]
            }),
            ("files", |a| {
                a.files = vec![File {
                    name: "../x".into(),
                    path: "x".into(),
                }]
            }),
            ("debian_depends", |a| a.debian_depends = vec!["a, b".into()]),
        ];
        for (field, change) in cases {
            let mut app = App::new("To-do", "com.example.todo", "1.2.3");
            app.check().unwrap();
            change(&mut app);
            match app.check() {
                Err(Error::Invalid { field: found, .. }) => assert_eq!(found, field),
                other => panic!("{field}: {other:?}"),
            }
        }
    }
}
