//! How the forms of the clipboard are called on Apple's systems, which have names of their own for types.

use objc2::msg_send_id;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::{NSData, NSString, ns_string};

use crate::clipboard::{Content, Form, MAX_BYTES, is_png, read_html, write_html};

pub(super) const TEXT: &str = "public.utf8-plain-text";
const HTML: &str = "public.html";
const PNG: &str = "public.png";
pub(super) const FILE: &str = "public.file-url";
/// What programs give that know no PNG.
#[cfg(target_os = "macos")]
pub(super) const TIFF: &str = "public.tiff";

/// The kinds of names that a type can have besides that of the system.
const MIME: &str = "public.mime-type";
const OLD: &str = "com.apple.nspboard-type";

/// The class for types. The frameworks for windows bring it along.
fn types() -> Option<&'static AnyClass> {
    AnyClass::get("UTType")
}

/// The type for something in this form. For a name that the system doesn't know it makes one up, in which the name is written.
pub(super) fn type_of(form: &Form) -> Option<Retained<NSString>> {
    let name = match form {
        Form::Text => TEXT,
        Form::Html => HTML,
        Form::Png => PNG,
        Form::Files => FILE,
        Form::Other(name) => {
            let is_mime = name.contains('/');
            let fits = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
            if !is_mime && name.contains('.') && name.chars().all(fits) {
                name
            } else {
                let kind = NSString::from_str(if is_mime { MIME } else { OLD });
                // SAFETY: the methods have these types.
                return unsafe {
                    // The usual one for types that nobody knows. With another one, or none, the name would be different from that of other programs.
                    let bytes: Option<Retained<AnyObject>> =
                        msg_send_id![types()?, typeWithIdentifier: ns_string!("public.data")];
                    let found: Option<Retained<AnyObject>> = msg_send_id![
                        types()?,
                        typeWithTag: &*NSString::from_str(name),
                        tagClass: &*kind,
                        conformingToType: &*bytes?
                    ];
                    msg_send_id![&found?, identifier]
                };
            }
        }
    };
    Some(NSString::from_str(name))
}

/// The form of something with this type. None for a made-up type without a name.
pub(super) fn form_of(name: &NSString) -> Option<Form> {
    let own = name.to_string();
    match &*own {
        TEXT => return Some(Form::Text),
        // The system gives the same as UTF-8.
        #[cfg(target_os = "macos")]
        "public.utf16-plain-text" | "public.utf16-external-plain-text" => return Some(Form::Text),
        #[cfg(target_os = "ios")]
        "public.plain-text" | "public.text" => return Some(Form::Text),
        HTML => return Some(Form::Html),
        PNG => return Some(Form::Png),
        #[cfg(target_os = "macos")]
        TIFF => return Some(Form::Png),
        FILE => return Some(Form::Files),
        _ => {}
    }
    // SAFETY: the methods have these types.
    let known = unsafe {
        let find = |class: &AnyClass| -> Option<Retained<AnyObject>> {
            msg_send_id![class, typeWithIdentifier: name]
        };
        types().and_then(find).and_then(|found| {
            let tags: Retained<AnyObject> = msg_send_id![&found, tags];
            let first = |kind: &NSString| -> Option<Retained<NSString>> {
                let names: Option<Retained<AnyObject>> = msg_send_id![&tags, objectForKey: kind];
                msg_send_id![&names?, firstObject]
            };
            let mime: Option<Retained<NSString>> = msg_send_id![&found, preferredMIMEType];
            mime.or_else(|| first(ns_string!("com.apple.nspboard-type")))
        })
    };
    let form = match known {
        Some(name) => Form::Other(name.to_string()),
        None if own.starts_with("dyn.") => return None,
        None => Form::Other(own),
    };
    form.is_usable().then_some(form)
}

/// The forms of these types, each once.
pub(super) fn forms<'a>(types: impl IntoIterator<Item = &'a NSString>) -> Vec<Form> {
    /// More forms than this are of no use to anybody.
    const MOST: usize = 256;
    let mut forms = Vec::new();
    for form in types.into_iter().take(MOST).filter_map(form_of) {
        if !forms.contains(&form) {
            forms.push(form);
        }
    }
    forms
}

/// The bytes of something that isn't files.
pub(super) fn to_data(content: &Content) -> Option<Retained<NSData>> {
    Some(match content {
        Content::Text(text) => NSData::with_bytes(text.as_bytes()),
        Content::Html(html) => NSData::with_bytes(&write_html(html)),
        Content::Png(bytes) | Content::Other(_, bytes) => NSData::with_bytes(bytes),
        Content::Files(_) => return None,
    })
}

/// Something in this form of these bytes, which another program has given.
pub(super) fn from_data(form: &Form, data: &NSData) -> Option<Content> {
    let bytes = data.bytes();
    if bytes.len() > MAX_BYTES {
        return None;
    }
    Some(match form {
        Form::Text => Content::Text(String::from_utf8_lossy(bytes).into()),
        Form::Html => Content::Html(read_html(bytes)),
        Form::Png => Content::Png(is_png(bytes).then(|| bytes.to_vec())?),
        Form::Files => return None,
        Form::Other(name) => Content::Other(name.clone(), bytes.to_vec()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_found_again() {
        for (name, is_known) in [
            ("image/jpeg", Some("public.jpeg")),
            ("application/x-example-notes", None),
            // As `UTType(mimeType: "application/x-own")` in a program in Swift.
            (
                "application/x-own",
                Some("dyn.ah62d4rv4gq80c6durvy0g2pyrf106p52fz11s5u"),
            ),
            ("com.example.notes", Some("com.example.notes")),
            ("Rich Text Format", None),
            ("ä 语", None),
        ] {
            let form = Form::Other(name.into());
            let there = type_of(&form).unwrap().to_string();
            match is_known {
                Some(known) => assert_eq!(there, known),
                None => assert!(there.starts_with("dyn."), "{there}"),
            }
            assert_eq!(form_of(&NSString::from_str(&there)), Some(form), "{there}");
        }
        for form in [Form::Text, Form::Html, Form::Png, Form::Files] {
            assert_eq!(form_of(&type_of(&form).unwrap()), Some(form));
        }
        assert_eq!(form_of(ns_string!("dyn.a")), None);
    }
}
