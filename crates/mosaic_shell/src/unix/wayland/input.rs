//! Mouse, touch, pen and keyboard on Wayland.

use super::Wayland;
use super::ffi::{Arg, Connection, Incoming, Proxy};
use super::frame::Part;
use super::protocol::*;
use crate::event::{
    Button, Buttons, Event, Ime, Key, Pointer, PointerKind, PointerPhase, Wheel, WheelPhase, WheelUnit,
};
use crate::geometry::Point;
use crate::key::{
    Modifiers, NamedKey, dead_character, from_evdev, named_from_keysym, named_from_physical, shortcut_character,
};
use crate::options::{Cursor, Edge, WindowId};
use crate::platform::xkb::{Composed, Keyboard};
use crate::platform::{event_time, memory, now};

/// Lines that a notch of a mouse wheel scrolls.
const LINES: f32 = 3.0;
/// Milliseconds and distance between the clicks of a double click on the title bar.
const DOUBLE_CLICK: (f64, f32) = (400.0, 5.0);

/// What a wheel or trackpad did since the last `wl_pointer.frame`.
#[derive(Default)]
struct Scrolled {
    pixels: Point,
    /// Parts of notches.
    notches: Point,
    stopped: bool,
    any: bool,
    source: Option<u32>,
    time: f64,
}

struct Touch {
    id: u32,
    surface: Proxy,
    position: Point,
}

/// A pen.
struct Tool {
    proxy: Proxy,
    eraser: bool,
    surface: Option<Proxy>,
    pointer: Pointer,
    /// What happened since the last frame, in order.
    changes: Vec<(PointerPhase, Option<Button>)>,
}

/// The key that is held down.
struct Held {
    code: u32,
    /// When to send it again.
    next: f64,
}

/// A person's mouse, keyboard and so on. The first one is used when there are several.
pub(super) struct Seat {
    pub(super) proxy: Proxy,
    /// Its number in the registry.
    pub(super) name: u32,
    pointer: Option<Proxy>,
    shape: Option<Proxy>,
    keyboard: Option<Proxy>,
    touch: Option<Proxy>,
    tablets: Option<Proxy>,
    /// Of the last key or button, which the server wants to see with requests.
    pub(super) serial: u32,
    /// Of the pointer's last arrival, which setting its shape needs.
    entered: u32,
    over: Option<Proxy>,
    position: Point,
    buttons: Buttons,
    scrolled: Scrolled,
    scrolling: bool,
    /// The last click on a title bar.
    click: Option<(f64, Point)>,
    touches: Vec<Touch>,
    tools: Vec<Tool>,
    /// The window with the keyboard.
    pub(super) focus: Option<WindowId>,
    layout: Option<Keyboard>,
    modifiers: Modifiers,
    held: Option<Held>,
    /// Time between repetitions and before the first, in milliseconds.
    repeat: Option<(f64, f64)>,
}

impl Seat {
    pub(super) fn new(proxy: Proxy, name: u32) -> Self {
        Self {
            proxy,
            name,
            pointer: None,
            shape: None,
            keyboard: None,
            touch: None,
            tablets: None,
            serial: 0,
            entered: 0,
            over: None,
            position: Point::default(),
            buttons: Buttons::default(),
            scrolled: Scrolled::default(),
            scrolling: false,
            click: None,
            touches: Vec::new(),
            tools: Vec::new(),
            focus: None,
            layout: None,
            modifiers: Modifiers::default(),
            held: None,
            // What most desktops use, for servers that don't say.
            repeat: Some((40.0, 400.0)),
        }
    }

    /// The surface under the pointer.
    pub(super) fn pointer_surface(&self) -> Option<Proxy> {
        self.over
    }

    /// When the key that is held has to be sent again.
    pub(super) fn deadline(&self) -> Option<f64> {
        self.held.as_ref().map(|h| h.next)
    }

    /// A surface is about to be destroyed.
    pub(super) fn surface_gone(&mut self, surface: Proxy) {
        if self.over == Some(surface) {
            self.over = None;
            self.buttons = Buttons::default();
        }
        self.touches.retain(|t| t.surface != surface);
        for tool in &mut self.tools {
            if tool.surface == Some(surface) {
                tool.surface = None;
            }
        }
    }

