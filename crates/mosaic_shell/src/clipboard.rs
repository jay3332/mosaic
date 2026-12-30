//! What can be on the clipboard besides text: the same thing in several forms at once.

use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(any(windows, target_os = "macos"))]
use crate::event::RequestId;

/// A form in which something is on the clipboard.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    /// Text without anything else.
    Text,
    /// A part of a page in HTML.
    Html,
    /// A picture.
    Png,
    /// Files and folders.
    Files,
    /// Any other, by the name of its type, such as `image/jpeg` or `application/x-example-notes`. A program that makes up a form of its own chooses a
    /// name in this way too, with its own in it. On all systems it is found again under the same name. Types without a name of this kind have the one
    /// that their system gives them, such as `Rich Text Format` on Windows. Names have at most 255 bytes, and no control characters: others are never
    /// there.
    Other(String),
}

impl Form {
    /// The one that a program pastes which takes files, text and pictures. Files come first, because some systems give their names as text. Text comes
    /// before a picture, because spreadsheets and word processors give both.
    pub fn to_paste(forms: &[Self]) -> Option<Self> {
        let wanted = [Self::Files, Self::Text, Self::Png];
        wanted.into_iter().find(|form| forms.contains(form))
    }

    /// Whether the systems can have it. Longer names would end the connection to a Wayland server, and Windows takes no more either.
    pub(crate) fn is_usable(&self) -> bool {
        let Self::Other(name) = self else {
            return true;
        };
        (1..=255).contains(&name.len()) && !name.contains(char::is_control)
    }
}

/// Something in one of these forms.
#[derive(Clone, PartialEq, Eq)]
pub enum Content {
    /// Text without anything else.
    Text(String),
    /// A part of a page in HTML, such as `<b>one</b> two`, or a whole one.
    Html(String),
    /// A picture, as the bytes of a PNG file.
    Png(Vec<u8>),
    /// Files and folders.
    Files(Vec<PathBuf>),
    /// Any other: the name of its type, and its bytes.
    Other(String, Vec<u8>),
}

impl Content {
    /// The form that it has.
    pub fn form(&self) -> Form {
        match self {
            Self::Text(_) => Form::Text,
            Self::Html(_) => Form::Html,
            Self::Png(_) => Form::Png,
            Self::Files(_) => Form::Files,
            Self::Other(name, _) => Form::Other(name.clone()),
        }
    }
}

/// Says how many bytes there are instead of all of them.
impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(text) => f.debug_tuple("Text").field(text).finish(),
            Self::Html(html) => f.debug_tuple("Html").field(html).finish(),
            Self::Png(bytes) => write!(f, "Png({} bytes)", bytes.len()),
            Self::Files(files) => f.debug_tuple("Files").field(files).finish(),
            Self::Other(name, bytes) => write!(f, "Other({name:?}, {} bytes)", bytes.len()),
        }
    }
}

/// One form of what [`Shell::offer_clipboard`](crate::Shell::offer_clipboard) puts on the clipboard: a [`Content`] that is there already, or one that
/// is made when somebody asks for it.
#[derive(Clone)]
pub struct Offer {
    pub(crate) form: Form,
    pub(crate) source: Source,
}

#[derive(Clone)]
pub(crate) enum Source {
    Ready(Arc<Content>),
    Later(Arc<dyn Fn() -> Option<Content> + Send + Sync>),
}

impl Offer {
    /// Something in this form that `make` makes when a program wants it, which may be never, or more than once. For what is large or takes long, such as
    /// a picture that still has to be drawn.
    ///
    /// It is called on another thread, so that windows go on meanwhile, except on macOS. It gives what was copied, and not what there is now: a copy of
    /// what it needs belongs to it. With none, or with another form than this, the other program gets nothing.
    ///
    /// Some systems want it at once, and then it is called right after the copy: iOS everything, macOS files, and Android files, text and HTML.
    pub fn later(form: Form, make: impl Fn() -> Option<Content> + Send + Sync + 'static) -> Self {
        Self {
            form,
            source: Source::Later(Arc::new(make)),
        }
    }

    /// Makes it now, on this thread.
    pub(crate) fn content(&self) -> Option<Arc<Content>> {
        match &self.source {
            Source::Ready(content) => Some(content.clone()),
            // Often the system has called us, which a mistake in the program mustn't reach.
            Source::Later(make) => catch_unwind(AssertUnwindSafe(|| make()))
                .ok()
                .flatten()
                .filter(|content| content.form() == self.form)
                .map(Arc::new),
        }
    }
}

/// The forms of these, each once.
#[cfg(any(target_vendor = "apple", target_os = "android"))]
pub(crate) fn forms_of(offers: &[Offer]) -> Vec<Form> {
    let mut forms = Vec::new();
    for offer in offers {
        if !forms.contains(&offer.form) {
            forms.push(offer.form.clone());
        }
    }
    forms
}

impl From<Content> for Offer {
    fn from(content: Content) -> Self {
        Self {
            form: content.form(),
            source: Source::Ready(Arc::new(content)),
        }
    }
}

