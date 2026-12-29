//! Places and files that come from outside of the program: from whoever starts it, as in `notes /notes/7`, and from the system, which starts it for
//! an address with a scheme of its own, as in `notes:/notes/7`, or for a file, or gives them to the program that runs.
//!
//! Anybody can have the system open an address. So everything is checked here, whoever has looked at it before.

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int};
use std::path::{Path, PathBuf};

use crate::abi::App;
use crate::core::{free_texts, give_list, give_new};
use crate::runtime::Main;
use crate::turns;

/// What the system wants to see in the program.
#[derive(Clone, Debug, PartialEq)]
enum Arrival {
    Place(String),
    /// The paths of files that were opened together.
    Files(Vec<String>),
}

/// Who has given the addresses.
#[derive(Clone, Copy, PartialEq)]
enum Source {
    /// They are the arguments of the program. There, the place itself is one too, and a file can stand as in any command.
    Arguments,
    System,
}

/// They wait for the first window.
static WAITING: Main<RefCell<Vec<(Source, Arrival)>>> = Main::new(RefCell::new(Vec::new()));

/// What has come while the program could still end for a wish from before: somebody wanted to close its window, and something in it has kept that from
/// happening, probably to ask first.
#[cfg(feature = "desktop")]
#[derive(Default)]
struct Doubtful {
    /// The window has been opened, and the session goes on.
    is_running: bool,
    is_asked: bool,
    all: Vec<Arrival>,
}

#[cfg(feature = "desktop")]
static DOUBTFUL: Main<RefCell<Doubtful>> = Main::new(RefCell::new(Doubtful {
    is_running: false,
    is_asked: false,
    all: Vec::new(),
}));

/// The program begins, or the whole session ends.
#[cfg(feature = "desktop")]
pub(super) fn is_running(is_running: bool) {
    DOUBTFUL.borrow_mut().is_running = is_running;
}

/// Somebody wants to close a window, and `is_kept` says whether the program keeps it. Whoever does that has seen what has come before.
#[cfg(feature = "desktop")]
pub(super) fn closing(is_kept: bool) {
    let mut doubtful = DOUBTFUL.borrow_mut();
    doubtful.is_asked = is_kept;
    doubtful.all.clear();
}

/// What nobody can have seen when the program is over, as arguments for another start: another program has handed it over, and doesn't start itself any
/// more. Never what this one was started for, or it could go on forever.
#[cfg(feature = "desktop")]
pub(super) fn unseen(app: &App) -> Vec<String> {
    let doubtful = DOUBTFUL.take();
    if !doubtful.is_running {
        return Vec::new();
    }
    let late = WAITING.take().into_iter();
    let late = late.filter(|(from, _)| *from == Source::System);
    let mut all = doubtful.all;
    all.extend(late.map(|(_, arrival)| arrival));
    arguments(app.scheme(), all)
}

/// Nothing counts behind an address, and of several, the last one is what would be shown.
#[cfg(feature = "desktop")]
fn arguments(scheme: Option<&str>, all: Vec<Arrival>) -> Vec<String> {
    let (places, files): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|arrival| matches!(arrival, Arrival::Place(_)));
    let mut left = addresses(scheme, &files);
    left.extend(addresses(scheme, &places).pop());
    left
}

/// Starts the program again.
#[cfg(feature = "desktop")]
pub(super) fn start_again(arguments: &[String]) {
    // An AppImage is unpacked at a place that is gone with the program.
    let image = std::env::var_os("APPIMAGE").filter(|_| cfg!(target_os = "linux"));
    let program = image.map_or_else(std::env::current_exe, |image| Ok(image.into()));
    let started = program.and_then(|program| {
        std::process::Command::new(program)
            .args(arguments)
            .env_remove("XDG_ACTIVATION_TOKEN")
            .env_remove("DESKTOP_STARTUP_ID")
            .spawn()
    });
    if let Err(error) = started {
        let why =
            format!("what was opened last isn't shown, and the program can't start again: {error}");
        crate::stop::warn("platform.window", &why);
    }
}

