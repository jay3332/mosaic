//! The one window that a program has here.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;

use objc2::rc::Retained;
use objc2::{DeclaredClass, sel};
use objc2_foundation::{CGRect, CGSize, MainThreadMarker, NSSet};
use objc2_quartz_core::CADisplayLink;
use objc2_ui_kit::{UICoordinateSpace, UIPress, UIScreen, UITouch, UIWindow, UIWindowScene};
use raw_window_handle::{UiKitDisplayHandle, UiKitWindowHandle};

#[cfg(feature = "accessibility")]
use super::super::Actions;
use super::super::frames::Frames;
use super::super::run_loop::Wake;
use super::link::Link;
use super::text::TextView;
use super::view::{Controller, View, key};
#[cfg(feature = "accessibility")]
use crate::assist::{Activation, Status};
use crate::event::{Button, Event, Key, PointerPhase, WindowState};
use crate::geometry::{Insets, Metrics, Size};
use crate::key::{Modifiers, NamedKey, Physical};
use crate::options::{Presentation, TextInput, WindowId, WindowOptions};
use crate::reactor::{self, Item};
use crate::shell::RawWindow;

pub(super) struct Window {
    pub(super) id: WindowId,
    mtm: MainThreadMarker,
    /// Another one when the system took the scene away and gives a new one.
    ui: RefCell<Retained<UIWindow>>,
    pub(super) controller: Retained<Controller>,
    pub(super) view: Retained<View>,
    text: Retained<TextView>,
    pub(super) metrics: Cell<Metrics>,
    pub(super) state: Cell<WindowState>,
    /// The program knows the window, so it hears of changes.
    known: Cell<bool>,
    frames: Frames,
    /// The upper edge of the keyboard, from the top of the screen.
    keyboard: Cell<Option<CGRect>>,
    /// Which touch has which number.
    touches: RefCell<Vec<(*const UITouch, u32)>>,
    button: Cell<Option<Button>>,
    pub(super) modifiers: Cell<Modifiers>,
    /// The modifier keys that are down, because the two sides are one for the system.
    held: RefCell<Vec<Physical>>,
    focused: Cell<bool>,
    /// The text system is getting keys that were dealt with here.
    passing: Cell<bool>,
    #[cfg(feature = "accessibility")]
    adapter: RefCell<Option<accesskit_ios::SubclassingAdapter>>,
    /// The item with the focus in the tree for assistive technology.
    #[cfg(feature = "accessibility")]
    item: Cell<Option<accesskit::NodeId>>,
    #[cfg(feature = "accessibility")]
    pub(super) accessible: Rc<Cell<Status>>,
}

/// Makes a window on the screen, or in a scene.
fn new_window(mtm: MainThreadMarker, scene: Option<&UIWindowScene>) -> Retained<UIWindow> {
    // SAFETY: plain initializers.
    unsafe {
        match scene {
            Some(scene) => UIWindow::initWithWindowScene(mtm.alloc(), scene),
            None => {
                #[allow(deprecated)]
                let bounds = UIScreen::mainScreen(mtm).bounds();
                UIWindow::initWithFrame(mtm.alloc(), bounds)
            }
        }
    }
}

