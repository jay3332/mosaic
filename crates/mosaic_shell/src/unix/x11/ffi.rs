//! The parts of Xlib and its extensions that are used, as in their C headers.

#![allow(non_snake_case, non_upper_case_globals, clippy::upper_case_acronyms)]

use std::ffi::{c_char, c_int, c_long, c_short, c_uchar, c_uint, c_ulong, c_void};

use crate::platform::dl::library;

pub type XID = c_ulong;
pub type Window = XID;
pub type Atom = c_ulong;
pub type Time = c_ulong;
pub type Colormap = XID;
pub type Bool = c_int;
pub type KeySym = XID;

/// `Display`, `Visual`, `GC`, `XIM` and `XIC` are only passed around.
pub type Display = c_void;
pub type Visual = c_void;
pub type Gc = *mut c_void;
pub type Xim = *mut c_void;
pub type Xic = *mut c_void;

pub const KeyPress: c_int = 2;
pub const KeyRelease: c_int = 3;
pub const ButtonPress: c_int = 4;
pub const ButtonRelease: c_int = 5;
pub const MotionNotify: c_int = 6;
pub const EnterNotify: c_int = 7;
pub const LeaveNotify: c_int = 8;
pub const FocusIn: c_int = 9;
pub const FocusOut: c_int = 10;
pub const Expose: c_int = 12;
pub const DestroyNotify: c_int = 17;
pub const UnmapNotify: c_int = 18;
pub const MapNotify: c_int = 19;
pub const ConfigureNotify: c_int = 22;
pub const PropertyNotify: c_int = 28;
pub const SelectionClear: c_int = 29;
pub const SelectionRequest: c_int = 30;
pub const SelectionNotify: c_int = 31;
pub const ClientMessage: c_int = 33;
pub const MappingNotify: c_int = 34;
pub const GenericEvent: c_int = 35;

pub const KeyPressMask: c_long = 1;
pub const KeyReleaseMask: c_long = 1 << 1;
pub const ButtonPressMask: c_long = 1 << 2;
pub const ButtonReleaseMask: c_long = 1 << 3;
pub const EnterWindowMask: c_long = 1 << 4;
pub const LeaveWindowMask: c_long = 1 << 5;
pub const PointerMotionMask: c_long = 1 << 6;
pub const ExposureMask: c_long = 1 << 15;
pub const StructureNotifyMask: c_long = 1 << 17;
pub const SubstructureNotifyMask: c_long = 1 << 19;
pub const SubstructureRedirectMask: c_long = 1 << 20;
pub const FocusChangeMask: c_long = 1 << 21;
pub const PropertyChangeMask: c_long = 1 << 22;

pub const ShiftMask: c_uint = 1;
pub const ControlMask: c_uint = 1 << 2;
pub const Mod1Mask: c_uint = 1 << 3;
pub const Mod2Mask: c_uint = 1 << 4;
pub const Mod4Mask: c_uint = 1 << 6;

pub const CWBackPixel: c_ulong = 1 << 1;
pub const CWBorderPixel: c_ulong = 1 << 3;
pub const CWBitGravity: c_ulong = 1 << 4;
pub const CWEventMask: c_ulong = 1 << 11;
pub const CWColormap: c_ulong = 1 << 13;

pub const NorthWestGravity: c_int = 1;
pub const StaticGravity: c_int = 10;
pub const PropModeReplace: c_int = 0;
pub const PropertyDelete: c_int = 1;
pub const XA_PRIMARY: Atom = 1;
pub const XA_ATOM: Atom = 4;
pub const XA_CARDINAL: Atom = 6;
pub const XA_INTEGER: Atom = 19;
pub const XA_STRING: Atom = 31;
pub const XA_RESOURCE_MANAGER: Atom = 23;

pub const PMinSize: c_long = 1 << 4;
pub const PMaxSize: c_long = 1 << 5;
pub const PPosition: c_long = 1 << 2;
pub const PSize: c_long = 1 << 3;
pub const PWinGravity: c_long = 1 << 9;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XAnyEvent {
    pub type_: c_int,
    pub serial: c_ulong,
    pub send_event: Bool,
    pub display: *mut Display,
    pub window: Window,
}

