//! What an app is, independent of the system.

use crate::icon::Icon;
use crate::{Error, Kind};
use mosaic_base::{Ask, decompose};
use std::collections::{BTreeMap, BTreeSet};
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
    /// These reasons in other languages of [`App::languages`], where they are said in another way.
    pub reasons: Vec<(String, Permission, String)>,
    /// Its sound goes on when nobody looks at it, as in a program for music. iOS and Android have to know. Stores ask what it is for, and refuse
    /// it to apps that don't need it.
    pub plays_in_background: bool,
    /// It reads texts aloud. Android lets only programs that say so find the voices.
    pub reads_aloud: bool,
    /// It shows notifications that lead to a place in it. Windows starts only programs for that whose installer has said how.
    pub has_places_in_notifications: bool,
    /// It puts pictures on the clipboard. On Android other apps read them from the app itself.
    pub copies_pictures: bool,
    /// Which of these it uses. An app for Android has only their classes, because stores look at what is in it. Without this it has all of them.
    pub java: Option<Vec<JavaPart>>,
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
    /// What has a service of its own, and its reason in the `app`.
    Ask(&'static Ask),
    Photos,
    Contacts,
    Calendars,
    Bluetooth,
    Notifications,
}

/// What Mosaic has in Java for Android, and only some programs need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JavaPart {
    /// The questions for the microphone and the camera.
    Asking,
    /// Gamepads.
    Gamepads,
    /// Where the device is.
    Location,
    /// Messages of the system.
    Notifications,
    /// Requests over the network.
    Requests,
    /// What controls sound from outside of the app.
    Sound,
    /// Texts that are read aloud.
    Speech,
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
        name.trim_matches(|c: char| is_empty(c) || c == '.')
            .to_owned()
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

    /// Everything that is wrong with the description, one mistake for each part of it. With kinds of packages, also what only these can't hold, and
    /// files that aren't there. [`bundle`](crate::bundle) stops at the first of them, so a program that takes long to compile should be checked
    /// before.
    pub fn check(&self, kinds: &[Kind]) -> Vec<Error> {
        let checks = [
            App::check_name,
            App::check_id,
            App::check_version,
            App::check_command,
            App::check_devices,
            App::check_texts,
            App::check_languages,
            App::check_types,
            App::check_schemes,
            App::check_permissions,
            App::check_files,
            App::check_debian,
        ];
        let mut all: Vec<Error> = checks.iter().filter_map(|c| c(self).err()).collect();
        let has = |kind| kinds.contains(&kind);
        let [major, minor, _] = self.numbers();
        if has(Kind::Msi) && (major > 255 || minor > 255) {
            let why = "can't be in an installer, whose first two numbers are at most 255";
            all.push(wrong("version", why));
        }
        // Without a part for the user, the whole path on Windows has 259 signs, with this in front.
        let length =
            |f: &File| r"C:\Program Files\\".len() + self.id.len() + f.name.encode_utf16().count();
        if let Some(file) = self
            .files
            .iter()
            .find(|f| has(Kind::Msi) && length(f) > 259)
        {
            let why = format!("has `{}`, a path that is too long for Windows", file.name);
            all.push(wrong("files", &why));
        }
        if has(Kind::Exe) && !self.files.is_empty() {
            let why = "don't fit into an `.exe`, which is only the program. An `.msi` has them";
            all.push(wrong("files", why));
        }
        if has(Kind::Deb) && self.email.is_empty() {
            let why = "is empty, and packages for Debian have to name an address";
            all.push(wrong("email", why));
        }
        if !kinds.is_empty() {
            let missing = |f: &File| Some(Error::file(&f.path, std::fs::metadata(&f.path).err()?));
            all.extend(self.files.iter().filter_map(missing));
            all.extend(Icon::new(self).err());
        }
        all
    }

    fn check_name(&self) -> Result<(), Error> {
        if self.file_name().is_empty() {
            return Err(wrong("name", "has nothing that can be seen"));
        }
        if self.file_name().len() > 200 {
            let why = "has to have at most 200 bytes, because files are called like this";
            return Err(wrong("name", why));
        }
        if self.name.chars().any(char::is_control) {
            return Err(wrong("name", "has signs that can't be shown"));
        }
        Ok(())
    }

    fn check_id(&self) -> Result<(), Error> {
        let is_part = |p: &str| {
            p.starts_with(|c: char| c.is_ascii_alphabetic())
                && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        };
        if !self.id.contains('.') || !self.id.split('.').all(is_part) || self.id.len() > 150 {
            let why = "has to be like `com.example.todo`: parts with dots between them, which begin with a letter and have only letters, digits \
                       and `-`";
            return Err(wrong("id", why));
        }
        Ok(())
    }

    fn check_version(&self) -> Result<(), Error> {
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
        Ok(())
    }

    fn check_command(&self) -> Result<(), Error> {
        let is_command = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
        if !self
            .command
            .starts_with(|c: char| c.is_ascii_alphanumeric())
            || !self.command.chars().all(is_command)
        {
            let why = "has to begin with a letter or digit and have only ASCII letters, digits, `-` and `_`";
            return Err(wrong("command", why));
        }
        if self.command.len() > 100 {
            return Err(wrong("command", "has to have at most 100 letters"));
        }
        Ok(())
    }

    fn check_devices(&self) -> Result<(), Error> {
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
        Ok(())
    }

    fn check_texts(&self) -> Result<(), Error> {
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
            if text.chars().count() > 1000 {
                return Err(wrong(field, "has to have at most 1000 letters"));
            }
            if !text.is_empty() && text.chars().all(is_empty) {
                return Err(wrong(field, "has nothing that can be seen"));
            }
        }
        Ok(())
    }

    fn check_languages(&self) -> Result<(), Error> {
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
        Ok(())
    }

    fn check_types(&self) -> Result<(), Error> {
        for kind in &self.file_types {
            let is_extension =
                |e: &String| !e.is_empty() && e.bytes().all(|b| b.is_ascii_alphanumeric());
            // As RFC 6838 allows them.
            let is_mime = |p: &str| {
                p.len() <= 127
                    && p.starts_with(|c: char| c.is_ascii_alphanumeric())
                    && p.chars()
                        .all(|c| c.is_ascii_alphanumeric() || ".+-_!#$&^".contains(c))
            };
            let is_whole = |m: &str| {
                m.split_once('/')
                    .is_some_and(|m| is_mime(m.0) && is_mime(m.1))
            };
            if kind.extensions.is_empty() || !kind.extensions.iter().all(is_extension) {
                let why = "needs endings of letters and digits, without a dot";
                return Err(wrong("file_types", why));
            }
            if !is_whole(&kind.mime) {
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
            if kind.name.chars().all(is_empty) || kind.name.chars().any(char::is_control) {
                return Err(wrong("file_types", "needs a name for each, in one line"));
            }
        }
        let extensions = self.file_types.iter().flat_map(|t| &t.extensions);
        let mut known = BTreeSet::new();
        for extension in extensions {
            if !known.insert(extension.to_ascii_lowercase()) {
                let why = format!("has the ending `{extension}` twice");
                return Err(wrong("file_types", &why));
            }
        }
        let own = self.file_types.iter().filter(|t| t.is_own);
        let is_started = |e: &&String| STARTED.contains(&e.to_ascii_lowercase().as_str());
        if let Some(bad) = own.flat_map(|t| &t.extensions).find(is_started) {
            let why = format!(
                "says that the app has invented `{bad}`, which is a kind of program on Windows"
            );
            return Err(wrong("file_types", &why));
        }
        Ok(())
    }

    fn check_schemes(&self) -> Result<(), Error> {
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
        let mut known = BTreeSet::new();
        if let Some(two) = self.url_schemes.iter().find(|s| !known.insert(*s)) {
            return Err(wrong("url_schemes", &format!("has `{two}` twice")));
        }
        // Names below which Windows keeps other things. The app would replace them for everybody.
        let is_class = |s: &String| s.ends_with("file") || CLASSES.contains(&s.as_str());
        if let Some(bad) = self.url_schemes.iter().find(|s| is_class(s)) {
            let why = format!("has `{bad}`, which means something else on Windows");
            return Err(wrong("url_schemes", &why));
        }
        Ok(())
    }

    fn check_permissions(&self) -> Result<(), Error> {
        for (i, (permission, reason)) in self.permissions.iter().enumerate() {
            if self.permissions[..i].iter().any(|p| p.0 == *permission) {
                let why = format!("has {permission:?} twice");
                return Err(wrong("permissions", &why));
            }
            // Nobody sees a reason for these two.
            let is_seen = !matches!(permission, Permission::Internet | Permission::Notifications);
            if is_seen && reason.chars().all(is_empty) {
                let why = format!(
                    "needs a reason for {permission:?}, which people see when they are asked"
                );
                return Err(wrong("permissions", &why));
            }
            if reason.chars().any(|c| c.is_control() && c != '\n') {
                let why = format!("has a reason for {permission:?} with signs that can't be shown");
                return Err(wrong("permissions", &why));
            }
        }
        Ok(())
    }

    fn check_files(&self) -> Result<(), Error> {
        // What some systems take for the same: they don't tell apart upper and lower case, or two ways to write an accent.
        // By way of the large letters, because `ß` and `ss` are one name on a Mac, and a sigma has two small forms.
        // Only the Turkish `ı` isn't the same as `i`.
        let key = |path: &str| -> String {
            let path = decompose(path);
            let mut key = String::new();
            for c in path.chars() {
                match c {
                    'ı' => key.push(c),
                    _ => key.extend(c.to_uppercase().flat_map(char::to_lowercase)),
                }
            }
            key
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
            let is_special = |c: char| c.is_control() || "\\:*?\"<>|".contains(c);
            let problem = |p: &str| {
                Some(match p {
                    "" => "has a part without a name".to_owned(),
                    _ if p.starts_with('.') => "has a part that begins with a dot".to_owned(),
                    _ if p.ends_with(['.', ' ']) => {
                        "has a part that ends with a dot or a space, which Windows leaves out"
                            .to_owned()
                    }
                    _ if is_device(p) => format!("has `{p}`, which is a device on Windows"),
                    // Linux takes 255, of which Debian's `dpkg` needs 9 while it installs.
                    _ if p.len() > 246 => "has a part with more than 246 bytes".to_owned(),
                    _ => {
                        let special = p.chars().find(|c| is_special(*c))?;
                        format!("has {special:?}, which Windows doesn't allow")
                    }
                })
            };
            // Systems allow about 1000 for all of it, with the folder in which the app is.
            let problem = match file.name.len() > 750 {
                true => Some("has more than 750 bytes".to_owned()),
                false => file.name.split('/').find_map(problem),
            };
            if let Some(problem) = problem {
                return Err(wrong(
                    "files",
                    &format!("has `{}`, but that {problem}", file.name),
                ));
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
        Ok(())
    }

    fn check_debian(&self) -> Result<(), Error> {
        for one in &self.debian_depends {
            // Without the name of a library in front.
            let package = crate::linux::package_of(one);
            if !package.split('|').all(|p| is_debian(p.trim())) {
                let why = format!(
                    "has `{one}`. An entry is like `foo`, `foo (>= 1.2) | bar` or `libfoo.so.1=libfoo1`"
                );
                return Err(wrong("debian_depends", &why));
            }
        }
        Ok(())
    }
}

fn wrong(field: &'static str, why: &str) -> Error {
    Error::invalid(field, why)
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

/// Signs that can't be seen: spaces of all kinds, and some letters without a shape.
fn is_empty(c: char) -> bool {
    c.is_whitespace()
        || c.is_control()
        || matches!(c, '\u{ad}' | '\u{115f}' | '\u{1160}' | '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{2064}')
        || matches!(c, '\u{2800}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}')
}

/// A package as the field `Depends` can name it: `foo`, `foo:any`, `foo (>= 1.2)`.
fn is_debian(text: &str) -> bool {
    let is_word = |t: &str, more: &str| {
        t.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || more.contains(c))
    };
    let (name, version) = match text.split_once('(') {
        Some((name, rest)) => (name.trim_end(), Some(rest)),
        None => (text, None),
    };
    let (name, arch) = name.split_once(':').unwrap_or((name, "any"));
    let is_version = |v: &str| {
        let v = v.trim();
        let number = ["<<", "<=", ">=", ">>", "="]
            .iter()
            .find_map(|o| v.strip_prefix(o));
        number.map(str::trim_start).is_some_and(|n| {
            n.starts_with(|c: char| c.is_ascii_alphanumeric())
                && n.chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".+~:-".contains(c))
        })
    };
    name.len() >= 2
        && !name.starts_with(['+', '-', '.'])
        && is_word(name, "+-.")
        && !arch.is_empty()
        && is_word(arch, "-")
        && version.is_none_or(|v| v.strip_suffix(')').is_some_and(is_version))
}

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

    fn first(app: &App) -> Result<(), Error> {
        app.check(&[]).into_iter().next().map_or(Ok(()), Err)
    }

    #[test]
    fn all_mistakes_are_named_at_once() {
        let app = App {
            command: "../x".into(),
            languages: Vec::new(),
            ..App::new("To-do", "com.example.todo", "256.0")
        };
        assert_eq!(app.check(&[]).len(), 2);
        assert_eq!(app.check(&[Kind::Msi]).len(), 3);
        // And there is no address.
        assert_eq!(app.check(&[Kind::Deb]).len(), 3);
        assert_eq!(app.check(&[Kind::Msi, Kind::Deb]).len(), 4);
        let long = File {
            name: "x/".repeat(115) + "x",
            path: "there is none".into(),
        };
        let app = App {
            files: vec![long],
            ..App::new("To-do", "com.example.todo", "1")
        };
        assert!(app.check(&[]).is_empty());
        let found = app.check(&[Kind::Msi]);
        assert!(
            matches!(found[..], [Error::Invalid { .. }, Error::File(..)]),
            "{found:?}"
        );
        assert_eq!(app.check(&[Kind::MacApp]).len(), 1);
    }

    #[test]
    fn commands_come_from_names() {
        let command = |name| App::new(name, "com.example.Thing", "1").command;
        assert_eq!(command("To-do List!"), "to-do-list");
        assert_eq!(command("Café Ü"), "cafe-u");
        assert_eq!(command("  A  "), "a");
        assert_eq!(command("予定"), "thing");
        first(&App::new("予定", "com.example.Thing", "1.0")).unwrap();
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
            match first(&app) {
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
            "nullable/a",
            "ı",
            "i"
        ]));
        // Bytes count, not letters.
        let long = |rest: usize| "x/".repeat(300) + &"x".repeat(rest);
        assert!(check(&[&"x".repeat(246)]) && !check(&[&"x".repeat(247)]));
        assert!(check(&[&"予".repeat(82)]) && !check(&[&"予".repeat(83)]));
        assert!(check(&[&long(150)]) && !check(&[&long(151)]));
        for names in [
            ["a", "a"],
            ["ä.txt", "Ä.txt"],
            ["é.txt", "e\u{301}.txt"],
            ["data", "data/x.txt"],
            ["Data/a/x", "data/a"],
            ["ΟΔΟΣ.txt", "οδοσ.txt"],
            ["ΟΔΟΣ", "οδοσ"],
            ["οδος", "οδοσ"],
            ["ß.txt", "SS.txt"],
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
    fn names_have_something_to_see() {
        let is_good = |name: &str| first(&App::new(name, "com.example.todo", "1")).is_ok();
        for name in [
            "\u{a0}",
            "\u{200b}",
            "\u{3164}",
            " .\u{2003}. ",
            &"x".repeat(201),
        ] {
            let app = App {
                command: "todo".into(),
                ..App::new(name, "com.example.todo", "1")
            };
            let made = first(&app);
            assert!(
                matches!(made, Err(Error::Invalid { field: "name", .. })),
                "{name:?}"
            );
        }
        assert!(is_good("予定") && is_good("a"));
        let app = App::new("\u{a0}To-do\u{200b}", "com.example.todo", "1");
        assert_eq!(app.file_name(), "To-do");
    }

    #[test]
    fn messages_say_what_is_wrong_with_a_path() {
        for (name, why) in [
            (".a", "begins with a dot"),
            ("a:b", "':'"),
            ("a /b", "ends with"),
            ("a//b", "without a name"),
            ("a/nul.txt", "device"),
        ] {
            let mut app = App::new("To-do", "com.example.todo", "1");
            app.files = vec![File {
                name: name.into(),
                path: "x".into(),
            }];
            let error = first(&app).unwrap_err().to_string();
            assert!(error.contains(why) && error.contains(name), "{error}");
        }
    }

    #[test]
    fn only_what_debian_understands_is_passed_on() {
        for good in [
            "foo",
            "foo (>= 1.0)",
            "foo | bar",
            "foo:any",
            "libc6 (>> 1:2.3~rc1-4+b1) | g++",
            "libfoo.so.1=libfoo1 | libfoo1t64 (= 1)",
        ] {
            let package = crate::linux::package_of(good);
            assert!(package.split('|').all(|p| is_debian(p.trim())), "{good}");
        }
        for bad in [
            "!!! ???",
            "bar; rm",
            "foo (>= x y)",
            "foo [amd64]",
            "foo <!nocheck>",
            "Foo",
            "foo (1.0)",
            "foo (>= 1.0",
            "foo |",
            "",
            "libfoo.so.1=",
        ] {
            let package = crate::linux::package_of(bad);
            assert!(!package.split('|').all(|p| is_debian(p.trim())), "{bad}");
        }
    }

    #[test]
    fn what_is_there_twice_or_has_no_reason_is_refused() {
        let check = |permissions: &[(Permission, &str)], types: &[&[&str]]| {
            let kind = |extensions: &&[&str]| FileType {
                name: "A".into(),
                extensions: extensions.iter().map(|e| (*e).to_owned()).collect(),
                mime: "image/svg+xml".into(),
                ..FileType::default()
            };
            let app = App {
                permissions: permissions.iter().map(|p| (p.0, p.1.to_owned())).collect(),
                file_types: types.iter().map(kind).collect(),
                ..App::new("To-do", "com.example.todo", "1")
            };
            match first(&app) {
                Ok(()) => "",
                Err(Error::Invalid { field, .. }) => field,
                other => panic!("{other:?}"),
            }
        };
        let asked = Permission::Ask(Ask::of_service("camera").unwrap());
        let camera = (asked, "To see\nyou.");
        let quiet = [(Permission::Internet, ""), (Permission::Notifications, "")];
        assert_eq!(
            check(&[camera, quiet[0], quiet[1]], &[&["a", "b"], &["c"]]),
            ""
        );
        for bad in [
            &[camera, camera][..],
            &[(asked, "")],
            &[(Permission::Photos, " ")],
            &[(Permission::Photos, "a\0")],
        ] {
            assert_eq!(check(bad, &[]), "permissions");
        }
        for bad in [&[&["hello"][..], &["hello"]][..], &[&["hello", "HELLO"]]] {
            assert_eq!(check(&[], bad), "file_types");
        }
    }

    #[test]
    fn mime_types_have_two_parts() {
        let check = |mime: &str| {
            let mut app = App::new("To-do", "com.example.todo", "1");
            app.file_types = vec![FileType {
                name: "A".into(),
                extensions: vec!["a".into()],
                mime: mime.into(),
                ..FileType::default()
            }];
            first(&app).is_ok()
        };
        assert!(check("application/vnd.example.todo+json") && check("image/svg+xml"));
        for bad in ["../..", "/a//b/", "a/b/c", "a/", ".a/b", "a", "a/b c"] {
            assert!(!check(bad), "{bad}");
        }
    }

    #[test]
    fn what_no_package_can_hold_is_refused() {
        type Change = fn(&mut App);
        let cases: [(&str, Change); 25] = [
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
            ("url_schemes", |a| {
                a.url_schemes = vec!["todo".into(), "todo".into()]
            }),
            ("copyright", |a| a.copyright = "x".repeat(1001)),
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
            first(&app).unwrap();
            change(&mut app);
            match first(&app) {
                Err(Error::Invalid { field: found, .. }) => assert_eq!(found, field),
                other => panic!("{field}: {other:?}"),
            }
        }
    }
}