    fn release_devices(&mut self, c: &Connection, pointer: bool, keyboard: bool, touch: bool) {
        // Before version 3 there is no request for it.
        let release = |proxy: Proxy, opcode| {
            if c.version(proxy) >= 3 {
                c.end(proxy, opcode);
            } else {
                c.destroy(proxy);
            }
        };
        if pointer {
            if let Some(shape) = self.shape.take() {
                c.end(shape, wp_cursor_shape_device_v1::DESTROY);
            }
            if let Some(proxy) = self.pointer.take() {
                release(proxy, wl_pointer::RELEASE);
            }
            self.over = None;
            self.buttons = Buttons::default();
        }
        if keyboard {
            if let Some(proxy) = self.keyboard.take() {
                release(proxy, wl_keyboard::RELEASE);
            }
            self.held = None;
        }
        if touch {
            if let Some(proxy) = self.touch.take() {
                release(proxy, wl_touch::RELEASE);
            }
            self.touches.clear();
        }
    }

    pub(super) fn destroy(mut self, c: &Connection) {
        self.release_devices(c, true, true, true);
        for tool in self.tools {
            c.end(tool.proxy, zwp_tablet_tool_v2::DESTROY);
        }
        if let Some(tablets) = self.tablets {
            c.end(tablets, zwp_tablet_seat_v2::DESTROY);
        }
        if c.version(self.proxy) >= 5 {
            c.end(self.proxy, wl_seat::RELEASE);
        } else {
            c.destroy(self.proxy);
        }
    }
}

impl Wayland {
    /// The mouse, keyboard or touch screen was plugged in or out.
    pub(super) fn on_seat(&mut self, e: &Incoming) {
        let Some(seat) = self.seat.as_mut().filter(|s| s.proxy == e.object) else {
            return;
        };
        if e.opcode != wl_seat::ON_CAPABILITIES {
            return;
        }
        let c = &self.c;
        let has = |bit: u32| e.uint(0) & bit != 0;
        let (pointer, keyboard, touch) = (has(1), has(2), has(4));
        seat.release_devices(c, !pointer, !keyboard, !touch);
        if pointer && seat.pointer.is_none() {
            let proxy = c.create(seat.proxy, wl_seat::GET_POINTER, &WL_POINTER, &[Arg::New]);
            seat.pointer = Some(proxy);
            seat.shape = self.globals.cursor_shapes.map(|manager| {
                let args = [Arg::New, Arg::Object(proxy)];
                let opcode = wp_cursor_shape_manager_v1::GET_POINTER;
                c.create(manager, opcode, &WP_CURSOR_SHAPE_DEVICE_V1, &args)
            });
        }
        if keyboard && seat.keyboard.is_none() {
            seat.keyboard = Some(c.create(seat.proxy, wl_seat::GET_KEYBOARD, &WL_KEYBOARD, &[Arg::New]));
        }
        if touch && seat.touch.is_none() {
            seat.touch = Some(c.create(seat.proxy, wl_seat::GET_TOUCH, &WL_TOUCH, &[Arg::New]));
        }
    }

    /// Asks for pens, once the seat and the protocol are known.
    pub(super) fn listen_to_pens(&mut self) {
        if let (Some(seat), Some(manager)) = (&mut self.seat, self.globals.tablets)
            && seat.tablets.is_none()
        {
            let args = [Arg::New, Arg::Object(seat.proxy)];
            let opcode = zwp_tablet_manager_v2::GET_TABLET_SEAT;
            seat.tablets = Some(self.c.create(manager, opcode, &ZWP_TABLET_SEAT_V2, &args));
        }
    }

