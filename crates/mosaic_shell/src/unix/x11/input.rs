//! Mouse, touch, pen and keyboard on X11.

use std::ffi::{c_int, c_uint, c_ulong};

use super::connection::{Connection, string};
use super::ffi::*;
use super::im::InputMethod;
use crate::event::{
    Button, Buttons, Event, Ime, Key, Pointer, PointerKind, PointerPhase, Wheel, WheelPhase,
    WheelUnit,
};
use crate::geometry::Point;
use crate::key::{
    Modifiers, NamedKey, base_character, dead_character, from_evdev, named_from_keysym,
    named_from_physical,
};
use crate::platform::event_time;

/// Lines that a notch of a mouse wheel scrolls.
const LINES: f32 = 3.0;

/// One of the numbers a device reports.
#[derive(Clone, Copy)]
struct Axis {
    number: c_int,
    min: f64,
    max: f64,
}

/// A scroll wheel as an ever-growing number.
struct Scroll {
    number: c_int,
    vertical: bool,
    /// One notch.
    increment: f64,
    last: Option<f64>,
}

/// A mouse, trackpad, touch screen or pen.
struct Device {
    id: c_int,
    eraser: bool,
    scrolls: Vec<Scroll>,
    pressure: Option<Axis>,
    tilt: [Option<Axis>; 2],
}

/// What is known about pointers and keys.
#[derive(Default)]
pub(super) struct Input {
    devices: Vec<Device>,
    stale: bool,
    buttons: Buttons,
    pub(super) modifiers: Modifiers,
    keys: [u8; 32],
    /// The device whose button is down, for handing the pointer to the window manager.
    pub(super) master: c_int,
}

fn modifiers(state: c_uint) -> Modifiers {
    Modifiers {
        shift: state & ShiftMask != 0,
        control: state & ControlMask != 0,
        alt: state & Mod1Mask != 0,
        meta: state & Mod4Mask != 0,
    }
}

impl Input {
    /// Devices were added or changed: ask again before they are needed.
    pub(super) fn forget_devices(&mut self) {
        self.stale = true;
    }

    fn update_devices(&mut self, c: &Connection) {
        let Some((xi, _)) = &c.input else { return };
        self.stale = false;
        self.devices.clear();
        // SAFETY: the server's answer is an array of `count` descriptions with `num_classes` pointers each. They are only read before it is freed.
        // A class starts with its type, which says what the rest is.
        unsafe {
            let mut count = 0;
            let infos = (xi.XIQueryDevice)(c.display, XIAllDevices, &raw mut count);
            if infos.is_null() {
                return;
            }
            for info in std::slice::from_raw_parts(infos, count.max(0) as usize) {
                let name = string(info.name).to_ascii_lowercase();
                let mut device = Device {
                    id: info.deviceid,
                    eraser: name.contains("eraser"),
                    scrolls: Vec::new(),
                    pressure: None,
                    tilt: [None; 2],
                };
                let mut values = Vec::new();
                let classes = if info.classes.is_null() {
                    0
                } else {
                    info.num_classes.max(0) as usize
                };
                for i in 0..classes {
                    let class = *info.classes.add(i);
                    match (*class).type_ {
                        XIValuatorClass => {
                            let v = &*class.cast::<XIValuatorClassInfo>();
                            values.push((v.number, v.value));
                            let axis = Some(Axis {
                                number: v.number,
                                min: v.min,
                                max: v.max,
                            });
                            if v.label == c.atoms.AbsPressure && v.max > v.min {
                                device.pressure = axis;
                            } else if v.label == c.atoms.AbsTiltX {
                                device.tilt[0] = axis;
                            } else if v.label == c.atoms.AbsTiltY {
                                device.tilt[1] = axis;
                            }
                        }
                        XIScrollClass => {
                            let s = &*class.cast::<XIScrollClassInfo>();
                            if s.increment != 0.0 {
                                device.scrolls.push(Scroll {
                                    number: s.number,
                                    vertical: s.scroll_type == XIScrollTypeVertical,
                                    increment: s.increment,
                                    last: None,
                                });
                            }
                        }
                        _ => {}
                    }
                }
                for scroll in &mut device.scrolls {
                    scroll.last = values.iter().find(|v| v.0 == scroll.number).map(|v| v.1);
                }
                self.devices.push(device);
            }
            (xi.XIFreeDeviceInfo)(infos);
        }
    }

