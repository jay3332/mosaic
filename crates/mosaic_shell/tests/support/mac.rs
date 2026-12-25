//! Plays the user on a Mac, and reads what VoiceOver would.
//!
//! macOS only lets programs do that which the user has allowed to control the computer, or which were started by one that is.

use std::ffi::c_void;
use std::process::Command;
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send, msg_send_id};
use objc2_foundation::{NSArray, NSNumber, NSObject, NSPoint, NSSize, NSString};

type Ref = *const c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn CGEventCreateMouseEvent(source: Ref, kind: u32, place: Place, button: u32) -> Ref;
    fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Ref;
    fn CGEventCreateScrollWheelEvent2(
        source: Ref,
        unit: u32,
        count: u32,
        y: i32,
        x: i32,
        z: i32,
    ) -> Ref;
    fn CGEventSetFlags(event: Ref, flags: u64);
    fn CGEventSetIntegerValueField(event: Ref, field: u32, value: i64);
    fn CGEventPost(tap: u32, event: Ref);
    fn AXUIElementCreateApplication(process: i32) -> Ref;
    fn AXUIElementCopyAttributeValue(element: Ref, name: Ref, value: *mut Ref) -> i32;
    fn AXUIElementSetAttributeValue(element: Ref, name: Ref, value: Ref) -> i32;
    fn AXUIElementPerformAction(element: Ref, name: Ref) -> i32;
    fn AXUIElementCopyActionNames(element: Ref, names: *mut Ref) -> i32;
    fn AXValueGetValue(value: Ref, kind: u32, out: *mut c_void) -> u8;
    fn AXValueCreate(kind: u32, value: *const c_void) -> Ref;
    fn CFRelease(object: Ref);
    fn CFRetain(object: Ref) -> Ref;
}

/// Whether we may type and click. Says so when a test is skipped.
pub fn allowed() -> bool {
    // SAFETY: a plain query.
    let allowed = unsafe { AXIsProcessTrusted() } != 0;
    if !allowed {
        eprintln!("skipped: the user hasn't allowed this program to control the computer");
    }
    allowed
}

fn post(event: Ref) {
    assert!(!event.is_null());
    // SAFETY: an event that we own.
    unsafe {
        CGEventPost(0, event);
        CFRelease(event);
    }
    std::thread::sleep(Duration::from_millis(15));
}

pub const LEFT: u32 = 0;
pub const RIGHT: u32 = 1;
pub const MIDDLE: u32 = 2;

fn mouse(kind: u32, x: f64, y: f64, button: u32, clicks: i64) {
    const CLICKS: u32 = 1;
    // SAFETY: a valid kind and button.
    unsafe {
        let event = CGEventCreateMouseEvent(std::ptr::null(), kind, Place { x, y }, button);
        CGEventSetIntegerValueField(event, CLICKS, clicks);
        post(event);
    }
}

/// In points, from the upper left corner of the first display.
pub fn move_to(x: f64, y: f64) {
    mouse(5, x, y, LEFT, 0);
}

pub fn press(button: u32, x: f64, y: f64) {
    mouse([1, 3, 25][button as usize], x, y, button, 1);
}

pub fn release(button: u32, x: f64, y: f64) {
    mouse([2, 4, 26][button as usize], x, y, button, 1);
}

pub fn double_click(x: f64, y: f64) {
    for clicks in [1, 2] {
        mouse(1, x, y, LEFT, clicks);
        mouse(2, x, y, LEFT, clicks);
    }
}

/// With the left button held.
pub fn drag_to(x: f64, y: f64) {
    mouse(6, x, y, LEFT, 1);
}

/// Lines of a wheel, or pixels of a trackpad.
pub fn scroll(pixels: bool, x: i32, y: i32) {
    // SAFETY: plain numbers.
    post(unsafe {
        CGEventCreateScrollWheelEvent2(std::ptr::null(), u32::from(!pixels), 2, y, x, 0)
    });
}

pub const SHIFT: (u16, u64) = (56, 1 << 17);
pub const OPTION: (u16, u64) = (58, 1 << 19);
pub const COMMAND: (u16, u64) = (55, 1 << 20);

/// The codes of the keys on an American keyboard.
pub fn code(key: char) -> u16 {
    const KEYS: [&str; 5] = [
        "asdfhgzxcv\u{0}bqweryt1234",
        "65=97-80]ou[ip\rlj'k;\\,/nm.",
        "\t ",
        "`\u{8}",
        "\u{1b}",
    ];
    const FIRST: [u16; 5] = [0, 22, 48, 50, 53];
    KEYS.iter()
        .zip(FIRST)
        .find_map(|(keys, first)| Some(first + keys.chars().position(|k| k == key)? as u16))
        .unwrap_or_else(|| panic!("where is {key:?}?"))
}

