//! The view that fills a window: what the mouse, the keyboard and the text system tell it.

use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{ClassType, DeclaredClass, declare_class, msg_send, msg_send_id, mutability};
use objc2_app_kit::{
    NSDragOperation, NSDraggingDestination, NSDraggingInfo, NSEvent, NSEventPhase, NSEventSubtype,
    NSPasteboard, NSPasteboardTypeFileURL, NSPasteboardTypeString, NSPointingDeviceType,
    NSResponder, NSTextInputClient, NSTrackingArea, NSTrackingAreaOptions, NSView,
    NSWindowDelegate,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSCopying,
    NSNotification, NSObject, NSPoint, NSRange, NSRect, NSSize, NSString, NSURL,
};

use super::super::keys::only_text;
use super::super::{NOWHERE, some_range};
use super::keys;
use super::window::Window;
use crate::event::{
    Button, Buttons, Drop, Event, Ime, Key, Pointer, PointerKind, PointerPhase, Wheel, WheelPhase,
    WheelUnit,
};
use crate::field::Field;
use crate::geometry::Point;
use crate::key::{Modifiers, NamedKey, Physical};

/// What the text system did with a key.
#[derive(Default)]
struct Typing {
    events: Vec<Ime>,
    /// It wants the key treated as a command.
    command: bool,
}

#[derive(Default)]
pub(super) struct ViewState {
    /// Set once, right after both were made.
    pub(super) window: OnceCell<Weak<Window>>,
    /// The field with the focus.
    pub(super) field: RefCell<Option<Field>>,
    /// While the text system handles a key.
    typing: RefCell<Option<Typing>>,
    modifiers: Cell<Modifiers>,
    buttons: Cell<Buttons>,
    /// The pen has its other end down.
    eraser: Cell<bool>,
    /// The left button acts as the right one, because Control was held.
    swapped: Cell<bool>,
    /// The last press, with which the system can move the window.
    pub(super) press: RefCell<Option<Retained<NSEvent>>>,
}