    fn device(&mut self, c: &Connection, id: c_int) -> Option<&mut Device> {
        if self.stale || self.devices.is_empty() {
            self.update_devices(c);
        }
        self.devices.iter_mut().find(|d| d.id == id)
    }

    fn set_modifiers(&mut self, new: Modifiers, out: &mut impl FnMut(Event)) {
        if new != self.modifiers {
            self.modifiers = new;
            out(Event::Modifiers(new));
        }
    }

    /// Movement, buttons and fingers.
    ///
    /// # Safety
    /// `e` must be an event from `XGetEventData` whose data hasn't been freed.
    pub(super) unsafe fn on_device_event(
        &mut self,
        c: &Connection,
        e: &XIDeviceEvent,
        scale: f32,
        out: &mut impl FnMut(Event),
    ) {
        self.set_modifiers(modifiers(e.mods.effective as c_uint), out);
        let modifiers = self.modifiers;
        let position = Point::new(e.event_x as f32 / scale, e.event_y as f32 / scale);
        let time = event_time(e.time as u32);
        let emulated = e.flags & XIPointerEmulated != 0;
        if let XI_TouchBegin | XI_TouchUpdate | XI_TouchEnd = e.evtype {
            let (phase, button) = match e.evtype {
                XI_TouchBegin => (PointerPhase::Down, Some(Button::Primary)),
                XI_TouchEnd => (PointerPhase::Up, Some(Button::Primary)),
                _ => (PointerPhase::Move, None),
            };
            let down = phase != PointerPhase::Up;
            out(Event::Pointer(Pointer {
                kind: PointerKind::Touch,
                id: e.detail as u32,
                phase,
                position,
                button,
                buttons: Buttons(u8::from(down)),
                pressure: if down { 0.5 } else { 0.0 },
                modifiers,
                time,
                ..Pointer::default()
            }));
            return;
        }
        let mut pointer = Pointer {
            position,
            modifiers,
            time,
            ..Pointer::default()
        };
        let mut delta = Point::default();
        // SAFETY: as promised by the caller: `values` has one number for each bit that is set in the mask.
        let values = unsafe { valuators(&e.valuators) };
        let pressed = self.buttons.any();
        if let Some(device) = self.device(c, e.sourceid) {
            if let Some(axis) = device.pressure {
                pointer.kind = PointerKind::Pen;
                pointer.eraser = device.eraser;
                let value = |a: Axis| values.iter().find(|v| v.0 == a.number).map(|v| v.1);
                pointer.pressure = value(axis).map_or(if pressed { 0.5 } else { 0.0 }, |v| {
                    ((v - axis.min) / (axis.max - axis.min)).clamp(0.0, 1.0) as f32
                });
                let tilt = |a: Option<Axis>| a.and_then(value).unwrap_or(0.0) as f32;
                pointer.tilt = (tilt(device.tilt[0]), tilt(device.tilt[1]));
            }
            for scroll in &mut device.scrolls {
                let Some(&(_, value)) = values.iter().find(|v| v.0 == scroll.number) else {
                    continue;
                };
                if let Some(last) = scroll.last.replace(value) {
                    let notches = ((value - last) / scroll.increment) as f32;
                    if scroll.vertical {
                        delta.y += notches * LINES;
                    } else {
                        delta.x += notches * LINES;
                    }
                }
            }
        }
        match e.evtype {
            XI_Motion => {
                let wheel = delta != Point::default();
                if wheel {
                    out(self.wheel(delta, position, time));
                }
                // Wheel events come as movement to the same place.
                let moved = values.is_empty() || values.iter().any(|v| v.0 < 2);
                if (moved || !wheel) && !emulated {
                    pointer.buttons = self.buttons;
                    if pointer.kind == PointerKind::Mouse && pressed {
                        pointer.pressure = 0.5;
                    }
                    out(Event::Pointer(pointer));
                }
            }
            // Buttons that repeat what the wheel's number already said.
            XI_ButtonPress | XI_ButtonRelease if emulated => {}
            XI_ButtonPress | XI_ButtonRelease => {
                self.master = e.deviceid;
                self.on_button(e.detail as u32, e.evtype == XI_ButtonPress, pointer, out);
            }
            _ => {}
        }
    }

    fn wheel(&self, delta: Point, position: Point, time: f64) -> Event {
        Event::Wheel(Wheel {
            delta,
            unit: WheelUnit::Lines,
            phase: WheelPhase::Single,
            position,
            modifiers: self.modifiers,
            time,
        })
    }

