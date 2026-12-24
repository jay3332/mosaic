//! Dialogs in which the user chooses files.

use std::path::PathBuf;

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, DeclaredClass, class, declare_class, msg_send, msg_send_id, mutability};
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSString, NSURL};
use objc2_ui_kit::{UIDocumentPickerDelegate, UIDocumentPickerViewController, UIViewController};

use crate::event::{Notice, RequestId};
use crate::options::{Dialog, DialogKind};
use crate::reactor::{self, Item};

#[link(name = "UniformTypeIdentifiers", kind = "framework")]
unsafe extern "C" {}

declare_class!(
    /// Hears what the user chose.
    pub(super) struct Picker;

    // SAFETY: used on the main thread, and nothing is done when it is freed.
    unsafe impl ClassType for Picker {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicPicker";
    }

    impl DeclaredClass for Picker {
        type Ivars = RequestId;
    }

    unsafe impl NSObjectProtocol for Picker {}

    // SAFETY: the types are those of the protocol.
    unsafe impl UIDocumentPickerDelegate for Picker {
        #[method(documentPicker:didPickDocumentsAtURLs:)]
        fn picked(&self, _: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            // Files of other programs can only be used after this. It is never taken back, because nobody says when the program is done with them.
            // SAFETY: plain queries.
            let path = |url: &NSURL| unsafe {
                let _: bool = msg_send![url, startAccessingSecurityScopedResource];
                url.path().map(|p| PathBuf::from(p.to_string()))
            };
            self.finish(urls.iter().filter_map(path).collect());
        }

        #[method(documentPickerWasCancelled:)]
        fn cancelled(&self, _: &UIDocumentPickerViewController) {
            self.finish(Vec::new());
        }
    }
);

impl Picker {
    fn finish(&self, files: Vec<PathBuf>) {
        // SAFETY: held until this method has returned.
        super::forget_picker(self);
        reactor::post(Item::Notice(Notice::Dialog(*self.ivars(), files)));
    }
}

/// Shows a dialog. The answer comes through the queue. The result has to be kept until then; none when there is no dialog.
pub(super) fn open(
    mtm: MainThreadMarker,
    over: &UIViewController,
    request: RequestId,
    dialog: &Dialog,
) -> Option<Retained<Picker>> {
    let alloc: Allocated<UIDocumentPickerViewController> = mtm.alloc();
    // SAFETY: the types are those of the methods, which exist from iOS 14 on.
    let panel = unsafe {
        if dialog.kind == DialogKind::Save {
            // This moves a file to the place that the user chooses. The program then writes over it.
            let name = if dialog.name.is_empty() {
                "Untitled"
            } else {
                &dialog.name
            };
            let file = std::env::temp_dir().join(name.replace('/', "-"));
            std::fs::write(&file, b"").ok()?;
            let url = NSURL::fileURLWithPath(&NSString::from_str(file.to_str()?));
            UIDocumentPickerViewController::initForExportingURLs_asCopy(
                alloc,
                &NSArray::from_vec(vec![url]),
                false,
            )
        } else {
            let folder = dialog.kind == DialogKind::Folder;
            // A folder can't be copied, and stays what it is.
            let panel: Retained<UIDocumentPickerViewController> =
                msg_send_id![alloc, initForOpeningContentTypes: &*types(dialog), asCopy: !folder];
            panel.setAllowsMultipleSelection(dialog.kind == DialogKind::OpenMany);
            panel
        }
    };
    let this = mtm.alloc::<Picker>().set_ivars(request);
    // SAFETY: the initializer of `NSObject`, and plain settings.
    unsafe {
        let picker: Retained<Picker> = msg_send_id![super(this), init];
        panel.setDelegate(Some(ProtocolObject::from_ref(&*picker)));
        if let Some(folder) = dialog.folder.as_ref().and_then(|f| f.to_str()) {
            panel.setDirectoryURL(Some(&NSURL::fileURLWithPath_isDirectory(
                &NSString::from_str(folder),
                true,
            )));
        }
        over.presentViewController_animated_completion(&panel, true, None);
        Some(picker)
    }
}

/// The kinds of files that can be chosen, as objects of the class `UTType`.
fn types(dialog: &Dialog) -> Retained<NSArray<AnyObject>> {
    let named = |name: &str| -> Option<Retained<AnyObject>> {
        // SAFETY: the method has this type.
        unsafe { msg_send_id![class!(UTType), typeWithIdentifier: &*NSString::from_str(name)] }
    };
    let types: Vec<_> = if dialog.kind == DialogKind::Folder {
        named("public.folder").into_iter().collect()
    } else if dialog.filters.is_empty() || dialog.filters.iter().any(|(_, e)| e.is_empty()) {
        named("public.item").into_iter().collect()
    } else {
        let extensions = dialog.filters.iter().flat_map(|(_, e)| e);
        let kind = |e: &String| -> Option<Retained<AnyObject>> {
            // SAFETY: as above.
            unsafe {
                msg_send_id![class!(UTType), typeWithFilenameExtension: &*NSString::from_str(e)]
            }
        };
        extensions.filter_map(kind).collect()
    };
    NSArray::from_vec(types)
}
