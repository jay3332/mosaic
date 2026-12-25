//! The clipboard in several forms at once.
//!
//! The system asks for what was promised, and answers what is read, on threads of its own. It tells the user when a program reads what another one has
//! copied, or asks whether it may, but not when a program only looks at the forms.

use std::cell::RefCell;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use block2::{Block, RcBlock};
use objc2::ClassType;
use objc2::rc::Retained;
use objc2_foundation::{
    NSArray, NSData, NSError, NSItemProvider, NSItemProviderRepresentationVisibility, NSProgress,
    NSString, NSURL,
};
use objc2_ui_kit::UIPasteboard;

use super::super::run_loop::{on_main, on_main_after};
use super::super::types::{FILE, form_of, forms, from_data, to_data, type_of};
use super::drop::load_file;
use crate::clipboard::{Content, Form, Offer};
use crate::event::{Notice, RequestId};
use crate::reactor::{self, Item};

/// How long another program may take, in seconds. The user may be asked first, and has to read that.
const LONGEST: u32 = 120;

/// What we have there, and the number that the clipboard had then. With every change it gets another one.
struct Offered {
    offers: Arc<Vec<Offer>>,
    change: isize,
}

thread_local! {
    static OFFERED: RefCell<Option<Offered>> = const { RefCell::new(None) };
}

fn board() -> Retained<UIPasteboard> {
    // SAFETY: a plain query.
    unsafe { UIPasteboard::generalPasteboard() }
}

/// What we have there, unless somebody else has copied something since.
fn own() -> Option<Arc<Vec<Offer>>> {
    // SAFETY: a plain query.
    let change = unsafe { board().changeCount() };
    OFFERED.with_borrow_mut(|offered| {
        offered.take_if(|own| own.change != change);
        offered.as_ref().map(|own| own.offers.clone())
    })
}

pub(super) fn offer(offers: Vec<Offer>) {
    let offers = Arc::new(offers);
    // SAFETY: plain requests, with types that the system has named.
    unsafe {
        let first = NSItemProvider::new();
        let mut items = vec![first.clone()];
        let mut names: Vec<Retained<NSString>> = Vec::new();
        for (index, offer) in offers.iter().enumerate() {
            let Some(name) = type_of(&offer.form).filter(|name| !names.contains(name)) else {
                continue;
            };
            if offer.form == Form::Files {
                // The system wants to know how many there are.
                if let Some(Content::Files(files)) = offer.content().as_deref() {
                    items.extend(files.iter().filter_map(|file| provide_file(file)));
                }
            } else {
                promise(&first, &name, offers.clone(), index);
            }
            names.push(name);
        }
        if first.registeredTypeIdentifiers().is_empty() {
            items.remove(0);
        }
        let board = board();
        board.setItemProviders(&NSArray::from_vec(items));
        let change = board.changeCount();
        OFFERED.set(Some(Offered { offers, change }));
    }
}

fn provide_file(file: &Path) -> Option<Retained<NSItemProvider>> {
    // SAFETY: a path.
    unsafe {
        let url = NSURL::fileURLWithPath(&NSString::from_str(file.to_str()?));
        NSItemProvider::initWithContentsOfURL(NSItemProvider::alloc(), Some(&url))
    }
}

/// Promises one form, which is made when a program wants it, on a thread of the system.
fn promise(item: &NSItemProvider, name: &NSString, offers: Arc<Vec<Offer>>, index: usize) {
    type Done = Block<dyn Fn(*mut NSData, *mut NSError)>;
    let make = RcBlock::new(move |done: std::ptr::NonNull<Done>| -> *mut NSProgress {
        let data = offers[index].content().as_deref().and_then(to_data);
        let data = data
            .as_deref()
            .map_or(null_mut(), |data| std::ptr::from_ref(data).cast_mut());
        // SAFETY: a valid block, which keeps what it is given. Without data the other program gets nothing.
        unsafe { done.as_ref() }.call((data, null_mut()));
        null_mut()
    });
    // SAFETY: the block is copied, and may be called and freed on any thread.
    unsafe {
        item.registerDataRepresentationForTypeIdentifier_visibility_loadHandler(
            name,
            NSItemProviderRepresentationVisibility::All,
            &make,
        );
    }
}