/// The path of a `file:` address on this computer.
fn path_in(address: &str) -> Option<String> {
    let (scheme, rest) = address.split_once(':')?;
    if !scheme.eq_ignore_ascii_case("file") {
        return None;
    }
    let path = match rest.strip_prefix("//") {
        Some(rest) => {
            let (host, _) = rest.split_once('/')?;
            if !(host.is_empty() || host.eq_ignore_ascii_case("localhost")) {
                return None;
            }
            &rest[host.len()..]
        }
        None => rest,
    };
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let mut bytes = Vec::with_capacity(path.len());
    let mut left = path.as_bytes();
    while let [first, rest @ ..] = left {
        left = rest;
        if *first != b'%' {
            bytes.push(*first);
            continue;
        }
        let digits = std::str::from_utf8(rest.get(..2)?).ok()?;
        if !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        bytes.push(u8::from_str_radix(digits, 16).ok()?);
        left = &rest[2..];
    }
    let path = String::from_utf8(bytes).ok()?;
    // `file:///C:/lists/a.todo` on Windows.
    let is_drive =
        matches!(path.as_bytes(), [b'/', letter, b':', ..] if letter.is_ascii_alphabetic());
    let path = if cfg!(windows) && is_drive {
        &path[1..]
    } else {
        &path
    };
    (Path::new(path).is_absolute() && !path.contains('\0')).then(|| path.to_owned())
}

/// The path of a file that is given in one of the ways that systems have.
fn file_of(text: &str, from: Source) -> Option<String> {
    if let Some(path) = path_in(text) {
        return Some(path);
    }
    let path = Path::new(text);
    match from {
        Source::System => path.is_absolute().then(|| text.to_owned()),
        Source::Arguments if path.is_file() => {
            let path = std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(text));
            path.into_os_string().into_string().ok()
        }
        Source::Arguments => None,
    }
}

/// What these addresses mean for a program. `place_of` is [`App::place_of`].
fn understood<'a>(
    given: impl IntoIterator<Item = &'a str>,
    from: Source,
    place_of: impl Fn(&'a str) -> Option<&'a str>,
) -> Vec<Arrival> {
    let (mut all, mut files) = (Vec::new(), Vec::new());
    for text in given {
        if let Some(place) = place_of(text) {
            all.push(Arrival::Place(format!("/{place}")));
            // Windows starts programs with a line of text, so an address with a `"` in it can look like several arguments.
            if from == Source::Arguments {
                break;
            }
        } else if from == Source::Arguments && text.starts_with('/') && !Path::new(text).is_file() {
            all.push(Arrival::Place(text.to_owned()));
        } else {
            files.extend(file_of(text, from));
        }
    }
    if !files.is_empty() {
        all.push(Arrival::Files(files));
    }
    all
}

/// Looks for places and files in the arguments of the program.
///
/// # Safety
/// They are those of `main`.
pub(super) unsafe fn started_with(app: &App, count: c_int, arguments: *const *const c_char) {
    if arguments.is_null() {
        return;
    }
    let all = (1..usize::try_from(count).unwrap_or(0)).filter_map(|at| {
        // SAFETY: there are `count` of them.
        let argument = unsafe { *arguments.add(at) };
        // SAFETY: each is a C string.
        (!argument.is_null()).then(|| unsafe { CStr::from_ptr(argument) })
    });
    let all = all.filter_map(|argument| argument.to_str().ok());
    let all = understood(all, Source::Arguments, |text| app.place_of(text));
    let all = all.into_iter().map(|arrival| (Source::Arguments, arrival));
    WAITING.borrow_mut().extend(all);
}

/// The system has these addresses for the program.
#[cfg(feature = "desktop")]
pub(super) fn arrived(app: &App, addresses: &[String]) {
    let all = addresses.iter().map(String::as_str);
    let all = understood(all, Source::System, |text| app.place_of(text));
    let all = all.into_iter().map(|arrival| (Source::System, arrival));
    WAITING.borrow_mut().extend(all);
}

/// What the program was started for, as addresses for one that runs already: that one could be in another folder.
#[cfg(feature = "desktop")]
pub(super) fn to_hand_over(app: &App) -> Vec<String> {
    let waiting = WAITING.borrow();
    addresses(app.scheme(), waiting.iter().map(|(_, arrival)| arrival))
}