declare_class!(
    pub(super) struct View;

    // SAFETY: views are used on the main thread, and nothing is done when they are freed.
    unsafe impl ClassType for View {
        #[inherits(NSResponder, NSObject)]
        type Super = NSView;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicView";
    }

    impl DeclaredClass for View {
        type Ivars = ViewState;
    }

    unsafe impl NSObjectProtocol for View {}

    // SAFETY: the types are those of the methods that are replaced, or of the ones that send the messages.
    unsafe impl View {
        #[method(isFlipped)]
        fn is_flipped(&self) -> bool {
            true
        }

        #[method(acceptsFirstResponder)]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        // The content is a layer of our own.
        #[method(wantsUpdateLayer)]
        fn wants_update_layer(&self) -> bool {
            true
        }

        #[method(updateLayer)]
        fn update_layer(&self) {}

        #[method(setFrameSize:)]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: the method that is replaced.
            let () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.with(Window::on_resize);
        }

        #[method(viewDidChangeBackingProperties)]
        fn backing_changed(&self) {
            // SAFETY: the method that is replaced.
            let () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.with(Window::on_resize);
        }

        #[method(viewDidChangeEffectiveAppearance)]
        fn appearance_changed(&self) {
            super::update_appearance();
        }

        #[method(cursorUpdate:)]
        fn cursor_update(&self, _event: &NSEvent) {
            self.with(|w| w.show_cursor());
        }

        // Control with Tab or Escape would otherwise move the focus between views, of which there is one.
        #[method(performKeyEquivalent:)]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            // The program hears the keys of its menus itself, so that they do the same as on other systems.
            let window = self.window().map(|w| w.id);
            let used = keys::is_focus_shortcut(event) || super::menu::has_keys(event, window);
            if used {
                self.on_key_down(event);
            }
            // SAFETY: the method that is replaced.
            used || unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }

        #[method(keyDown:)]
        fn key_down(&self, event: &NSEvent) {
            self.on_key_down(event);
        }

        #[method(keyUp:)]
        fn key_up(&self, event: &NSEvent) {
            self.update_modifiers(event);
            self.send(Event::Key(keys::key(event, false)));
        }

        #[method(flagsChanged:)]
        fn flags_changed(&self, event: &NSEvent) {
            self.update_modifiers(event);
            if let Some(key) = keys::modifier_key(event) {
                self.send(Event::Key(key));
            }
        }

        // Command and period.
        #[method(cancelOperation:)]
        fn cancel_operation(&self, _sender: Option<&AnyObject>) {
            let event = super::application(MainThreadMarker::from(self)).currentEvent();
            if let Some(event) = event.filter(|e| super::is_key_down(e)) {
                self.update_modifiers(&event);
                self.send(Event::Key(keys::key(&event, true)));
            }
        }

        // What somebody chooses in the menu Edit does what its keys do.
        #[method(undo:)]
        fn undo(&self, _sender: Option<&AnyObject>) {
            self.press(Physical::KeyZ, 'z', false);
        }

        #[method(redo:)]
        fn redo(&self, _sender: Option<&AnyObject>) {
            self.press(Physical::KeyZ, 'z', true);
        }

        #[method(cut:)]
        fn cut(&self, _sender: Option<&AnyObject>) {
            self.press(Physical::KeyX, 'x', false);
        }

        #[method(copy:)]
        fn copy(&self, _sender: Option<&AnyObject>) {
            self.press(Physical::KeyC, 'c', false);
        }

        #[method(paste:)]
        fn paste(&self, _sender: Option<&AnyObject>) {
            self.press(Physical::KeyV, 'v', false);
        }

        #[method(selectAll:)]
        fn select_all(&self, _sender: Option<&AnyObject>) {
            self.press(Physical::KeyA, 'a', false);
        }

        #[method(mouseMoved:)]
        fn mouse_moved(&self, event: &NSEvent) {
            self.on_mouse(event, PointerPhase::Move, None);
        }

        #[method(mouseDragged:)]
        fn mouse_dragged(&self, event: &NSEvent) {
            if !self.window().is_some_and(|w| w.on_drag()) {
                self.on_mouse(event, PointerPhase::Move, None);
            }
        }

        #[method(rightMouseDragged:)]
        fn right_mouse_dragged(&self, event: &NSEvent) {
            self.on_mouse(event, PointerPhase::Move, None);
        }

        #[method(otherMouseDragged:)]
        fn other_mouse_dragged(&self, event: &NSEvent) {
            self.on_mouse(event, PointerPhase::Move, None);
        }

        #[method(mouseDown:)]
        fn mouse_down(&self, event: &NSEvent) {
            self.ivars().press.replace(Some(event.copy()));
            // The habit from the time of mice with one button, and still what the system's own programs do.
            let swapped = keys::modifiers(event).control;
            self.ivars().swapped.set(swapped);
            self.on_mouse(event, PointerPhase::Down, Some(if swapped { Button::Secondary } else { Button::Primary }));
        }

        #[method(mouseUp:)]
        fn mouse_up(&self, event: &NSEvent) {
            let swapped = self.ivars().swapped.take();
            self.ivars().press.take();
            self.on_mouse(event, PointerPhase::Up, Some(if swapped { Button::Secondary } else { Button::Primary }));
        }

        #[method(rightMouseDown:)]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.on_mouse(event, PointerPhase::Down, Some(Button::Secondary));
        }

        #[method(rightMouseUp:)]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.on_mouse(event, PointerPhase::Up, Some(Button::Secondary));
        }

        #[method(otherMouseDown:)]
        fn other_mouse_down(&self, event: &NSEvent) {
            if let Some(button) = other_button(event) {
                self.on_mouse(event, PointerPhase::Down, Some(button));
            }
        }

        #[method(otherMouseUp:)]
        fn other_mouse_up(&self, event: &NSEvent) {
            if let Some(button) = other_button(event) {
                self.on_mouse(event, PointerPhase::Up, Some(button));
            }
        }

        #[method(mouseEntered:)]
        fn mouse_entered(&self, event: &NSEvent) {
            self.with(|w| w.inside.set(true));
            self.on_mouse(event, PointerPhase::Move, None);
        }

        #[method(mouseExited:)]
        fn mouse_exited(&self, event: &NSEvent) {
            self.with(|w| w.inside.set(false));
            // While a button is held its movement goes on, and it leaves with the release.
            if !self.ivars().buttons.get().any() {
                self.on_mouse(event, PointerPhase::Leave, None);
            }
        }

        #[method(tabletProximity:)]
        fn tablet_proximity(&self, event: &NSEvent) {
            // SAFETY: this kind of event has both.
            let eraser =
                unsafe { event.isEnteringProximity() && event.pointingDeviceType() == NSPointingDeviceType::Eraser };
            self.ivars().eraser.set(eraser);
        }

        #[method(scrollWheel:)]
        fn scroll_wheel(&self, event: &NSEvent) {
            self.on_wheel(event);
        }

        #[method(magnifyWithEvent:)]
        fn magnify(&self, event: &NSEvent) {
            self.on_magnify(event);
        }
    }

    // SAFETY: the types are those of the protocol.
    unsafe impl NSTextInputClient for View {
        #[method(hasMarkedText)]
        fn has_marked_text(&self) -> bool {
            self.is_composing()
        }

        #[method(markedRange)]
        fn marked_range(&self) -> NSRange {
            ns_range(self.ivars().field.borrow().as_ref().and_then(Field::marked))
        }

        #[method(selectedRange)]
        fn selected_range(&self) -> NSRange {
            ns_range(self.ivars().field.borrow().as_ref().map(Field::selected))
        }

        #[method(setMarkedText:selectedRange:replacementRange:)]
        fn set_marked_text(&self, text: &AnyObject, selected: NSRange, replacement: NSRange) {
            let (text, cursor) = (plain(text), some_range(selected).unwrap_or(0..0));
            self.edit(|f| f.mark(&text, cursor, some_range(replacement)));
        }

        #[method(unmarkText)]
        fn unmark_text(&self) {
            self.edit(Field::unmark);
        }

        #[method_id(validAttributesForMarkedText)]
        fn valid_attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::new()
        }

        #[method_id(attributedSubstringForProposedRange:actualRange:)]
        fn substring(&self, range: NSRange, actual: *mut NSRange) -> Option<Retained<NSAttributedString>> {
            self.text_in(range).map(|(text, real)| {
                if !actual.is_null() {
                    // SAFETY: the caller wants the range there.
                    unsafe { actual.write(ns_range(Some(real))) };
                }
                NSAttributedString::from_nsstring(&NSString::from_str(&text))
            })
        }

        #[method(characterIndexForPoint:)]
        fn character_at(&self, _point: NSPoint) -> usize {
            // The program knows, but isn't asked: only the dictionary panel would use it.
            NOWHERE
        }

        #[method(firstRectForCharacterRange:actualRange:)]
        fn first_rect(&self, range: NSRange, actual: *mut NSRange) -> NSRect {
            if !actual.is_null() {
                // SAFETY: the caller wants the range there.
                unsafe { actual.write(range) };
            }
            let caret = self.ivars().field.borrow().as_ref().map(|f| f.input().caret).unwrap_or_default();
            let rect = NSRect::new(
                NSPoint::new(caret.x.into(), caret.y.into()),
                NSSize::new(caret.width.into(), caret.height.into()),
            );
            let rect = self.convertRect_toView(rect, None);
            (**self).window().map_or(rect, |w| w.convertRectToScreen(rect))
        }

        #[method(insertText:replacementRange:)]
        fn insert_text(&self, text: &AnyObject, replacement: NSRange) {
            let text = only_text(&plain(text));
            self.edit(|f| f.insert(&text, some_range(replacement)));
        }

        #[method(doCommandBySelector:)]
        fn do_command(&self, _command: Sel) {
            // The program has its own meaning for keys.
            if let Some(typing) = self.ivars().typing.borrow_mut().as_mut() {
                typing.command = true;
            }
        }
    }

    // SAFETY: the types are those of the protocol.
    unsafe impl NSDraggingDestination for View {
        #[method(draggingEntered:)]
        fn dragging_entered(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.dragged_over(info)
        }

        #[method(draggingUpdated:)]
        fn dragging_updated(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.dragged_over(info)
        }

        #[method(draggingExited:)]
        fn dragging_exited(&self, _info: Option<&ProtocolObject<dyn NSDraggingInfo>>) {
            self.send(Event::Drop(Drop::Left));
        }

        #[method(performDragOperation:)]
        fn dropped(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            // SAFETY: valid while this is called.
            let (position, board) = unsafe { (self.position(info.draggingLocation()), info.draggingPasteboard()) };
            let files = files(&board);
            let text = if files.is_empty() { text(&board) } else { None };
            let useful = !files.is_empty() || text.is_some();
            self.send(Event::Drop(if useful {
                Drop::Dropped { position, files, text }
            } else {
                Drop::Left
            }));
            useful
        }
    }

    // SAFETY: the types are those of the protocol.
    unsafe impl NSWindowDelegate for View {
        #[method(windowShouldClose:)]
        fn should_close(&self, _sender: &AnyObject) -> bool {
            self.send(Event::CloseRequested);
            false
        }

        #[method(windowDidMove:)]
        fn did_move(&self, _: &NSNotification) {
            self.with(Window::on_move);
        }

        #[method(windowDidChangeScreen:)]
        fn did_change_screen(&self, _: &NSNotification) {
            self.with(Window::on_screen);
        }

        #[method(windowDidBecomeKey:)]
        fn did_become_key(&self, _: &NSNotification) {
            self.with(|w| w.on_focus(true));
        }

        #[method(windowDidResignKey:)]
        fn did_resign_key(&self, _: &NSNotification) {
            self.set_modifiers(Modifiers::default());
            self.with(|w| w.on_focus(false));
        }

        #[method(windowDidMiniaturize:)]
        fn did_miniaturize(&self, _: &NSNotification) {
            self.with(Window::on_state);
        }

        #[method(windowDidDeminiaturize:)]
        fn did_deminiaturize(&self, _: &NSNotification) {
            self.with(Window::on_state);
        }

        #[method(windowDidChangeOcclusionState:)]
        fn did_change_occlusion(&self, _: &NSNotification) {
            self.with(Window::on_occlusion);
        }

        #[method(windowDidEnterFullScreen:)]
        fn did_enter_full_screen(&self, _: &NSNotification) {
            self.with(Window::on_state);
        }

        #[method(windowDidExitFullScreen:)]
        fn did_exit_full_screen(&self, _: &NSNotification) {
            self.with(Window::on_state);
        }
    }
);

