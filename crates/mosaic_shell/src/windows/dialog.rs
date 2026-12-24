//! Dialogs in which the user chooses files.

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows_sys::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows_sys::Win32::UI::Shell::{
    FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog,
    SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows_sys::core::GUID;

use super::com::{Com, IFileDialog, IShellItem, IShellItemArray};
use super::wide;
use crate::options::{Dialog, DialogKind};

const FILE_OPEN_DIALOG: GUID = GUID::from_u128(0xd57c7288_d4ad_4768_be02_9d969532d960);
const FILE_SAVE_DIALOG: GUID = GUID::from_u128(0x84bccd23_5fde_4cdb_aea4_af64b83d78ab);
const SHELL_ITEM: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);

/// Shows a dialog and returns what was chosen. Runs on a thread of its own, because it takes as long as the user does.
pub(super) fn run(owner: HWND, dialog: &Dialog) -> Vec<PathBuf> {
    // SAFETY: undone below when it worked. No object lives longer than `choose`.
    unsafe {
        let started = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let files = choose(owner, dialog).unwrap_or_default();
        if started {
            CoUninitialize();
        }
        files
    }
}

/// # Safety
/// COM must be initialized on this thread.
unsafe fn choose(owner: HWND, dialog: &Dialog) -> Option<Vec<PathBuf>> {
    let save = dialog.kind == DialogKind::Save;
    let (class, interface) = if save {
        (&FileSaveDialog, &FILE_SAVE_DIALOG)
    } else {
        (&FileOpenDialog, &FILE_OPEN_DIALOG)
    };
    // SAFETY: strings end with zero and live until the dialog is closed, and objects are checked before use.
    unsafe {
        let mut object = null_mut();
        let result = CoCreateInstance(
            class,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            interface,
            &raw mut object,
        );
        let window = Com::<IFileDialog>::from(result, object)?;
        let mut options = 0;
        (window.GetOptions)(window.this(), &raw mut options);
        options |= FOS_FORCEFILESYSTEM;
        match dialog.kind {
            DialogKind::OpenMany => options |= FOS_ALLOWMULTISELECT,
            DialogKind::Folder => options |= FOS_PICKFOLDERS,
            DialogKind::Open | DialogKind::Save => {}
        }
        (window.SetOptions)(window.this(), options);
        if !dialog.title.is_empty() {
            (window.SetTitle)(window.this(), wide(&dialog.title).as_ptr());
        }
        if !dialog.name.is_empty() {
            (window.SetFileName)(window.this(), wide(&dialog.name).as_ptr());
        }
        let filters: Vec<_> = dialog
            .filters
            .iter()
            .map(|(name, e)| (wide(name), wide(&patterns(e))))
            .collect();
        if !filters.is_empty() && dialog.kind != DialogKind::Folder {
            let list: Vec<_> = filters
                .iter()
                .map(|(name, patterns)| COMDLG_FILTERSPEC {
                    pszName: name.as_ptr(),
                    pszSpec: patterns.as_ptr(),
                })
                .collect();
            (window.SetFileTypes)(window.this(), list.len() as u32, list.as_ptr());
            // Added to a name without one, and changed with the kind of file.
            if save && let Some(extension) = dialog.filters.iter().find_map(|(_, e)| e.first()) {
                (window.SetDefaultExtension)(window.this(), wide(extension).as_ptr());
            }
        }
        if let Some(folder) = &dialog.folder {
            let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
            let mut object = null_mut();
            let result = SHCreateItemFromParsingName(
                path.as_ptr(),
                null_mut(),
                &SHELL_ITEM,
                &raw mut object,
            );
            if let Some(item) = Com::<IShellItem>::from(result, object) {
                (window.SetFolder)(window.this(), item.this());
            }
        }
        // Not only a failure, but also what it returns when the user gives up.
        if (window.Show)(window.this(), owner) < 0 {
            return None;
        }
        let mut object: *mut c_void = null_mut();
        if save {
            let result = (window.GetResult)(window.this(), &raw mut object);
            return Some(path(&Com::from(result, object)?).into_iter().collect());
        }
        let result = (window.GetResults)(window.this(), &raw mut object);
        let items = Com::<IShellItemArray>::from(result, object)?;
        let mut count = 0;
        (items.GetCount)(items.this(), &raw mut count);
        let files = (0..count).filter_map(|i| {
            let mut object = null_mut();
            let result = (items.GetItemAt)(items.this(), i, &raw mut object);
            path(&Com::from(result, object)?)
        });
        Some(files.collect())
    }
}

/// Where a file or folder is.
fn path(item: &Com<IShellItem>) -> Option<PathBuf> {
    let mut name = null_mut();
    // SAFETY: the object is valid. The name ends with zero, and has to be freed.
    unsafe {
        if (item.GetDisplayName)(item.this(), SIGDN_FILESYSPATH, &raw mut name) < 0
            || name.is_null()
        {
            return None;
        }
        let len = (0..).take_while(|&i| *name.add(i) != 0).count();
        let path = OsString::from_wide(std::slice::from_raw_parts(name, len)).into();
        CoTaskMemFree(name.cast());
        Some(path)
    }
}

fn patterns(extensions: &[String]) -> String {
    if extensions.is_empty() {
        return "*.*".into();
    }
    extensions
        .iter()
        .map(|e| format!("*.{e}"))
        .collect::<Vec<_>>()
        .join(";")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_for_files() {
        assert_eq!(patterns(&["png".into(), "jpg".into()]), "*.png;*.jpg");
        assert_eq!(patterns(&[]), "*.*");
    }
}
