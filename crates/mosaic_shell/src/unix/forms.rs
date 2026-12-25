//! The clipboard in more forms than text. Only programs that ask for them have this code.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Weak};

use super::exchange::{self, Arrived, Copied, FILES, Keyed, Piece, TEXT};
use super::{Item, Native, Wake, uri};
use crate::clipboard::{self, Content, Form, Offer, Source};
use crate::event::{Notice, RequestId};

const HTML: &str = "text/html";
const PNG: &str = "image/png";
/// The files that file managers of GNOME, Xfce and Cinnamon paste: what to do with them, and their addresses.
const GNOME_FILES: &str = "x-special/gnome-copied-files";

pub(crate) fn offer_clipboard(backend: &mut Native, offers: Vec<Offer>) {
    let wake = backend.common().wake.clone();
    backend.copy(Rc::new(Offered::new(offers, wake)));
}

pub(crate) fn clipboard_forms(backend: &mut Native, request: RequestId) {
    backend.read_types(Box::new(move |types| {
        Item::Notice(Notice::ClipboardForms(request, forms(&types)))
    }));
}

pub(crate) fn read_clipboard_as(backend: &mut Native, request: RequestId, form: Form) {
    if !form.is_usable() {
        return backend
            .common()
            .notice(Notice::ClipboardContent(request, None));
    }
    let names: Vec<String> = match &form {
        Form::Text => TEXT.map(str::to_owned).to_vec(),
        Form::Html => vec![HTML.into()],
        Form::Png => vec![PNG.into()],
        Form::Files => exchange::files().map(str::to_owned).collect(),
        Form::Other(name) => vec![name.clone()],
    };
    let asked = names.clone();
    let answer = move |content| Item::Notice(Notice::ClipboardContent(request, content));
    let done = move |got: Option<(usize, Vec<u8>)>| {
        let got = got.filter(|(_, bytes)| !bytes.is_empty());
        let Some((index, bytes)) = got else {
            return Arrived::Told(answer(None));
        };
        let files = |files: Vec<_>| (!files.is_empty()).then_some(Content::Files(files));
        Arrived::Told(answer(match form {
            Form::Text => Some(Content::Text(exchange::decode(bytes))),
            Form::Html => Some(Content::Html(clipboard::read_html(&bytes))),
            Form::Png => clipboard::is_png(&bytes).then_some(Content::Png(bytes)),
            Form::Files if asked[index] == FILES => files(uri::files(&bytes)),
            Form::Files => {
                return Arrived::Keyed(Keyed {
                    key: exchange::decode(bytes),
                    done: Box::new(move |found| answer(files(found))),
                });
            }
            Form::Other(name) => Some(Content::Other(name, bytes)),
        }))
    };
    backend.read_as(names, Box::new(done));
}

/// What a program can ask for when these types are there.
fn forms(types: &[String]) -> Vec<Form> {
    // They are about the exchange, and not about what is there; or are text for programs that know nothing else.
    const NO_FORMS: [&str; 7] = [
        "TARGETS",
        "MULTIPLE",
        "TIMESTAMP",
        "SAVE_TARGETS",
        "DELETE",
        "COMPOUND_TEXT",
        exchange::FILE_TRANSFER,
    ];
    let mut forms = Vec::new();
    for name in types {
        let is = |other: &str| name.eq_ignore_ascii_case(other);
        let form = if TEXT.into_iter().any(is) {
            Form::Text
        } else if is(HTML) {
            Form::Html
        } else if is(PNG) {
            Form::Png
        } else if exchange::files().any(is) {
            Form::Files
        } else if NO_FORMS.into_iter().any(is)
            || is(GNOME_FILES)
            || name.starts_with("text/plain;")
            || name.starts_with(super::MARK)
        {
            continue;
        } else {
            Form::Other(name.clone())
        };
        if !forms.contains(&form) {
            forms.push(form);
        }
    }
    forms
}

/// One of the types of what we offer.
struct Type {
    name: String,
    /// The place of its form.
    offer: usize,
    /// The place of the first type with the same bytes.
    slot: usize,
}

/// What this program has copied.
struct Offered {
    offers: Vec<Offer>,
    types: Vec<Type>,
    /// What others are reading, for each type: more than one of them gets the same, and nothing is made twice at a time.
    given: RefCell<Vec<Weak<Piece>>>,
    wake: Arc<Wake>,
}

/// Something that a thread makes. When this is gone, it is made, or never will be.
struct Making {
    piece: Arc<Piece>,
    wake: Arc<Wake>,
}

impl Drop for Making {
    fn drop(&mut self) {
        // Only if there is nothing yet.
        let _ = self.piece.set(None);
        self.wake.nudge();
    }
}

impl Offered {
    fn new(offers: Vec<Offer>, wake: Arc<Wake>) -> Self {
        let mut types: Vec<Type> = Vec::new();
        for (offer, Offer { form, .. }) in offers.iter().enumerate() {
            let names = match form {
                Form::Text => &TEXT[..],
                Form::Html => &[HTML],
                Form::Png => &[PNG],
                Form::Files => &[FILES, GNOME_FILES],
                Form::Other(name) => &[&**name],
            };
            let first = types.len();
            for &name in names {
                if types.iter().all(|t| t.name != name) {
                    let own = *form != Form::Text;
                    types.push(Type {
                        name: name.to_owned(),
                        offer,
                        slot: if own { types.len() } else { first },
                    });
                }
            }
        }
        Self {
            given: RefCell::new(types.iter().map(|_| Weak::new()).collect()),
            offers,
            types,
            wake,
        }
    }
}