impl View {
    pub(super) fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = mtm.alloc().set_ivars(ViewState::default());
        // SAFETY: the initializer of the class that is extended.
        let this: Retained<Self> = unsafe { msg_send_id![super(this), initWithFrame: frame] };
        let options = NSTrackingAreaOptions::NSTrackingMouseEnteredAndExited
            | NSTrackingAreaOptions::NSTrackingMouseMoved
            | NSTrackingAreaOptions::NSTrackingCursorUpdate
            | NSTrackingAreaOptions::NSTrackingActiveAlways
            | NSTrackingAreaOptions::NSTrackingInVisibleRect;
        // SAFETY: the owner has the methods for these options, and the view doesn't hold on to itself through it.
        unsafe {
            let area = NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                options,
                Some(&this),
                None,
            );
            this.addTrackingArea(&area);
            let types = [
                NSPasteboardTypeFileURL.copy(),
                NSPasteboardTypeString.copy(),
            ];
            this.registerForDraggedTypes(&NSArray::from_vec(types.into()));
        }
        this
    }

    fn is_composing(&self) -> bool {
        self.ivars()
            .field
            .borrow()
            .as_ref()
            .is_some_and(Field::is_composing)
    }

    /// The text in a range, and the range that it really is.
    fn text_in(&self, range: NSRange) -> Option<(String, std::ops::Range<usize>)> {
        let (text, real) = self
            .ivars()
            .field
            .borrow()
            .as_ref()?
            .text(some_range(range)?);
        (!text.is_empty()).then_some((text, real))
    }

    fn window(&self) -> Option<Rc<Window>> {
        self.ivars().window.get()?.upgrade()
    }

    fn with(&self, f: impl FnOnce(&Window)) {
        if let Some(window) = self.window() {
            f(&window);
        }
    }

    fn send(&self, event: Event) {
        self.with(|w| w.event(event));
    }

    /// Lets the program hear a letter with Command, as if somebody had typed it.
    fn press(&self, physical: Physical, letter: char, shift: bool) {
        let before = self.ivars().modifiers.get();
        let held = Modifiers {
            shift,
            meta: true,
            ..Modifiers::default()
        };
        self.set_modifiers(held);
        for pressed in [true, false] {
            self.send(Event::Key(keys::letter(physical, letter, held, pressed)));
        }
        self.set_modifiers(before);
    }

    fn set_modifiers(&self, new: Modifiers) {
        if self.ivars().modifiers.replace(new) != new {
            self.send(Event::Modifiers(new));
        }
    }

    fn update_modifiers(&self, event: &NSEvent) {
        self.set_modifiers(keys::modifiers(event));
    }

    /// The program has a field, or another state of it, or none.
    pub(super) fn set_field(&self, input: Option<crate::options::TextInput>) {
        let context = self.inputContext();
        let ended = {
            let mut field = self.ivars().field.borrow_mut();
            match (field.as_mut(), input) {
                (Some(field), Some(input)) => {
                    field.update(input);
                    false
                }
                (_, input) => {
                    let composing = field.as_ref().is_some_and(Field::is_composing);
                    *field = input.map(Field::new);
                    composing
                }
            }
        };
        // Both may call back.
        if let Some(context) = context {
            if ended {
                context.discardMarkedText();
            }
            context.invalidateCharacterCoordinates();
        }
    }

    /// Changes the field, and tells the program: now, or together with the key that did it.
    fn edit(&self, change: impl FnOnce(&mut Field) -> Vec<Ime>) {
        let events = self
            .ivars()
            .field
            .borrow_mut()
            .as_mut()
            .map(change)
            .unwrap_or_default();
        if let Some(typing) = self.ivars().typing.borrow_mut().as_mut() {
            typing.events.extend(events);
            return;
        }
        for event in events {
            self.send(Event::Ime(event));
        }
    }

    fn on_key_down(&self, event: &NSEvent) {
        self.update_modifiers(event);
        let mut key = keys::key(event, true);
        let has_field = self.ivars().field.borrow().is_some();
        let context = self.inputContext().filter(|_| has_field && !key.shortcut);
        let Some(context) = context else {
            self.send(Event::Key(key));
            return;
        };
        let composing = self.is_composing();
        self.ivars().typing.replace(Some(Typing::default()));
        // SAFETY: a valid event. It calls the methods of `NSTextInputClient`.
        let handled = unsafe { context.handleEvent(event) };
        let typing = self.ivars().typing.take().unwrap_or_default();
        if !composing
            && let [
                Ime::Commit {
                    text,
                    replace: None,
                },
            ] = typing.events.as_slice()
        {
            // A key that types what is on it, or an accent and a letter.
            key.text.clone_from(text);
            if matches!(key.named, NamedKey::Dead | NamedKey::Other) {
                key.named = NamedKey::Character;
            }
            if key.character.is_empty() {
                key.character.clone_from(text);
            }
            self.send(Event::Key(key));
            return;
        }
        let used = composing || !typing.events.is_empty();
        if used {
            self.send(Event::Key(Key {
                named: NamedKey::Process,
                character: String::new(),
                base: String::new(),
                text: String::new(),
                ..key.clone()
            }));
            for event in typing.events {
                self.send(Event::Ime(event));
            }
        }
        // Some end the composition and want the key treated as if there hadn't been one.
        if typing.command && !self.is_composing() || !used {
            if handled {
                key.text.clear();
            }
            self.send(Event::Key(key));
        }
    }

    /// Logical coordinates in the content.
    fn position(&self, in_window: NSPoint) -> Point {
        let p = self.convertPoint_fromView(in_window, None);
        Point::new(p.x as f32, p.y as f32)
    }

    fn on_mouse(&self, event: &NSEvent, phase: PointerPhase, button: Option<Button>) {
        self.update_modifiers(event);
        let state = self.ivars();
        let mut buttons = state.buttons.get();
        if let Some(button) = button {
            buttons.set(button, phase == PointerPhase::Down);
            state.buttons.set(buttons);
        }
        // SAFETY: plain queries. Tablets are only asked about events that say that they come from one.
        let (position, time, pen) = unsafe {
            let crossing = matches!(phase, PointerPhase::Leave) || !super::is_mouse(event);
            let pen = !crossing && event.subtype() == NSEventSubtype::TabletPoint;
            (
                self.position(event.locationInWindow()),
                event.timestamp() * 1000.0,
                pen,
            )
        };
        let mut pointer = Pointer {
            phase,
            position,
            button,
            buttons,
            pressure: if buttons.any() { 0.5 } else { 0.0 },
            modifiers: state.modifiers.get(),
            time,
            ..Pointer::default()
        };
        if pen {
            // SAFETY: as above.
            let (pressure, tilt) = unsafe { (event.pressure(), event.tilt()) };
            pointer.kind = PointerKind::Pen;
            pointer.pressure = if buttons.any() { pressure } else { 0.0 };
            // Up is positive there.
            pointer.tilt = (tilt.x as f32 * 90.0, tilt.y as f32 * -90.0);
            pointer.eraser = state.eraser.get();
        }
        self.send(Event::Pointer(pointer));
        let inside = self.window().is_some_and(|w| w.inside.get());
        if phase == PointerPhase::Up && !buttons.any() && !inside {
            self.send(Event::Pointer(Pointer {
                phase: PointerPhase::Leave,
                button: None,
                ..pointer
            }));
        }
    }

    /// Two fingers that move apart or together on a trackpad, as browsers and Windows tell of them: a wheel with Control.
    fn on_magnify(&self, event: &NSEvent) {
        self.update_modifiers(event);
        // SAFETY: this kind of event has all of these.
        let (more, phase, place, time) = unsafe {
            (
                event.magnification(),
                event.phase(),
                event.locationInWindow(),
                event.timestamp() * 1000.0,
            )
        };
        let is = |flag: NSEventPhase| phase.0 & flag.0 != 0;
        let phase = if is(NSEventPhase::Began) {
            WheelPhase::Started
        } else if is(NSEventPhase::Ended) || is(NSEventPhase::Cancelled) {
            WheelPhase::Ended
        } else {
            WheelPhase::Moved
        };
        self.send(Event::Wheel(Wheel {
            delta: Point::new(0.0, (-100.0 * more.max(-0.9).ln_1p()) as f32),
            unit: WheelUnit::Pixels,
            phase,
            position: self.position(place),
            modifiers: Modifiers {
                control: true,
                ..self.ivars().modifiers.get()
            },
            time,
        }));
    }

    fn on_wheel(&self, event: &NSEvent) {
        self.update_modifiers(event);
        // SAFETY: this kind of event has all of these.
        let (x, y, precise, phase, momentum, place, time) = unsafe {
            (
                event.scrollingDeltaX(),
                event.scrollingDeltaY(),
                event.hasPreciseScrollingDeltas(),
                event.phase(),
                event.momentumPhase(),
                event.locationInWindow(),
                event.timestamp() * 1000.0,
            )
        };
        let has = |phase: NSEventPhase, flag: NSEventPhase| phase.0 & flag.0 != 0;
        let over = |p| has(p, NSEventPhase::Ended) || has(p, NSEventPhase::Cancelled);
        let phase = if momentum != NSEventPhase::None {
            if over(momentum) {
                WheelPhase::MomentumEnded
            } else {
                WheelPhase::Momentum
            }
        } else if phase == NSEventPhase::None {
            WheelPhase::Single
        } else if has(phase, NSEventPhase::Began) {
            WheelPhase::Started
        } else if over(phase) {
            WheelPhase::Ended
        } else if has(phase, NSEventPhase::MayBegin) {
            // Fingers rest on it.
            return;
        } else {
            WheelPhase::Moved
        };
        self.send(Event::Wheel(Wheel {
            // Positive there moves the content down.
            delta: Point::new(-x as f32, -y as f32),
            unit: if precise {
                WheelUnit::Pixels
            } else {
                WheelUnit::Lines
            },
            phase,
            position: self.position(place),
            modifiers: self.ivars().modifiers.get(),
            time,
        }));
    }

    fn dragged_over(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
        // SAFETY: plain queries.
        let (place, allowed) =
            unsafe { (info.draggingLocation(), info.draggingSourceOperationMask()) };
        self.send(Event::Drop(Drop::Over(self.position(place))));
        let copy = allowed & NSDragOperation::Copy;
        if copy.is_empty() {
            allowed & NSDragOperation::Generic
        } else {
            copy
        }
    }

    /// Forgets the buttons that were held when something else took the mouse.
    pub(super) fn cancel_buttons(&self) {
        self.ivars().swapped.set(false);
        if self.ivars().buttons.replace(Buttons::default()).any() {
            self.send(Event::Pointer(Pointer {
                phase: PointerPhase::Cancel,
                modifiers: self.ivars().modifiers.get(),
                time: super::super::now(),
                ..Pointer::default()
            }));
        }
    }
}

