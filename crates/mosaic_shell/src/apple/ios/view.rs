//! The view that fills the screen: fingers, pencils, mice and keys.

use std::cell::OnceCell;
use std::rc::{Rc, Weak};

use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, DeclaredClass, declare_class, msg_send, msg_send_id, mutability, sel};
use objc2_foundation::{CGPoint, CGRect, MainThreadMarker, NSArray, NSObject, NSSet};
use objc2_quartz_core::CADisplayLink;
use objc2_ui_kit::{
    UIDragDropSession, UIDropInteraction, UIDropInteractionDelegate, UIDropOperation,
    UIDropProposal, UIDropSession, UIEvent, UIGestureRecognizerState, UIHoverGestureRecognizer,
    UIKeyModifierFlags, UIPanGestureRecognizer, UIPress, UIPressesEvent, UIResponder,
    UIScrollTypeMask, UITouch, UITouchType, UITraitCollection, UIView, UIViewController,
};

use super::super::{keys, now};
use super::window::Window;
use crate::event::{
    Button, Drop, Event, Key, Pointer, PointerKind, PointerPhase, Wheel, WheelPhase, WheelUnit,
};
use crate::geometry::Point;
use crate::key::{Modifiers, base_without_shift, from_usage};

/// Set once, right after both were made.
pub(super) type Owner = OnceCell<Weak<Window>>;