impl Window {
    pub(super) fn open(
        mtm: MainThreadMarker,
        id: WindowId,
        options: &WindowOptions,
        scene: Option<&UIWindowScene>,
        wake: Arc<Wake>,
    ) -> Rc<Self> {
        let ui = new_window(mtm, scene);
        let view = View::new(mtm, ui.bounds());
        let text = TextView::new(mtm);
        let controller = Controller::new(mtm, &view);
        // SAFETY: a plain view.
        unsafe { view.addSubview(&text) };
        let this = Rc::new(Self {
            id,
            mtm,
            ui: RefCell::new(ui),
            controller,
            view,
            text,
            metrics: Cell::new(Metrics::default()),
            state: Cell::new(WindowState {
                fullscreen: options.fullscreen,
                ..WindowState::default()
            }),
            known: Cell::new(false),
            frames: Frames::new(id, options.presentation, wake.clone()),
            keyboard: Cell::new(None),
            touches: RefCell::default(),
            button: Cell::new(None),
            modifiers: Cell::default(),
            held: RefCell::default(),
            focused: Cell::new(false),
            passing: Cell::new(false),
            #[cfg(feature = "accessibility")]
            adapter: RefCell::new(None),
            #[cfg(feature = "accessibility")]
            item: Cell::new(None),
            #[cfg(feature = "accessibility")]
            accessible: Rc::default(),
        });
        // Only set here.
        let _ = this.view.ivars().set(Rc::downgrade(&this));
        let _ = this.text.ivars().window.set(Rc::downgrade(&this));
        this.frames.set_layer(&this.view.layer(), true);
        this.create_link();
        this.controller.set_fullscreen(options.fullscreen);
        #[cfg(feature = "accessibility")]
        this.create_adapter(wake);
        #[cfg(not(feature = "accessibility"))]
        drop(wake);
        this.show();
        this.update_metrics();
        this.known.set(true);
        this
    }

    /// Puts the content into the current window of the system.
    fn show(&self) {
        let ui = self.ui.borrow().clone();
        ui.setRootViewController(Some(&self.controller));
        ui.makeKeyAndVisible();
        self.take_keys();
    }

    /// Goes on in another scene.
    pub(super) fn move_to(&self, scene: &UIWindowScene) {
        self.ui.replace(new_window(self.mtm, Some(scene)));
        self.show();
        self.on_resize();
    }

    /// Makes the view get the keys, instead of the text field.
    pub(super) fn take_keys(&self) {
        // SAFETY: the view is in a window.
        unsafe { self.view.becomeFirstResponder() };
    }

    fn create_link(&self) {
        // SAFETY: the method that will be called has the right type. The link holds the view until it is ended in `close`.
        let link = unsafe {
            CADisplayLink::displayLinkWithTarget_selector(&self.view, sel!(mosaicFrame:))
        };
        self.frames.set_link(Link::new(link));
        self.frames.set_rate(self.rate());
    }

    /// Pictures per second.
    fn rate(&self) -> f32 {
        let rate = self.ui.borrow().screen().maximumFramesPerSecond();
        rate.clamp(24, 1000) as f32
    }

    fn period(&self) -> f64 {
        1000.0 / f64::from(self.rate())
    }

    pub(super) fn close(&self) {
        self.frames.end();
        #[cfg(feature = "accessibility")]
        self.adapter.replace(None);
        let ui = self.ui.borrow();
        ui.setHidden(true);
        ui.setRootViewController(None);
    }

    pub(super) fn set_title(&self, title: &str) {
        // Shown among the open programs on an iPad.
        // SAFETY: a plain title.
        unsafe {
            if let Some(scene) = self.ui.borrow().windowScene() {
                scene.setTitle(Some(&objc2_foundation::NSString::from_str(title)));
            }
        }
    }

    /// Only an iPad or a Mac lets the user resize it, and has these.
    pub(super) fn set_limits(&self, min: Option<Size>, max: Option<Size>) {
        let size = |s: Size| CGSize::new(s.width.into(), s.height.into());
        // SAFETY: plain settings.
        unsafe {
            let limits = self
                .ui
                .borrow()
                .windowScene()
                .and_then(|s| s.sizeRestrictions());
            if let Some(limits) = limits {
                limits.setMinimumSize(size(min.unwrap_or_default()));
                if let Some(max) = max {
                    limits.setMaximumSize(size(max));
                }
            }
        }
    }

    pub(super) fn set_fullscreen(&self, on: bool) {
        self.controller.set_fullscreen(on);
        self.change_state(|s| s.fullscreen = on);
    }

    fn change_state(&self, change: impl FnOnce(&mut WindowState)) {
        let mut state = self.state.get();
        change(&mut state);
        if self.state.replace(state) != state {
            self.frames.stop(state.hidden);
            self.event(Event::State(state));
        }
    }

    /// The program left the screen, or came back.
    pub(super) fn set_hidden(&self, on: bool) {
        self.change_state(|s| s.hidden = on);
    }