pub fn key(code: u16, down: bool, flags: u64) {
    // SAFETY: plain numbers.
    unsafe {
        let event = CGEventCreateKeyboardEvent(std::ptr::null(), code, down);
        CGEventSetFlags(event, flags);
        post(event);
    }
}

pub fn tap(key_code: u16) {
    key(key_code, true, 0);
    key(key_code, false, 0);
}

pub fn with((modifier, flag): (u16, u64), key_code: u16) {
    key(modifier, true, flag);
    key(key_code, true, flag);
    key(key_code, false, flag);
    key(modifier, false, 0);
}

/// Everything before the caret. This works without a menu, unlike the shortcut for all of the text.
pub fn select_line() {
    const LEFT: u16 = 123;
    let flags = COMMAND.1 | SHIFT.1;
    key(COMMAND.0, true, COMMAND.1);
    key(SHIFT.0, true, flags);
    key(LEFT, true, flags);
    key(LEFT, false, flags);
    key(SHIFT.0, false, COMMAND.1);
    key(COMMAND.0, false, 0);
}

pub fn type_text(text: &str) {
    const SHIFTED: &str = "~_+{}|:\"<>?";
    const PLAIN: &str = "`-=[]\\;',./";
    for c in text.chars() {
        if let Some(i) = SHIFTED.find(c) {
            with(SHIFT, code(PLAIN[i..].chars().next().unwrap()));
        } else if c.is_ascii_uppercase() {
            with(SHIFT, code(c.to_ascii_lowercase()));
        } else {
            tap(code(c));
        }
    }
}

/// Something that assistive programs see.
pub struct Element(Ref);

impl Drop for Element {
    fn drop(&mut self) {
        // SAFETY: we own it.
        unsafe { CFRelease(self.0) };
    }
}

