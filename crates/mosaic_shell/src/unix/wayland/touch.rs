//! Fingers and pens on Wayland.

use super::Wayland;
use super::ffi::{Incoming, Proxy};
use super::frame::Part;
use super::protocol::*;
use crate::event::{Button, Buttons, Event, Pointer, PointerKind, PointerPhase};
use crate::geometry::Point;
use crate::platform::{event_time, now};

/// A finger.
pub(super) struct Touch {
    pub(super) id: u32,
    pub(super) surface: Proxy,
    pub(super) position: Point,
}

/// A pen.
pub(super) struct Tool {
    pub(super) proxy: Proxy,
    pub(super) eraser: bool,
    pub(super) surface: Option<Proxy>,
    pub(super) pointer: Pointer,
    /// What happened since the last frame, in order.
    pub(super) changes: Vec<(PointerPhase, Option<Button>)>,
}

impl Wayland {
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
                    self.frame_hover(i, part);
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
                    self.frame_hover(i, None);
                } else {
                    self.touched(
                        touch.surface,
                        touch.id,
                        PointerPhase::Up,
                        touch.position,
                        time,
                    );
                }
            }
            wl_touch::ON_MOTION => {
                let Some(touch) = seat.touches.iter_mut().find(|t| t.id == e.uint(1)) else {
                    return;
                };
                touch.position = Point::new(e.fixed(2), e.fixed(3));
                let (surface, id, position) = (touch.surface, touch.id, touch.position);
                if let Some((i, part)) = self.frame_part(surface, position) {
                    self.frame_hover(i, part);
                    self.frame_dragged(i, position);
                } else {
                    self.touched(
                        surface,
                        id,
                        PointerPhase::Move,
                        position,
                        event_time(e.uint(0)),
                    );
                }
            }
            wl_touch::ON_CANCEL => self.touches_lost(),
            _ => {}
        }
    }

    /// The fingers are for somebody else, or the touch screen is gone.
    pub(super) fn touches_lost(&mut self) {
        let Some(seat) = &mut self.seat else { return };
        for t in std::mem::take(&mut seat.touches) {
            if let Some((i, _)) = self.frame_part(t.surface, t.position)
                && let Some(frame) = &mut self.windows[i].frame
            {
                frame.let_go();
            } else {
                self.touched(t.surface, t.id, PointerPhase::Cancel, t.position, now());
            }
        }
    }

    fn frame_hover(&mut self, i: usize, part: Option<Part>) {
        if let Some(frame) = &mut self.windows[i].frame {
            frame.set_hover(part);
        }
    }

    pub(super) fn touched(
        &mut self,
        surface: Proxy,
        id: u32,
        phase: PointerPhase,
        position: Point,
        time: f64,
    ) {
        let (Some(seat), Some(w)) = (
            &self.seat,
            self.windows.iter().find(|w| w.surface == surface),
        ) else {
            return;
        };
        let down = matches!(phase, PointerPhase::Down | PointerPhase::Move);
        let pointer = Pointer {
            kind: PointerKind::Touch,
            // They start with 0 there.
            id: id.saturating_add(1),
            phase,
            position,
            button: matches!(phase, PointerPhase::Down | PointerPhase::Up)
                .then_some(Button::Primary),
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
            tool.pointer
                .buttons
                .set(button, phase == PointerPhase::Down);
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
            zwp_tablet_tool_v2::ON_MOTION => {
                tool.pointer.position = Point::new(e.fixed(0), e.fixed(1))
            }
            zwp_tablet_tool_v2::ON_PRESSURE => tool.pointer.pressure = e.uint(0) as f32 / 65535.0,
            zwp_tablet_tool_v2::ON_TILT => tool.pointer.tilt = (e.fixed(0), e.fixed(1)),
            zwp_tablet_tool_v2::ON_BUTTON => {
                let which = match e.uint(1) {
                    0x14b => Button::Secondary,
                    0x14c => Button::Middle,
                    _ => return,
                };
                let down = e.uint(2) == 1;
                button(
                    if down {
                        PointerPhase::Down
                    } else {
                        PointerPhase::Up
                    },
                    which,
                );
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
                    self.pen(
                        surface,
                        Pointer {
                            phase,
                            button,
                            ..pointer
                        },
                    );
                }
            }
            _ => {}
        }
    }

    fn pen(&mut self, surface: Proxy, pointer: Pointer) {
        if let Some(w) = self.windows.iter().find(|w| w.surface == surface) {
            self.common.event(w.id, Event::Pointer(pointer));
        } else if let Some((i, part)) = self.frame_part(surface, pointer.position) {
            let down = pointer.phase == PointerPhase::Down;
            let part = part.filter(|_| pointer.phase != PointerPhase::Leave);
            self.frame_hover(i, part);
            match pointer.button {
                Some(Button::Primary) => {
                    self.frame_button(i, part, down, pointer.position, pointer.time)
                }
                _ => self.frame_dragged(i, pointer.position),
            }
        }
    }
}