    pub(super) fn raw(&self) -> RawWindow {
        let mut handle = UiKitWindowHandle::new(NonNull::from(&*self.view).cast());
        handle.ui_view_controller = Some(NonNull::from(&*self.controller).cast());
        RawWindow {
            window: handle.into(),
            display: UiKitDisplayHandle::new().into(),
        }
    }

    pub(super) fn set_text_input(&self, input: Option<TextInput>) {
        self.text.set_field(input);
        #[cfg(feature = "accessibility")]
        self.tell_who_types();
    }

    pub(super) fn event(&self, event: Event) {
        self.queue(event);
        reactor::drain();
    }

    fn queue(&self, event: Event) {
        if self.known.get() {
            reactor::queue(Item::Event(self.id, event));
        }
    }

    /// The keyboard has this place on the screen now, or none.
    pub(super) fn set_keyboard(&self, place: Option<CGRect>) {
        self.keyboard.set(place);
        self.on_resize();
    }

    /// The height at the bottom that the keyboard covers.
    fn covered(&self) -> f32 {
        let (Some(place), Some(window)) = (self.keyboard.get(), self.view.window()) else {
            return 0.0;
        };
        let place = self
            .view
            .convertRect_fromCoordinateSpace(place, &window.screen().coordinateSpace());
        let bottom = self.view.bounds().size.height;
        // On an iPad it can float, and then it covers what the user wants it to.
        let docked = place.origin.y + place.size.height >= bottom - 1.0;
        if docked {
            (bottom - place.origin.y).max(0.0) as f32
        } else {
            0.0
        }
    }

    /// Reads size, scale and what is covered. True if something changed.
    fn update_metrics(&self) -> bool {
        let content = self.view.bounds().size;
        // The view's own factor is 1 on every screen, because it doesn't draw itself. Programs that draw with a GPU ask for it.
        let scale = self.ui.borrow().screen().scale();
        if self.view.contentScaleFactor() != scale {
            self.view.setContentScaleFactor(scale);
        }
        let safe = self.view.safeAreaInsets();
        let new = Metrics {
            size: Size::new(content.width as f32, content.height as f32),
            width: (content.width * scale).round().max(0.0) as u32,
            height: (content.height * scale).round().max(0.0) as u32,
            scale: scale as f32,
            safe_area: Insets {
                top: safe.top as f32,
                right: safe.right as f32,
                bottom: safe.bottom as f32,
                left: safe.left as f32,
            },
            keyboard: self.covered(),
        };
        if new == self.metrics.get() {
            return false;
        }
        self.metrics.set(new);
        self.frames.invalidate();
        self.queue(Event::Resized(new));
        true
    }

    pub(super) fn on_resize(&self) {
        // While the window is made this is called before it is complete.
        if self.known.get() && self.update_metrics() {
            // The system shows the new size with this turn of the run loop.
            self.draw(None);
        }
    }

    pub(super) fn set_presentation(&self, presentation: Presentation) {
        self.frames.set_presentation(presentation);
        self.frames.set_layer(&self.view.layer(), true);
        self.request_frame();
    }

    pub(super) fn request_frame(&self) {
        self.frames.request();
    }

    /// The display is ready for another picture, which will be seen at this time.
    pub(super) fn on_frame(&self, time: f64) {
        if self.frames.tick() {
            self.draw(Some(time));
        }
    }

    pub(super) fn is_due(&self) -> bool {
        self.frames.due(self.period()).is_some()
    }

    pub(super) fn draw(&self, time: Option<f64>) {
        // First what the program may not know yet, such as the size.
        reactor::drain();
        self.frames.draw(&self.metrics.get(), time, self.period());
    }

    pub(super) fn set_modifiers(&self, new: Modifiers) {
        if self.modifiers.replace(new) != new {
            self.event(Event::Modifiers(new));
        }
    }

