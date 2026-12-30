//! `Windows.Gaming.Input`, which is a part of Windows 10 and later. It gives gamepads only to a program whose window is in front.
//!
//! One thread asks for everything and takes no events, because objects that Windows gives away on threads of its own have crashed other programs at
//! their end.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Deref;
use std::ptr::null_mut;
use std::sync::{Arc, Once};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Com::CoIncrementMTAUsage;
use windows_sys::core::{GUID, HRESULT, IInspectable_Vtbl, IUnknown_Vtbl};

use crate::kinds::kind_of;
use crate::shared::{Desk, Pad, with_triggers};
use crate::tables::{Table, held_of, table_of};
use crate::{Axes, Kind, News};

/// How long the thread rests while a gamepad is there, and how long it takes until it looks for new ones.
const REST: Duration = Duration::from_millis(8);
const LOOK: Duration = Duration::from_millis(500);

/// A text of the Windows Runtime. Null is the empty one.
type RawText = *mut c_void;

windows_link::link!("combase.dll" "system" fn RoGetActivationFactory(class: RawText, interface: *const GUID, factory: *mut *mut c_void) -> HRESULT);
windows_link::link!("combase.dll" "system" fn WindowsCreateString(text: *const u16, length: u32, string: *mut RawText) -> HRESULT);
windows_link::link!("combase.dll" "system" fn WindowsDeleteString(string: RawText) -> HRESULT);
windows_link::link!("combase.dll" "system" fn WindowsGetStringRawBuffer(string: RawText, length: *mut u32) -> *const u16);

const RAW: &str = "Windows.Gaming.Input.RawGameController";
const GAMEPAD: &str = "Windows.Gaming.Input.Gamepad";

const UNKNOWN_ID: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const CONTROLLER_ID: GUID = GUID::from_u128(0x1baf6522_5f64_42c5_8267_b9fe2215bfbd);
const RAW2_ID: GUID = GUID::from_u128(0x43c0c035_bb73_4756_a787_3ed6bea617bd);
const RAW_STATICS_ID: GUID = GUID::from_u128(0xeb8d0792_e95a_4b19_afc7_0a59f8bf759e);
const GAMEPAD_STATICS2_ID: GUID = GUID::from_u128(0x42676dc5_0856_47c4_9213_b395504c3a3c);

/// A method that isn't used, but has its place in the table.
type Unused = *const c_void;
type Get<T> = unsafe extern "system" fn(*mut c_void, *mut T) -> HRESULT;
type Give = Get<*mut c_void>;
type FromOther = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;

