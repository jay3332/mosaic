//! Files and text that the user drags from another program, on iPads and newer iPhones.
//!
//! The other program may take a while to make them, and other threads say when they are there. The program hears of the drop when all of it is.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, ProtocolObject};
use objc2::{ClassType, msg_send, msg_send_id};
use objc2_foundation::{NSError, NSItemProvider, NSProgress, NSString, NSURL, ns_string};
use objc2_ui_kit::{UIDragDropSession, UIDropSession};

use super::super::run_loop::Wake;
use crate::event::{Drop as Dropped, Event};
use crate::geometry::Point;
use crate::options::WindowId;
use crate::reactor::{self, Item};

/// Drops that are complete, for the main thread.
static ARRIVED: Mutex<Vec<(WindowId, Dropped)>> = Mutex::new(Vec::new());

enum Part {
    File(PathBuf),
    Text(String),
}

/// A drop, of which some parts may still be on their way. Everyone who brings one holds it, and when the last of them lets go it is complete, also when
/// some have failed.
struct Arriving {
    window: WindowId,
    position: Point,
    parts: Mutex<Vec<Option<Part>>>,
    wake: Arc<Wake>,
}

impl Arriving {
    fn bring(&self, index: usize, part: Option<Part>) {
        let mut parts = self.parts.lock().unwrap_or_else(PoisonError::into_inner);
        parts[index] = part;
    }
}

impl Drop for Arriving {
    fn drop(&mut self) {
        let parts = self.parts.get_mut().unwrap_or_else(PoisonError::into_inner);
        let event = complete(self.position, std::mem::take(parts));
        ARRIVED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((self.window, event));
        self.wake.post();
    }
}

/// What the program hears: files, or text when there are none.
fn complete(position: Point, parts: Vec<Option<Part>>) -> Dropped {
    let (mut files, mut texts) = (Vec::new(), Vec::new());
    for part in parts.into_iter().flatten() {
        match part {
            Part::File(file) => files.push(file),
            Part::Text(text) => texts.push(text),
        }
    }
    let text = (files.is_empty() && !texts.is_empty()).then(|| texts.join("\n"));
    if files.is_empty() && text.is_none() {
        Dropped::Left
    } else {
        Dropped::Dropped {
            position,
            files,
            text,
        }
    }
}

/// Tells the program of drops that are complete.
pub(super) fn collect() {
    let arrived = std::mem::take(&mut *ARRIVED.lock().unwrap_or_else(PoisonError::into_inner));
    for (window, event) in arrived {
        reactor::queue(Item::Event(window, Event::Drop(event)));
    }
}

/// Asks for everything that was dropped. It has to be done while the system says that it was.
pub(super) fn receive(
    session: &ProtocolObject<dyn UIDropSession>,
    window: WindowId,
    position: Point,
    wake: Arc<Wake>,
) {
    // SAFETY: plain queries.
    let providers: Vec<_> = unsafe {
        let items = session.items();
        items.iter().map(|item| item.itemProvider()).collect()
    };
    let arriving = Arc::new(Arriving {
        window,
        position,
        parts: Mutex::new(providers.iter().map(|_| None).collect()),
        wake,
    });
    for (index, provider) in providers.iter().enumerate() {
        let (text, address) = (NSString::class(), NSURL::class());
        // Text and links have no name, or a link has that of its page. A file says where it is or what it is called.
        // SAFETY: plain queries.
        let (is_text, is_link) = unsafe {
            let named = provider.suggestedName().is_some();
            let file = provider.hasItemConformingToTypeIdentifier(ns_string!("public.file-url"));
            (
                !named && !file && can_load(provider, text),
                !file && can_load(provider, address),
            )
        };
        if is_link {
            load_text(provider, address, index, &arriving);
        } else if is_text {
            load_text(provider, text, index, &arriving);
        } else {
            let arriving = arriving.clone();
            load_file(provider, move |file| {
                arriving.bring(index, file.map(Part::File))
            });
        }
    }
}

fn can_load(provider: &NSItemProvider, class: &AnyClass) -> bool {
    // SAFETY: the method has this type, and both classes that are asked for can be read from providers.
    unsafe { msg_send![provider, canLoadObjectOfClass: class] }
}

/// Asks for a string or an address.
fn load_text(provider: &NSItemProvider, class: &AnyClass, index: usize, to: &Arc<Arriving>) {
    let to = to.clone();
    let done = RcBlock::new(move |object: *mut AnyObject, _: *mut NSError| {
        // SAFETY: null, or an object of a class that was asked for and that is valid during this call. Both are immutable.
        let text = unsafe {
            object.as_ref().and_then(|object| {
                let address: bool = msg_send![object, isKindOfClass: NSURL::class()];
                if address {
                    let text: Option<Retained<NSString>> = msg_send_id![object, absoluteString];
                    text.map(|t| t.to_string())
                } else {
                    let text: Retained<NSString> = msg_send_id![object, description];
                    Some(text.to_string())
                }
            })
        };
        to.bring(index, text.map(Part::Text));
    });
    // SAFETY: the method has this type. The system copies the block, whose content other threads may use and free.
    let _: Retained<NSProgress> =
        unsafe { msg_send_id![provider, loadObjectOfClass: class, completionHandler: &*done] };
}

/// Asks for a file, in the first form that is offered, which is the best. The answer comes on another thread, or `done` is just freed.
pub(super) fn load_file(provider: &NSItemProvider, done: impl Fn(Option<PathBuf>) + 'static) {
    // SAFETY: a plain query.
    let kinds = unsafe { provider.registeredTypeIdentifiers() };
    let Some(kind) = kinds.first() else { return };
    // SAFETY: a plain query.
    let name = unsafe { provider.suggestedName() }.map(|name| name.to_string());
    let done = RcBlock::new(move |url: *mut NSURL, _: *mut NSError| {
        // SAFETY: null, or an address that is valid during this call.
        let path = unsafe { url.as_ref().and_then(|url| url.path()) };
        done(path.and_then(|p| keep(Path::new(&p.to_string()), name.as_deref())));
    });
    // SAFETY: as above.
    unsafe { provider.loadFileRepresentationForTypeIdentifier_completionHandler(kind, &done) };
}

/// Takes a file that the system deletes soon to a folder of its own, where the system deletes it when the space is needed. The name is what the other
/// program says, which may be anything, and usually comes without its ending. The system has made up another one for a file from the clipboard.
fn keep(file: &Path, name: Option<&str>) -> Option<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("dropped-{}-{number}", std::process::id()));
    std::fs::create_dir_all(&folder).ok()?;
    let name = name.filter(|name| name.len() < 200 && !name.contains('\0'));
    let name = name.and_then(|name| Path::new(name).file_name());
    let mut to = folder.join(name.or(file.file_name())?);
    if let Some(end) = file.extension().filter(|end| to.extension() != Some(*end)) {
        to.as_mut_os_string().push(".");
        to.as_mut_os_string().push(end);
    }
    // Usually both are in the program's own space. Folders can only be moved.
    if std::fs::rename(file, &to).is_err() {
        std::fs::copy(file, &to).ok()?;
    }
    Some(to)
}
