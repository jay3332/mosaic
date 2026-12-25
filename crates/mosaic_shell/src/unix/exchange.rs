//! What programs give each other: what is on the clipboard, what is selected, and what is dragged. The names of types and what they mean are the same for
//! all of these, in X11 and in Wayland.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use super::{Item, portal, uri};
use crate::event::{Event, Notice, RequestId};
use crate::geometry::Point;
use crate::options::WindowId;

/// Names for text, the best first. Some programs write them in capitals.
pub(super) const TEXT: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "TEXT",
    "STRING",
];
/// A list of addresses.
pub(super) const FILES: &str = "text/uri-list";
/// Files for programs that may not open those of others. The content is a key.
pub(super) const FILE_TRANSFER: &str = "application/vnd.portal.filetransfer";

/// The names for files that are worth asking for, the best first.
pub(super) fn files() -> impl Iterator<Item = &'static str> {
    let transfer = portal::is_sandboxed().then_some(FILE_TRANSFER);
    transfer.into_iter().chain([FILES])
}

/// What this program gives others for one type. Not there yet while another thread makes it, and none when that couldn't.
pub(crate) type Piece = OnceLock<Option<Vec<u8>>>;

/// Something that this program has copied.
pub(crate) trait Copied {
    /// The names of its types, the best first.
    fn types(&self) -> Vec<&str>;

    /// What others get for the type at this place. The loop turns once more when it is there.
    fn give(&self, index: usize) -> Arc<Piece>;

    /// Its text, if that is there already.
    fn text(&self) -> Option<&str>;
}

/// Text alone.
pub(super) struct Plain(Arc<Piece>);

impl Plain {
    pub(super) fn copied(text: &str) -> Rc<dyn Copied> {
        Rc::new(Self(Arc::new(Some(text.as_bytes().to_vec()).into())))
    }
}

impl Copied for Plain {
    fn types(&self) -> Vec<&str> {
        TEXT.to_vec()
    }

    fn give(&self, _: usize) -> Arc<Piece> {
        self.0.clone()
    }

    fn text(&self) -> Option<&str> {
        str::from_utf8(self.0.get()?.as_ref()?).ok()
    }
}

/// What has to be done with something that arrived.
pub(crate) enum Arrived {
    Told(Item),
    Keyed(Keyed),
}

/// Files that came as a key, which the portal has to give us.
pub(crate) struct Keyed {
    pub(crate) key: String,
    pub(crate) done: FilesDone,
}

/// Is told the files, none when they can't be had.
pub(crate) type FilesDone = Box<dyn FnOnce(Vec<PathBuf>) -> Item>;

/// Is told what another program has given: the place of its name among those that were asked for, and its bytes. None when it hasn't.
pub(crate) type Done = Box<dyn FnOnce(Option<(usize, Vec<u8>)>) -> Arrived>;

/// Is told the names of all types that are there.
pub(crate) type TypesDone = Box<dyn FnOnce(Vec<String>) -> Item>;

/// Tells the program the text that it wanted to read.
pub(super) fn read_text(request: RequestId) -> Done {
    Box::new(move |got| {
        let text = got.map(|(_, bytes)| decode(bytes));
        Arrived::Told(Item::Notice(Notice::Clipboard(request, text)))
    })
}

/// Tells the program what was dropped on a window, under this name.
pub(super) fn dropped(window: WindowId, position: Point, name: &str) -> Done {
    let (is_key, is_list) = (name == FILE_TRANSFER, name == FILES);
    let item = move |drop| Item::Event(window, Event::Drop(drop));
    Box::new(move |got| {
        let drop = match got {
            None => crate::event::Drop::Left,
            Some((_, bytes)) if is_key => {
                let done = move |files| item(uri::files_dropped(position, files));
                return Arrived::Keyed(Keyed {
                    key: decode(bytes),
                    done: Box::new(done),
                });
            }
            Some((_, bytes)) if is_list => uri::dropped(position, &bytes),
            Some((_, bytes)) => uri::text_dropped(position, decode(bytes)),
        };
        Arrived::Told(item(drop))
    })
}

/// Text from another program. Some end it with a zero.
pub(super) fn decode(mut bytes: Vec<u8>) -> String {
    while bytes.last() == Some(&0) {
        bytes.pop();
    }
    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_bytes_and_final_zeros() {
        assert_eq!(decode(b"a\0b\0\0".to_vec()), "a\0b");
        assert_eq!(decode(vec![0xff, b'a']), "\u{fffd}a");
    }
}
