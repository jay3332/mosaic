//! The parts of COM that are used, which the bindings don't have.

use std::ffi::c_void;
use std::ops::Deref;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::{FORMATETC, STGMEDIUM};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl, PCWSTR, PWSTR};

use super::wide;

/// A method that isn't used, but has its place in the table.
type Unused = *const c_void;

/// An interface whose object belongs to us.
pub(super) struct Com<V: 'static>(*mut &'static V);

impl<V> Com<V> {
    /// Takes over an object that a function has written to a pointer.
    ///
    /// # Safety
    /// If the result is a success, the pointer must be null or an object that has these methods.
    pub(super) unsafe fn from(result: HRESULT, object: *mut c_void) -> Option<Self> {
        // Not `then_some`: that would drop what must not exist.
        (result >= 0 && !object.is_null()).then(|| Self(object.cast()))
    }

    pub(super) fn this(&self) -> *mut c_void {
        self.0.cast()
    }
}

impl<V> Deref for Com<V> {
    type Target = V;

    fn deref(&self) -> &V {
        // SAFETY: an object begins with the pointer to its methods, and lives until `drop`.
        unsafe { *self.0 }
    }
}

impl<V> Drop for Com<V> {
    fn drop(&mut self) {
        // SAFETY: every table begins with the methods of `IUnknown`, and the reference is ours.
        unsafe {
            let base: &IUnknown_Vtbl = &**self.0.cast::<&IUnknown_Vtbl>();
            (base.Release)(self.this());
        }
    }
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IFileDialog {
    pub base: IUnknown_Vtbl,
    pub Show: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    pub SetFileTypes:
        unsafe extern "system" fn(*mut c_void, u32, *const COMDLG_FILTERSPEC) -> HRESULT,
    SetFileTypeIndex: Unused,
    GetFileTypeIndex: Unused,
    Advise: Unused,
    Unadvise: Unused,
    pub SetOptions: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT,
    pub GetOptions: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    SetDefaultFolder: Unused,
    pub SetFolder: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    GetFolder: Unused,
    GetCurrentSelection: Unused,
    pub SetFileName: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
    GetFileName: Unused,
    pub SetTitle: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
    SetOkButtonLabel: Unused,
    SetFileNameLabel: Unused,
    pub GetResult: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    AddPlace: Unused,
    pub SetDefaultExtension: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
    Close: Unused,
    SetClientGuid: Unused,
    ClearClientData: Unused,
    SetFilter: Unused,
    /// Only in `IFileOpenDialog`.
    pub GetResults: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IShellItem {
    pub base: IUnknown_Vtbl,
    BindToHandler: Unused,
    GetParent: Unused,
    pub GetDisplayName: unsafe extern "system" fn(*mut c_void, i32, *mut PWSTR) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IShellItemArray {
    pub base: IUnknown_Vtbl,
    BindToHandler: Unused,
    GetPropertyStore: Unused,
    GetPropertyDescriptionList: Unused,
    GetAttributes: Unused,
    pub GetCount: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    pub GetItemAt: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IDataObject {
    pub base: IUnknown_Vtbl,
    pub GetData:
        unsafe extern "system" fn(*mut c_void, *const FORMATETC, *mut STGMEDIUM) -> HRESULT,
    GetDataHere: Unused,
    pub QueryGetData: unsafe extern "system" fn(*mut c_void, *const FORMATETC) -> HRESULT,
}

/// The base of interfaces of the Windows Runtime.
#[repr(C)]
#[allow(non_snake_case)]
struct IInspectable {
    base: IUnknown_Vtbl,
    GetIids: Unused,
    GetRuntimeClassName: Unused,
    GetTrustLevel: Unused,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IInputPaneInterop {
    base: IInspectable,
    GetForWindow:
        unsafe extern "system" fn(*mut c_void, HWND, *const GUID, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IInputPane2 {
    base: IInspectable,
    TryShow: unsafe extern "system" fn(*mut c_void, *mut bool) -> HRESULT,
    TryHide: unsafe extern "system" fn(*mut c_void, *mut bool) -> HRESULT,
}

const INPUT_PANE_INTEROP: GUID = GUID::from_u128(0x75cf2c57_9195_4931_8332_f0b409e916af);
const INPUT_PANE_2: GUID = GUID::from_u128(0x8a6b3f26_7090_4793_944c_c3f2cde26276);

/// Shows or hides the on-screen keyboard of tablets. Does nothing where there is none.
pub(super) fn keyboard(window: HWND, show: bool) {
    let _ = try_keyboard(window, show);
}

fn try_keyboard(window: HWND, show: bool) -> Option<()> {
    type CreateString = unsafe extern "system" fn(PCWSTR, u32, *mut *mut c_void) -> HRESULT;
    type DeleteString = unsafe extern "system" fn(*mut c_void) -> HRESULT;
    type GetFactory =
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
    let name = wide("Windows.UI.ViewManagement.InputPane");
    // SAFETY: the functions have these types. Every object is checked before use, and freed.
    unsafe {
        // Loaded by hand: it isn't needed otherwise, and not every system that runs this has it.
        let library = LoadLibraryW(wide("combase.dll").as_ptr());
        if library.is_null() {
            return None;
        }
        let find = |name: &std::ffi::CStr| GetProcAddress(library, name.as_ptr().cast());
        let create: CreateString = std::mem::transmute(find(c"WindowsCreateString")?);
        let delete: DeleteString = std::mem::transmute(find(c"WindowsDeleteString")?);
        let get: GetFactory = std::mem::transmute(find(c"RoGetActivationFactory")?);
        let mut class = null_mut();
        if create(name.as_ptr(), name.len() as u32 - 1, &raw mut class) < 0 {
            return None;
        }
        let mut object = null_mut();
        let result = get(class, &INPUT_PANE_INTEROP, &raw mut object);
        delete(class);
        let factory = Com::<IInputPaneInterop>::from(result, object)?;
        let mut object = null_mut();
        let result = (factory.GetForWindow)(factory.this(), window, &INPUT_PANE_2, &raw mut object);
        let pane = Com::<IInputPane2>::from(result, object)?;
        let mut done = false;
        (if show { pane.TryShow } else { pane.TryHide })(pane.this(), &raw mut done);
    }
    Some(())
}
