//! Files and text dragged in from other programs.

use std::cell::Cell;
use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::{null_mut, without_provenance_mut};

use windows_sys::Win32::Foundation::{
    E_NOINTERFACE, E_POINTER, HGLOBAL, HWND, POINT, POINTL, S_OK,
};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Ole::{
    CF_HDROP, CF_UNICODETEXT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, OleInitialize,
    RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows_sys::Win32::UI::Shell::DragQueryFileW;
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl};

use super::com::IDataObject;
use super::window::Window;
use super::{from_wide, state};
use crate::event::{Drop, Event};
use crate::geometry::Point;
use crate::options::WindowId;

const UNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const DROP_TARGET: GUID = GUID::from_u128(0x00000122_0000_0000_c000_000000000046);

/// Our object with the interface `IDropTarget`. The system calls it on the thread of the window.
#[repr(C)]
pub(super) struct Target {
    methods: &'static Methods,
    references: Cell<u32>,
    window: WindowId,
    /// Whether what is being dragged can be used.
    useful: Cell<bool>,
}

#[repr(C)]
struct Methods {
    base: IUnknown_Vtbl,
    drag_enter:
        unsafe extern "system" fn(*mut c_void, *mut c_void, u32, POINTL, *mut u32) -> HRESULT,
    drag_over: unsafe extern "system" fn(*mut c_void, u32, POINTL, *mut u32) -> HRESULT,
    drag_leave: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    drop: unsafe extern "system" fn(*mut c_void, *mut c_void, u32, POINTL, *mut u32) -> HRESULT,
}

static METHODS: Methods = Methods {
    base: IUnknown_Vtbl {
        QueryInterface: query,
        AddRef: add_reference,
        Release: release,
    },
    drag_enter,
    drag_over,
    drag_leave,
    drop,
};

/// Lets things be dropped on a window. The result is for [`revoke`].
pub(super) fn register(window: &Window) -> *mut Target {
    let target = Box::into_raw(Box::new(Target {
        methods: &METHODS,
        references: Cell::new(1),
        window: window.id,
        useful: Cell::new(false),
    }));
    // SAFETY: the object has the right methods, and lives until its last reference is given back. The first call does what the second needs, and
    // never has to be undone, because the thread ends with the program.
    unsafe {
        OleInitialize(std::ptr::null());
        if RegisterDragDrop(window.handle, target.cast()) < 0 {
            release(target.cast());
            return null_mut();
        }
    }
    target
}

/// Ends it, before the window is gone.
pub(super) fn revoke(window: HWND, target: *mut Target) {
    if !target.is_null() {
        // SAFETY: registered with this window, and our reference is given back only here.
        unsafe {
            RevokeDragDrop(window);
            release(target.cast());
        }
    }
}

/// # Safety
/// `this` must come from `register`, and not be freed yet. All methods below are only called by the system, with such objects.
unsafe fn this<'a>(this: *mut c_void) -> &'a Target {
    // SAFETY: promised by the caller.
    unsafe { &*this.cast::<Target>() }
}

unsafe extern "system" fn query(
    object: *mut c_void,
    id: *const GUID,
    result: *mut *mut c_void,
) -> HRESULT {
    if result.is_null() {
        return E_POINTER;
    }
    // SAFETY: the caller gives valid pointers.
    unsafe {
        let id = &*id;
        let same = |b: &GUID| {
            (id.data1, id.data2, id.data3, id.data4) == (b.data1, b.data2, b.data3, b.data4)
        };
        if !same(&UNKNOWN) && !same(&DROP_TARGET) {
            *result = null_mut();
            return E_NOINTERFACE;
        }
        add_reference(object);
        *result = object;
    }
    S_OK
}

unsafe extern "system" fn add_reference(object: *mut c_void) -> u32 {
    // SAFETY: a valid object.
    let references = unsafe { &this(object).references };
    references.set(references.get() + 1);
    references.get()
}

unsafe extern "system" fn release(object: *mut c_void) -> u32 {
    // SAFETY: a valid object. It was made by `Box`, and this is the last reference when there are none left.
    unsafe {
        let left = this(object).references.get() - 1;
        this(object).references.set(left);
        if left == 0 {
            std::mem::drop(Box::from_raw(object.cast::<Target>()));
        }
        left
    }
}

impl Target {
    /// Tells the program where something is.
    fn over(&self, at: POINTL, effect: *mut u32) {
        // SAFETY: the system gives a valid pointer.
        let effect = unsafe { &mut *effect };
        let Some((window, position)) = self.position(at).filter(|_| self.useful.get()) else {
            *effect = DROPEFFECT_NONE;
            return;
        };
        *effect = accepted(*effect);
        window.event(Event::Drop(Drop::Over(position)));
    }

    fn position(&self, at: POINTL) -> Option<(std::rc::Rc<Window>, Point)> {
        let window = state()?.window(self.window)?;
        let mut point = POINT { x: at.x, y: at.y };
        // SAFETY: the window exists and the point is valid.
        unsafe { ScreenToClient(window.handle, &raw mut point) };
        let point = window.point(point.x as f32, point.y as f32);
        Some((window, point))
    }
}

/// What will be done, of what is allowed. Files are read, so they stay where they are.
fn accepted(allowed: u32) -> u32 {
    if allowed & DROPEFFECT_COPY != 0 {
        DROPEFFECT_COPY
    } else {
        allowed & DROPEFFECT_LINK
    }
}