    pub(super) fn on_pointer(&mut self, e: &Incoming) {
        let Some(seat) = self.seat.as_mut().filter(|s| s.pointer == Some(e.object)) else {
            return;
        };
        let framed = self.c.version(e.object) >= 5;
        match e.opcode {
            wl_pointer::ON_ENTER => {
                seat.entered = e.uint(0);
                seat.over = e.object(1);
                seat.position = Point::new(e.fixed(2), e.fixed(3));
                self.pointer_moved(now());
                self.update_cursor();
            }
            wl_pointer::ON_LEAVE => {
                let held = std::mem::take(&mut seat.buttons).any();
                if let Some(surface) = seat.over.take() {
                    let phase = if held { PointerPhase::Cancel } else { PointerPhase::Leave };
                    self.pointer_left(surface, phase);
                }
            }
            wl_pointer::ON_MOTION => {
                seat.position = Point::new(e.fixed(1), e.fixed(2));
                self.pointer_moved(event_time(e.uint(0)));
            }
            wl_pointer::ON_BUTTON => {
                let button = match e.uint(2) {
                    0x110 => Button::Primary,
                    0x111 => Button::Secondary,
                    0x112 => Button::Middle,
                    0x113 | 0x116 => Button::Back,
                    0x114 | 0x115 => Button::Forward,
                    _ => return,
                };
                let down = e.uint(3) == 1;
                if down {
                    seat.serial = e.uint(0);
                }
                self.pointer_button(button, down, event_time(e.uint(1)));
                if down {
                    self.offer_waiting_copy();
                }
            }
            wl_pointer::ON_AXIS => {
                let s = &mut seat.scrolled;
                s.any = true;
                s.time = event_time(e.uint(0));
                *axis(&mut s.pixels, e.uint(1)) += e.fixed(2);
                if !framed {
                    self.pointer_scrolled();
                }
            }
            wl_pointer::ON_AXIS_SOURCE => seat.scrolled.source = Some(e.uint(0)),
            wl_pointer::ON_AXIS_STOP => {
                let s = &mut seat.scrolled;
                s.stopped = true;
                s.time = event_time(e.uint(0));
            }
            wl_pointer::ON_AXIS_DISCRETE => {
                *axis(&mut seat.scrolled.notches, e.uint(0)) += e.int(1) as f32;
            }
            wl_pointer::ON_AXIS_VALUE120 => {
                *axis(&mut seat.scrolled.notches, e.uint(0)) += e.int(1) as f32 / 120.0;
            }
            wl_pointer::ON_FRAME => self.pointer_scrolled(),
            _ => {}
        }
    }

    fn pointer_moved(&mut self, time: f64) {
        let Some(seat) = &self.seat else { return };
        let Some(surface) = seat.over else { return };
        let (position, buttons) = (seat.position, seat.buttons);
        if let Some(i) = self.windows.iter().position(|w| w.surface == surface) {
            let pointer = Pointer {
                position,
                buttons,
                pressure: if buttons.any() { 0.5 } else { 0.0 },
                modifiers: seat.modifiers,
                time,
                ..Pointer::default()
            };
            let id = self.windows[i].id;
            self.common.event(id, Event::Pointer(pointer));
        } else if let Some((i, part)) = self.frame_part(surface, position)
            && let Some(frame) = &mut self.windows[i].frame
        {
            let before = frame.hover;
            frame.set_hover(Some(part));
            if before != frame.hover {
                self.update_cursor();
            }
        }
    }

    fn pointer_left(&mut self, surface: Proxy, phase: PointerPhase) {
        let Some(seat) = &self.seat else { return };
        for w in &mut self.windows {
            if w.surface == surface {
                let pointer = Pointer {
                    phase,
                    position: seat.position,
                    modifiers: seat.modifiers,
                    time: now(),
                    ..Pointer::default()
                };
                self.common.event(w.id, Event::Pointer(pointer));
            } else if let Some(frame) = &mut w.frame
                && frame.piece(surface).is_some()
            {
                frame.pressed = None;
                frame.set_hover(None);
            }
        }
    }

    fn pointer_button(&mut self, button: Button, down: bool, time: f64) {
        let Some(seat) = &mut self.seat else { return };
        let Some(surface) = seat.over else { return };
        let position = seat.position;
        if let Some(w) = self.windows.iter().find(|w| w.surface == surface) {
            seat.buttons.set(button, down);
            let pointer = Pointer {
                phase: if down { PointerPhase::Down } else { PointerPhase::Up },
                position,
                button: Some(button),
                buttons: seat.buttons,
                pressure: if seat.buttons.any() { 0.5 } else { 0.0 },
                modifiers: seat.modifiers,
                time,
                ..Pointer::default()
            };
            self.common.event(w.id, Event::Pointer(pointer));
        } else if let Some((i, part)) = self.frame_part(surface, position) {
            match button {
                Button::Primary => self.frame_button(i, part, down, position, time),
                Button::Secondary if down && part == Part::Title => {
                    let w = &self.windows[i];
                    let Some(seat) = &self.seat else { return };
                    let args = [
                        Arg::Object(seat.proxy),
                        Arg::Uint(seat.serial),
                        Arg::Int(position.x as i32),
                        Arg::Int(position.y as i32),
                    ];
                    self.c.call(w.toplevel, xdg_toplevel::SHOW_WINDOW_MENU, &args);
                }
                _ => {}
            }
        }
    }