declare_class!(
    pub(super) struct View;

    // SAFETY: views are used on the main thread, and nothing is done when they are freed.
    unsafe impl ClassType for View {
        #[inherits(UIResponder, NSObject)]
        type Super = UIView;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicView";
    }

    impl DeclaredClass for View {
        type Ivars = Owner;
    }

    unsafe impl NSObjectProtocol for View {}

    // SAFETY: the types are those of the methods that are replaced, or of the ones that send the messages.
    unsafe impl View {
        #[method(layoutSubviews)]
        fn layout_subviews(&self) {
            // SAFETY: the method that is replaced.
            let () = unsafe { msg_send![super(self), layoutSubviews] };
            self.with(Window::on_resize);
        }

        #[method(safeAreaInsetsDidChange)]
        fn safe_area_changed(&self) {
            // SAFETY: the method that is replaced.
            let () = unsafe { msg_send![super(self), safeAreaInsetsDidChange] };
            self.with(Window::on_resize);
        }

        #[method(traitCollectionDidChange:)]
        fn traits_changed(&self, old: Option<&UITraitCollection>) {
            // SAFETY: the method that is replaced.
            let () = unsafe { msg_send![super(self), traitCollectionDidChange: old] };
            super::update_appearance();
            // It may be on another screen now.
            self.with(Window::on_resize);
        }

        // So that it gets the keys while no text field has the focus.
        #[method(canBecomeFirstResponder)]
        fn can_become_first_responder(&self) -> bool {
            true
        }

        #[method(mosaicFrame:)]
        fn frame_due(&self, link: &CADisplayLink) {
            // SAFETY: a plain query.
            let time = unsafe { link.targetTimestamp() } * 1000.0;
            self.with(|w| w.on_frame(time));
        }

        #[method(touchesBegan:withEvent:)]
        fn touches_began(&self, touches: &NSSet<UITouch>, event: Option<&UIEvent>) {
            self.on_touches(touches, event, PointerPhase::Down);
        }

        #[method(touchesMoved:withEvent:)]
        fn touches_moved(&self, touches: &NSSet<UITouch>, event: Option<&UIEvent>) {
            self.on_touches(touches, event, PointerPhase::Move);
        }

        #[method(touchesEnded:withEvent:)]
        fn touches_ended(&self, touches: &NSSet<UITouch>, event: Option<&UIEvent>) {
            self.on_touches(touches, event, PointerPhase::Up);
        }

        #[method(touchesCancelled:withEvent:)]
        fn touches_cancelled(&self, touches: &NSSet<UITouch>, event: Option<&UIEvent>) {
            self.on_touches(touches, event, PointerPhase::Cancel);
        }

        #[method(mosaicHover:)]
        fn hovered(&self, recognizer: &UIHoverGestureRecognizer) {
            let over = matches!(
                recognizer.state(),
                UIGestureRecognizerState::Began | UIGestureRecognizerState::Changed
            );
            // SAFETY: the view is alive.
            let position = point(unsafe { recognizer.locationInView(Some(self)) });
            self.send(Event::Pointer(Pointer {
                phase: if over { PointerPhase::Move } else { PointerPhase::Leave },
                position,
                modifiers: self.window().map(|w| w.modifiers.get()).unwrap_or_default(),
                time: now(),
                ..Pointer::default()
            }));
        }

        #[method(mosaicScroll:)]
        fn scrolled(&self, recognizer: &UIPanGestureRecognizer) {
            let phase = match recognizer.state() {
                UIGestureRecognizerState::Began => WheelPhase::Started,
                UIGestureRecognizerState::Changed => WheelPhase::Moved,
                _ => WheelPhase::Ended,
            };
            let moved = recognizer.translationInView(Some(self));
            recognizer.setTranslation_inView(CGPoint::new(0.0, 0.0), Some(self));
            // SAFETY: the view is alive.
            let position = point(unsafe { recognizer.locationInView(Some(self)) });
            self.send(Event::Wheel(Wheel {
                // It says how the content moves.
                delta: Point::new(-moved.x as f32, -moved.y as f32),
                unit: WheelUnit::Pixels,
                phase,
                position,
                modifiers: self.window().map(|w| w.modifiers.get()).unwrap_or_default(),
                time: now(),
            }));
        }

        #[method(pressesBegan:withEvent:)]
        fn presses_began(&self, presses: &NSSet<UIPress>, event: Option<&UIPressesEvent>) {
            if !self.window().is_some_and(|w| w.on_presses(presses, true, false)) {
                // SAFETY: the method that is replaced.
                unsafe { msg_send![super(self), pressesBegan: presses, withEvent: event] }
            }
        }

        #[method(pressesEnded:withEvent:)]
        fn presses_ended(&self, presses: &NSSet<UIPress>, event: Option<&UIPressesEvent>) {
            if !self.window().is_some_and(|w| w.on_presses(presses, false, false)) {
                // SAFETY: the method that is replaced.
                unsafe { msg_send![super(self), pressesEnded: presses, withEvent: event] }
            }
        }

        #[method(pressesCancelled:withEvent:)]
        fn presses_cancelled(&self, presses: &NSSet<UIPress>, event: Option<&UIPressesEvent>) {
            if !self.window().is_some_and(|w| w.on_presses(presses, false, false)) {
                // SAFETY: the method that is replaced.
                unsafe { msg_send![super(self), pressesCancelled: presses, withEvent: event] }
            }
        }
    }

    // SAFETY: the types are those of the protocol.
    unsafe impl UIDropInteractionDelegate for View {
        #[method_id(dropInteraction:sessionDidUpdate:)]
        fn dragged_over(
            &self,
            _: &UIDropInteraction,
            session: &ProtocolObject<dyn UIDropSession>,
        ) -> Retained<UIDropProposal> {
            // SAFETY: the view is alive.
            let position = point(unsafe { session.locationInView(self) });
            self.send(Event::Drop(Drop::Over(position)));
            let mtm = MainThreadMarker::from(self);
            // SAFETY: the initializer of the class.
            unsafe { UIDropProposal::initWithDropOperation(mtm.alloc(), UIDropOperation::Copy) }
        }

        #[method(dropInteraction:sessionDidExit:)]
        fn drag_left(&self, _: &UIDropInteraction, _: &ProtocolObject<dyn UIDropSession>) {
            self.send(Event::Drop(Drop::Left));
        }

        #[method(dropInteraction:performDrop:)]
        fn dropped(&self, _: &UIDropInteraction, session: &ProtocolObject<dyn UIDropSession>) {
            // SAFETY: the view is alive.
            let position = point(unsafe { session.locationInView(self) });
            if let (Some(window), Some(state)) = (self.window(), super::state()) {
                super::drop::receive(session, window.id, position, state.wake.clone());
            }
        }
    }
);

