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

/// An interface with a name.
pub(super) trait Interface: 'static {
    const ID: GUID;
}

impl<V: Interface> Com<V> {
    /// Asks an object that belongs to somebody else for this interface.
    ///
    /// # Safety
    /// The pointer must be null or an object.
    pub(super) unsafe fn ask(object: *mut c_void) -> Option<Self> {
        if object.is_null() {
            return None;
        }
        let mut found = null_mut();
        // SAFETY: every object begins with the methods of `IUnknown`, and gives what was asked for.
        unsafe {
            let base: &IUnknown_Vtbl = *object.cast::<&IUnknown_Vtbl>();
            let result = (base.QueryInterface)(object, &V::ID, &raw mut found);
            Self::from(result, found)
        }
    }
}

impl<V> Com<V> {
    /// Another interface of the same object.
    pub(super) fn query<W: Interface>(&self) -> Option<Com<W>> {
        // SAFETY: a valid object.
        unsafe { Com::ask(self.this()) }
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

macro_rules! interfaces {
    ($($name:ident: $id:literal;)*) => {$(
        impl Interface for $name {
            const ID: GUID = GUID::from_u128($id);
        }
    )*};
}

interfaces! {
    IAsyncInfo: 0x00000036_0000_0000_c000_000000000046;
    IGeolocator: 0xa9c3bf62_4524_4989_8aa9_de019d2e551f;
    IGeolocatorStatics: 0x9a8e7571_2df5_4591_9f87_eb5fd894e9b7;
    IPositionChangedEventArgs: 0x37859ce5_9d1e_46c5_bf3b_6ad8cac1a093;
    IStatusChangedEventArgs: 0x3453d2da_8c93_4111_a205_9aecfc9be5c0;
    IInputPaneInterop: 0x75cf2c57_9195_4931_8332_f0b409e916af;
    IToastNotificationManagerStatics: 0x50ac103f_d235_4598_bbef_98fe4d1a3ad4;
    IToastNotificationManagerStatics2: 0x7ab93c52_0e48_4750_ba9d_1a4113981847;
    IToastNotificationHistory: 0x5caddc63_01d3_4c97_986f_0533483fee14;
    IToastNotificationFactory: 0x04124b20_82c6_4229_b109_fd9ed4662b53;
    IToastNotification2: 0x9dfb9fd1_143a_490e_90bf_b9fba7132de7;
    IToastActivatedEventArgs: 0xe3bf92f3_c197_436f_8265_0625824f8dac;
    IToastDismissedEventArgs: 0x3f89d935_d9cb_4538_a0f0_ffe7659938f8;
    IScheduledToastNotification: 0x79f577f8_0de7_48cd_9740_9b370490c838;
    IScheduledToastNotification2: 0xa66ea09c_31b4_43b0_b5dd_7a40e85363b1;
    IScheduledToastNotificationFactory: 0xe7bed191_0bb9_4189_8394_31761b476fd7;
    IXmlDocument: 0xf7f3a506_1e87_42d6_bcfb_b8c809fa5494;
    IXmlDocumentIO: 0x6cd0e74e_ee65_4489_9ebf_ca43e87ba637;
}

const INPUT_PANE_2: GUID = GUID::from_u128(0x8a6b3f26_7090_4793_944c_c3f2cde26276);

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IToastNotificationManagerStatics {
    base: IInspectable,
    pub CreateToastNotifier: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    pub CreateToastNotifierWithId:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IToastNotificationManagerStatics2 {
    base: IInspectable,
    pub History: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IToastNotificationHistory {
    base: IInspectable,
    RemoveGroup: Unused,
    RemoveGroupWithId: Unused,
    pub RemoveGroupedTagWithId:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> HRESULT,
    pub RemoveGroupedTag:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IToastNotifier {
    base: IInspectable,
    pub Show: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    Hide: Unused,
    pub Setting: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    pub AddToSchedule: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    pub RemoveFromSchedule: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    pub GetScheduledToastNotifications:
        unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

/// `IVectorView`. Its id depends on what is in it, and nobody asks for it.
#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IVectorView {
    base: IInspectable,
    pub GetAt: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
    pub Size: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IScheduledToastNotification {
    base: IInspectable,
    Content: Unused,
    DeliveryTime: Unused,
    SnoozeInterval: Unused,
    MaximumSnoozeCount: Unused,
    pub SetId: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    pub Id: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IScheduledToastNotification2 {
    base: IInspectable,
    pub SetTag: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    Tag: Unused,
    pub SetGroup: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IScheduledToastNotificationFactory {
    base: IInspectable,
    /// The time is a `DateTime`: a structure of one number, which goes where the number alone would.
    pub CreateScheduledToastNotification:
        unsafe extern "system" fn(*mut c_void, *mut c_void, i64, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IToastNotificationFactory {
    base: IInspectable,
    pub CreateToastNotification:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT,
}

/// Adds a handler for an event, and writes a number with which it could be removed.
type AddHandler = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i64) -> HRESULT;

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IToastNotification {
    base: IInspectable,
    Content: Unused,
    SetExpirationTime: Unused,
    ExpirationTime: Unused,
    pub Dismissed: AddHandler,
    RemoveDismissed: Unused,
    pub Activated: AddHandler,
    RemoveActivated: Unused,
    pub Failed: AddHandler,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IToastNotification2 {
    base: IInspectable,
    pub SetTag: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    Tag: Unused,
    pub SetGroup: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IToastActivatedEventArgs {
    base: IInspectable,
    pub Arguments: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IToastDismissedEventArgs {
    base: IInspectable,
    pub Reason: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IAsyncInfo {
    base: IInspectable,
    Id: Unused,
    pub Status: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
}

/// Its id says what the result is, so nobody asks for it by that.
#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IAsyncOperation {
    base: IInspectable,
    SetCompleted: Unused,
    Completed: Unused,
    pub GetResults: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IGeolocatorStatics {
    base: IInspectable,
    pub RequestAccessAsync: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IGeolocator {
    base: IInspectable,
    DesiredAccuracy: Unused,
    pub SetDesiredAccuracy: unsafe extern "system" fn(*mut c_void, i32) -> HRESULT,
    MovementThreshold: Unused,
    SetMovementThreshold: Unused,
    ReportInterval: Unused,
    pub SetReportInterval: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT,
    LocationStatus: Unused,
    GetGeopositionAsync: Unused,
    GetGeopositionAsyncWithAgeAndTimeout: Unused,
    pub PositionChanged: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i64) -> HRESULT,
    pub RemovePositionChanged: unsafe extern "system" fn(*mut c_void, i64) -> HRESULT,
    pub StatusChanged: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i64) -> HRESULT,
    pub RemoveStatusChanged: unsafe extern "system" fn(*mut c_void, i64) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IPositionChangedEventArgs {
    base: IInspectable,
    pub Position: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IStatusChangedEventArgs {
    base: IInspectable,
    pub Status: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IGeoposition {
    base: IInspectable,
    pub Coordinate: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IGeocoordinate {
    base: IInspectable,
    pub Latitude: unsafe extern "system" fn(*mut c_void, *mut f64) -> HRESULT,
    pub Longitude: unsafe extern "system" fn(*mut c_void, *mut f64) -> HRESULT,
    Altitude: Unused,
    pub Accuracy: unsafe extern "system" fn(*mut c_void, *mut f64) -> HRESULT,
    AltitudeAccuracy: Unused,
    Heading: Unused,
    Speed: Unused,
    pub Timestamp: unsafe extern "system" fn(*mut c_void, *mut i64) -> HRESULT,
}

/// Only its name is needed.
#[repr(C)]
pub(super) struct IXmlDocument {
    base: IInspectable,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IXmlDocumentIO {
    base: IInspectable,
    pub LoadXml: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct IStream {
    pub base: IUnknown_Vtbl,
    Read: Unused,
    Write: Unused,
    pub Seek: unsafe extern "system" fn(*mut c_void, i64, u32, *mut u64) -> HRESULT,
}

pub(super) fn is_same(a: &GUID, b: &GUID) -> bool {
    (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
}

type CreateText = unsafe extern "system" fn(PCWSTR, u32, *mut *mut c_void) -> HRESULT;
type DeleteText = unsafe extern "system" fn(*mut c_void) -> HRESULT;
type ReadText = unsafe extern "system" fn(*mut c_void, *mut u32) -> PCWSTR;
type GetFactory = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
type Activate = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;

/// The functions of the Windows Runtime. Loaded by hand: they aren't needed otherwise, and not every system that runs this has them.
#[derive(Clone)]
pub(super) struct Runtime {
    create_text: CreateText,
    delete_text: DeleteText,
    read_text: ReadText,
    get_factory: GetFactory,
    activate: Activate,
}

/// A string of the Windows Runtime.
pub(super) struct Text(pub(super) *mut c_void, DeleteText);

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: the string is ours.
        unsafe { (self.1)(self.0) };
    }
}

impl Runtime {
    pub(super) fn load() -> Option<Self> {
        // SAFETY: the functions have these types, and the library stays.
        unsafe {
            let library = LoadLibraryW(wide("combase.dll").as_ptr());
            if library.is_null() {
                return None;
            }
            let find = |name: &std::ffi::CStr| GetProcAddress(library, name.as_ptr().cast());
            type Found = unsafe extern "system" fn() -> isize;
            Some(Self {
                create_text: std::mem::transmute::<Found, CreateText>(find(
                    c"WindowsCreateString",
                )?),
                delete_text: std::mem::transmute::<Found, DeleteText>(find(
                    c"WindowsDeleteString",
                )?),
                read_text: std::mem::transmute::<Found, ReadText>(find(
                    c"WindowsGetStringRawBuffer",
                )?),
                get_factory: std::mem::transmute::<Found, GetFactory>(find(
                    c"RoGetActivationFactory",
                )?),
                activate: std::mem::transmute::<Found, Activate>(find(c"RoActivateInstance")?),
            })
        }
    }

    pub(super) fn text(&self, text: &str) -> Option<Text> {
        let text = wide(text);
        let mut made = null_mut();
        // SAFETY: a string that ends with zero, and its length without that.
        let result =
            unsafe { (self.create_text)(text.as_ptr(), text.len() as u32 - 1, &raw mut made) };
        (result >= 0).then_some(Text(made, self.delete_text))
    }

    /// Reads a string that the system has given us, and frees it.
    ///
    /// # Safety
    /// It must be one.
    pub(super) unsafe fn take(&self, text: *mut c_void) -> String {
        let text = Text(text, self.delete_text);
        let mut len = 0;
        // SAFETY: the characters live as long as the string. An empty one has some, too.
        unsafe {
            let start = (self.read_text)(text.0, &raw mut len);
            String::from_utf16_lossy(std::slice::from_raw_parts(start, len as usize))
        }
    }

    /// The object that stands for a class.
    pub(super) fn factory<V: Interface>(&self, class: &str) -> Option<Com<V>> {
        let class = self.text(class)?;
        let mut object = null_mut();
        // SAFETY: a success gives an object with the methods of `V`.
        unsafe {
            let result = (self.get_factory)(class.0, &V::ID, &raw mut object);
            Com::from(result, object)
        }
    }

    /// A new object.
    pub(super) fn create(&self, class: &str) -> Option<Com<IUnknown_Vtbl>> {
        let class = self.text(class)?;
        let mut object = null_mut();
        // SAFETY: as for `factory`.
        unsafe {
            let result = (self.activate)(class.0, &raw mut object);
            Com::from(result, object)
        }
    }
}

/// Shows or hides the on-screen keyboard of tablets. Does nothing where there is none.
pub(super) fn keyboard(window: HWND, show: bool) {
    let _ = try_keyboard(window, show);
}

fn try_keyboard(window: HWND, show: bool) -> Option<()> {
    let class = "Windows.UI.ViewManagement.InputPane";
    let factory = Runtime::load()?.factory::<IInputPaneInterop>(class)?;
    // SAFETY: a success gives an object, which is checked before use.
    unsafe {
        let mut object = null_mut();
        let result = (factory.GetForWindow)(factory.this(), window, &INPUT_PANE_2, &raw mut object);
        let pane = Com::<IInputPane2>::from(result, object)?;
        let mut done = false;
        (if show { pane.TryShow } else { pane.TryHide })(pane.this(), &raw mut done);
    }
    Some(())
}