    /// Which part of which window's frame is at a place.
    fn frame_part(&self, surface: Proxy, position: Point) -> Option<(usize, Part)> {
        self.windows.iter().enumerate().find_map(|(i, w)| {
            let frame = w.frame.as_ref()?;
            let piece = frame.piece(surface)?;
            Some((i, frame.part(piece, position, w.options.resizable)))
        })
    }

    /// The main button, a finger or a pen on the frame of a window.
    fn frame_button(&mut self, i: usize, part: Part, down: bool, position: Point, time: f64) {
        let w = &mut self.windows[i];
        let id = w.id;
        let Some(frame) = &mut w.frame else { return };
        let pressed = frame.pressed.take();
        frame.changed();
        if !down {
            if pressed == Some(part) {
                match part {
                    Part::Close => self.common.event(id, Event::CloseRequested),
                    Part::Maximize => {
                        let on = !w.states.maximized;
                        w.request_maximized(&self.c, on);
                    }
                    Part::Minimize => self.c.call(w.toplevel, xdg_toplevel::SET_MINIMIZED, &[]),
                    Part::Title | Part::Edge(_) => {}
                }
            }
            return;
        }
        match part {
            Part::Title => {
                let Some(seat) = &mut self.seat else { return };
                let double = seat.click.is_some_and(|(t, p)| {
                    let distance = (p.x - position.x).abs().max((p.y - position.y).abs());
                    time - t < DOUBLE_CLICK.0 && distance < DOUBLE_CLICK.1
                });
                if double && w.options.resizable {
                    seat.click = None;
                    let on = !w.states.maximized;
                    w.request_maximized(&self.c, on);
                } else {
                    seat.click = Some((time, position));
                    self.drag_window(i, None);
                }
            }
            Part::Edge(edge) => self.drag_window(i, Some(edge)),
            button => frame.pressed = Some(button),
        }
    }

    /// Hands the pointer or finger that is held down to the server, to move or resize a window.
    pub(super) fn drag_window(&mut self, i: usize, edge: Option<Edge>) {
        let Some(seat) = &self.seat else { return };
        let toplevel = self.windows[i].toplevel;
        let (proxy, serial) = (Arg::Object(seat.proxy), Arg::Uint(seat.serial));
        match edge {
            None => self.c.call(toplevel, xdg_toplevel::MOVE, &[proxy, serial]),
            Some(edge) => {
                let number = match edge {
                    Edge::Top => 1,
                    Edge::Bottom => 2,
                    Edge::Left => 4,
                    Edge::TopLeft => 5,
                    Edge::BottomLeft => 6,
                    Edge::Right => 8,
                    Edge::TopRight => 9,
                    Edge::BottomRight => 10,
                };
                self.c
                    .call(toplevel, xdg_toplevel::RESIZE, &[proxy, serial, Arg::Uint(number)]);
            }
        }
    }