impl fmt::Debug for Offer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.source {
            Source::Ready(content) => content.fmt(f),
            Source::Later(_) => write!(f, "{:?} later", self.form),
        }
    }
}

/// What the thread is told that has the clipboard, on Windows and macOS.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) enum Order {
    Offer(Vec<Offer>),
    /// Text, for the notice that is for text alone.
    Text(RequestId),
    Forms(RequestId),
    Read(RequestId, Form),
}

/// Tells the thread. Programs that only use text don't have the code behind it.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) type Board = std::rc::Rc<dyn Fn(Order)>;

/// More than anybody means to paste. Whoever offers more is broken, or means harm. Phones have less memory, and end programs that take too much of it.
pub(crate) const MAX_BYTES: usize = if cfg!(any(target_os = "android", target_os = "ios")) {
    64 << 20
} else {
    256 << 20
};

/// Goes before HTML, because many programs take it for Latin-1 otherwise. Chromium writes the same.
#[cfg(not(any(windows, target_os = "android")))]
const UTF_8: &str = r#"<meta http-equiv="content-type" content="text/html; charset=utf-8">"#;

/// HTML as other programs want it.
#[cfg(not(any(windows, target_os = "android")))]
pub(crate) fn write_html(html: &str) -> Vec<u8> {
    [UTF_8, html].concat().into_bytes()
}

/// HTML from another program. Some write UTF-16.
#[cfg(not(any(windows, target_os = "android")))]
pub(crate) fn read_html(bytes: &[u8]) -> String {
    let utf_16 = |unit: fn([u8; 2]) -> u16| {
        let units = bytes[2..].as_chunks::<2>().0.iter();
        let text = char::decode_utf16(units.map(|&two| unit(two)));
        text.map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    };
    let html: String = match bytes {
        [0xff, 0xfe, ..] => utf_16(u16::from_le_bytes),
        [0xfe, 0xff, ..] => utf_16(u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).into(),
    };
    let html = html.trim_end_matches('\0');
    html.strip_prefix(UTF_8).unwrap_or(html).to_owned()
}

/// Whether these bytes at least begin as a PNG file.
pub(crate) fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_made_later_has_the_form_that_was_promised() {
        let text = || Content::Text("a".into());
        let made = |form| Offer::later(form, move || Some(text())).content();
        assert_eq!(made(Form::Text).as_deref(), Some(&text()));
        assert_eq!(made(Form::Html), None);
        assert_eq!(Offer::from(text()).form, Form::Text);
        assert_eq!(Offer::later(Form::Png, || None).content(), None);
        assert_eq!(Offer::later(Form::Png, || panic!("a test")).content(), None);
    }

    #[test]
    fn what_is_pasted_first() {
        let first = |forms: &[Form]| Form::to_paste(forms);
        assert_eq!(
            first(&[Form::Text, Form::Png, Form::Files]),
            Some(Form::Files)
        );
        assert_eq!(
            first(&[Form::Png, Form::Html, Form::Text]),
            Some(Form::Text)
        );
        assert_eq!(first(&[Form::Html, Form::Png]), Some(Form::Png));
        assert_eq!(first(&[Form::Html, Form::Other("a/b".into())]), None);
    }

    #[test]
    fn names_that_no_system_takes() {
        let is_usable = |name: &str| Form::Other(name.into()).is_usable();
        assert!(Form::Text.is_usable() && is_usable("a") && is_usable(&"ä".repeat(127)));
        assert!(!is_usable("") && !is_usable(&"ä".repeat(128)) && !is_usable("a\0"));
    }

    #[test]
    fn long_contents_have_short_descriptions() {
        let other = Content::Other("a/b".into(), vec![0; 9]);
        assert_eq!(format!("{other:?}"), r#"Other("a/b", 9 bytes)"#);
        assert_eq!(
            format!("{:?}", Offer::from(other)),
            r#"Other("a/b", 9 bytes)"#
        );
        assert_eq!(
            format!("{:?}", Offer::later(Form::Png, || None)),
            "Png later"
        );
    }

    #[test]
    #[cfg(not(any(windows, target_os = "android")))]
    fn html_of_others() {
        let own = "<b>Grüße</b> 语";
        assert_eq!(read_html(&write_html(own)), own);
        assert_eq!(read_html(b"<i>a</i>\0"), "<i>a</i>");
        assert_eq!(read_html(b"\xef\xbb\xbf<i>"), "<i>");
        let units = own.encode_utf16();
        let little: Vec<u8> = units.clone().flat_map(u16::to_le_bytes).collect();
        let big: Vec<u8> = units.flat_map(u16::to_be_bytes).collect();
        assert_eq!(read_html(&[b"\xff\xfe", &*little].concat()), own);
        assert_eq!(read_html(&[b"\xfe\xff", &*big, b"x"].concat()), own);
        assert_eq!(read_html(b"\xff\xfe\x00\xd8"), "\u{fffd}");
        assert_eq!(read_html(b"\xff"), "\u{fffd}");
    }
}
