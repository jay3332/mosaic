//! What browsers open with a page that is installed: addresses that begin with one of the program's `schemes`, and files of its `file_types`. The build names
//! them in the manifest, and the script hears of them.

use mosaic_ir::{App, Program};

use crate::output::{Entry, Options};

/// The page that opens an address, for the manifest. Browsers put the address in the place of `%s`. Behind the `#`, no server hears of it.
pub const OPENED: &str = "./#opened=%s";

/// The schemes that pages can take by their own names: <https://html.spec.whatwg.org/multipage/system-state.html#safelisted-scheme>.
const SAFE: [&str; 24] = [
    "bitcoin",
    "ftp",
    "ftps",
    "geo",
    "im",
    "irc",
    "ircs",
    "magnet",
    "mailto",
    "matrix",
    "mms",
    "news",
    "nntp",
    "openpgp4fpr",
    "sftp",
    "sip",
    "sms",
    "smsto",
    "ssh",
    "tel",
    "urn",
    "webcal",
    "wtai",
    "xmpp",
];

/// What a scheme is called where a page takes it: `web+todo` for `todo`. All others but [`SAFE`] need this beginning, and only letters after it. `None` if
/// there is no such name, as for `com.example.todo`.
pub fn scheme_in_pages(scheme: &str) -> Option<String> {
    let is_word = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase());
    if SAFE.contains(&scheme) || scheme.strip_prefix("web+").is_some_and(is_word) {
        return Some(scheme.to_owned());
    }
    is_word(scheme).then(|| format!("web+{scheme}"))
}

/// The schemes of a program as its page takes them, each once.
pub fn schemes_in_pages(app: &App) -> Vec<String> {
    let mut found = Vec::new();
    for scheme in app.schemes.iter().filter_map(|s| scheme_in_pages(s)) {
        if !found.contains(&scheme) {
            found.push(scheme);
        }
    }
    found
}

/// Whether browsers can open something with the page of a program. Only a page with an icon can be installed, and none is while somebody works on it.
pub(crate) fn is_opened(program: &Program, options: &Options) -> bool {
    let is_opened = |app: &App| {
        app.icon.is_some() && !(app.file_types.is_empty() && schemes_in_pages(app).is_empty())
    };
    options.entry == Entry::App
        && options.is_release()
        && program.app.as_ref().is_some_and(is_opened)
}

#[cfg(test)]
mod tests {
    use super::scheme_in_pages;

    #[test]
    fn names_of_schemes() {
        for (scheme, name) in [
            ("todo", Some("web+todo")),
            ("web+todo", Some("web+todo")),
            ("mailto", Some("mailto")),
            ("com.example.todo", None),
            ("todo2", None),
            ("to-do", None),
            ("web+to-do", None),
            ("web+", None),
        ] {
            assert_eq!(scheme_in_pages(scheme).as_deref(), name, "{scheme}");
        }
    }
}
