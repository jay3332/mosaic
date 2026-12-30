//! GameController of macOS and iOS. It calls us on the main thread when something about a gamepad changes, and gives them only to the program in front.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::NonNull;
use std::sync::{Arc, Weak};

use block2::{Block, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Sel};
use objc2::{class, msg_send, msg_send_id, sel};
use objc2_foundation::{NSArray, NSString};

use crate::kinds::kind_of;
use crate::shared::{Desk, Pad, with_triggers};
use crate::{Axes, Kind, News};

unsafe extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
    );
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// Loaded when somebody asks, so that other programs neither name it nor wait for it.
const FRAMEWORK: &CStr = c"/System/Library/Frameworks/GameController.framework/GameController";
const CAME: &CStr = c"GCControllerDidConnectNotification";
const WENT: &CStr = c"GCControllerDidDisconnectNotification";
const RTLD_LAZY: c_int = 1;

#[derive(Default)]
pub(crate) struct Bell;

impl Bell {
    #[allow(clippy::unused_self, reason = "as on other systems")]
    pub fn ring(&self) {}
}

/// A gamepad that we listen to.
struct Device {
    controller: Retained<AnyObject>,
    pad: Pad,
}

thread_local! {
    /// By the address of the controller, which nobody else has while we hold it. Only on the main thread.
    static DEVICES: RefCell<BTreeMap<u64, Device>> = const { RefCell::new(BTreeMap::new()) };
    /// Who wants to know. The interpreter has a new one each time it begins the program again.
    static DESKS: RefCell<Vec<Weak<Desk>>> = const { RefCell::new(Vec::new()) };
}

/// Tells everybody, who may ask at once.
fn tell(what: impl Fn(&Desk)) {
    let desks: Vec<_> = DESKS.with_borrow(|desks| desks.iter().filter_map(Weak::upgrade).collect());
    for desk in desks {
        what(&desk);
    }
}

pub(crate) fn begin(desk: &Arc<Desk>) {
    unsafe extern "C" fn run(desk: *mut c_void) {
        // SAFETY: that is what was given for it, once.
        start(&unsafe { Arc::from_raw(desk.cast_const().cast::<Desk>()) });
    }
    let own = Arc::into_raw(Arc::clone(desk)).cast_mut().cast();
    // SAFETY: the queue is there as long as the program, and takes what `run` needs.
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, own, run) };
}

/// On the main thread. What listens stays, because it costs nothing while nothing changes.
fn start(desk: &Arc<Desk>) {
    let is_first = DESKS.with_borrow_mut(|desks| {
        let is_first = desks.is_empty();
        desks.retain(|desk| desk.strong_count() > 0);
        desks.push(Arc::downgrade(desk));
        is_first
    });
    // SAFETY: both are texts of C. The names are those of texts in the framework.
    let names = unsafe {
        let library = dlopen(FRAMEWORK.as_ptr(), RTLD_LAZY);
        if library.is_null() {
            return desk.failed(News::Unsupported);
        }
        [CAME, WENT].map(|name| {
            let name = dlsym(library, name.as_ptr()).cast::<*const NSString>();
            name.as_ref().and_then(|name| name.as_ref())
        })
    };
    let (Some(controllers), [Some(came), Some(went)]) = (AnyClass::get("GCController"), names)
    else {
        return desk.failed(News::Unsupported);
    };
    if is_first {
        for name in [came, went] {
            listen(name, move || look(controllers));
        }
    }
    look(controllers);
}

fn listen(name: &NSString, heard: impl Fn() + 'static) {
    let block = RcBlock::new(move |_: NonNull<AnyObject>| heard());
    let nothing: Option<&AnyObject> = None;
    // SAFETY: these are the documented types. The center keeps a copy of the block, and GameController tells it on the main thread.
    let observer: Option<Retained<AnyObject>> = unsafe {
        let center: Option<Retained<AnyObject>> =
            msg_send_id![class!(NSNotificationCenter), defaultCenter];
        let Some(center) = center else { return };
        msg_send_id![
            &center,
            addObserverForName: name,
            object: nothing,
            queue: nothing,
            usingBlock: &*block
        ]
    };
    // The center has it until it is removed, which never happens.
    drop(observer);
}

/// A property that is an object, if this version of the system has it.
///
/// # Safety
/// If there is one, it must be an object.
unsafe fn part(of: &AnyObject, name: Sel) -> Option<Retained<AnyObject>> {
    // SAFETY: every object of the framework has these two, and the caller promises the rest.
    unsafe {
        let has_it: Bool = msg_send![of, respondsToSelector: name];
        if !has_it.as_bool() {
            return None;
        }
        msg_send_id![of, performSelector: name]
    }
}

/// A text that is a property.
///
/// # Safety
/// If there is one, it must be a text.
unsafe fn text(of: &AnyObject, name: Sel) -> String {
    // SAFETY: the caller promises it.
    unsafe {
        part(of, name).map_or_else(String::new, |text| {
            let text: &NSString = &*Retained::as_ptr(&text).cast::<NSString>();
            text.to_string()
        })
    }
}

