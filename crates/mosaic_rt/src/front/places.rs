//! Places in the program that come from outside of it: from whoever starts it, as in `notes /notes/7`, and from the system, which starts it for
//! an address with a scheme of its own, as in `notes:/notes/7`, or gives it to the program that runs.

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int};
use std::path::Path;

use mosaic_abi::Address;

use crate::runtime::Main;
use crate::turns;

/// They wait for the first window.
static WAITING: Main<RefCell<Vec<String>>> = Main::new(RefCell::new(Vec::new()));

/// The place that an address means which the system has for this program. `None` for files, which begin with `/` there too, and for addresses that
/// belong to other programs.
fn place_in(address: &str) -> Option<String> {
    let (scheme, rest) = address.split_once(':')?;
    // One letter is a drive of Windows.
    let is_scheme = scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    let is_own = is_scheme
        && !Address::is_outside(address)
        && !["file", "content"]
            .iter()
            .any(|other| scheme.eq_ignore_ascii_case(other));
    // Nobody has a server for it, so whatever follows is the place, however many slashes there are: `notes://notes/7` is `/notes/7`.
    is_own.then(|| format!("/{}", rest.trim_start_matches('/')))
}

/// The same for an argument, which can also be the place itself. Files that a program is started for are arguments as well.
fn place_of_argument(argument: &str) -> Option<String> {
    if argument.starts_with('/') && !Path::new(argument).is_file() {
        return Some(argument.to_owned());
    }
    place_in(argument)
}

/// Looks for a place in the arguments of the program.
///
/// # Safety
/// They are those of `main`.
pub(super) unsafe fn started_with(count: c_int, arguments: *const *const c_char) {
    if arguments.is_null() {
        return;
    }
    let all = (1..usize::try_from(count).unwrap_or(0)).filter_map(|at| {
        // SAFETY: there are `count` of them.
        let argument = unsafe { *arguments.add(at) };
        // SAFETY: each is a C string.
        (!argument.is_null()).then(|| unsafe { CStr::from_ptr(argument) })
    });
    let places = all.filter_map(|argument| place_of_argument(argument.to_str().ok()?));
    WAITING.borrow_mut().extend(places);
}

/// The system has these addresses for the program.
#[cfg(feature = "desktop")]
pub(super) fn arrived(addresses: &[String]) {
    let places = addresses.iter().filter_map(|address| place_in(address));
    WAITING.borrow_mut().extend(places);
}

/// Shows the places that have come, in the first window, which is there now.
pub(super) fn show() {
    for place in WAITING.take() {
        turns::open_place(0, &place);
    }
}

#[cfg(test)]
mod tests {
    use super::{place_in, place_of_argument};

    #[test]
    fn places_from_outside() {
        for (address, place) in [
            ("notes:/notes/7", Some("/notes/7")),
            ("notes:///notes/7?as=list", Some("/notes/7?as=list")),
            ("notes://notes/7", Some("/notes/7")),
            ("com.example.notes:", Some("/")),
            ("/home/me/list.todo", None),
            ("file:///home/me/list.todo", None),
            ("content://a/b", None),
            ("https://example.com/notes/7", None),
            ("MAILTO:a@b.c", None),
            ("C:\\lists\\a.todo", None),
            ("notes", None),
            ("not a scheme:/x", None),
        ] {
            assert_eq!(place_in(address).as_deref(), place, "{address}");
        }
        assert_eq!(place_of_argument("/notes/7").as_deref(), Some("/notes/7"));
        assert_eq!(
            place_of_argument("notes:/notes/7").as_deref(),
            Some("/notes/7")
        );
        let file = std::env::current_exe().expect("a test is a file");
        assert_eq!(place_of_argument(&file.to_string_lossy()), None);
        assert_eq!(place_of_argument("--fast"), None);
    }
}