fn point(p: CGPoint) -> Point {
    Point::new(p.x as f32, p.y as f32)
}

impl View {
    pub(super) fn new(mtm: MainThreadMarker, frame: CGRect) -> Retained<Self> {
        let this = mtm.alloc().set_ivars(OnceCell::new());
        // SAFETY: the initializer of the class that is extended.
        let this: Retained<Self> = unsafe { msg_send_id![super(this), initWithFrame: frame] };
        this.setMultipleTouchEnabled(true);
        // SAFETY: the target has these methods. It holds the recognizers, and they don't hold it.
        unsafe {
            let hover = UIHoverGestureRecognizer::initWithTarget_action(
                mtm.alloc(),
                Some(&this),
                Some(sel!(mosaicHover:)),
            );
            this.addGestureRecognizer(&hover);
            let scroll = UIPanGestureRecognizer::initWithTarget_action(
                mtm.alloc(),
                Some(&this),
                Some(sel!(mosaicScroll:)),
            );
            // Only wheels and trackpads, no fingers: how those scroll is up to the program.
            scroll.setAllowedScrollTypesMask(UIScrollTypeMask::All);
            scroll.setAllowedTouchTypes(&NSArray::new());
            this.addGestureRecognizer(&scroll);
            let drops =
                UIDropInteraction::initWithDelegate(mtm.alloc(), ProtocolObject::from_ref(&*this));
            this.addInteraction(ProtocolObject::from_ref(&*drops));
        }
        this
    }

    fn window(&self) -> Option<Rc<Window>> {
        self.ivars().get()?.upgrade()
    }

    fn with(&self, f: impl FnOnce(&Window)) {
        if let Some(window) = self.window() {
            f(&window);
        }
    }

    fn send(&self, event: Event) {
        self.with(|w| w.event(event));
    }

    fn on_touches(&self, touches: &NSSet<UITouch>, event: Option<&UIEvent>, phase: PointerPhase) {
        let Some(window) = self.window() else { return };
        if let Some(event) = event {
            // SAFETY: a plain query.
            window.set_modifiers(modifiers(unsafe { event.modifierFlags() }));
        }
        for touch in touches {
            let kind = touch.r#type();
            let mouse = kind == UITouchType::IndirectPointer;
            let pointer = Pointer {
                kind: match kind {
                    UITouchType::Pencil => PointerKind::Pen,
                    UITouchType::IndirectPointer => PointerKind::Mouse,
                    _ => PointerKind::Touch,
                },
                id: if mouse {
                    0
                } else {
                    window.touch_id(touch, phase)
                },
                phase,
                modifiers: window.modifiers.get(),
                ..Pointer::default()
            };
            let button = if mouse {
                // SAFETY: a plain query.
                let mask = event.map_or(0, |e| unsafe { e.buttonMask() }.0);
                window.mouse_button(mask, phase)
            } else {
                Button::Primary
            };
            // Screens that sample more often than they show say what happened between.
            // SAFETY: the touch belongs to the event.
            let between = event
                .filter(|_| phase == PointerPhase::Move)
                .and_then(|e| unsafe { e.coalescedTouchesForTouch(touch) });
            match between.filter(|b| b.count() > 0) {
                Some(between) => between
                    .iter()
                    .for_each(|t| self.send_touch(t, pointer, button)),
                None => self.send_touch(touch, pointer, button),
            }
        }
    }