    fn pointer_scrolled(&mut self) {
        let Some(seat) = &mut self.seat else { return };
        let s = std::mem::take(&mut seat.scrolled);
        let Some(w) = self.windows.iter().find(|w| Some(w.surface) == seat.over) else {
            seat.scrolling = false;
            return;
        };
        const WHEEL: [u32; 2] = [0, 3];
        let is_wheel = s.notches != Point::default() || s.source.is_some_and(|s| WHEEL.contains(&s));
        let mut send = |delta, unit, phase| {
            let wheel = Wheel {
                delta,
                unit,
                phase,
                position: seat.position,
                modifiers: seat.modifiers,
                time: s.time,
            };
            self.common.event(w.id, Event::Wheel(wheel));
        };
        if is_wheel {
            let mut notches = s.notches;
            if notches == Point::default() {
                // Too old a server to count notches: they are 10 long everywhere.
                notches = Point::new(s.pixels.x / 10.0, s.pixels.y / 10.0);
            }
            if notches != Point::default() {
                let delta = Point::new(notches.x * LINES, notches.y * LINES);
                send(delta, WheelUnit::Lines, WheelPhase::Single);
            }
            return;
        }
        if s.any {
            const FINGER: u32 = 1;
            let phase = match (s.source, seat.scrolling) {
                // Only fingers say when they are lifted.
                (Some(FINGER), false) => WheelPhase::Started,
                (Some(FINGER), true) => WheelPhase::Moved,
                _ => WheelPhase::Single,
            };
            seat.scrolling = phase != WheelPhase::Single;
            send(s.pixels, WheelUnit::Pixels, phase);
        }
        if s.stopped && std::mem::take(&mut seat.scrolling) {
            send(Point::default(), WheelUnit::Pixels, WheelPhase::Ended);
        }
    }

    /// Shows the shape that belongs to what is under the pointer.
    pub(super) fn update_cursor(&mut self) {
        let Some(seat) = &self.seat else { return };
        let (Some(pointer), Some(surface)) = (seat.pointer, seat.over) else {
            return;
        };
        let content = self.windows.iter().find(|w| w.surface == surface);
        let cursor = match content {
            Some(w) => w.cursor,
            None => match self.frame_part(surface, seat.position) {
                Some((_, Part::Edge(edge))) => edge.cursor(),
                Some(_) => Cursor::Arrow,
                None => return,
            },
        };
        let scale = self.windows.iter().map(|w| w.metrics.scale).fold(1.0, f32::max);
        self.cursors
            .show(&self.c, &self.globals, pointer, seat.shape, seat.entered, cursor, scale);
    }

    pub(super) fn on_touch(&mut self, e: &Incoming) {
        let Some(seat) = self.seat.as_mut().filter(|s| s.touch == Some(e.object)) else {
            return;
        };
        match e.opcode {
            wl_touch::ON_DOWN => {
                let Some(surface) = e.object(2) else { return };
                seat.serial = e.uint(0);
                let touch = Touch {
                    id: e.uint(3),
                    surface,
                    position: Point::new(e.fixed(4), e.fixed(5)),
                };
                let (id, position) = (touch.id, touch.position);
                seat.touches.retain(|t| t.id != id);
                seat.touches.push(touch);
                let time = event_time(e.uint(1));
                if let Some((i, part)) = self.frame_part(surface, position) {
                    self.frame_button(i, part, true, position, time);
                } else {
                    self.touched(surface, id, PointerPhase::Down, position, time);
                }
                self.offer_waiting_copy();
            }
            wl_touch::ON_UP => {
                let Some(i) = seat.touches.iter().position(|t| t.id == e.uint(2)) else {
                    return;
                };
                let touch = seat.touches.remove(i);
                let time = event_time(e.uint(1));
                if let Some((i, part)) = self.frame_part(touch.surface, touch.position) {
                    self.frame_button(i, part, false, touch.position, time);
                } else {
                    self.touched(touch.surface, touch.id, PointerPhase::Up, touch.position, time);
                }
            }
            wl_touch::ON_MOTION => {
                let Some(touch) = seat.touches.iter_mut().find(|t| t.id == e.uint(1)) else {
                    return;
                };
                touch.position = Point::new(e.fixed(2), e.fixed(3));
                let (surface, id, position) = (touch.surface, touch.id, touch.position);
                self.touched(surface, id, PointerPhase::Move, position, event_time(e.uint(0)));
            }
            wl_touch::ON_CANCEL => {
                for t in std::mem::take(&mut seat.touches) {
                    self.touched(t.surface, t.id, PointerPhase::Cancel, t.position, now());
                }
            }
            _ => {}
        }
    }