/// How a `GCExtendedGamepad` is held.
///
/// # Safety
/// It must be one, on the main thread.
unsafe fn read(gamepad: &AnyObject, kind: Kind) -> Axes {
    // SAFETY: the names are those of buttons, axes and pads, with the documented types.
    unsafe {
        let is_down = |of: &AnyObject, name| {
            part(of, name).is_some_and(|button| {
                let is_down: Bool = msg_send![&button, isPressed];
                is_down.as_bool()
            })
        };
        let value = |of: &AnyObject, name| {
            part(of, name).map_or(0.0, |axis| {
                let value: f32 = msg_send![&axis, value];
                f64::from(value)
            })
        };
        // Those of Nintendo go by their letters here, and theirs are the other way around.
        let [a, b, x, y] = if kind == Kind::Nintendo {
            [1, 0, 3, 2]
        } else {
            [0, 1, 2, 3]
        };
        let buttons = [
            (sel!(buttonA), a),
            (sel!(buttonB), b),
            (sel!(buttonX), x),
            (sel!(buttonY), y),
            (sel!(leftShoulder), 4),
            (sel!(rightShoulder), 5),
            (sel!(buttonOptions), 8),
            (sel!(buttonMenu), 9),
            (sel!(leftThumbstickButton), 10),
            (sel!(rightThumbstickButton), 11),
            (sel!(buttonHome), 16),
        ];
        let mut held = 0;
        for (name, place) in buttons {
            held |= u32::from(is_down(gamepad, name)) << place;
        }
        if let Some(cross) = part(gamepad, sel!(dpad)) {
            let sides = [
                (sel!(up), 12),
                (sel!(down), 13),
                (sel!(left), 14),
                (sel!(right), 15),
            ];
            for (name, place) in sides {
                held |= u32::from(is_down(&cross, name)) << place;
            }
        }
        // Up is positive there.
        let stick = |name| {
            part(gamepad, name).map_or([0.0; 2], |stick| {
                [value(&stick, sel!(xAxis)), -value(&stick, sel!(yAxis))]
            })
        };
        let ([left_x, left_y], [right_x, right_y]) =
            (stick(sel!(leftThumbstick)), stick(sel!(rightThumbstick)));
        let triggers = [sel!(leftTrigger), sel!(rightTrigger)].map(|name| value(gamepad, name));
        Axes {
            sticks: [left_x, left_y, right_x, right_y],
            triggers,
            held: with_triggers(held, triggers),
        }
    }
}

/// Everything that is there now. It listens to those that are new.
fn look(controllers: &'static AnyClass) {
    // SAFETY: the class has this, and it is a list of controllers.
    let all: Option<Retained<NSArray<AnyObject>>> =
        unsafe { msg_send_id![controllers, controllers] };
    let count = all.as_ref().map_or(0, |all| all.count());
    let here = DEVICES.with_borrow_mut(|devices| {
        let mut old = std::mem::take(devices);
        for at in 0..count {
            // SAFETY: there are so many, and `extendedGamepad` is an object or nothing: a remote control has none.
            let found = unsafe {
                let controller: Option<Retained<AnyObject>> = all
                    .as_ref()
                    .and_then(|all| msg_send_id![all, objectAtIndex: at]);
                controller.and_then(|one| Some((part(&one, sel!(extendedGamepad))?, one)))
            };
            let Some((gamepad, controller)) = found else {
                continue;
            };
            let id = Retained::as_ptr(&controller) as usize as u64;
            if let Some(device) = old.remove(&id) {
                devices.insert(id, device);
                continue;
            }
            // SAFETY: both are texts, and the gamepad is one, on the main thread.
            let pad = unsafe {
                let name = text(&controller, sel!(vendorName));
                let category = text(&controller, sel!(productCategory));
                let kind = kind_of(0, &format!("{category} {name}"));
                let axes = read(&gamepad, kind);
                Pad {
                    name: if name.is_empty() {
                        "Gamepad".into()
                    } else {
                        name
                    },
                    kind,
                    can_rumble: false,
                    axes,
                }
            };
            let kind = pad.kind;
            let moved = RcBlock::new(move |gamepad: NonNull<AnyObject>, _: *mut AnyObject| {
                // SAFETY: the system gives the gamepad that has changed, on the main thread.
                let axes = unsafe { read(gamepad.as_ref(), kind) };
                tell(|desk| desk.moved(id, axes));
            });
            // SAFETY: these are the documented types. The gamepad keeps a copy of the block.
            let () = unsafe { msg_send![&gamepad, setValueChangedHandler: &*moved] };
            devices.insert(id, Device { controller, pad });
        }
        // Those that are left are gone.
        for device in old.values() {
            let nothing: Option<&Block<dyn Fn(NonNull<AnyObject>, *mut AnyObject)>> = None;
            // SAFETY: the controller lives as long as we hold it, and without a handler it calls nobody.
            unsafe {
                if let Some(gamepad) = part(&device.controller, sel!(extendedGamepad)) {
                    let () = msg_send![&gamepad, setValueChangedHandler: nothing];
                }
            }
        }
        let here = devices.iter().map(|(id, device)| {
            // SAFETY: a gamepad, on the main thread.
            let gamepad = unsafe { part(&device.controller, sel!(extendedGamepad)) };
            let axes = gamepad.map(|gamepad| unsafe { read(&gamepad, device.pad.kind) });
            let pad = Pad {
                axes: axes.unwrap_or(device.pad.axes),
                ..device.pad.clone()
            };
            (*id, pad)
        });
        here.collect::<BTreeMap<_, _>>()
    });
    tell(|desk| desk.found(here.clone()));
}