unsafe extern "system" fn drag_enter(
    object: *mut c_void,
    data: *mut c_void,
    _: u32,
    at: POINTL,
    effect: *mut u32,
) -> HRESULT {
    // SAFETY: a valid object, and valid data.
    let (target, useful) = unsafe {
        (
            this(object),
            has(data, CF_HDROP) || has(data, CF_UNICODETEXT),
        )
    };
    target.useful.set(useful);
    target.over(at, effect);
    S_OK
}

unsafe extern "system" fn drag_over(
    object: *mut c_void,
    _: u32,
    at: POINTL,
    effect: *mut u32,
) -> HRESULT {
    // SAFETY: a valid object.
    unsafe { this(object) }.over(at, effect);
    S_OK
}

unsafe extern "system" fn drag_leave(object: *mut c_void) -> HRESULT {
    // SAFETY: a valid object.
    let target = unsafe { this(object) };
    if target.useful.replace(false)
        && let Some(window) = state().and_then(|s| s.window(target.window))
    {
        window.event(Event::Drop(Drop::Left));
    }
    S_OK
}

unsafe extern "system" fn drop(
    object: *mut c_void,
    data: *mut c_void,
    _: u32,
    at: POINTL,
    effect: *mut u32,
) -> HRESULT {
    // SAFETY: a valid object, and valid data.
    let (target, files) = unsafe { (this(object), files(data)) };
    let text = if files.is_empty() {
        // SAFETY: valid data.
        unsafe { text(data) }
    } else {
        None
    };
    // SAFETY: the system gives a valid pointer.
    let effect = unsafe { &mut *effect };
    target.useful.set(false);
    let Some((window, position)) = target.position(at) else {
        *effect = DROPEFFECT_NONE;
        return S_OK;
    };
    if files.is_empty() && text.is_none() {
        *effect = DROPEFFECT_NONE;
        window.event(Event::Drop(Drop::Left));
    } else {
        *effect = accepted(*effect);
        window.event(Event::Drop(Drop::Dropped {
            position,
            files,
            text,
        }));
    }
    S_OK
}

/// Drags something in, and lets it go. Returns what was accepted.
#[cfg(test)]
pub(super) fn play(target: *mut c_void, data: *mut c_void, at: POINTL, allowed: u32) -> u32 {
    let mut effect = allowed;
    // SAFETY: used by the tests as the system does.
    unsafe {
        let methods = this(target).methods;
        (methods.drag_enter)(target, data, 0, at, &raw mut effect);
        effect = allowed;
        (methods.drag_over)(target, 0, at, &raw mut effect);
        effect = allowed;
        (methods.drop)(target, data, 0, at, &raw mut effect);
    }
    effect
}

fn description(format: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: format,
        ptd: null_mut(),
        dwAspect: DVASPECT_CONTENT,
        lindex: -1,
        tymed: TYMED_HGLOBAL as u32,
    }
}

/// # Safety
/// `data` must be null or have the interface `IDataObject`.
unsafe fn has(data: *mut c_void, format: u16) -> bool {
    // SAFETY: promised by the caller.
    unsafe {
        !data.is_null()
            && ((*data.cast::<&IDataObject>()).QueryGetData)(data, &description(format)) == S_OK
    }
}

/// Calls a function with the memory that has the data in a format.
///
/// # Safety
/// As for `has`.
unsafe fn with_data<R>(data: *mut c_void, format: u16, f: impl FnOnce(HGLOBAL) -> R) -> Option<R> {
    if data.is_null() {
        return None;
    }
    // SAFETY: promised by the caller. The medium is freed after use.
    unsafe {
        let mut medium: STGMEDIUM = std::mem::zeroed();
        if ((*data.cast::<&IDataObject>()).GetData)(data, &description(format), &raw mut medium) < 0
        {
            return None;
        }
        let result = (medium.tymed == TYMED_HGLOBAL as u32 && !medium.u.hGlobal.is_null())
            .then(|| f(medium.u.hGlobal));
        ReleaseStgMedium(&raw mut medium);
        result
    }
}

/// # Safety
/// As for `has`.
unsafe fn files(data: *mut c_void) -> Vec<PathBuf> {
    let read = |memory: HGLOBAL| {
        let list = without_provenance_mut(memory as usize);
        // SAFETY: the memory has this format. First asks for the number and the lengths, then gives as much room.
        unsafe {
            let count = DragQueryFileW(list, u32::MAX, null_mut(), 0);
            let file = |i| {
                let mut name = vec![0u16; DragQueryFileW(list, i, null_mut(), 0) as usize + 1];
                let len = DragQueryFileW(list, i, name.as_mut_ptr(), name.len() as u32);
                PathBuf::from(OsString::from_wide(&name[..len as usize]))
            };
            (0..count).map(file).collect()
        }
    };
    // SAFETY: promised by the caller.
    unsafe { with_data(data, CF_HDROP, read) }.unwrap_or_default()
}

/// # Safety
/// As for `has`.
unsafe fn text(data: *mut c_void) -> Option<String> {
    let read = |memory: HGLOBAL| {
        // SAFETY: the memory is unlocked after use, and is as large as the system says.
        unsafe {
            let text = GlobalLock(memory).cast::<u16>();
            if text.is_null() {
                return None;
            }
            let result = from_wide(std::slice::from_raw_parts(text, GlobalSize(memory) / 2));
            GlobalUnlock(memory);
            Some(result.replace("\r\n", "\n"))
        }
    };
    // SAFETY: promised by the caller.
    unsafe { with_data(data, CF_UNICODETEXT, read) }.flatten()
}
