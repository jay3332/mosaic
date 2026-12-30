//! Where the device is: Core Location.
//!
//! Its framework is loaded with the first question, so that other programs don't have it. The system asks the user in its own words and with the reason in
//! the bundle, and does nothing at all without one.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_char, c_int, c_void};

use mosaic_abi::{NoLocation, Place};
use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{ClassType, DeclaredClass, declare_class, msg_send, msg_send_id, mutability};
use objc2_foundation::{NSArray, NSBundle, NSError, NSObject, ns_string};

use crate::event::Notice;
use crate::reactor::{self, Item};
use crate::shell::Backend;

const FRAMEWORK: &CStr = c"/System/Library/Frameworks/CoreLocation.framework/CoreLocation";

/// `kCLLocationAccuracyBest`
const EXACT: f64 = -1.0;
/// `kCLLocationAccuracyThreeKilometers`
const ROUGH: f64 = 3000.0;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
}

/// `CLLocationCoordinate2D`
#[repr(C)]
struct Coordinate {
    latitude: f64,
    longitude: f64,
}

// SAFETY: the system has this structure under this name.
unsafe impl Encode for Coordinate {
    const ENCODING: Encoding =
        Encoding::Struct("CLLocationCoordinate2D", &[f64::ENCODING, f64::ENCODING]);
}

declare_class!(
    struct Listener;

    // SAFETY: it has no contents, and nothing is done when it is freed.
    unsafe impl ClassType for Listener {
        type Super = NSObject;
        type Mutability = mutability::InteriorMutable;
        const NAME: &'static str = "MosaicLocationListener";
    }

    impl DeclaredClass for Listener {}

    // SAFETY: the types are those of the protocol `CLLocationManagerDelegate`. All of it is called on the main thread, where the manager was made.
    unsafe impl Listener {
        #[method(locationManagerDidChangeAuthorization:)]
        fn did_change(&self, _: &AnyObject) {
            answer();
        }

        #[method(locationManager:didUpdateLocations:)]
        fn did_update(&self, _: &AnyObject, all: &NSArray<AnyObject>) {
            if let Some(place) = all.last().and_then(place) {
                tell(Notice::Location(Ok(place)));
            }
        }

        #[method(locationManager:didFailWithError:)]
        fn did_fail(&self, _: &AnyObject, error: &NSError) {
            const NOT_YET: isize = 0;
            const DENIED: isize = 1;
            let why = match error.code() {
                NOT_YET => return,
                DENIED => NoLocation::Refused,
                _ => NoLocation::Unavailable,
            };
            measure(None);
            tell(Notice::Location(Err(why)));
        }
    }
);

struct Manager {
    manager: Retained<AnyObject>,
    /// The manager doesn't keep it.
    _listener: Retained<Listener>,
}

thread_local! {
    static MANAGER: RefCell<Option<Manager>> = const { RefCell::new(None) };
    /// The program waits for the answer of the user.
    static IS_ASKED: Cell<bool> = const { Cell::new(false) };
}

fn tell(notice: Notice) {
    reactor::post(Item::Notice(notice));
}

/// What the program may know, or none if the user hasn't said it yet.
fn allowed() -> Option<Result<(), NoLocation>> {
    // Not while this is borrowed: the system may call the listener at once.
    let Some(manager) = MANAGER.with_borrow(|m| m.as_ref().map(|m| m.manager.clone())) else {
        return Some(Err(NoLocation::Unsupported));
    };
    // SAFETY: the method has this type, from iOS 14 and macOS 11 on.
    let status: c_int = unsafe { msg_send![&manager, authorizationStatus] };
    match status {
        0 => None,
        1 | 2 => Some(Err(NoLocation::Refused)),
        _ => Some(Ok(())),
    }
}

fn answer() {
    if let Some(allowed) = allowed()
        && IS_ASKED.replace(false)
    {
        tell(Notice::LocationAllowed(allowed));
    }
}

/// None for a program that isn't in a bundle, as while it is written, or whose bundle has no reason: nobody would be asked.
fn manager() -> Option<Manager> {
    let bundle = NSBundle::mainBundle();
    // SAFETY: plain queries. The framework stays.
    unsafe {
        bundle.bundleIdentifier()?;
        let key = ns_string!("NSLocationWhenInUseUsageDescription");
        let reason: Option<Retained<AnyObject>> =
            msg_send_id![&bundle, objectForInfoDictionaryKey: key];
        reason?;
        const LAZY: c_int = 1;
        dlopen(FRAMEWORK.as_ptr(), LAZY);
        let class = AnyClass::get("CLLocationManager")?;
        let manager: Retained<AnyObject> = msg_send_id![class, new];
        let listener: Retained<Listener> = msg_send_id![Listener::class(), new];
        let _: () = msg_send![&manager, setDelegate: &*listener];
        Some(Manager {
            manager,
            _listener: listener,
        })
    }
}

/// How exactly doesn't matter to the question, and the reason is in the bundle.
pub(crate) fn ask_location(_: &mut dyn Backend, _exact: bool, _: &str) {
    if MANAGER.with_borrow(Option::is_none) {
        MANAGER.set(manager());
    }
    IS_ASKED.set(true);
    if allowed().is_some() {
        return answer();
    }
    let manager = MANAGER.with_borrow(|m| m.as_ref().map(|m| m.manager.clone()));
    if let Some(manager) = manager {
        // SAFETY: the method takes nothing. The answer comes to the listener.
        let _: () = unsafe { msg_send![&manager, requestWhenInUseAuthorization] };
    }
}

pub(crate) fn locate(_: &mut dyn Backend, exact: Option<bool>) {
    if !measure(exact) {
        tell(Notice::Location(Err(NoLocation::Unsupported)));
    }
}

/// False if there is nobody who could.
fn measure(exact: Option<bool>) -> bool {
    let Some(manager) = MANAGER.with_borrow(|m| m.as_ref().map(|m| m.manager.clone())) else {
        return exact.is_none();
    };
    // SAFETY: the methods have these types.
    unsafe {
        if let Some(exact) = exact {
            let accuracy = if exact { EXACT } else { ROUGH };
            let _: () = msg_send![&manager, setDesiredAccuracy: accuracy];
            let _: () = msg_send![&manager, startUpdatingLocation];
        } else {
            let _: () = msg_send![&manager, stopUpdatingLocation];
        }
    }
    true
}

/// The place in a `CLLocation`.
fn place(from: &AnyObject) -> Option<Place> {
    // SAFETY: the methods have these types.
    let (coordinate, accuracy, at) = unsafe {
        let coordinate: Coordinate = msg_send![from, coordinate];
        let accuracy: f64 = msg_send![from, horizontalAccuracy];
        let time: Retained<AnyObject> = msg_send_id![from, timestamp];
        let at: f64 = msg_send![&time, timeIntervalSince1970];
        (coordinate, accuracy, at * 1000.0)
    };
    // Less than 0 means that the place is wrong.
    let is_right = accuracy >= 0.0;
    let Coordinate {
        latitude,
        longitude,
    } = coordinate;
    is_right
        .then(|| Place::checked(latitude, longitude, accuracy, at))
        .flatten()
}