    fn on_button(
        &mut self,
        number: u32,
        down: bool,
        mut pointer: Pointer,
        out: &mut impl FnMut(Event),
    ) {
        let button = match number {
            1 => Button::Primary,
            2 => Button::Middle,
            3 => Button::Secondary,
            4..=7 => {
                if down {
                    let delta = match number {
                        4 => Point::new(0.0, -LINES),
                        5 => Point::new(0.0, LINES),
                        6 => Point::new(-LINES, 0.0),
                        _ => Point::new(LINES, 0.0),
                    };
                    out(self.wheel(delta, pointer.position, pointer.time));
                }
                return;
            }
            8 => Button::Back,
            9 => Button::Forward,
            _ => return,
        };
        self.buttons.set(button, down);
        pointer.phase = if down {
            PointerPhase::Down
        } else {
            PointerPhase::Up
        };
        pointer.button = Some(button);
        pointer.buttons = self.buttons;
        if pointer.kind == PointerKind::Mouse {
            pointer.pressure = if self.buttons.any() { 0.5 } else { 0.0 };
        }
        out(Event::Pointer(pointer));
    }

    /// The pointer entered or left the window.
    pub(super) fn on_crossing(
        &mut self,
        e: &XIEnterEvent,
        scale: f32,
        out: &mut impl FnMut(Event),
    ) {
        self.set_modifiers(modifiers(e.mods.effective as c_uint), out);
        // Wheels have turned elsewhere.
        self.stale = true;
        let position = Point::new(e.event_x as f32 / scale, e.event_y as f32 / scale);
        self.crossed(
            e.evtype == XI_Enter,
            position,
            event_time(e.time as u32),
            out,
        );
    }

    fn crossed(&mut self, entered: bool, position: Point, time: f64, out: &mut impl FnMut(Event)) {
        // While a button is down the movement keeps coming.
        if self.buttons.any() {
            return;
        }
        out(Event::Pointer(Pointer {
            phase: if entered {
                PointerPhase::Move
            } else {
                PointerPhase::Leave
            },
            position,
            modifiers: self.modifiers,
            time,
            ..Pointer::default()
        }));
    }

    /// The same for servers without XInput 2, from core events.
    pub(super) fn on_core_event(&mut self, e: &XKeyEvent, scale: f32, out: &mut impl FnMut(Event)) {
        let position = Point::new(e.x as f32 / scale, e.y as f32 / scale);
        let time = event_time(e.time as u32);
        let kind = e.any.type_;
        // In the events for entering and leaving other fields are in the place of `state`.
        if kind == EnterNotify || kind == LeaveNotify {
            self.crossed(kind == EnterNotify, position, time, out);
            return;
        }
        self.set_modifiers(modifiers(e.state), out);
        let pointer = Pointer {
            position,
            modifiers: self.modifiers,
            buttons: self.buttons,
            pressure: if self.buttons.any() { 0.5 } else { 0.0 },
            time,
            ..Pointer::default()
        };
        match kind {
            MotionNotify => out(Event::Pointer(pointer)),
            _ => self.on_button(e.keycode, kind == ButtonPress, pointer, out),
        }
    }

    /// The window manager took the pointer to move or resize the window.
    pub(super) fn release_pointer(&mut self) -> Option<Pointer> {
        let held = std::mem::take(&mut self.buttons).any();
        held.then(|| Pointer {
            phase: PointerPhase::Cancel,
            modifiers: self.modifiers,
            time: super::super::now(),
            ..Pointer::default()
        })
    }

    pub(super) fn focus_lost(&mut self, out: &mut impl FnMut(Event)) {
        self.keys = [0; 32];
        self.set_modifiers(Modifiers::default(), out);
    }