/// The same as text. A place gets a scheme, if the program has any.
#[cfg(feature = "desktop")]
fn addresses<'a>(scheme: Option<&str>, all: impl IntoIterator<Item = &'a Arrival>) -> Vec<String> {
    let mut texts = Vec::new();
    for arrival in all {
        match arrival {
            Arrival::Place(place) => {
                texts.extend(scheme.map(|scheme| format!("{scheme}:{place}")));
            }
            Arrival::Files(paths) => texts.extend(paths.iter().cloned()),
        }
    }
    texts
}

/// Gives what has come to the program, in the first window, which is there now.
pub(super) fn show() {
    for (from, arrival) in WAITING.take() {
        let is_seen = tell(&arrival);
        #[cfg(feature = "desktop")]
        if !is_seen && from == Source::System {
            let mut doubtful = DOUBTFUL.borrow_mut();
            if doubtful.is_asked {
                doubtful.all.push(arrival);
            }
        }
        #[cfg(not(feature = "desktop"))]
        let _ = (is_seen, from);
    }
}

/// Whether it has certainly reached somebody, or never will.
fn tell(arrival: &Arrival) -> bool {
    match arrival {
        Arrival::Place(place) => turns::arrive(0, place) != turns::Told::Goes,
        Arrival::Files(paths) => {
            let paths = give_list(paths.iter().map(|path| give_new(path)));
            // SAFETY: the list was made here, and is only lent.
            unsafe {
                let is_told = turns::arrive_files(0, paths);
                free_texts(paths);
                !is_told
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mosaic_abi::Address;

    use super::{Arrival, Source, path_in, understood};

    fn notes(given: &[&str], from: Source) -> Vec<Arrival> {
        let given = given.iter().copied();
        understood(given, from, |text| Address::of_program(text, ["notes"]))
    }

    fn place(path: &str) -> Arrival {
        Arrival::Place(path.to_owned())
    }

    #[test]
    fn places_from_outside() {
        for from in [Source::Arguments, Source::System] {
            for (address, path) in [
                ("notes:/notes/7", "/notes/7"),
                ("notes:///notes/7?as=list", "/notes/7?as=list"),
                ("notes:", "/"),
            ] {
                assert_eq!(notes(&[address], from), [place(path)], "{address}");
            }
            for address in [
                "other:/notes/7",
                "https://example.com/notes/7",
                "content://a/b",
                "file://example.com/a",
                "file:///a%zz",
                "file:///a%00b",
                "notes",
                "--fast",
                "",
            ] {
                assert!(notes(&[address], from).is_empty(), "{address}");
            }
        }
        assert_eq!(notes(&["/notes/7"], Source::Arguments), [place("/notes/7")]);
    }

    #[test]
    fn nothing_follows_an_address_among_arguments() {
        let file = std::env::current_exe().expect("a test is a file");
        let file = file.to_str().expect("a path in UTF-8");
        let given = ["notes:/a", file, "notes:/b"];
        assert_eq!(notes(&given, Source::Arguments), [place("/a")]);
        let files = Arrival::Files(vec![file.to_owned()]);
        assert_eq!(
            notes(&[file], Source::Arguments),
            std::slice::from_ref(&files)
        );
        assert_eq!(
            notes(&given, Source::System),
            [place("/a"), place("/b"), files]
        );
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn what_nobody_has_seen_starts_the_program_again() {
        let files = Arrival::Files(vec!["/a.todo".to_owned(), "/b.todo".to_owned()]);
        let all = vec![place("/a"), files.clone(), place("/b?c=d")];
        let left = super::arguments(Some("notes"), all);
        assert_eq!(left, ["/a.todo", "/b.todo", "notes:/b?c=d"]);
        assert_eq!(super::arguments(None, vec![place("/a")]).len(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn files_from_outside() {
        for (address, path) in [
            ("file:///home/me/list.todo", Some("/home/me/list.todo")),
            ("file://localhost/a%20b%C3%A9", Some("/a bé")),
            ("FILE:/a", Some("/a")),
            ("file:a", None),
            ("file:///a%ff", None),
            ("file:///a%4", None),
            ("file:///a%é", None),
        ] {
            assert_eq!(path_in(address).as_deref(), path, "{address}");
        }
        let given = ["/a.todo", "file:///b.todo"];
        let files = Arrival::Files(vec!["/a.todo".to_owned(), "/b.todo".to_owned()]);
        assert_eq!(notes(&given, Source::System), [files]);
    }
}