    fn touched(&mut self, surface: Proxy, id: u32, phase: PointerPhase, position: Point, time: f64) {
        let (Some(seat), Some(w)) = (&self.seat, self.windows.iter().find(|w| w.surface == surface)) else {
            return;
        };
        let down = matches!(phase, PointerPhase::Down | PointerPhase::Move);
        let pointer = Pointer {
            kind: PointerKind::Touch,
            id,
            phase,
            position,
            button: matches!(phase, PointerPhase::Down | PointerPhase::Up).then_some(Button::Primary),
            buttons: Buttons(u8::from(down)),
            pressure: if down { 0.5 } else { 0.0 },
            modifiers: seat.modifiers,
            time,
            ..Pointer::default()
        };
        self.common.event(w.id, Event::Pointer(pointer));
    }

    /// A pen appeared.
    pub(super) fn on_tablet_seat(&mut self, e: &Incoming) {
        let (Some(seat), Some(proxy)) = (&mut self.seat, e.object(0)) else {
            return;
        };
        if e.opcode == zwp_tablet_seat_v2::ON_TOOL_ADDED {
            let id = seat.tools.len() as u32;
            seat.tools.push(Tool {
                proxy,
                eraser: false,
                surface: None,
                pointer: Pointer {
                    kind: PointerKind::Pen,
                    id,
                    ..Pointer::default()
                },
                changes: Vec::new(),
            });
        }
    }

    pub(super) fn on_tool(&mut self, e: &Incoming) {
        let Some(seat) = &mut self.seat else { return };
        let Some(i) = seat.tools.iter().position(|t| t.proxy == e.object) else {
            return;
        };
        let tool = &mut seat.tools[i];
        let mut button = |phase, button: Button| {
            tool.pointer.buttons.set(button, phase == PointerPhase::Down);
            tool.changes.push((phase, Some(button)));
        };
        match e.opcode {
            zwp_tablet_tool_v2::ON_TYPE => tool.eraser = e.uint(0) == 0x141,
            zwp_tablet_tool_v2::ON_REMOVED => {
                self.c.end(tool.proxy, zwp_tablet_tool_v2::DESTROY);
                seat.tools.remove(i);
            }
            zwp_tablet_tool_v2::ON_PROXIMITY_IN => {
                seat.serial = e.uint(0);
                tool.surface = e.object(2);
                tool.changes.push((PointerPhase::Move, None));
            }
            zwp_tablet_tool_v2::ON_PROXIMITY_OUT => {
                tool.pointer.buttons = Buttons::default();
                tool.changes.push((PointerPhase::Leave, None));
            }
            zwp_tablet_tool_v2::ON_DOWN => {
                seat.serial = e.uint(0);
                button(PointerPhase::Down, Button::Primary);
            }
            zwp_tablet_tool_v2::ON_UP => button(PointerPhase::Up, Button::Primary),
            zwp_tablet_tool_v2::ON_MOTION => tool.pointer.position = Point::new(e.fixed(0), e.fixed(1)),
            zwp_tablet_tool_v2::ON_PRESSURE => tool.pointer.pressure = e.uint(0) as f32 / 65535.0,
            zwp_tablet_tool_v2::ON_TILT => tool.pointer.tilt = (e.fixed(0), e.fixed(1)),
            zwp_tablet_tool_v2::ON_BUTTON => {
                let which = match e.uint(1) {
                    0x14b => Button::Secondary,
                    0x14c => Button::Middle,
                    _ => return,
                };
                let down = e.uint(2) == 1;
                button(if down { PointerPhase::Down } else { PointerPhase::Up }, which);
            }
            zwp_tablet_tool_v2::ON_FRAME => {
                tool.pointer.time = event_time(e.uint(0));
                tool.pointer.eraser = tool.eraser;
                tool.pointer.modifiers = seat.modifiers;
                let mut changes = std::mem::take(&mut tool.changes);
                if changes.is_empty() {
                    changes.push((PointerPhase::Move, None));
                }
                let (pointer, Some(surface)) = (tool.pointer, tool.surface) else {
                    return;
                };
                if changes.iter().any(|c| c.0 == PointerPhase::Leave) {
                    tool.surface = None;
                }
                for (phase, button) in changes {
                    self.pen(surface, Pointer { phase, button, ..pointer });
                }
            }
            _ => {}
        }
    }

    fn pen(&mut self, surface: Proxy, pointer: Pointer) {
        if let Some(w) = self.windows.iter().find(|w| w.surface == surface) {
            self.common.event(w.id, Event::Pointer(pointer));
        } else if let Some((i, part)) = self.frame_part(surface, pointer.position)
            && pointer.button == Some(Button::Primary)
        {
            let down = pointer.phase == PointerPhase::Down;
            self.frame_button(i, part, down, pointer.position, pointer.time);
        }
    }