fn name(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

fn pointer<T>(object: &T) -> Ref {
    std::ptr::from_ref(object).cast()
}

impl Element {
    pub fn program(process: u32) -> Self {
        // SAFETY: a process that runs.
        Self(unsafe { AXUIElementCreateApplication(process as i32) })
    }

    fn get(&self, attribute: &str) -> Option<Self> {
        let mut value = std::ptr::null();
        // SAFETY: a valid element and name, and room for the answer, which we own.
        let error = unsafe {
            AXUIElementCopyAttributeValue(self.0, pointer(&*name(attribute)), &raw mut value)
        };
        (error == 0 && !value.is_null()).then(|| Self(value))
    }

    /// The elements in this attribute, `AXChildren` or `AXWindows`.
    pub fn list(&self, attribute: &str) -> Vec<Self> {
        let Some(list) = self.get(attribute) else {
            return Vec::new();
        };
        // SAFETY: these attributes are lists, and lists of both frameworks are the same. Each element is kept beyond the list.
        unsafe {
            let list = &*list.0.cast::<NSArray<NSObject>>();
            list.iter().map(|e| Self(CFRetain(pointer(e)))).collect()
        }
    }

    /// An attribute as text. Numbers become their digits.
    pub fn text(&self, attribute: &str) -> String {
        let Some(value) = self.get(attribute) else {
            return String::new();
        };
        // SAFETY: all objects have a description.
        let text: Retained<NSString> =
            unsafe { msg_send_id![&*value.0.cast::<NSObject>(), description] };
        text.to_string()
    }

    /// Where it is, and how large: from the upper left corner of the first display.
    pub fn place(&self) -> (Place, Place) {
        let read = |attribute, kind| {
            let mut place = Place::default();
            if let Some(value) = self.get(attribute) {
                // SAFETY: the value has this type, and there is room for it.
                unsafe { AXValueGetValue(value.0, kind, (&raw mut place).cast()) };
            }
            place
        };
        (read("AXPosition", 1), read("AXSize", 2))
    }

    /// Moves and resizes a window, with its title bar.
    pub fn set_place(&self, x: f64, y: f64, width: f64, height: f64) -> bool {
        let set = |attribute, kind, x, y| {
            let place = Place { x, y };
            // SAFETY: a valid element, name and value. The value is ours, and freed again.
            unsafe {
                let value = Self(AXValueCreate(kind, (&raw const place).cast()));
                AXUIElementSetAttributeValue(self.0, pointer(&*name(attribute)), value.0) == 0
            }
        };
        set("AXPosition", 1, x, y) && set("AXSize", 2, width, height)
    }

    /// What can be done with it. Programs name their own actions with several lines, the first is `Name:` and what people read.
    pub fn actions(&self) -> Vec<String> {
        let mut names = std::ptr::null();
        // SAFETY: a valid element, and room for the answer, a list of texts that we own.
        unsafe {
            if AXUIElementCopyActionNames(self.0, &raw mut names) != 0 || names.is_null() {
                return Vec::new();
            }
            let names = Self(names);
            let list = &*names.0.cast::<NSArray<NSString>>();
            list.iter().map(|n| n.to_string()).collect()
        }
    }

    /// Does this with the first element inside whose title, description or value contains the text, and which can do it.
    pub fn act_on(&self, text: &str, action: &str) -> bool {
        self.list("AXChildren").iter().any(|child| {
            let texts = ["AXTitle", "AXDescription", "AXValue"].map(|a| child.text(a));
            let mut actions = child.actions().into_iter();
            let action_there = actions
                .find(|a| a == action || a.lines().next() == Some(&format!("Name:{action}")));
            let here = texts.iter().any(|t| t.contains(text));
            here && action_there.is_some_and(|a| child.act(&a)) || child.act_on(text, action)
        })
    }

    pub fn act(&self, action: &str) -> bool {
        // SAFETY: a valid element and name.
        unsafe { AXUIElementPerformAction(self.0, pointer(&*name(action))) == 0 }
    }

    pub fn set_flag(&self, attribute: &str, on: bool) -> bool {
        let value = NSNumber::new_bool(on);
        // SAFETY: a valid element, name and value.
        unsafe {
            AXUIElementSetAttributeValue(self.0, pointer(&*name(attribute)), pointer(&*value)) == 0
        }
    }

    pub fn set_text(&self, attribute: &str, text: &str) -> bool {
        // SAFETY: as above.
        unsafe {
            AXUIElementSetAttributeValue(self.0, pointer(&*name(attribute)), pointer(&*name(text)))
                == 0
        }
    }

    /// The first one inside whose title, description or value is this.
    pub fn find(&self, wanted: &str) -> Option<Self> {
        for child in self.list("AXChildren") {
            let texts = ["AXTitle", "AXDescription", "AXValue"].map(|a| child.text(a));
            if texts.iter().any(|t| t == wanted) {
                return Some(child);
            }
            if let Some(found) = child.find(wanted) {
                return Some(found);
            }
        }
        None
    }

    /// Everything in it, a line for each.
    pub fn describe(&self, indent: usize) -> String {
        let (place, size) = self.place();
        let texts = ["AXRole", "AXTitle", "AXDescription", "AXValue"].map(|a| self.text(a));
        let mut all = format!(
            "{:indent$}{} '{}' '{}' '{}' at {}, {}, {} x {}, {:?}\n",
            "",
            texts[0],
            texts[1],
            texts[2],
            texts[3],
            place.x,
            place.y,
            size.x,
            size.y,
            self.actions()
        );
        for child in self.list("AXChildren") {
            all += &child.describe(indent + 2);
        }
        all
    }
}

/// Switches all of the desktop. The user's setting comes back with the end.
pub struct Dark(bool);

fn theme<R>(name: &std::ffi::CStr, call: impl FnOnce(Ref) -> R) -> Option<R> {
    unsafe extern "C" {
        fn dlopen(path: *const i8, mode: i32) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const i8) -> Ref;
    }
    // SAFETY: strings that end with zero. The library stays.
    let function = unsafe {
        let path = c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight";
        dlsym(dlopen(path.as_ptr().cast(), 1), name.as_ptr().cast())
    };
    (!function.is_null()).then(|| call(function))
}

impl Dark {
    fn set(on: bool) -> Option<()> {
        theme(c"SLSSetAppearanceThemeLegacy", |f| {
            // SAFETY: the function has this type.
            unsafe { std::mem::transmute::<Ref, extern "C" fn(bool)>(f)(on) }
        })
    }

    pub fn new() -> Option<Self> {
        let before = theme(c"SLSGetAppearanceThemeLegacy", |f| {
            // SAFETY: the function has this type.
            unsafe { std::mem::transmute::<Ref, extern "C" fn() -> bool>(f)() }
        })?;
        Self::set(!before)?;
        Some(Self(before))
    }
}

impl Drop for Dark {
    fn drop(&mut self) {
        Self::set(self.0);
    }
}

/// A second display that doesn't exist, with two pixels for each point. The classes for it aren't documented, so it may not be there.
pub struct Display {
    object: Retained<AnyObject>,
    pub number: u32,
}