fn other_button(event: &NSEvent) -> Option<Button> {
    // SAFETY: only for mouse events, which have it.
    match unsafe { event.buttonNumber() } {
        2 => Some(Button::Middle),
        3 => Some(Button::Back),
        4 => Some(Button::Forward),
        _ => None,
    }
}

/// Text on a pasteboard.
pub(super) fn text(board: &NSPasteboard) -> Option<String> {
    // SAFETY: a constant of the system.
    unsafe { board.stringForType(NSPasteboardTypeString) }.map(|t| t.to_string())
}

/// The files on a pasteboard.
pub(super) fn files(board: &NSPasteboard) -> Vec<PathBuf> {
    // SAFETY: the types fit the methods. The list has one item for each file, and each has the address as a string.
    unsafe {
        let items: Option<Retained<NSArray<NSObject>>> = msg_send_id![board, pasteboardItems];
        let path = |item: &NSObject| {
            let address: Option<Retained<NSString>> =
                msg_send_id![item, stringForType: NSPasteboardTypeFileURL];
            // Finder names files by numbers, which this looks up.
            let url = NSURL::URLWithString(&*address?)?;
            let url: Option<Retained<NSURL>> = msg_send_id![&url, filePathURL];
            let url = url?;
            url.path().map(|p| PathBuf::from(p.to_string()))
        };
        items
            .iter()
            .flat_map(|i| i.iter())
            .filter_map(path)
            .collect()
    }
}

/// The text of what a text system passes, which may have attributes.
fn plain(text: &AnyObject) -> String {
    let object: *const AnyObject = text;
    // SAFETY: its documentation says that it is one of these two.
    unsafe {
        let object = &*object.cast::<objc2_foundation::NSObject>();
        if object.is_kind_of::<NSAttributedString>() {
            (*std::ptr::from_ref(object).cast::<NSAttributedString>())
                .string()
                .to_string()
        } else {
            (*std::ptr::from_ref(object).cast::<NSString>()).to_string()
        }
    }
}

fn ns_range(range: Option<std::ops::Range<usize>>) -> NSRange {
    range.map_or(NSRange::new(NOWHERE, 0), |r| NSRange::new(r.start, r.len()))
}