    pub(super) fn on_keyboard(&mut self, e: &Incoming) {
        let Some(seat) = self.seat.as_mut().filter(|s| s.keyboard == Some(e.object)) else {
            return;
        };
        match e.opcode {
            wl_keyboard::ON_KEYMAP => {
                const XKB: u32 = 1;
                let (fd, len) = (e.int(1), e.uint(2) as usize);
                let text = (e.uint(0) == XKB).then(|| memory::read_file(fd, len)).flatten();
                // SAFETY: the descriptor came with the event and is ours.
                unsafe { libc::close(fd) };
                if seat.layout.is_none() {
                    seat.layout = Keyboard::load();
                }
                if let (Some(text), Some(layout)) = (text, &mut seat.layout) {
                    layout.set_layout(&text);
                }
            }
            wl_keyboard::ON_ENTER => {
                seat.serial = e.uint(0);
                let window = self.windows.iter().find(|w| Some(w.surface) == e.object(1));
                seat.focus = window.map(|w| w.id);
                if let Some(id) = seat.focus {
                    self.common.event(id, Event::Focus(true));
                }
            }
            wl_keyboard::ON_LEAVE => self.focus_lost(),
            wl_keyboard::ON_KEY => {
                let (code, state) = (e.uint(2), e.uint(3));
                let pressed = state == 1;
                if pressed {
                    seat.serial = e.uint(0);
                }
                let time = event_time(e.uint(1));
                if pressed {
                    let repeats = seat.layout.as_ref().is_none_or(|l| l.repeats(code));
                    if let Some((_, delay)) = seat.repeat.filter(|_| repeats) {
                        // Counted from when it was pressed, not from when we got to it.
                        seat.held = Some(Held {
                            code,
                            next: time + delay,
                        });
                    }
                } else if seat.held.as_ref().is_some_and(|h| h.code == code) {
                    seat.held = None;
                }
                self.key(code, pressed, false, time);
                if pressed {
                    self.offer_waiting_copy();
                }
            }
            wl_keyboard::ON_MODIFIERS => {
                if let Some(layout) = &mut seat.layout {
                    layout.set_modifiers(e.uint(1), e.uint(2), e.uint(3), e.uint(4));
                    let new = Modifiers {
                        shift: layout.is_active(c"Shift"),
                        control: layout.is_active(c"Control"),
                        alt: layout.is_active(c"Mod1"),
                        meta: layout.is_active(c"Mod4"),
                    };
                    self.set_modifiers(new);
                }
            }
            wl_keyboard::ON_REPEAT_INFO => {
                let (rate, delay) = (e.int(0), e.int(1));
                seat.repeat = (rate > 0).then(|| (1000.0 / f64::from(rate), f64::from(delay.max(0))));
                if seat.repeat.is_none() {
                    seat.held = None;
                }
            }
            _ => {}
        }
    }

    fn focus_lost(&mut self) {
        self.set_modifiers(Modifiers::default());
        let Some(seat) = &mut self.seat else { return };
        seat.held = None;
        let composing = seat.layout.as_mut().is_some_and(|l| {
            let composing = !l.pending.is_empty();
            l.reset();
            composing
        });
        if let Some(id) = seat.focus.take() {
            if composing {
                self.common.event(id, no_preedit());
            }
            self.common.event(id, Event::Focus(false));
        }
    }

    fn set_modifiers(&mut self, new: Modifiers) {
        if let Some(seat) = &mut self.seat
            && seat.modifiers != new
        {
            seat.modifiers = new;
            // They are also wanted for clicks in a window without the keyboard.
            let over = self.windows.iter().find(|w| Some(w.surface) == seat.over);
            if let Some(id) = seat.focus.or(over.map(|w| w.id)) {
                self.common.event(id, Event::Modifiers(new));
            }
        }
    }

    /// Sends a key that is held again when it is time.
    pub(super) fn repeat_key(&mut self, now: f64) {
        let Some(seat) = &mut self.seat else { return };
        if let (Some(held), Some((interval, _))) = (&mut seat.held, seat.repeat)
            && held.next <= now
        {
            let time = held.next;
            // What was missed while the program was busy is not made up for.
            held.next = (time + interval).max(now);
            let code = held.code;
            self.key(code, true, true, time);
        }
    }