#[repr(C)]
#[allow(non_snake_case)]
struct IRawStatics {
    base: IInspectable_Vtbl,
    RawGameControllerAdded: Unused,
    RemoveRawGameControllerAdded: Unused,
    RawGameControllerRemoved: Unused,
    RemoveRawGameControllerRemoved: Unused,
    RawGameControllers: Give,
    FromGameController: Unused,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IVectorView {
    base: IInspectable_Vtbl,
    GetAt: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
    Size: Get<u32>,
    IndexOf: Unused,
    GetMany: Unused,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IRaw {
    base: IInspectable_Vtbl,
    AxisCount: Get<i32>,
    ButtonCount: Get<i32>,
    ForceFeedbackMotors: Unused,
    HardwareProductId: Get<u16>,
    HardwareVendorId: Get<u16>,
    SwitchCount: Get<i32>,
    GetButtonLabel: Unused,
    GetCurrentReading: unsafe extern "system" fn(
        *mut c_void,
        u32,
        *mut bool,
        u32,
        *mut i32,
        u32,
        *mut f64,
        *mut u64,
    ) -> HRESULT,
    GetSwitchKind: Unused,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IRaw2 {
    base: IInspectable_Vtbl,
    SimpleHapticsControllers: Unused,
    NonRoamableId: Give,
    DisplayName: Give,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IGamepadStatics2 {
    base: IInspectable_Vtbl,
    FromGameController: FromOther,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IGamepad {
    base: IInspectable_Vtbl,
    Vibration: Unused,
    SetVibration: unsafe extern "system" fn(*mut c_void, Vibration) -> HRESULT,
    GetCurrentReading: Get<Reading>,
}

/// `GamepadVibration`
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Vibration {
    strong: f64,
    weak: f64,
    left_trigger: f64,
    right_trigger: f64,
}

/// `GamepadReading`. The sticks point up with positive numbers.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Reading {
    time: u64,
    buttons: u32,
    triggers: [f64; 2],
    sticks: [f64; 4],
}

/// An object that belongs to us. `V` is the table of its methods, and begins with those of `IUnknown`.
struct Com<V: 'static>(*mut &'static V);

impl<V> Com<V> {
    /// Takes over an object that a function has written to a pointer.
    ///
    /// # Safety
    /// If the result is a success, the pointer must be null or an object that has these methods.
    unsafe fn from(result: HRESULT, object: *mut c_void) -> Option<Self> {
        // Not `then_some`: that would drop what must not exist.
        (result >= 0 && !object.is_null()).then(|| Self(object.cast()))
    }

    /// Another interface of the same object.
    ///
    /// # Safety
    /// `W` must be the table of `id`.
    unsafe fn cast<W>(&self, id: &GUID) -> Option<Com<W>> {
        let mut other = null_mut();
        // SAFETY: the object lives, and its table begins like this. The caller promises the rest.
        unsafe {
            let base: &IUnknown_Vtbl = &**self.0.cast::<&IUnknown_Vtbl>();
            let result = (base.QueryInterface)(self.this(), id, &raw mut other);
            Com::from(result, other)
        }
    }

    fn this(&self) -> *mut c_void {
        self.0.cast()
    }

    /// Asks a method that only gives a value.
    fn get<T: Default>(&self, method: Get<T>) -> Option<T> {
        let mut value = T::default();
        // SAFETY: it is a method of this object, which lives, and writes only this value.
        let result = unsafe { method(self.this(), &raw mut value) };
        (result >= 0).then_some(value)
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

/// The object of a class that has what belongs to all of its objects.
///
/// # Safety
/// `V` must be the table of `id`.
unsafe fn factory<V>(class: &str, id: &GUID) -> Option<Com<V>> {
    let class: Vec<u16> = class.encode_utf16().collect();
    let (mut name, mut object) = (null_mut(), null_mut());
    // SAFETY: the pointers are valid, and there are so many units. The caller promises the rest.
    unsafe {
        if WindowsCreateString(class.as_ptr(), class.len() as u32, &raw mut name) < 0 {
            return None;
        }
        let result = RoGetActivationFactory(name, id, &raw mut object);
        WindowsDeleteString(name);
        Com::from(result, object)
    }
}

/// Lets every thread without an apartment of its own use COM until the program ends.
fn enter() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let mut cookie = null_mut();
        // SAFETY: the pointer is valid. The cookie would be needed to take it back.
        unsafe { CoIncrementMTAUsage(&raw mut cookie) };
    });
}

/// The thread looks at what is asked for after each rest.
#[derive(Default)]
pub(crate) struct Bell;

impl Bell {
    #[allow(clippy::unused_self, reason = "as on other systems")]
    pub fn ring(&self) {}
}

pub(crate) fn begin(desk: &Arc<Desk>) {
    let own = Arc::clone(desk);
    let thread = std::thread::Builder::new().name("gamepads".into());
    if thread.spawn(move || watch(&own)).is_err() {
        desk.failed(News::Unsupported);
    }
}

/// What gives the readings.
enum Source {
    /// One that Windows knows as a gamepad.
    Known(Com<IGamepad>),
    Raw(Com<IRaw>, &'static Table),
}

struct Device {
    /// The object itself, by which it is found again.
    object: Com<IUnknown_Vtbl>,
    id: u64,
    source: Source,
    pad: Pad,
    /// When it stops shaking.
    until: Option<Instant>,
}

/// A text about a gamepad, if it has one.
fn text_of(raw: &Com<IRaw2>, method: Give) -> Option<String> {
    // SAFETY: it is a method of this object. The text is ours, and lives until it is deleted.
    unsafe {
        let mut text = null_mut();
        if method(raw.this(), &raw mut text) < 0 {
            return None;
        }
        let mut length = 0;
        let units = WindowsGetStringRawBuffer(text, &raw mut length);
        let name = (!units.is_null() && length > 0)
            .then(|| String::from_utf16_lossy(std::slice::from_raw_parts(units, length as usize)));
        WindowsDeleteString(text);
        name
    }
}

impl Source {
    fn read(&self) -> Option<Axes> {
        match self {
            Self::Known(gamepad) => {
                let reading = gamepad.get(gamepad.GetCurrentReading)?;
                let [left_x, left_y, right_x, right_y] = reading.sticks;
                Some(Axes {
                    sticks: [left_x, -left_y, right_x, -right_y],
                    triggers: reading.triggers,
                    held: with_triggers(held_of(reading.buttons), reading.triggers),
                })
            }
            Self::Raw(raw, table) => {
                let count = |method: Get<i32>| raw.get(method).unwrap_or(0).clamp(0, 256) as usize;
                let mut buttons = vec![false; count(raw.ButtonCount)];
                let mut switches = vec![0; count(raw.SwitchCount)];
                let mut axes = vec![0.5; count(raw.AxisCount)];
                let mut time = 0;
                // SAFETY: there is room for as many as it is told.
                let result = unsafe {
                    (raw.GetCurrentReading)(
                        raw.this(),
                        buttons.len() as u32,
                        buttons.as_mut_ptr(),
                        switches.len() as u32,
                        switches.as_mut_ptr(),
                        axes.len() as u32,
                        axes.as_mut_ptr(),
                        &raw mut time,
                    )
                };
                // Before the first report, everything is 0, and the sticks would point up and left.
                (result >= 0 && time != 0).then(|| table.read(&buttons, &switches, &axes))
            }
        }
    }
}

/// Everything that is there now. Those that were there before stay as they are.
fn look(
    statics: &Com<IRawStatics>,
    gamepads: Option<&Com<IGamepadStatics2>>,
    devices: &mut Vec<Device>,
) {
    let mut list = null_mut();
    // SAFETY: it is a method of this object, and gives such a list, which is ours.
    let list = unsafe {
        let result = (statics.RawGameControllers)(statics.this(), &raw mut list);
        Com::<IVectorView>::from(result, list)
    };
    let Some(list) = list else { return };
    let mut old = std::mem::take(devices);
    for at in 0..list.get(list.Size).unwrap_or(0) {
        let mut item = null_mut();
        // SAFETY: the pointers are valid, the tables those of the interfaces, and the list has objects of this class.
        let found = unsafe {
            let result = (list.GetAt)(list.this(), at, &raw mut item);
            let raw = Com::<IRaw>::from(result, item);
            raw.and_then(|raw| Some((raw.cast::<IUnknown_Vtbl>(&UNKNOWN_ID)?, raw)))
        };
        let Some((object, raw)) = found else { continue };
        let known = old
            .iter()
            .position(|device| device.object.this() == object.this());
        if let Some(known) = known {
            devices.push(old.swap_remove(known));
            continue;
        }
        let maker = raw.get(raw.HardwareVendorId).unwrap_or(0);
        let product = raw.get(raw.HardwareProductId).unwrap_or(0);
        // SAFETY: the tables are those of the interfaces.
        let gamepad = unsafe {
            gamepads.and_then(|statics| {
                let controller = raw.cast::<IInspectable_Vtbl>(&CONTROLLER_ID)?;
                let mut gamepad = null_mut();
                let from = statics.FromGameController;
                let result = from(statics.this(), controller.this(), &raw mut gamepad);
                Com::<IGamepad>::from(result, gamepad)
            })
        };
        // Windows has the texts from version 1709 on.
        // SAFETY: the table is the one of the interface.
        let more = unsafe { raw.cast::<IRaw2>(&RAW2_ID) };
        let more = more.as_ref();
        let name = more.and_then(|raw| text_of(raw, raw.DisplayName));
        // It stays the same while the gamepad is connected, also when nobody has looked for a while.
        let own = more.and_then(|raw| text_of(raw, raw.NonRoamableId));
        let mut hash = DefaultHasher::new();
        match own {
            Some(own) => own.hash(&mut hash),
            None => (maker, product, at).hash(&mut hash),
        }
        let (source, kind, can_rumble) = match (gamepad, table_of(maker, product)) {
            (Some(gamepad), _) => {
                // Windows takes only those for gamepads that behave as one for the Xbox.
                let kind = match kind_of(maker, name.as_deref().unwrap_or("")) {
                    Kind::Other => Kind::Xbox,
                    kind => kind,
                };
                (Source::Known(gamepad), kind, true)
            }
            (None, Some(table)) => (Source::Raw(raw, table), table.kind, false),
            (None, None) => continue,
        };
        devices.push(Device {
            object,
            id: hash.finish(),
            pad: Pad {
                name: name.unwrap_or_else(|| "Gamepad".into()),
                kind,
                can_rumble,
                axes: source.read().unwrap_or_default(),
            },
            source,
            until: None,
        });
    }
}

fn vibrate(device: &Device, strong: f64, weak: f64) {
    if let Source::Known(gamepad) = &device.source {
        let how = Vibration {
            strong: strong.clamp(0.0, 1.0),
            weak: weak.clamp(0.0, 1.0),
            ..Vibration::default()
        };
        // SAFETY: a method of an object that lives.
        unsafe { (gamepad.SetVibration)(gamepad.this(), how) };
    }
}

/// The thread.
fn watch(desk: &Desk) {
    enter();
    // SAFETY: the tables are those of the interfaces.
    let (statics, gamepads) = unsafe {
        (
            factory::<IRawStatics>(RAW, &RAW_STATICS_ID),
            factory::<IGamepadStatics2>(GAMEPAD, &GAMEPAD_STATICS2_ID),
        )
    };
    let Some(statics) = statics else {
        return desk.failed(News::Unsupported);
    };
    let mut devices = Vec::new();
    let mut looked: Option<Instant> = None;
    while desk.goes_on() {
        if looked.is_none_or(|at| at.elapsed() >= LOOK) {
            look(&statics, gamepads.as_ref(), &mut devices);
            looked = Some(Instant::now());
            let here = devices.iter().map(|device| (device.id, device.pad.clone()));
            desk.found(here.collect::<BTreeMap<_, _>>());
        }
        for shake in desk.shakes() {
            let device = devices.iter_mut().find(|device| device.id == shake.device);
            if let Some(device) = device {
                vibrate(device, shake.strong, shake.weak);
                let time = Duration::try_from_secs_f64((shake.ms / 1000.0).clamp(0.0, 3600.0));
                let time = time.unwrap_or_default();
                device.until = Some(Instant::now() + time);
            }
        }
        for device in &mut devices {
            if device
                .until
                .take_if(|until| *until <= Instant::now())
                .is_some()
            {
                vibrate(device, 0.0, 0.0);
            }
            if let Some(axes) = device.source.read() {
                device.pad.axes = axes;
                desk.moved(device.id, axes);
            }
        }
        std::thread::sleep(if devices.is_empty() { LOOK } else { REST });
    }
    for device in devices.iter().filter(|device| device.until.is_some()) {
        vibrate(device, 0.0, 0.0);
    }
}