    /// A key that no input method took. With `context` a text field has the focus.
    pub(super) fn on_key(
        &mut self,
        c: &Connection,
        mut e: XKeyEvent,
        context: Option<Xic>,
        out: &mut impl FnMut(Event),
    ) {
        let pressed = e.any.type_ == KeyPress;
        let code = e.keycode;
        let typed = match context {
            Some(context) if pressed => Some(InputMethod::look_up(c, context, &mut e)),
            _ => None,
        };
        // An input method sends its result as a key that doesn't exist.
        if code == 0 {
            if let Some((text, _)) = typed
                && !text.is_empty()
            {
                out(Event::Ime(Ime::Commit {
                    text,
                    replace: None,
                }));
            }
            return;
        }
        let physical = from_evdev(code.wrapping_sub(8));
        // The state of an event is the one before it.
        let mut now = modifiers(e.state);
        match named_from_physical(physical) {
            Some(NamedKey::Shift) => now.shift = pressed,
            Some(NamedKey::Control) => now.control = pressed,
            Some(NamedKey::Alt) if e.state & Mod1Mask != 0 || !pressed => now.alt = pressed,
            Some(NamedKey::Meta) => now.meta = pressed,
            _ => {}
        }
        // The character on the key: with Shift and AltGr, but not Control.
        let symbol = |mut e: XKeyEvent, held: u32| {
            e.state &= held;
            // Only asking for the symbol works for any keyboard and locale.
            e.any.type_ = KeyPress;
            let mut sym: c_ulong = 0;
            // SAFETY: there is no buffer for text, as its length says, and the symbol is written to a valid place.
            unsafe {
                (c.x.XLookupString)(
                    &raw mut e,
                    std::ptr::null_mut(),
                    0,
                    &raw mut sym,
                    std::ptr::null_mut(),
                )
            };
            sym
        };
        let sym = symbol(e, !(ControlMask | Mod1Mask | Mod4Mask));
        let mut named = named_from_keysym(sym as u32);
        let mut character = String::new();
        match named {
            NamedKey::Alt => now.alt = pressed,
            NamedKey::Meta => now.meta = pressed,
            // Alt is another key in this layout.
            NamedKey::AltGraph => now.alt = false,
            NamedKey::Character => match c.character(sym) {
                Some(ch) => character.push(ch),
                None => named = NamedKey::Other,
            },
            NamedKey::Dead => character.extend(dead_character(sym as u32)),
            _ => {}
        }
        let base = if matches!(named, NamedKey::Character | NamedKey::Dead) {
            // Num Lock, and which of the layouts it is.
            const LAYOUT: u32 = Mod2Mask | 0x6000;
            let plain = c.character(symbol(e, LAYOUT));
            base_character(&plain.map(String::from).unwrap_or_default(), physical)
        } else {
            String::new()
        };
        self.set_modifiers(now, out);
        let bit = 1 << (code & 7);
        let slot = &mut self.keys[(code as usize >> 3) & 31];
        let repeat = pressed && *slot & bit != 0;
        *slot = if pressed { *slot | bit } else { *slot & !bit };
        let shortcut = now.shortcut();
        let mut text = String::new();
        if pressed && !(now.control || now.alt || now.meta) {
            text = match typed {
                Some((text, _)) => text,
                None if named == NamedKey::Space => " ".into(),
                None if named == NamedKey::Character => character.clone(),
                None => text,
            };
            text.retain(|ch| !ch.is_control());
        }
        out(Event::Key(Key {
            pressed,
            named,
            character,
            base,
            text,
            physical,
            repeat,
            shortcut,
            modifiers: now,
            time: event_time(e.time as u32),
        }));
    }
}

/// The numbers that came with an event: which axis, and where it is.
///
/// # Safety
/// `state` must come from an event whose data hasn't been freed.
unsafe fn valuators(state: &XIValuatorState) -> Vec<(c_int, f64)> {
    if state.mask.is_null() || state.values.is_null() {
        return Vec::new();
    }
    // SAFETY: as promised by the caller, the mask has that many bytes and there is a value for each bit in it.
    unsafe {
        let mask = std::slice::from_raw_parts(state.mask, state.mask_len.max(0) as usize);
        (0..mask.len() * 8)
            .filter(|i| mask[i / 8] & (1 << (i % 8)) != 0)
            .enumerate()
            .map(|(n, i)| (i as c_int, *state.values.add(n)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_belong_to_the_bits_that_are_set() {
        let mut mask = [0b0000_1001u8, 0b1];
        let mut values = [1.5, 2.5, 3.5];
        let state = XIValuatorState {
            mask_len: 2,
            mask: mask.as_mut_ptr(),
            values: values.as_mut_ptr(),
        };
        // SAFETY: three bits and three values.
        assert_eq!(unsafe { valuators(&state) }, [(0, 1.5), (3, 2.5), (8, 3.5)]);
    }

    #[test]
    fn modifier_bits() {
        let m = modifiers(ShiftMask | Mod4Mask | 2);
        assert!(m.shift && m.meta && !m.control && !m.alt);
    }
}