    /// The number of a touch, from 1 on.
    pub(super) fn touch_id(&self, touch: &UITouch, phase: PointerPhase) -> u32 {
        let mut touches = self.touches.borrow_mut();
        // The object is the same until the touch ends. It is only compared.
        let touch: *const UITouch = touch;
        let known = touches.iter().position(|t| t.0 == touch);
        let id = known.map_or_else(
            || {
                (1..)
                    .find(|n| touches.iter().all(|t| t.1 != *n))
                    .unwrap_or(1)
            },
            |i| touches[i].1,
        );
        match (known, phase) {
            (Some(i), PointerPhase::Up | PointerPhase::Cancel) => {
                touches.swap_remove(i);
            }
            (None, PointerPhase::Down) => touches.push((touch, id)),
            _ => {}
        }
        if phase == PointerPhase::Down {
            self.on_touch();
        }
        id
    }

    /// The user is here again, so a text field gets its keyboard back when it asks for it, and until then the view gets the keys.
    fn on_touch(&self) {
        self.text.touched();
        // SAFETY: plain queries.
        if unsafe { !self.text.isFirstResponder() && !self.view.isFirstResponder() } {
            self.take_keys();
        }
    }

    /// The button of the mouse that a touch by it is about.
    pub(super) fn mouse_button(&self, mask: isize, phase: PointerPhase) -> Button {
        if phase == PointerPhase::Down {
            self.on_touch();
            self.button.set(Some(match mask {
                m if m & 1 != 0 => Button::Primary,
                m if m & 2 != 0 => Button::Secondary,
                m if m & 4 != 0 => Button::Middle,
                m if m & 8 != 0 => Button::Back,
                m if m & 16 != 0 => Button::Forward,
                _ => Button::Primary,
            }));
        }
        self.button.get().unwrap_or(Button::Primary)
    }

    /// When a modifier key is released, the system still says that it is held, and nothing else comes after that.
    fn hold(&self, key: &mut Key) {
        use Physical::{
            AltLeft, AltRight, ControlLeft, ControlRight, MetaLeft, MetaRight, ShiftLeft,
            ShiftRight,
        };
        let (sides, flag) = match key.physical {
            ShiftLeft | ShiftRight => ([ShiftLeft, ShiftRight], &mut key.modifiers.shift),
            ControlLeft | ControlRight => ([ControlLeft, ControlRight], &mut key.modifiers.control),
            AltLeft | AltRight => ([AltLeft, AltRight], &mut key.modifiers.alt),
            MetaLeft | MetaRight => ([MetaLeft, MetaRight], &mut key.modifiers.meta),
            _ => return,
        };
        let mut held = self.held.borrow_mut();
        held.retain(|&k| k != key.physical);
        if key.pressed {
            held.push(key.physical);
        }
        *flag = sides.iter().any(|side| held.contains(side));
        key.shortcut = key.modifiers.shortcut();
    }

    /// Keys were pressed or released. With `typing` a text field has the focus. True if the system needn't see them.
    pub(super) fn on_presses(&self, presses: &NSSet<UIPress>, pressed: bool, typing: bool) -> bool {
        if self.passing.get() {
            return false;
        }
        let mut done = true;
        for press in presses {
            let Some(mut key) = key(self.mtm, press, pressed) else {
                done = false;
                continue;
            };
            self.hold(&mut key);
            self.set_modifiers(key.modifiers);
            let types = matches!(
                key.named,
                NamedKey::Character | NamedKey::Space | NamedKey::Dead
            );
            let to_text = typing
                && !key.shortcut
                && !key.modifiers.control
                && (types || self.text.is_composing());
            if to_text {
                // It repeats them itself.
                super::repeat(None);
                done = false;
                self.event(Event::Key(Key {
                    named: NamedKey::Process,
                    character: String::new(),
                    base: String::new(),
                    text: String::new(),
                    ..key
                }));
                continue;
            }
            let is_modifier = matches!(
                key.named,
                NamedKey::Shift
                    | NamedKey::Control
                    | NamedKey::Alt
                    | NamedKey::Meta
                    | NamedKey::CapsLock
            );
            if !is_modifier {
                super::repeat(pressed.then(|| (self.id, key.clone())));
            }
            self.event(Event::Key(key));
        }
        done
    }

    /// Lets the text system have the keys.
    pub(super) fn pass_presses(&self, pass_on: impl FnOnce()) {
        let before = self.passing.replace(true);
        pass_on();
        self.passing.set(before);
    }