/// The forms of what is there. For this the user isn't told anything.
pub(super) fn list(request: RequestId) {
    let mut all = Vec::new();
    if let Some(offers) = own() {
        for offer in offers.iter() {
            if !all.contains(&offer.form) {
                all.push(offer.form.clone());
            }
        }
    } else {
        // SAFETY: a plain query. Without a set it is about all items.
        let types = unsafe { board().pasteboardTypesForItemSet(None) };
        let types = types.map(|items| items.iter().flat_map(NSArray::to_vec_retained).collect());
        let types: Vec<Retained<NSString>> = types.unwrap_or_default();
        all = forms(types.iter().map(|name| &**name));
    }
    reactor::queue(Item::Notice(Notice::ClipboardForms(request, all)));
}

pub(super) fn read(request: RequestId, form: Form) {
    if let Some(offers) = own() {
        let question = Question::new(request, 1);
        // It may take long to make.
        std::thread::spawn(move || {
            let offer = offers.iter().find(|offer| offer.form == form);
            let content = offer.and_then(Offer::content).map(Arc::unwrap_or_clone);
            question.bring(0, content);
        });
        return;
    }
    // SAFETY: a plain query.
    let items = unsafe { board().itemProviders() }.to_vec_retained();
    if form == Form::Files {
        let is_file = |item: &Retained<NSItemProvider>| {
            // SAFETY: plain queries.
            unsafe {
                item.suggestedName().is_some()
                    || item.hasItemConformingToTypeIdentifier(&NSString::from_str(FILE))
            }
        };
        let files: Vec<_> = items.into_iter().filter(is_file).collect();
        let question = Question::new(request, files.len());
        for (index, item) in files.iter().enumerate() {
            let question = question.clone();
            load_file(item, move |file| {
                question.bring(index, file.map(|file| Content::Files(vec![file])));
            });
        }
        return;
    }
    let question = Question::new(request, 1);
    let name = type_of(&form);
    let found = items.iter().find_map(|item| {
        // SAFETY: a plain query.
        let there = unsafe { item.registeredTypeIdentifiers() }.to_vec_retained();
        let is_it = |there: &Retained<NSString>| {
            name.as_ref() == Some(there) || form_of(there).as_ref() == Some(&form)
        };
        Some((item, there.into_iter().find(is_it)?))
    });
    if let Some((item, name)) = found {
        let done = RcBlock::new(move |data: *mut NSData, _: *mut NSError| {
            // SAFETY: null, or data that is valid during this call.
            let data = unsafe { data.as_ref() };
            question.bring(0, data.and_then(|data| from_data(&form, data)));
        });
        // SAFETY: the system copies the block, whose content other threads may use and free.
        unsafe { item.loadDataRepresentationForTypeIdentifier_completionHandler(&name, &done) };
    }
}

/// A question of the program, with one part for each item. Everyone who brings one holds it, and when the last of them lets go it is answered, also when
/// some have failed.
struct Question {
    request: RequestId,
    /// None when it has been answered.
    parts: Mutex<Option<Vec<Option<Content>>>>,
}

impl Question {
    fn new(request: RequestId, parts: usize) -> Arc<Self> {
        let this = Arc::new(Self {
            request,
            parts: Mutex::new(Some(vec![None; parts])),
        });
        let waiting = Arc::downgrade(&this);
        on_main_after(LONGEST, move || {
            if let Some(this) = waiting.upgrade() {
                this.answer();
            }
        });
        this
    }

    fn parts(&self) -> MutexGuard<'_, Option<Vec<Option<Content>>>> {
        self.parts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn bring(&self, index: usize, part: Option<Content>) {
        if let Some(parts) = &mut *self.parts() {
            parts[index] = part;
        }
    }

    fn answer(&self) {
        let Some(parts) = self.parts().take() else {
            return;
        };
        // One thing, or the files of all items.
        let whole = parts
            .into_iter()
            .flatten()
            .reduce(|first, next| match (first, next) {
                (Content::Files(mut files), Content::Files(more)) => {
                    files.extend(more);
                    Content::Files(files)
                }
                (first, _) => first,
            });
        let notice = Notice::ClipboardContent(self.request, whole);
        on_main(move || reactor::post(Item::Notice(notice)));
    }
}

impl Drop for Question {
    fn drop(&mut self) {
        self.answer();
    }
}