/// `XKeyEvent`, and with other names for the last fields `XButtonEvent` and `XMotionEvent` (`keycode` is the button).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct XKeyEvent {
    pub any: XAnyEvent,
    pub root: Window,
    pub subwindow: Window,
    pub time: Time,
    pub x: c_int,
    pub y: c_int,
    pub x_root: c_int,
    pub y_root: c_int,
    pub state: c_uint,
    pub keycode: c_uint,
    pub same_screen: Bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XFocusChangeEvent {
    pub any: XAnyEvent,
    pub mode: c_int,
    pub detail: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XExposeEvent {
    pub any: XAnyEvent,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub count: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XConfigureEvent {
    /// `any.window` is the window the event was selected on.
    pub any: XAnyEvent,
    pub window: Window,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub border_width: c_int,
    pub above: Window,
    pub override_redirect: Bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XPropertyEvent {
    pub any: XAnyEvent,
    pub atom: Atom,
    pub time: Time,
    pub state: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XSelectionRequestEvent {
    /// `any.window` is the owner.
    pub any: XAnyEvent,
    pub requestor: Window,
    pub selection: Atom,
    pub target: Atom,
    pub property: Atom,
    pub time: Time,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XSelectionEvent {
    /// `any.window` is the requestor.
    pub any: XAnyEvent,
    pub selection: Atom,
    pub target: Atom,
    pub property: Atom,
    pub time: Time,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XClientMessageEvent {
    pub any: XAnyEvent,
    pub message_type: Atom,
    pub format: c_int,
    pub data: [c_long; 5],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XGenericEventCookie {
    pub type_: c_int,
    pub serial: c_ulong,
    pub send_event: Bool,
    pub display: *mut Display,
    pub extension: c_int,
    pub evtype: c_int,
    pub cookie: c_uint,
    pub data: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union XEvent {
    pub type_: c_int,
    pub any: XAnyEvent,
    pub key: XKeyEvent,
    pub focus: XFocusChangeEvent,
    pub expose: XExposeEvent,
    pub configure: XConfigureEvent,
    pub property: XPropertyEvent,
    pub selection_request: XSelectionRequestEvent,
    pub selection: XSelectionEvent,
    pub client: XClientMessageEvent,
    pub cookie: XGenericEventCookie,
    pub shm: XShmCompletionEvent,
    pub pad: [c_long; 24],
}

#[repr(C)]
pub struct XSetWindowAttributes {
    pub background_pixmap: XID,
    pub background_pixel: c_ulong,
    pub border_pixmap: XID,
    pub border_pixel: c_ulong,
    pub bit_gravity: c_int,
    pub win_gravity: c_int,
    pub backing_store: c_int,
    pub backing_planes: c_ulong,
    pub backing_pixel: c_ulong,
    pub save_under: Bool,
    pub event_mask: c_long,
    pub do_not_propagate_mask: c_long,
    pub override_redirect: Bool,
    pub colormap: Colormap,
    pub cursor: XID,
}

#[repr(C)]
pub struct XVisualInfo {
    pub visual: *mut Visual,
    pub visualid: c_ulong,
    pub screen: c_int,
    pub depth: c_int,
    pub class: c_int,
    pub red_mask: c_ulong,
    pub green_mask: c_ulong,
    pub blue_mask: c_ulong,
    pub colormap_size: c_int,
    pub bits_per_rgb: c_int,
}

#[repr(C)]
pub struct XSizeHints {
    pub flags: c_long,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub min_width: c_int,
    pub min_height: c_int,
    pub max_width: c_int,
    pub max_height: c_int,
    pub width_inc: c_int,
    pub height_inc: c_int,
    pub min_aspect: [c_int; 2],
    pub max_aspect: [c_int; 2],
    pub base_width: c_int,
    pub base_height: c_int,
    pub win_gravity: c_int,
}

#[repr(C)]
pub struct XClassHint {
    pub res_name: *const c_char,
    pub res_class: *const c_char,
}

#[repr(C)]
pub struct XImage {
    pub width: c_int,
    pub height: c_int,
    pub xoffset: c_int,
    pub format: c_int,
    pub data: *mut c_char,
    pub byte_order: c_int,
    pub bitmap_unit: c_int,
    pub bitmap_bit_order: c_int,
    pub bitmap_pad: c_int,
    pub depth: c_int,
    pub bytes_per_line: c_int,
    pub bits_per_pixel: c_int,
    pub red_mask: c_ulong,
    pub green_mask: c_ulong,
    pub blue_mask: c_ulong,
    pub obdata: *mut c_void,
    pub functions: [*mut c_void; 6],
}

#[repr(C)]
pub struct XShmSegmentInfo {
    pub shmseg: c_ulong,
    pub shmid: c_int,
    pub shmaddr: *mut c_char,
    pub readOnly: Bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XPoint {
    pub x: c_short,
    pub y: c_short,
}

pub const XIMPreeditCallbacks: c_ulong = 0x0002;
pub const XIMPreeditNothing: c_ulong = 0x0008;
pub const XIMPreeditNone: c_ulong = 0x0010;
pub const XIMStatusNothing: c_ulong = 0x0400;
pub const XIMStatusNone: c_ulong = 0x0800;
pub const XLookupChars: c_int = 2;
pub const XLookupBoth: c_int = 4;
pub const XBufferOverflow: c_int = -1;
pub const XIMReverse: c_ulong = 1;
pub const XIMHighlight: c_ulong = 1 << 2;

#[repr(C)]
pub struct XIMStyles {
    pub count: u16,
    pub styles: *mut c_ulong,
}

#[repr(C)]
pub struct XIMCallback {
    pub client_data: *mut c_char,
    pub callback: *const c_void,
}

#[repr(C)]
pub struct XIMText {
    pub length: u16,
    pub feedback: *mut c_ulong,
    pub encoding_is_wchar: Bool,
    pub string: *mut c_char,
}

#[repr(C)]
pub struct XIMPreeditDrawCallbackStruct {
    pub caret: c_int,
    pub chg_first: c_int,
    pub chg_length: c_int,
    pub text: *mut XIMText,
}

#[repr(C)]
pub struct XIMPreeditCaretCallbackStruct {
    pub position: c_int,
    pub direction: c_int,
    pub style: c_int,
}

pub type XErrorHandler = unsafe extern "C" fn(*mut Display, *mut XErrorEvent) -> c_int;
pub type XIDProc = unsafe extern "C" fn(*mut Display, *mut c_char, *mut c_char);
pub type XIOErrorHandler = unsafe extern "C" fn(*mut Display) -> c_int;
pub type XIOErrorExitHandler = unsafe extern "C" fn(*mut Display, *mut c_void);

#[repr(C)]
pub struct XErrorEvent {
    pub type_: c_int,
    pub display: *mut Display,
    pub resourceid: XID,
    pub serial: c_ulong,
    pub error_code: c_uchar,
    pub request_code: c_uchar,
    pub minor_code: c_uchar,
}

library! {
    /// libX11.
    Xlib [c"libX11.so.6", c"libX11.so"] {
        fn XInitThreads() -> c_int;
        fn XOpenDisplay(*const c_char) -> *mut Display;
        fn XCloseDisplay(*mut Display) -> c_int;
        fn XConnectionNumber(*mut Display) -> c_int;
        fn XPending(*mut Display) -> c_int;
        fn XEventsQueued(*mut Display, c_int) -> c_int;
        fn XNextEvent(*mut Display, *mut XEvent) -> c_int;
        fn XFlush(*mut Display) -> c_int;
        fn XSync(*mut Display, Bool) -> c_int;
        fn XFree(*mut c_void) -> c_int;
        fn XDefaultScreen(*mut Display) -> c_int;
        fn XDisplayWidth(*mut Display, c_int) -> c_int;
        fn XDisplayHeight(*mut Display, c_int) -> c_int;
        fn XRootWindow(*mut Display, c_int) -> Window;
        fn XMaxRequestSize(*mut Display) -> c_long;
        fn XSetErrorHandler(Option<XErrorHandler>) -> Option<XErrorHandler>;
        fn XInternAtoms(*mut Display, *const *const c_char, c_int, Bool, *mut Atom) -> c_int;
        fn XGetAtomName(*mut Display, Atom) -> *mut c_char;
        fn XMatchVisualInfo(*mut Display, c_int, c_int, c_int, *mut XVisualInfo) -> c_int;
        fn XCreateColormap(*mut Display, Window, *mut Visual, c_int) -> Colormap;
        fn XCreateWindow(*mut Display, Window, c_int, c_int, c_uint, c_uint, c_uint, c_int, c_uint, *mut Visual, c_ulong, *mut XSetWindowAttributes) -> Window;
        fn XDestroyWindow(*mut Display, Window) -> c_int;
        fn XMapRaised(*mut Display, Window) -> c_int;
        fn XRaiseWindow(*mut Display, Window) -> c_int;
        fn XIconifyWindow(*mut Display, Window, c_int) -> c_int;
        fn XResizeWindow(*mut Display, Window, c_uint, c_uint) -> c_int;
        fn XTranslateCoordinates(*mut Display, Window, Window, c_int, c_int, *mut c_int, *mut c_int, *mut Window) -> Bool;
        fn XChangeProperty(*mut Display, Window, Atom, Atom, c_int, c_int, *const c_uchar, c_int) -> c_int;
        fn XDeleteProperty(*mut Display, Window, Atom) -> c_int;
        fn XGetWindowProperty(*mut Display, Window, Atom, c_long, c_long, Bool, Atom, *mut Atom, *mut c_int, *mut c_ulong, *mut c_ulong, *mut *mut c_uchar) -> c_int;
        fn XSendEvent(*mut Display, Window, Bool, c_long, *mut XEvent) -> c_int;
        fn XSelectInput(*mut Display, Window, c_long) -> c_int;
        fn XSetWMNormalHints(*mut Display, Window, *mut XSizeHints);
        fn XSetWMProtocols(*mut Display, Window, *mut Atom, c_int) -> c_int;
        fn XSetClassHint(*mut Display, Window, *mut XClassHint) -> c_int;
        fn XSetTransientForHint(*mut Display, Window, Window) -> c_int;
        fn XCreateGC(*mut Display, XID, c_ulong, *mut c_void) -> Gc;
        fn XFreeGC(*mut Display, Gc) -> c_int;
        fn XPutImage(*mut Display, XID, Gc, *mut XImage, c_int, c_int, c_int, c_int, c_uint, c_uint) -> c_int;
        fn XInitImage(*mut XImage) -> c_int;
        fn XDefineCursor(*mut Display, Window, XID) -> c_int;
        fn XCreateFontCursor(*mut Display, c_uint) -> XID;
        fn XCreateBitmapFromData(*mut Display, XID, *const c_char, c_uint, c_uint) -> XID;
        fn XCreatePixmapCursor(*mut Display, XID, XID, *mut [u8; 16], *mut [u8; 16], c_uint, c_uint) -> XID;
        fn XFreePixmap(*mut Display, XID) -> c_int;
        fn XSetWindowBackground(*mut Display, Window, c_ulong) -> c_int;
        fn XSetSelectionOwner(*mut Display, Atom, Window, Time) -> c_int;
        fn XGetSelectionOwner(*mut Display, Atom) -> Window;
        fn XConvertSelection(*mut Display, Atom, Atom, Atom, Window, Time) -> c_int;
        fn XGetEventData(*mut Display, *mut XGenericEventCookie) -> Bool;
        fn XFreeEventData(*mut Display, *mut XGenericEventCookie);
        fn XQueryExtension(*mut Display, *const c_char, *mut c_int, *mut c_int, *mut c_int) -> Bool;
        fn XFilterEvent(*mut XEvent, Window) -> Bool;
        fn XSetLocaleModifiers(*const c_char) -> *mut c_char;
        fn XOpenIM(*mut Display, *mut c_void, *mut c_char, *mut c_char) -> Xim;
        fn XCloseIM(Xim) -> c_int;
        fn XDestroyIC(Xic);
        fn XSetICFocus(Xic);
        fn XUnsetICFocus(Xic);
        fn Xutf8LookupString(Xic, *mut XKeyEvent, *mut c_char, c_int, *mut KeySym, *mut c_int) -> c_int;
        fn Xutf8ResetIC(Xic) -> *mut c_char;
        fn XRegisterIMInstantiateCallback(*mut Display, *mut c_void, *mut c_char, *mut c_char, XIDProc, *mut c_char) -> Bool;
        fn XUnregisterIMInstantiateCallback(*mut Display, *mut c_void, *mut c_char, *mut c_char, XIDProc, *mut c_char) -> Bool;
        fn XLookupString(*mut XKeyEvent, *mut c_char, c_int, *mut KeySym, *mut c_void) -> c_int;
        fn XRefreshKeyboardMapping(*mut c_void) -> c_int;
        fn XkbSetDetectableAutoRepeat(*mut Display, Bool, *mut Bool) -> Bool;
        fn XQueryPointer(*mut Display, Window, *mut Window, *mut Window, *mut c_int, *mut c_int, *mut c_int, *mut c_int, *mut c_uint) -> Bool;
        fn XUngrabPointer(*mut Display, Time) -> c_int;
        fn XSetInputFocus(*mut Display, Window, c_int, Time) -> c_int;
        fn XVisualIDFromVisual(*mut Visual) -> c_ulong;
    }
    variadic {
        XCreateIC: unsafe extern "C" fn(Xim, ...) -> Xic,
        XSetICValues: unsafe extern "C" fn(Xic, ...) -> *mut c_char,
        XGetIMValues: unsafe extern "C" fn(Xim, ...) -> *mut c_char,
        XSetIMValues: unsafe extern "C" fn(Xim, ...) -> *mut c_char,
        XVaCreateNestedList: unsafe extern "C" fn(c_int, ...) -> *mut c_void,
    }
}

library! {
    /// Parts of libX11 that aren't in its headers or are newer.
    KeySyms [c"libX11.so.6", c"libX11.so"] {
        fn KeySymToUcs4(KeySym) -> c_uint;
    }
}

library! {
    /// Since libX11 1.7: be told that the server is gone instead of ending the process.
    IoErrors [c"libX11.so.6", c"libX11.so"] {
        fn XSetIOErrorExitHandler(*mut Display, XIOErrorExitHandler, *mut c_void);
        fn XSetIOErrorHandler(XIOErrorHandler) -> Option<XIOErrorHandler>;
    }
}

library! {
    /// libXext.
    Xext [c"libXext.so.6", c"libXext.so"] {
        fn XShmQueryExtension(*mut Display) -> Bool;
        fn XShmGetEventBase(*mut Display) -> c_int;
        fn XShmAttach(*mut Display, *mut XShmSegmentInfo) -> Bool;
        fn XShmDetach(*mut Display, *mut XShmSegmentInfo) -> Bool;
        fn XShmPutImage(*mut Display, XID, Gc, *mut XImage, c_int, c_int, c_int, c_int, c_uint, c_uint, Bool) -> Bool;
        fn XSyncInitialize(*mut Display, *mut c_int, *mut c_int) -> c_int;
        fn XSyncCreateCounter(*mut Display, XSyncValue) -> XID;
        fn XSyncSetCounter(*mut Display, XID, XSyncValue) -> c_int;
        fn XSyncDestroyCounter(*mut Display, XID) -> c_int;
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct XSyncValue {
    pub hi: c_int,
    pub lo: c_uint,
}

library! {
    /// libXcursor.
    Xcursor [c"libXcursor.so.1", c"libXcursor.so"] {
        fn XcursorLibraryLoadCursor(*mut Display, *const c_char) -> XID;
        fn XcursorSetDefaultSize(*mut Display, c_int) -> Bool;
    }
}

pub const XIAllDevices: c_int = 0;
pub const XIAllMasterDevices: c_int = 1;
pub const XI_DeviceChanged: c_int = 1;
pub const XI_ButtonPress: c_int = 4;
pub const XI_ButtonRelease: c_int = 5;
pub const XI_Motion: c_int = 6;
pub const XI_Enter: c_int = 7;
pub const XI_Leave: c_int = 8;
pub const XI_HierarchyChanged: c_int = 11;
pub const XI_TouchBegin: c_int = 18;
pub const XI_TouchUpdate: c_int = 19;
pub const XI_TouchEnd: c_int = 20;
pub const XIPointerEmulated: c_int = 1 << 16;
pub const XIValuatorClass: c_int = 2;
pub const XIScrollClass: c_int = 3;
pub const XIScrollTypeVertical: c_int = 1;

#[repr(C)]
pub struct XIEventMask {
    pub deviceid: c_int,
    pub mask_len: c_int,
    pub mask: *mut c_uchar,
}

#[repr(C)]
pub struct XIDeviceInfo {
    pub deviceid: c_int,
    pub name: *mut c_char,
    pub use_: c_int,
    pub attachment: c_int,
    pub enabled: Bool,
    pub num_classes: c_int,
    pub classes: *mut *mut XIAnyClassInfo,
}

#[repr(C)]
pub struct XIAnyClassInfo {
    pub type_: c_int,
    pub sourceid: c_int,
}

#[repr(C)]
pub struct XIValuatorClassInfo {
    pub any: XIAnyClassInfo,
    pub number: c_int,
    pub label: Atom,
    pub min: f64,
    pub max: f64,
    pub value: f64,
    pub resolution: c_int,
    pub mode: c_int,
}

#[repr(C)]
pub struct XIScrollClassInfo {
    pub any: XIAnyClassInfo,
    pub number: c_int,
    pub scroll_type: c_int,
    pub increment: f64,
    pub flags: c_int,
}

#[repr(C)]
pub struct XIButtonState {
    pub mask_len: c_int,
    pub mask: *mut c_uchar,
}

#[repr(C)]
pub struct XIValuatorState {
    pub mask_len: c_int,
    pub mask: *mut c_uchar,
    pub values: *mut f64,
}

#[repr(C)]
pub struct XIModifierState {
    pub base: c_int,
    pub latched: c_int,
    pub locked: c_int,
    pub effective: c_int,
}

/// `XIEnterEvent` begins with the same fields up to `event_y`.
#[repr(C)]
pub struct XIDeviceEvent {
    pub type_: c_int,
    pub serial: c_ulong,
    pub send_event: Bool,
    pub display: *mut Display,
    pub extension: c_int,
    pub evtype: c_int,
    pub time: Time,
    pub deviceid: c_int,
    pub sourceid: c_int,
    pub detail: c_int,
    pub root: Window,
    pub event: Window,
    pub child: Window,
    pub root_x: f64,
    pub root_y: f64,
    pub event_x: f64,
    pub event_y: f64,
    pub flags: c_int,
    pub buttons: XIButtonState,
    pub valuators: XIValuatorState,
    pub mods: XIModifierState,
    pub group: XIModifierState,
}

/// `XIEnterEvent`, used for `XI_Enter` and `XI_Leave`.
#[repr(C)]
pub struct XIEnterEvent {
    pub type_: c_int,
    pub serial: c_ulong,
    pub send_event: Bool,
    pub display: *mut Display,
    pub extension: c_int,
    pub evtype: c_int,
    pub time: Time,
    pub deviceid: c_int,
    pub sourceid: c_int,
    pub detail: c_int,
    pub root: Window,
    pub event: Window,
    pub child: Window,
    pub root_x: f64,
    pub root_y: f64,
    pub event_x: f64,
    pub event_y: f64,
    pub mode: c_int,
    pub focus: Bool,
    pub same_screen: Bool,
    pub buttons: XIButtonState,
    pub mods: XIModifierState,
    pub group: XIModifierState,
}

library! {
    /// libXi.
    Xinput2 [c"libXi.so.6", c"libXi.so"] {
        fn XIQueryVersion(*mut Display, *mut c_int, *mut c_int) -> c_int;
        fn XISelectEvents(*mut Display, Window, *mut XIEventMask, c_int) -> c_int;
        fn XIQueryDevice(*mut Display, c_int, *mut c_int) -> *mut XIDeviceInfo;
        fn XIFreeDeviceInfo(*mut XIDeviceInfo);
        fn XIUngrabDevice(*mut Display, c_int, Time) -> c_int;
    }
}

library! {
    /// libX11-xcb.
    XlibXcb [c"libX11-xcb.so.1", c"libX11-xcb.so"] {
        fn XGetXCBConnection(*mut Display) -> *mut c_void;
    }
}

library! {
    /// libxcb, which libX11 is built on.
    Xcb [c"libxcb.so.1", c"libxcb.so"] {
        fn xcb_generate_id(*mut c_void) -> u32;
        fn xcb_register_for_special_xge(*mut c_void, *mut c_void, u32, *mut u32) -> *mut c_void;
        fn xcb_unregister_for_special_event(*mut c_void, *mut c_void);
        fn xcb_poll_for_special_event(*mut c_void, *mut c_void) -> *mut c_void;
        fn xcb_get_extension_data(*mut c_void, *mut c_void) -> *const [u8; 12];
    }
}

library! {
    /// libxcb-present.
    XcbPresent [c"libxcb-present.so.0", c"libxcb-present.so"] {
        fn xcb_present_select_input(*mut c_void, u32, u32, u32) -> c_uint;
        fn xcb_present_notify_msc(*mut c_void, u32, u32, u64, u64, u64) -> c_uint;
    }
    variadic {
        // Not a function: the extension's description.
        xcb_present_id: *mut c_void,
    }
}

/// The server has finished reading shared memory.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct XShmCompletionEvent {
    pub any: XAnyEvent,
    pub major_code: c_int,
    pub minor_code: c_int,
    pub shmseg: c_ulong,
    pub offset: c_ulong,
}
