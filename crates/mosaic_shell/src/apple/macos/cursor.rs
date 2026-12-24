//! Pointer shapes.

use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2::{ClassType, msg_send, msg_send_id, sel};
use objc2_app_kit::{NSCursor, NSImage};
use objc2_foundation::{NSPoint, NSSize};

use crate::options::Cursor;

pub(super) fn get(cursor: Cursor) -> Retained<NSCursor> {
    match cursor {
        // There is none for waiting: the system shows its own.
        Cursor::Arrow | Cursor::Wait => NSCursor::arrowCursor(),
        Cursor::Pointer => NSCursor::pointingHandCursor(),
        Cursor::Text => NSCursor::IBeamCursor(),
        Cursor::Grab | Cursor::Move => NSCursor::openHandCursor(),
        Cursor::Grabbing => NSCursor::closedHandCursor(),
        Cursor::Crosshair => NSCursor::crosshairCursor(),
        Cursor::ResizeHorizontal => NSCursor::resizeLeftRightCursor(),
        Cursor::ResizeVertical => NSCursor::resizeUpDownCursor(),
        Cursor::ResizeFalling => corner(TOP | LEFT),
        Cursor::ResizeRising => corner(TOP | RIGHT),
        Cursor::NotAllowed => NSCursor::operationNotAllowedCursor(),
        Cursor::Hidden => {
            // SAFETY: a picture without content.
            unsafe {
                let nothing = NSImage::initWithSize(NSImage::alloc(), NSSize::new(16.0, 16.0));
                NSCursor::initWithImage_hotSpot(NSCursor::alloc(), &nothing, NSPoint::new(0.0, 0.0))
            }
        }
    }
}

const TOP: usize = 1;
const LEFT: usize = 2;
const RIGHT: usize = 8;

/// The one for a corner of a window, which programs may use from macOS 15 on.
fn corner(position: usize) -> Retained<NSCursor> {
    const INWARD_AND_OUTWARD: usize = 3;
    let class: &AnyClass = NSCursor::class();
    // SAFETY: the method has these types where it exists.
    unsafe {
        let known: bool =
            msg_send![class, respondsToSelector: sel!(frameResizeCursorFromPosition:inDirections:)];
        if !known {
            return NSCursor::crosshairCursor();
        }
        msg_send_id![class, frameResizeCursorFromPosition: position, inDirections: INWARD_AND_OUTWARD]
    }
}