    /// Other programs may get the releases of keys and the ends of touches from now on.
    pub(super) fn on_focus(&self, on: bool) {
        // The system may say twice that the program is active.
        if self.focused.replace(on) == on {
            return;
        }
        if !on {
            super::repeat(None);
            self.held.borrow_mut().clear();
            self.set_modifiers(Modifiers::default());
        }
        self.event(Event::Focus(on));
    }

    #[cfg(feature = "accessibility")]
    fn create_adapter(&self, wake: Arc<Wake>) {
        let view: *const View = &*self.view;
        let activation = FirstTree {
            activation: Activation {
                window: self.id,
                status: self.accessible.clone(),
            },
            text: self.text.clone(),
        };
        let actions = Actions {
            window: self.id,
            wake,
        };
        // SAFETY: the view exists, and isn't shown or observed yet.
        let adapter = unsafe {
            accesskit_ios::SubclassingAdapter::new(
                view.cast::<std::ffi::c_void>().cast_mut(),
                activation,
                actions,
                Deactivation(self.accessible.clone()),
            )
        };
        self.adapter.replace(Some(adapter));
    }

    /// Gives the system the tree that it still waits for.
    #[cfg(feature = "accessibility")]
    pub(super) fn complete_accessibility(&self) {
        if let Some(tree) = crate::assist::wanted(self.id, &self.accessible) {
            self.update_accessibility(tree);
        }
    }

    #[cfg(feature = "accessibility")]
    pub(super) fn update_accessibility(&self, update: accesskit::TreeUpdate) {
        self.item.set(Some(update.focus));
        let events = self
            .adapter
            .borrow_mut()
            .as_mut()
            .and_then(|a| a.update_if_active(|| update));
        // Before anybody hears that another field has the focus.
        self.tell_who_types();
        if let Some(events) = events {
            events.raise();
        }
    }

    /// The system has taken the first tree by itself, without `update_accessibility`.
    #[cfg(feature = "accessibility")]
    pub(super) fn set_first_item(&self, item: accesskit::NodeId) {
        self.item.set(Some(item));
        self.tell_who_types();
    }

    /// Says to assistive technology which item the keyboard writes into. Without that, the system takes no field for the one that has the keys.
    #[cfg(feature = "accessibility")]
    pub(super) fn tell_who_types(&self) {
        // In the middle of an update, which ends with this.
        let Ok(adapter) = self.adapter.try_borrow() else {
            return;
        };
        let Some(adapter) = &*adapter else { return };
        match self.item.get().filter(|_| self.text.is_typing()) {
            Some(item) => {
                let view: *const TextView = &*self.text;
                // SAFETY: the view exists and is a text input.
                unsafe {
                    adapter.set_text_input_view(
                        view.cast::<std::ffi::c_void>().cast_mut(),
                        item,
                        accesskit::TreeId::ROOT,
                    );
                }
            }
            None => adapter.clear_text_input_view(),
        }
    }

    /// Assistive technology went to the view that gets the keys, and is to go to the field.
    #[cfg(feature = "accessibility")]
    pub(super) fn redirect_accessibility(&self) {
        let events =
            (self.adapter.borrow().as_ref()).and_then(|a| a.redirect_accessibility_focus());
        if let Some(events) = events {
            events.raise();
        }
    }
}

/// Gives the system the first tree when it asks, and says which item in it gets the keys. If the program changes nothing after that, nobody else would say it.
#[cfg(feature = "accessibility")]
struct FirstTree {
    activation: Activation,
    text: Retained<TextView>,
}

#[cfg(feature = "accessibility")]
impl accesskit::ActivationHandler for FirstTree {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        let tree = self.activation.request_initial_tree()?;
        self.text.set_first_item(tree.focus);
        Some(tree)
    }
}

/// Nobody needs the tree anymore.
#[cfg(feature = "accessibility")]
struct Deactivation(Rc<Cell<Status>>);

#[cfg(feature = "accessibility")]
impl accesskit::DeactivationHandler for Deactivation {
    fn deactivate_accessibility(&mut self) {
        self.0.set(Status::Unused);
    }
}
