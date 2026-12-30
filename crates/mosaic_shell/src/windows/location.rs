//! Where the device is: the `Geolocator` of the Windows Runtime.
//!
//! A thread does everything with it, from the first question on, because the person may take long to answer it.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use mosaic_abi::{NoLocation, Place};
use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use super::com::{
    Com, IAsyncInfo, IAsyncOperation, IGeocoordinate, IGeolocator, IGeolocatorStatics,
    IGeoposition, IPositionChangedEventArgs, IStatusChangedEventArgs, Runtime,
};
use super::handler::handler;
use super::{Delivery, Wake, state};
use crate::event::Notice;

const GEOLOCATOR: &str = "Windows.Devices.Geolocation.Geolocator";

/// `TypedEventHandler<Geolocator, …>` for `PositionChangedEventArgs` and `StatusChangedEventArgs`.
const POSITION_CHANGED: u128 = 0xdf3c6164_4e7b_5e8e_9a7e_13da059dec1e;
const STATUS_CHANGED: u128 = 0x97fcf582_de6b_5cd3_9690_e2ecbb66da4d;

/// Cases of `PositionStatus`: switched off, and there is nothing that could know it.
const DISABLED: i32 = 3;
const NOT_AVAILABLE: i32 = 5;

/// How often it measures at most, in milliseconds.
const INTERVAL: u32 = 1000;

/// What the thread is told.
enum Order {
    Ask,
    Locate(Option<bool>),
    /// Nothing more comes.
    End(NoLocation),
}

thread_local! {
    static ORDERS: RefCell<Option<Sender<Order>>> = const { RefCell::new(None) };
}

pub(super) fn ask() {
    order(Order::Ask);
}

pub(super) fn locate(exact: Option<bool>) {
    order(Order::Locate(exact));
}

fn order(order: Order) {
    let Some(state) = state() else { return };
    ORDERS.with_borrow_mut(|orders| {
        let orders = orders.get_or_insert_with(|| {
            let (orders, receiver) = channel();
            let (wake, own) = (state.wake.clone(), orders.clone());
            // It ends with the process.
            std::thread::spawn(move || work(&wake, &own, &receiver));
            orders
        });
        let _ = orders.send(order);
    });
}

/// What the thread does.
fn work(wake: &Arc<Wake>, own: &Sender<Order>, orders: &Receiver<Order>) {
    // SAFETY: no pointers but an empty one.
    unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) };
    let runtime = Runtime::load();
    let tell = |notice| wake.deliver(Delivery::Notice(notice));
    let mut running = None;
    for order in orders {
        match order {
            Order::Ask => {
                let status = runtime.as_ref().and_then(access);
                tell(Notice::LocationAllowed(match status {
                    Some(1) => Ok(()),
                    Some(2) => Err(NoLocation::Refused),
                    Some(_) => Err(NoLocation::Unavailable),
                    None => Err(NoLocation::Unsupported),
                }));
            }
            Order::Locate(exact) => {
                running = None;
                let Some(exact) = exact else { continue };
                running = runtime
                    .as_ref()
                    .and_then(|runtime| Running::start(runtime, exact, wake, own));
                if running.is_none() {
                    tell(Notice::Location(Err(NoLocation::Unavailable)));
                }
            }
            Order::End(why) => {
                if running.take().is_some() {
                    tell(Notice::Location(Err(why)));
                }
            }
        }
    }
}

/// Asks the person if nobody has yet: a case of `GeolocationAccessStatus`.
fn access(runtime: &Runtime) -> Option<i32> {
    let factory = runtime.factory::<IGeolocatorStatics>(GEOLOCATOR)?;
    let mut object = null_mut();
    // SAFETY: each method gets what it wants, and what it gives back is checked.
    unsafe {
        let result = (factory.RequestAccessAsync)(factory.this(), &raw mut object);
        let operation = Com::<IAsyncOperation>::from(result, object)?;
        let info = operation.query::<IAsyncInfo>()?;
        let mut status = 0;
        // 0 is under way, and 1 is done.
        while (info.Status)(info.this(), &raw mut status) >= 0 && status == 0 {
            std::thread::sleep(Duration::from_millis(50));
        }
        let mut access = 0;
        let result = (operation.GetResults)(operation.this(), (&raw mut access).cast());
        (result >= 0 && status == 1).then_some(access)
    }
}

