//! For a while: finds out what tests of apps ask to know which field has the keyboard.

use std::ffi::CString;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{ffi, msg_send, msg_send_id};
use objc2_foundation::{CGPoint, CGRect, CGSize, NSArray, NSObject, NSString};

static TRAITS: OnceLock<Imp> = OnceLock::new();

unsafe extern "C" fn yes(_: *mut AnyObject, _: Sel) -> Bool {
    Bool::YES
}

unsafe extern "C" fn editing(this: *mut AnyObject, sel: Sel) -> u64 {
    let old: unsafe extern "C" fn(*mut AnyObject, Sel) -> u64 =
        unsafe { std::mem::transmute(*TRAITS.get().expect("the old one")) };
    unsafe { old(this, sel) | 0x20_0000 | 0x4_0000 }
}

fn say(text: &str) {
    let Ok(path) = std::env::var("PROBE_LOG") else {
        return;
    };
    let path = path.replace(".log", "-look.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        _ = writeln!(file, "{text}");
    }
}

/// The methods of a class itself whose names have one of these words: name and types.
fn methods(class: &AnyClass) -> Vec<(Sel, String)> {
    let words = [
        "eyboardFocus",
        "irstResponder",
        "IsEditing",
        "ativeFocus",
        "ocusedElement",
        "TextOperations",
        "TextEntry",
    ];
    let all = class.instance_methods();
    (all.iter())
        .filter(|m| words.iter().any(|word| m.name().name().contains(word)))
        .map(|m| (m.name(), m.return_type().to_string()))
        .collect()
}

fn about(name: &str, object: &AnyObject) {
    let class = object.class();
    let mut text = format!("{name}: {}", class.name());
    let (traits, first): (u64, Bool) = unsafe {
        (
            msg_send![object, accessibilityTraits],
            msg_send![object, isFirstResponder],
        )
    };
    _ = write!(
        text,
        ", traits {traits:#x}, isFirstResponder {}",
        first.as_bool()
    );
    let mut at = Some(class);
    let mut seen = Vec::new();
    while let Some(class) = at {
        for (sel, types) in methods(class) {
            let name = sel.name().to_owned();
            if name.contains(':') || !name.starts_with("_accessibility") || seen.contains(&name) {
                continue;
            }
            if types == "B" || types == "c" {
                let value: Bool = unsafe { ffi_bool(object, sel) };
                _ = write!(text, "\n    {name} = {}", value.as_bool());
            } else if types == "@" {
                let value: *mut AnyObject = unsafe { ffi_object(object, sel) };
                let class = unsafe { value.as_ref() }.map_or("nil", |v| v.class().name());
                _ = write!(text, "\n    {name} = {class}");
            }
            seen.push(name);
        }
        at = class.superclass();
    }
    say(&text);
}

unsafe fn ffi_bool(object: &AnyObject, sel: Sel) -> Bool {
    let send: unsafe extern "C" fn(*const AnyObject, Sel) -> Bool =
        unsafe { std::mem::transmute(ffi::objc_msgSend as unsafe extern "C" fn()) };
    unsafe { send(object, sel) }
}

unsafe fn ffi_object(object: &AnyObject, sel: Sel) -> *mut AnyObject {
    let send: unsafe extern "C" fn(*const AnyObject, Sel) -> *mut AnyObject =
        unsafe { std::mem::transmute(ffi::objc_msgSend as unsafe extern "C" fn()) };
    unsafe { send(object, sel) }
}

fn change(variant: &str) {
    let Some(class) = AnyClass::get("AccessKitTextInputNode") else {
        return say("the class isn't there");
    };
    let raw: *mut ffi::objc_class = std::ptr::from_ref(class).cast_mut().cast();
    let add = |name: &str, imp: Imp, types: &str| {
        let types = CString::new(types).expect("types");
        let sel = Sel::register(name);
        let done = unsafe {
            ffi::class_replaceMethod(
                raw,
                sel.as_ptr(),
                Some(std::mem::transmute(imp)),
                types.as_ptr(),
            )
        };
        done
    };
    let yes: Imp =
        unsafe { std::mem::transmute(yes as unsafe extern "C" fn(*mut AnyObject, Sel) -> Bool) };
    match variant {
        "responder" => _ = add("isFirstResponder", yes, "B@:"),
        "inner" => _ = add("_accessibilityIsFirstResponder", yes, "B@:"),
        "traits" if TRAITS.get().is_none() => {
            let old = class
                .instance_method(Sel::register("accessibilityTraits"))
                .expect("it is there");
            _ = TRAITS.set(old.implementation());
            let new: Imp = unsafe {
                std::mem::transmute(editing as unsafe extern "C" fn(*mut AnyObject, Sel) -> u64)
            };
            _ = add("accessibilityTraits", new, "Q@:");
        }
        _ => {}
    }
}

pub(super) fn look(view: &AnyObject, text: &AnyObject) {
    static ONCE: OnceLock<()> = OnceLock::new();
    let Ok(variant) = std::env::var("PROBE_VARIANT") else {
        return;
    };
    if ONCE.set(()).is_err() {
        return;
    }
    say(&format!("variant {variant}"));
    for name in [
        "NSObject",
        "UIResponder",
        "UIView",
        "UIAccessibilityElement",
        "UIApplication",
        "UIWindow",
        "UITextField",
        "UITextInputMode",
    ] {
        if let Some(class) = AnyClass::get(name) {
            let all = methods(class)
                .into_iter()
                .map(|(sel, types)| format!("{types} {}", sel.name()));
            say(&format!(
                "{name} has {}",
                all.collect::<Vec<_>>().join(", ")
            ));
        }
    }
    unsafe {
        let window: Option<Retained<NSObject>> = msg_send_id![view, window];
        if variant == "native" {
            let field: Retained<NSObject> = msg_send_id![msg_send_id![AnyClass::get("UITextField").expect("it is there"), alloc], initWithFrame: CGRect::new(CGPoint::new(20.0, 200.0), CGSize::new(200.0, 40.0))];
            let () = msg_send![&field, setAccessibilityLabel: &*NSString::from_str("Native")];
            if let Some(window) = &window {
                let () = msg_send![window, addSubview: &*field];
            }
            let done: Bool = msg_send![&field, becomeFirstResponder];
            say(&format!("the native one: {}", done.as_bool()));
            about("native", &field);
            // It lives as long as the program.
            std::mem::forget(field);
        }
        let elements: Option<Retained<NSArray<NSObject>>> =
            msg_send_id![view, accessibilityElements];
        change(&variant);
        for element in elements.iter().flat_map(|all| all.iter()) {
            about("element", element);
        }
        about("our text view", text);
        if let Some(window) = &window {
            about("window", window);
        }
        let app: Retained<NSObject> = msg_send_id![
            AnyClass::get("UIApplication").expect("it is there"),
            sharedApplication
        ];
        about("app", &app);
    }
}