impl Copied for Offered {
    fn types(&self) -> Vec<&str> {
        self.types.iter().map(|t| &*t.name).collect()
    }

    fn give(&self, index: usize) -> Arc<Piece> {
        let Type { name, offer, slot } = &self.types[index];
        let mut given = self.given.borrow_mut();
        if let Some(piece) = given[*slot].upgrade() {
            return piece;
        }
        let piece = Arc::new(Piece::new());
        given[*slot] = Arc::downgrade(&piece);
        let offer = &self.offers[*offer];
        if let Source::Ready(content) = &offer.source {
            let _ = piece.set(Some(encode(name, content)));
        } else {
            let making = Making {
                piece: piece.clone(),
                wake: self.wake.clone(),
            };
            let (name, offer) = (name.clone(), offer.clone());
            let make = move || {
                let content = offer.content();
                let _ = making.piece.set(content.map(|c| encode(&name, &c)));
            };
            // Without a thread nobody gets anything, because `making` goes with the function.
            let _ = std::thread::Builder::new()
                .name("clipboard".into())
                .spawn(make);
        }
        piece
    }

    fn text(&self) -> Option<&str> {
        self.offers.iter().find_map(|offer| match &offer.source {
            Source::Ready(content) => match &**content {
                Content::Text(text) => Some(&**text),
                _ => None,
            },
            Source::Later(_) => None,
        })
    }
}

/// The bytes that other programs get for a type.
fn encode(name: &str, content: &Content) -> Vec<u8> {
    match content {
        Content::Text(text) => text.as_bytes().to_vec(),
        Content::Html(html) => clipboard::write_html(html),
        Content::Png(bytes) | Content::Other(_, bytes) => bytes.clone(),
        Content::Files(files) => {
            let address = |file| uri::encode(&std::path::absolute(file).unwrap_or_default());
            let addresses = files.iter().map(|f| address(Path::new(f)));
            if name == GNOME_FILES {
                let all: Vec<_> = std::iter::once("copy".into()).chain(addresses).collect();
                all.join("\n").into_bytes()
            } else {
                addresses
                    .flat_map(|a| [a, "\r\n".into()])
                    .collect::<String>()
                    .into_bytes()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn offered(offers: Vec<Offer>) -> Offered {
        Offered::new(offers, Arc::new(Wake::new().unwrap()))
    }

    fn made(piece: &Piece) -> Option<Vec<u8>> {
        piece.wait().clone()
    }

    #[test]
    fn each_form_has_its_names() {
        let what = offered(vec![
            Content::Html("<b>".into()).into(),
            Content::Text("ä".into()).into(),
            Content::Files(vec!["/a b".into(), "/c".into()]).into(),
            Content::Other("application/x-own".into(), vec![0, 1]).into(),
        ]);
        let types = what.types();
        assert_eq!(types.len(), 9);
        assert_eq!((types[0], types[1]), (HTML, TEXT[0]));
        let get = |name| made(&what.give(types.iter().position(|t| *t == name).unwrap()));
        assert!(get(HTML).unwrap().ends_with(b"<b>"));
        assert_eq!(get("STRING").unwrap(), "ä".as_bytes());
        assert_eq!(get(FILES).unwrap(), b"file:///a%20b\r\nfile:///c\r\n");
        assert_eq!(get(GNOME_FILES).unwrap(), b"copy\nfile:///a%20b\nfile:///c");
        assert_eq!(get("application/x-own").unwrap(), [0, 1]);
        assert_eq!(what.text(), Some("ä"));
        let names: Vec<_> = types.iter().map(|t| (*t).to_owned()).collect();
        let own = Form::Other("application/x-own".into());
        assert_eq!(forms(&names), [Form::Html, Form::Text, Form::Files, own]);
    }

    #[test]
    fn what_several_read_is_made_once() {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let make = || {
            MADE.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(50));
            Some(Content::Text("a".into()))
        };
        let what = offered(vec![Offer::later(Form::Text, make)]);
        assert_eq!(what.text(), None);
        let all: Vec<_> = (0..5).map(|i| what.give(i)).collect();
        assert!(all[0].get().is_none());
        assert!(all.iter().all(|piece| made(piece) == Some(b"a".to_vec())));
        assert_eq!(MADE.load(Ordering::Relaxed), 1);
        // Nobody holds it any more, so it doesn't stay in memory. The thread may still have it for a moment.
        drop(all);
        until_gone(&what);
        assert_eq!(made(&what.give(0)), Some(b"a".to_vec()));
        assert_eq!(MADE.load(Ordering::Relaxed), 2);
    }

    fn until_gone(what: &Offered) {
        while what.given.borrow()[0].upgrade().is_some() {
            std::thread::yield_now();
        }
    }

    #[test]
    fn what_cannot_be_made_is_nothing() {
        let what = offered(vec![
            Offer::later(Form::Png, || None),
            Offer::later(Form::Html, || Some(Content::Text("a".into()))),
        ]);
        assert_eq!(made(&what.give(0)), None);
        assert_eq!(made(&what.give(1)), None);
    }

    #[test]
    fn a_function_that_panics_leaves_nothing_behind() {
        let what = offered(vec![Offer::later(Form::Png, || panic!("on purpose"))]);
        assert_eq!(made(&what.give(0)), None);
    }

    #[test]
    fn names_of_the_exchange_are_no_forms() {
        let names = [
            "TARGETS",
            "TIMESTAMP",
            "text/plain;charset=UTF-8",
            "TEXT",
            "image/bmp",
        ];
        let names = names.map(str::to_owned);
        assert_eq!(forms(&names), [Form::Text, Form::Other("image/bmp".into())]);
        assert_eq!(forms(&[]), []);
    }
}