impl Display {
    /// So many points, and pictures a second.
    pub fn new(width: u32, height: u32, rate: f64) -> Option<Self> {
        use objc2::runtime::AnyClass;
        let [descriptor, display, mode, settings] = [
            "CGVirtualDisplayDescriptor",
            "CGVirtualDisplay",
            "CGVirtualDisplayMode",
            "CGVirtualDisplaySettings",
        ]
        .map(AnyClass::get);
        let (descriptor, display, mode, settings) = (descriptor?, display?, mode?, settings?);
        // SAFETY: the methods have these types in all versions of macOS that have the classes.
        unsafe {
            let about: Retained<AnyObject> = msg_send_id![descriptor, new];
            let queue: Retained<AnyObject> = {
                unsafe extern "C" {
                    fn dispatch_queue_create(name: *const i8, attributes: Ref) -> *mut AnyObject;
                }
                Retained::from_raw(dispatch_queue_create(std::ptr::null(), std::ptr::null()))?
            };
            let _: () = msg_send![&about, setQueue: &*queue];
            let _: () = msg_send![&about, setName: &*name("Test")];
            let _: () = msg_send![&about, setMaxPixelsWide: width * 2];
            let _: () = msg_send![&about, setMaxPixelsHigh: height * 2];
            // The colors of sRGB.
            let _: () = msg_send![&about, setRedPrimary: NSPoint::new(0.64, 0.33)];
            let _: () = msg_send![&about, setGreenPrimary: NSPoint::new(0.3, 0.6)];
            let _: () = msg_send![&about, setBluePrimary: NSPoint::new(0.15, 0.06)];
            let _: () = msg_send![&about, setWhitePoint: NSPoint::new(0.3127, 0.329)];
            let size = NSSize::new(300.0, 200.0);
            let _: () = msg_send![&about, setSizeInMillimeters: size];
            for (i, set) in [0x1234u32, 0x5678, 1].into_iter().enumerate() {
                match i {
                    0 => {
                        let _: () = msg_send![&about, setVendorID: set];
                    }
                    1 => {
                        let _: () = msg_send![&about, setProductID: set];
                    }
                    _ => {
                        let _: () = msg_send![&about, setSerialNum: set];
                    }
                }
            }
            let object: Option<Retained<AnyObject>> =
                msg_send_id![msg_send_id![display, alloc], initWithDescriptor: &*about];
            let object = object?;
            let mode: Retained<AnyObject> = msg_send_id![msg_send_id![mode, alloc], initWithWidth: width, height: height, refreshRate: rate];
            let list: Retained<AnyObject> = msg_send_id![class!(NSArray), arrayWithObject: &*mode];
            let settings: Retained<AnyObject> = msg_send_id![settings, new];
            let _: () = msg_send![&settings, setHiDPI: 1u32];
            let _: () = msg_send![&settings, setModes: &*list];
            let applied: bool = msg_send![&object, applySettings: &*settings];
            if !applied {
                return None;
            }
            let number: u32 = msg_send![&object, displayID];
            Some(Self { object, number })
        }
    }

    /// Pictures a second, as the system has understood it.
    pub fn rate(&self) -> f64 {
        #[link(name = "CoreGraphics", kind = "framework")]
        unsafe extern "C" {
            fn CGDisplayCopyDisplayMode(display: u32) -> Ref;
            fn CGDisplayModeGetRefreshRate(mode: Ref) -> f64;
        }
        // SAFETY: the display has a mode, which is owned here.
        unsafe {
            let mode = CGDisplayCopyDisplayMode(self.number);
            assert!(!mode.is_null());
            let rate = CGDisplayModeGetRefreshRate(mode);
            CFRelease(mode);
            rate
        }
    }

    /// Where it is, and how large, in points.
    pub fn bounds(&self) -> (Place, Place) {
        #[repr(C)]
        struct Rect(Place, Place);
        unsafe extern "C" {
            fn CGDisplayBounds(display: u32) -> Rect;
        }
        let _ = &self.object;
        // SAFETY: a plain query.
        let r = unsafe { CGDisplayBounds(self.number) };
        (r.0, r.1)
    }
}

/// Runs a line of AppleScript.
pub fn script(line: &str) -> String {
    super::output(Command::new("osascript").args(["-e", line]))
}

/// Another keyboard or input method. The one of before comes back with the end.
pub struct InputSource(String);

impl InputSource {
    fn select(ids: &[&str]) -> Result<String, String> {
        let program = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/support/input_source.swift"
        );
        let result = Command::new("swift").arg(program).args(ids).output();
        let result = result.map_err(|e| format!("swift: {e}"))?;
        let said = String::from_utf8_lossy(&result.stdout).into_owned();
        if !result.status.success() {
            return Err(said + &String::from_utf8_lossy(&result.stderr));
        }
        Ok(said.lines().next().unwrap_or_default().to_owned())
    }

    /// The last of them, for which the others are needed. Says so when a test is skipped.
    pub fn new(ids: &[&str]) -> Option<Self> {
        match Self::select(ids) {
            Ok(before) => Some(Self(before)),
            Err(error) => {
                eprintln!("skipped: {error}");
                None
            }
        }
    }
}

impl Drop for InputSource {
    fn drop(&mut self) {
        if let Err(error) = Self::select(&[&self.0]) {
            eprintln!("{} doesn't come back: {error}", self.0);
        }
    }
}
