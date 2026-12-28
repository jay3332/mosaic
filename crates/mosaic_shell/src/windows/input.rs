//! Mouse, touch and pen.

use std::cell::RefCell;

use windows_sys::Win32::Foundation::{HANDLE, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows_sys::Win32::UI::Input::Pointer::{
    GetPointerDeviceRects, GetPointerInfoHistory, GetPointerPenInfo, GetPointerPenInfoHistory,
    GetPointerTouchInfo, GetPointerType, POINTER_FLAG_CANCELED, POINTER_FLAG_INCONTACT,
    POINTER_INFO, POINTER_PEN_INFO, POINTER_TOUCH_INFO,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::window::Window;
use super::{from_counter, keyboard, message_time, now, settings};
use crate::event::{
    Button, Buttons, Event, Pointer, PointerKind, PointerPhase, Wheel, WheelPhase, WheelUnit,
};
use crate::geometry::Point;

thread_local! {
    /// The fingers and pens on or over the screen: the system's numbers. Ours are the places in this list, so that they are small.
    static CONTACTS: RefCell<Vec<Option<u32>>> = const { RefCell::new(Vec::new()) };
}

/// None for messages that aren't about pointers. The inner value is none when the system should have the message, too.
pub(super) fn handle(
    window: &Window,
    message: u32,
    w: WPARAM,
    l: LPARAM,
) -> Option<Option<LRESULT>> {
    let button = |button| Some(button);
    match message {
        WM_MOUSEMOVE => {
            if !window.inside.replace(true) {
                track_leaving(window);
            }
            let point = place(l);
            mouse(
                window,
                PointerPhase::Move,
                None,
                window.point(point.0, point.1),
            );
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => pressed(window, button(Button::Primary), true, l),
        WM_LBUTTONUP => pressed(window, button(Button::Primary), false, l),
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => pressed(window, button(Button::Secondary), true, l),
        WM_RBUTTONUP => pressed(window, button(Button::Secondary), false, l),
        WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => pressed(window, button(Button::Middle), true, l),
        WM_MBUTTONUP => pressed(window, button(Button::Middle), false, l),
        WM_XBUTTONDOWN | WM_XBUTTONDBLCLK | WM_XBUTTONUP => {
            let which = match (w >> 16) as u16 {
                XBUTTON1 => Some(Button::Back),
                XBUTTON2 => Some(Button::Forward),
                _ => None,
            };
            pressed(window, which, message != WM_XBUTTONUP, l);
            // Unlike the others these say that they were used.
            return Some(Some(1));
        }
        WM_MOUSELEAVE => {
            window.inside.set(false);
            if !window.buttons.get().any() {
                mouse(window, PointerPhase::Leave, None, last_position(window));
            }
        }
        WM_CAPTURECHANGED => {
            if window.buttons.replace(Buttons::default()).any() {
                mouse(window, PointerPhase::Cancel, None, last_position(window));
            }
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => wheel(window, message == WM_MOUSEHWHEEL, w, l),
        WM_POINTERDOWN
        | WM_POINTERUPDATE
        | WM_POINTERUP
        | WM_POINTERLEAVE
        | WM_POINTERCAPTURECHANGED => {
            return contact(window, message, (w & 0xffff) as u32)
                .then_some(Some(0))
                .or(Some(None));
        }
        _ => return None,
    }
    Some(Some(0))
}

/// Two signed numbers of 16 bits: the place in a message.
fn place(l: LPARAM) -> (f32, f32) {
    (
        f32::from(l as u16 as i16),
        f32::from((l >> 16) as u16 as i16),
    )
}

/// Asks to be told when the mouse leaves.
fn track_leaving(window: &Window) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: window.handle,
        dwHoverTime: 0,
    };
    // SAFETY: the structure is valid and the window exists.
    unsafe { TrackMouseEvent(&raw mut track) };
}

/// Where the mouse was with the last message.
fn last_position(window: &Window) -> Point {
    // SAFETY: no arguments.
    let position = unsafe { GetMessagePos() };
    let (x, y) = place(position as LPARAM);
    let origin = window.origin();
    window.point(x - origin.x as f32, y - origin.y as f32)
}

fn mouse(window: &Window, phase: PointerPhase, button: Option<Button>, position: Point) {
    keyboard::update_modifiers(window);
    let buttons = window.buttons.get();
    window.event(Event::Pointer(Pointer {
        phase,
        position,
        button,
        buttons,
        pressure: if buttons.any() { 0.5 } else { 0.0 },
        modifiers: keyboard::modifiers(),
        time: message_time(),
        ..Pointer::default()
    }));
}

fn pressed(window: &Window, button: Option<Button>, down: bool, l: LPARAM) {
    let Some(button) = button else { return };
    window.touched.set(false);
    let before = window.buttons.get();
    let mut buttons = before;
    buttons.set(button, down);
    window.buttons.set(buttons);
    // While one is held the mouse belongs to the window, also outside.
    // SAFETY: the window exists. The buttons are up to date before the message that says that the capture ended.
    unsafe {
        if down && !before.any() {
            SetCapture(window.handle);
        }
        if !buttons.any() && GetCapture() == window.handle {
            ReleaseCapture();
        }
    }
    let (x, y) = place(l);
    let position = window.point(x, y);
    mouse(
        window,
        if down {
            PointerPhase::Down
        } else {
            PointerPhase::Up
        },
        Some(button),
        position,
    );
    if !down && !buttons.any() && !window.inside.get() {
        mouse(window, PointerPhase::Leave, None, position);
    }
}

fn wheel(window: &Window, sideways: bool, w: WPARAM, l: LPARAM) {
    keyboard::update_modifiers(window);
    let notches = f32::from((w >> 16) as u16 as i16) / 120.0;
    let speed = settings::wheel_speed(sideways);
    let Point { x, y } = {
        let (x, y) = place(l);
        let mut point = POINT {
            x: x as i32,
            y: y as i32,
        };
        // SAFETY: the window exists and the point is valid.
        unsafe { ScreenToClient(window.handle, &raw mut point) };
        window.point(point.x as f32, point.y as f32)
    };
    // "A page" is the height of the window, and three lines are 100px.
    let lines = if speed < 0 {
        window.metrics.get().size.height * 0.03
    } else {
        speed as f32
    };
    let delta = if sideways {
        Point::new(notches * lines, 0.0)
    } else {
        Point::new(0.0, -notches * lines)
    };
    window.event(Event::Wheel(Wheel {
        delta,
        unit: WheelUnit::Lines,
        phase: WheelPhase::Single,
        position: Point::new(x, y),
        modifiers: keyboard::modifiers(),
        time: message_time(),
    }));
}

/// A small number for a finger or pen, from 1: its place in our list.
fn number(system: u32) -> u32 {
    CONTACTS.with_borrow_mut(|contacts| {
        if let Some(i) = contacts.iter().position(|c| *c == Some(system)) {
            return i as u32 + 1;
        }
        let free = contacts
            .iter()
            .position(Option::is_none)
            .unwrap_or(contacts.len());
        if free == contacts.len() {
            contacts.push(None);
        }
        contacts[free] = Some(system);
        free as u32 + 1
    })
}

fn forget(system: u32) {
    CONTACTS.with_borrow_mut(|contacts| {
        contacts
            .iter_mut()
            .filter(|c| **c == Some(system))
            .for_each(|c| *c = None);
        while contacts.last().is_some_and(Option::is_none) {
            contacts.pop();
        }
    });
}

/// Handles a finger or pen. False for others.
fn contact(window: &Window, message: u32, system: u32) -> bool {
    let mut kind = 0;
    // SAFETY: valid for writing.
    if unsafe { GetPointerType(system, &raw mut kind) } == 0 {
        return false;
    }
    let pen = kind == PT_PEN;
    if !pen && kind != PT_TOUCH {
        return false;
    }
    window.touched.set(true);
    keyboard::update_modifiers(window);
    let phase = match message {
        WM_POINTERDOWN => PointerPhase::Down,
        WM_POINTERUPDATE => PointerPhase::Move,
        WM_POINTERUP => PointerPhase::Up,
        WM_POINTERLEAVE => PointerPhase::Leave,
        _ => PointerPhase::Cancel,
    };
    let Some((last, details)) = details(system, pen) else {
        return false;
    };
    let id = number(system);
    let base = Pointer {
        kind: if pen {
            PointerKind::Pen
        } else {
            PointerKind::Touch
        },
        id,
        phase,
        modifiers: keyboard::modifiers(),
        ..details
    };
    let origin = window.origin();
    let at = |info: &POINTER_INFO| Pointer {
        position: position(window, origin, info),
        time: if info.PerformanceCount == 0 {
            now()
        } else {
            from_counter(info.PerformanceCount as i64)
        },
        ..base
    };
    match phase {
        PointerPhase::Move => {
            // All places since the last message, the oldest first. A pen has more of them than there are frames.
            for mut pointer in history(system, pen, &last)
                .iter()
                .rev()
                .map(|(info, pressure)| Pointer {
                    pressure: pressure.unwrap_or(base.pressure),
                    ..at(info)
                })
            {
                if !pointer.buttons.any() {
                    pointer.pressure = 0.0;
                }
                window.event(Event::Pointer(pointer));
            }
        }
        PointerPhase::Down | PointerPhase::Up => {
            let canceled = last.pointerFlags & POINTER_FLAG_CANCELED != 0;
            window.event(Event::Pointer(Pointer {
                phase: if canceled {
                    PointerPhase::Cancel
                } else {
                    phase
                },
                button: (!canceled).then_some(Button::Primary),
                ..at(&last)
            }));
        }
        _ => {
            // Fingers have left with `Up`.
            if pen || phase == PointerPhase::Cancel {
                window.event(Event::Pointer(at(&last)));
            }
            forget(system);
        }
    }
    true
}

/// The newest state of a finger or pen: its place, and what it presses.
fn details(system: u32, pen: bool) -> Option<(POINTER_INFO, Pointer)> {
    // SAFETY: the structures are only numbers and handles, and valid for writing.
    unsafe {
        let mut pointer = Pointer::default();
        let info = if pen {
            let mut info: POINTER_PEN_INFO = std::mem::zeroed();
            if GetPointerPenInfo(system, &raw mut info) == 0 {
                return None;
            }
            pointer.pressure = pressure(&info).unwrap_or(0.5);
            pointer.tilt = (
                if info.penMask & PEN_MASK_TILT_X != 0 {
                    info.tiltX as f32
                } else {
                    0.0
                },
                if info.penMask & PEN_MASK_TILT_Y != 0 {
                    info.tiltY as f32
                } else {
                    0.0
                },
            );
            pointer.eraser = info.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0;
            pointer
                .buttons
                .set(Button::Secondary, info.penFlags & PEN_FLAG_BARREL != 0);
            info.pointerInfo
        } else {
            let mut info: POINTER_TOUCH_INFO = std::mem::zeroed();
            if GetPointerTouchInfo(system, &raw mut info) == 0 {
                return None;
            }
            // Screens that don't measure it say nothing, or the middle.
            let known = info.touchMask & TOUCH_MASK_PRESSURE != 0;
            pointer.pressure = if known {
                info.pressure as f32 / 1024.0
            } else {
                0.5
            };
            info.pointerInfo
        };
        let down = info.pointerFlags & POINTER_FLAG_INCONTACT != 0;
        pointer.buttons.set(Button::Primary, down);
        if !down {
            pointer.pressure = 0.0;
        }
        Some((info, pointer))
    }
}

fn pressure(info: &POINTER_PEN_INFO) -> Option<f32> {
    (info.penMask & PEN_MASK_PRESSURE != 0).then_some(info.pressure as f32 / 1024.0)
}

/// Where it was since the last message, the newest first, with the pressure if it is a pen that has one.
fn history(system: u32, pen: bool, last: &POINTER_INFO) -> Vec<(POINTER_INFO, Option<f32>)> {
    let mut count = last.historyCount.clamp(1, 256);
    // SAFETY: the structures are only numbers and handles, and there is room for as many as `count` says.
    let list = unsafe {
        if pen {
            let mut list = vec![std::mem::zeroed::<POINTER_PEN_INFO>(); count as usize];
            let ok = GetPointerPenInfoHistory(system, &raw mut count, list.as_mut_ptr());
            list.truncate(if ok != 0 { count as usize } else { 0 });
            list.iter().map(|i| (i.pointerInfo, pressure(i))).collect()
        } else {
            let mut list = vec![std::mem::zeroed::<POINTER_INFO>(); count as usize];
            let ok = GetPointerInfoHistory(system, &raw mut count, list.as_mut_ptr());
            list.truncate(if ok != 0 { count as usize } else { 0 });
            list.iter().map(|i| (*i, None)).collect::<Vec<_>>()
        }
    };
    if list.is_empty() {
        vec![(*last, None)]
    } else {
        list
    }
}

/// Where it is, with parts of pixels: from the device's own units if they are known.
fn position(window: &Window, origin: POINT, info: &POINTER_INFO) -> Point {
    let (mut x, mut y) = (info.ptPixelLocation.x as f32, info.ptPixelLocation.y as f32);
    if let Some((device, display)) = device_rects(info.sourceDevice) {
        let part = |v: i32, from: (i32, i32), to: (i32, i32)| {
            f64::from(to.0)
                + f64::from(v - from.0) / f64::from(from.1 - from.0) * f64::from(to.1 - to.0)
        };
        let fine_x = part(
            info.ptHimetricLocation.x,
            (device.left, device.right),
            (display.left, display.right),
        );
        let fine_y = part(
            info.ptHimetricLocation.y,
            (device.top, device.bottom),
            (display.top, display.bottom),
        );
        // They must agree, or the device is described in another way than expected.
        if (fine_x as f32 - x).abs() <= 1.5 && (fine_y as f32 - y).abs() <= 1.5 {
            (x, y) = (fine_x as f32, fine_y as f32);
        }
    }
    window.point(x - origin.x as f32, y - origin.y as f32)
}

/// The area of a digitizer in its units, and the area of the desktop it belongs to.
fn device_rects(device: HANDLE) -> Option<(RECT, RECT)> {
    if device.is_null() {
        return None;
    }
    // SAFETY: the rectangles are valid for writing.
    unsafe {
        let (mut from, mut to): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
        let ok = GetPointerDeviceRects(device, &raw mut from, &raw mut to) != 0;
        (ok && from.right > from.left && from.bottom > from.top).then_some((from, to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_may_be_negative() {
        assert_eq!(place(0xffff_fffe), (-2.0, -1.0));
        assert_eq!(place(0x0010_0020), (32.0, 16.0));
    }

    #[test]
    fn fingers_have_small_numbers() {
        assert_eq!((number(900), number(77), number(900)), (1, 2, 1));
        forget(900);
        assert_eq!((number(5), number(77), number(6)), (1, 2, 3));
        [5, 6, 77].into_iter().for_each(forget);
        assert_eq!(number(1), 1);
        forget(1);
    }
}