    fn send_touch(&self, touch: &UITouch, mut pointer: Pointer, button: Button) {
        let pen = pointer.kind == PointerKind::Pen;
        pointer.position = point(if pen {
            // SAFETY: the view is alive.
            unsafe { touch.preciseLocationInView(Some(self)) }
        } else {
            touch.locationInView(Some(self))
        });
        pointer.time = touch.timestamp() * 1000.0;
        let held = matches!(pointer.phase, PointerPhase::Down | PointerPhase::Move);
        if held {
            pointer.buttons.set(button, true);
            let (force, most) = (touch.force(), touch.maximumPossibleForce());
            pointer.pressure = if most > 0.0 && (pen || force > 0.0) {
                (force / most) as f32
            } else {
                0.5
            };
        }
        if matches!(pointer.phase, PointerPhase::Down | PointerPhase::Up) {
            pointer.button = Some(button);
        }
        if pen {
            pointer.tilt = tilt(touch.altitudeAngle(), touch.azimuthAngleInView(Some(self)));
        }
        self.send(Event::Pointer(pointer));
    }
}

/// The tilt to the right and towards the user, from the angle to the screen and the direction the pen leans to.
fn tilt(altitude: f64, azimuth: f64) -> (f32, f32) {
    let length = altitude.tan().max(1e-6).recip();
    let angle = |part: f64| (part * length).atan().to_degrees() as f32;
    (angle(azimuth.cos()), angle(azimuth.sin()))
}

pub(super) fn modifiers(flags: UIKeyModifierFlags) -> Modifiers {
    let has = |flag| flags.contains(flag);
    Modifiers {
        shift: has(UIKeyModifierFlags::UIKeyModifierShift),
        control: has(UIKeyModifierFlags::UIKeyModifierControl),
        alt: has(UIKeyModifierFlags::UIKeyModifierAlternate),
        meta: has(UIKeyModifierFlags::UIKeyModifierCommand),
    }
}

/// The key of a press. None for the buttons of remote controls.
pub(super) fn key(mtm: MainThreadMarker, press: &UIPress, pressed: bool) -> Option<Key> {
    // SAFETY: plain queries.
    unsafe {
        let key = press.key(mtm)?;
        let physical = from_usage(key.keyCode().0);
        let plain = keys::plain(
            physical,
            modifiers(key.modifierFlags()),
            pressed,
            press.timestamp() * 1000.0,
        );
        let shift = key.charactersIgnoringModifiers().to_string();
        let typed = keys::Typed {
            all: key.characters().to_string(),
            base: base_without_shift(&keys::only_text(&shift), plain.modifiers.shift, physical),
            // It doesn't say what Option chooses while Command is held.
            option: shift.clone(),
            shift,
        };
        Some(keys::with_text(plain, typed))
    }
}

#[derive(Default)]
pub(super) struct ControllerState {
    pub(super) fullscreen: std::cell::Cell<bool>,
}

declare_class!(
    /// Holds the view, and decides about the bars of the system.
    pub(super) struct Controller;

    // SAFETY: used on the main thread, and nothing is done when it is freed.
    unsafe impl ClassType for Controller {
        #[inherits(UIResponder, NSObject)]
        type Super = UIViewController;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicViewController";
    }

    impl DeclaredClass for Controller {
        type Ivars = ControllerState;
    }

    // SAFETY: the types are those of the methods that are replaced.
    unsafe impl Controller {
        #[method(prefersStatusBarHidden)]
        fn prefers_status_bar_hidden(&self) -> bool {
            self.ivars().fullscreen.get()
        }

        #[method(prefersHomeIndicatorAutoHidden)]
        fn prefers_home_indicator_hidden(&self) -> bool {
            self.ivars().fullscreen.get()
        }
    }
);

impl Controller {
    pub(super) fn new(mtm: MainThreadMarker, view: &View) -> Retained<Self> {
        let this = mtm.alloc().set_ivars(ControllerState::default());
        // SAFETY: the initializer of the class that is extended.
        let this: Retained<Self> = unsafe { msg_send_id![super(this), init] };
        this.setView(Some(view));
        this
    }

    pub(super) fn set_fullscreen(&self, on: bool) {
        self.ivars().fullscreen.set(on);
        self.setNeedsStatusBarAppearanceUpdate();
        self.setNeedsUpdateOfHomeIndicatorAutoHidden();
    }
}