/// It measures as long as this is there.
struct Running {
    locator: Com<IGeolocator>,
    /// What takes the handlers away again.
    tokens: [i64; 2],
}

impl Running {
    fn start(
        runtime: &Runtime,
        exact: bool,
        wake: &Arc<Wake>,
        own: &Sender<Order>,
    ) -> Option<Self> {
        let locator = runtime.create(GEOLOCATOR)?.query::<IGeolocator>()?;
        let mut running = Self {
            locator,
            tokens: [0; 2],
        };
        let moved = {
            let wake = wake.clone();
            handler(POSITION_CHANGED, move |more| {
                // SAFETY: what the event brings along.
                if let Some(place) = unsafe { place(more) } {
                    wake.deliver(Delivery::Notice(Notice::Location(Ok(place))));
                }
            })
        };
        let own = own.clone();
        let changed = handler(STATUS_CHANGED, move |more| {
            let mut status = 0;
            // SAFETY: as before.
            unsafe {
                if let Some(more) = Com::<IStatusChangedEventArgs>::ask(more) {
                    (more.Status)(more.this(), &raw mut status);
                }
            }
            let why = match status {
                DISABLED => NoLocation::Refused,
                NOT_AVAILABLE => NoLocation::Unsupported,
                _ => return,
            };
            let _ = own.send(Order::End(why));
        });
        let it = &running.locator;
        // SAFETY: as in `access`. The system takes references of its own to the handlers. It begins with the first of them.
        let result = unsafe {
            (it.SetDesiredAccuracy)(it.this(), i32::from(exact));
            (it.SetReportInterval)(it.this(), INTERVAL);
            (it.StatusChanged)(it.this(), changed.this(), &raw mut running.tokens[1]);
            (it.PositionChanged)(it.this(), moved.this(), &raw mut running.tokens[0])
        };
        (result >= 0).then_some(running)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let it = &self.locator;
        // SAFETY: numbers that it has given us, or 0, which it doesn't know.
        unsafe {
            (it.RemovePositionChanged)(it.this(), self.tokens[0]);
            (it.RemoveStatusChanged)(it.this(), self.tokens[1]);
        }
    }
}

/// The place in a `PositionChangedEventArgs`.
///
/// # Safety
/// The pointer must be null or an object.
unsafe fn place(more: *mut c_void) -> Option<Place> {
    // From the year 1601 on, in steps of 100 ns.
    const UNIX_EPOCH: i64 = 116_444_736_000_000_000;
    let (mut latitude, mut longitude) = (f64::NAN, f64::NAN);
    let (mut accuracy, mut time) = (f64::NAN, 0);
    let mut object = null_mut();
    // SAFETY: as in `access`.
    unsafe {
        let more = Com::<IPositionChangedEventArgs>::ask(more)?;
        let result = (more.Position)(more.this(), &raw mut object);
        let position = Com::<IGeoposition>::from(result, object)?;
        let result = (position.Coordinate)(position.this(), &raw mut object);
        let it = Com::<IGeocoordinate>::from(result, object)?;
        (it.Latitude)(it.this(), &raw mut latitude);
        (it.Longitude)(it.this(), &raw mut longitude);
        (it.Accuracy)(it.this(), &raw mut accuracy);
        (it.Timestamp)(it.this(), &raw mut time);
    }
    let at = (time - UNIX_EPOCH) as f64 / 10_000.0;
    Place::checked(latitude, longitude, accuracy, at)
}