    fn key(&mut self, code: u32, pressed: bool, repeat: bool, time: f64) {
        let Some(seat) = &mut self.seat else { return };
        let (Some(id), Some(layout)) = (seat.focus, &mut seat.layout) else {
            return;
        };
        let physical = from_evdev(code);
        let symbol = layout.symbol(code);
        let mut named = named_from_keysym(symbol);
        let mut now = seat.modifiers;
        // The modifiers that the server sends come after the key.
        match named {
            NamedKey::Shift => now.shift = pressed,
            NamedKey::Control => now.control = pressed,
            NamedKey::Alt => now.alt = pressed,
            NamedKey::Meta => now.meta = pressed,
            _ => {}
        }
        let mut character = String::new();
        match named {
            NamedKey::Character => match layout.character(symbol) {
                Some(ch) => character.push(ch),
                None => named = NamedKey::Other,
            },
            NamedKey::Dead => character.extend(dead_character(symbol)),
            NamedKey::Other => named = named_from_physical(physical).filter(|_| symbol == 0).unwrap_or(named),
            _ => {}
        }
        let shortcut = now.shortcut();
        let types = pressed && !(now.control || now.alt || now.meta);
        let field = self.windows.iter().any(|w| w.id == id && w.text_input.is_some());
        let is_modifier = matches!(
            named,
            NamedKey::Shift | NamedKey::Control | NamedKey::Alt | NamedKey::AltGraph | NamedKey::Meta | NamedKey::CapsLock
        );
        let mut text = String::new();
        let mut composed = None;
        if types && field && !is_modifier {
            match layout.compose(symbol) {
                Composed::No => {}
                Composed::Pending => {
                    let text = layout.pending.clone();
                    let end = text.len();
                    composed = Some(Ime::Preedit {
                        text,
                        cursor: Some(end..end),
                    });
                }
                Composed::Text(text) => composed = Some(Ime::Commit { text, replace: None }),
                Composed::Cancelled => {
                    composed = Some(Ime::Preedit {
                        text: String::new(),
                        cursor: None,
                    });
                }
            }
        }
        if composed.is_some() {
            named = NamedKey::Process;
            character.clear();
        } else if types {
            match named {
                NamedKey::Space => text.push(' '),
                NamedKey::Character => text.clone_from(&character),
                _ => {}
            }
        }
        if shortcut && named == NamedKey::Character {
            character = shortcut_character(&character, physical);
        }
        self.set_modifiers(now);
        let key = Key {
            pressed,
            named,
            character,
            text,
            physical,
            repeat,
            shortcut,
            modifiers: now,
            time,
        };
        self.common.event(id, Event::Key(key));
        if let Some(ime) = composed {
            self.common.event(id, Event::Ime(ime));
        }
    }

    /// The server takes the pointer to move or resize a window: for the program the press is over.
    pub(super) fn cancel_pointer(&mut self, id: WindowId) {
        let Some(seat) = &mut self.seat else { return };
        if std::mem::take(&mut seat.buttons).any() {
            let pointer = Pointer {
                phase: PointerPhase::Cancel,
                position: seat.position,
                modifiers: seat.modifiers,
                time: now(),
                ..Pointer::default()
            };
            self.common.event(id, Event::Pointer(pointer));
        }
        let surface = self.windows.iter().find(|w| w.id == id).map(|w| w.surface);
        let (gone, kept) = std::mem::take(&mut seat.touches)
            .into_iter()
            .partition::<Vec<_>, _>(|t| Some(t.surface) == surface);
        seat.touches = kept;
        for t in gone {
            self.touched(t.surface, t.id, PointerPhase::Cancel, t.position, now());
        }
    }
}

/// The part of a distance for a `wl_pointer.axis`.
fn axis(point: &mut Point, axis: u32) -> &mut f32 {
    if axis == 0 { &mut point.y } else { &mut point.x }
}

pub(super) fn no_preedit() -> Event {
    Event::Ime(Ime::Preedit {
        text: String::new(),
        cursor: None,
    })
}
