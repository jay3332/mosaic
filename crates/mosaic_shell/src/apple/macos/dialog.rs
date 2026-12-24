//! Dialogs in which the user chooses files.

use std::path::PathBuf;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{NSModalResponse, NSModalResponseOK, NSOpenPanel, NSSavePanel, NSWindow};
use objc2_foundation::{MainThreadMarker, NSArray, NSString, NSURL};

use crate::event::{Notice, RequestId};
use crate::options::{Dialog, DialogKind};
use crate::reactor::{self, Item};

/// Shows a dialog, as a sheet if it belongs to a window. The answer comes through the queue.
pub(super) fn open(
    mtm: MainThreadMarker,
    owner: Option<&NSWindow>,
    request: RequestId,
    dialog: &Dialog,
) {
    // SAFETY: all of these are plain settings.
    let (panel, open): (Retained<NSSavePanel>, Option<Retained<NSOpenPanel>>) = unsafe {
        if dialog.kind == DialogKind::Save {
            (NSSavePanel::savePanel(mtm), None)
        } else {
            let open = NSOpenPanel::openPanel(mtm);
            open.setCanChooseFiles(dialog.kind != DialogKind::Folder);
            open.setCanChooseDirectories(dialog.kind == DialogKind::Folder);
            open.setAllowsMultipleSelection(dialog.kind == DialogKind::OpenMany);
            (Retained::into_super(open.clone()), Some(open))
        }
    };
    // SAFETY: as above.
    unsafe {
        panel.setCanCreateDirectories(true);
        if !dialog.title.is_empty() {
            // Open dialogs have no title bar anymore, but show a message.
            panel.setMessage(Some(&NSString::from_str(&dialog.title)));
            panel.setTitle(Some(&NSString::from_str(&dialog.title)));
        }
        if !dialog.name.is_empty() {
            panel.setNameFieldStringValue(&NSString::from_str(&dialog.name));
        }
        if let Some(folder) = dialog.folder.as_ref().and_then(|f| f.to_str()) {
            panel.setDirectoryURL(Some(&NSURL::fileURLWithPath_isDirectory(
                &NSString::from_str(folder),
                true,
            )));
        }
        let extensions = dialog.filters.iter().flat_map(|(_, e)| e);
        let extensions: Vec<_> = extensions.map(|e| NSString::from_str(e)).collect();
        // One filter that allows everything allows everything.
        let anything = dialog.filters.iter().any(|(_, e)| e.is_empty());
        if !extensions.is_empty() && !anything && dialog.kind != DialogKind::Folder {
            // Its replacement needs another framework, and does the same.
            #[allow(deprecated)]
            panel.setAllowedFileTypes(Some(&NSArray::from_vec(extensions)));
        }
    }
    let result = panel.clone();
    let done = RcBlock::new(move |response: NSModalResponse| {
        // SAFETY: plain queries.
        let files = unsafe {
            if response != NSModalResponseOK {
                Vec::new()
            } else if let Some(open) = &open {
                open.URLs().iter().filter_map(path).collect()
            } else {
                result.URL().iter().filter_map(|u| path(u)).collect()
            }
        };
        reactor::post(Item::Notice(Notice::Dialog(request, files)));
    });
    // SAFETY: the block has the right type, and the panel keeps it.
    unsafe {
        match owner {
            Some(window) => panel.beginSheetModalForWindow_completionHandler(window, &done),
            None => panel.beginWithCompletionHandler(&done),
        }
    }
}

fn path(url: &NSURL) -> Option<PathBuf> {
    // SAFETY: a plain query.
    unsafe { url.path() }.map(|p| PathBuf::from(p.to_string()))
}
