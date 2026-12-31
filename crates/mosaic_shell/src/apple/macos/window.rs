//! One window: its life, its size, and its frames.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;

use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, DeclaredClass, declare_class, msg_send, msg_send_id, mutability, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSRequestUserAttentionType, NSResponder, NSScreen,
    NSWindow, NSWindowCollectionBehavior, NSWindowOcclusionState, NSWindowOrderingMode,
    NSWindowStyleMask, NSWindowTabbingMode,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSPoint, NSRect, NSSize, NSString};
use raw_window_handle::{AppKitDisplayHandle, AppKitWindowHandle};

#[cfg(feature = "accessibility")]
use super::super::Actions;
use super::super::frames::Frames;
use super::super::run_loop::Wake;
use super::cursor;
use super::link::Link;
use super::view::View;
#[cfg(feature = "accessibility")]
use crate::assist::{Activation, Status};
use crate::event::{Event, WindowState};
use crate::geometry::{Metrics, Point, Size};
use crate::options::{Cursor, Edge, Presentation, TextInput, WindowId, WindowOptions};
use crate::reactor::{self, Item};
use crate::shell::{Error, RawWindow};

declare_class!(
    /// A window that can have the keyboard also without a title bar.
    struct NativeWindow;

    // SAFETY: windows are used on the main thread, and nothing is done when they are freed.
    unsafe impl ClassType for NativeWindow {
        #[inherits(NSResponder, NSObject)]
        type Super = NSWindow;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicWindow";
    }

    impl DeclaredClass for NativeWindow {}

    // SAFETY: the types are those of the methods that are replaced.
    unsafe impl NativeWindow {
        #[method(canBecomeKeyWindow)]
        fn can_become_key(&self) -> bool {
            true
        }

        #[method(canBecomeMainWindow)]
        fn can_become_main(&self) -> bool {
            true
        }
    }
);

/// An edge that the user holds: which one, where the mouse was, and the frame of the window then.
type Held = (Edge, NSPoint, NSRect);

pub(super) struct Window {
    pub(super) id: WindowId,
    ns: Retained<NativeWindow>,
    pub(super) view: Retained<View>,
    options: WindowOptions,
    pub(super) metrics: Cell<Metrics>,
    pub(super) state: Cell<WindowState>,
    /// The program knows the window, so it hears of changes.
    known: Cell<bool>,
    /// It appears with its first frame, above this one.
    shown: Cell<bool>,
    parent: RefCell<Option<Retained<NativeWindow>>>,
    /// The system says that nothing of it can be seen.
    occluded: Cell<bool>,
    closed: Cell<bool>,
    frames: Frames,
    /// The outline of a transparent window may have changed.
    reshaped: Cell<bool>,
    cursor: Cell<Cursor>,
    /// Whether the mouse is over the content.
    pub(super) inside: Cell<bool>,
    held: Cell<Option<Held>>,
    #[cfg(feature = "accessibility")]
    adapter: RefCell<Option<accesskit_macos::SubclassingAdapter>>,
    #[cfg(feature = "accessibility")]
    pub(super) accessible: Rc<Cell<Status>>,
}

fn size(size: Size) -> NSSize {
    NSSize::new(size.width.into(), size.height.into())
}

/// The height of the first screen, from whose lower left corner everything is measured.
fn desktop_height(mtm: MainThreadMarker) -> f64 {
    NSScreen::screens(mtm)
        .first()
        .map_or(0.0, |s| s.frame().size.height)
}

impl Window {
    pub(super) fn open(
        mtm: MainThreadMarker,
        id: WindowId,
        options: WindowOptions,
        parent: Option<&Self>,
        wake: Arc<Wake>,
    ) -> Result<Rc<Self>, Error> {
        let mut style = if options.decorations {
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
        } else {
            NSWindowStyleMask::Borderless | NSWindowStyleMask::Miniaturizable
        };
        if options.resizable {
            style |= NSWindowStyleMask::Resizable;
        }
        let content = NSRect::new(NSPoint::new(0.0, 0.0), size(options.size));
        let this = mtm.alloc().set_ivars(());
        // SAFETY: the initializer of the class that is extended. We own the window, so it must not free itself when it is closed.
        let ns: Retained<NativeWindow> = unsafe {
            let ns: Option<Retained<NativeWindow>> = msg_send_id![
                super(this),
                initWithContentRect: content,
                styleMask: style,
                backing: NSBackingStoreType::NSBackingStoreBuffered,
                defer: false,
            ];
            let ns = ns.ok_or_else(|| Error::new("the window can't be created"))?;
            ns.setReleasedWhenClosed(false);
            ns
        };
        let view = View::new(mtm, content);
        ns.setTitle(&NSString::from_str(&options.title));
        ns.setTabbingMode(NSWindowTabbingMode::Disallowed);
        if options.transparent {
            ns.setOpaque(false);
            // SAFETY: a plain color.
            let clear = unsafe { NSColor::clearColor() };
            ns.setBackgroundColor(Some(&clear));
        }
        if options.resizable {
            // SAFETY: a flag that windows with any style accept.
            unsafe { ns.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenPrimary) };
        }
        let this = Rc::new(Self {
            id,
            ns,
            view,
            metrics: Cell::new(Metrics::default()),
            state: Cell::new(WindowState::default()),
            known: Cell::new(false),
            shown: Cell::new(false),
            parent: RefCell::new(parent.map(|p| p.ns.clone())),
            occluded: Cell::new(false),
            closed: Cell::new(false),
            frames: Frames::new(id, options.presentation, wake.clone()),
            reshaped: Cell::new(true),
            cursor: Cell::new(Cursor::Arrow),
            inside: Cell::new(false),
            held: Cell::new(None),
            options,
            #[cfg(feature = "accessibility")]
            adapter: RefCell::new(None),
            #[cfg(feature = "accessibility")]
            accessible: Rc::default(),
        });
        // Only set here.
        let _ = this.view.ivars().window.set(Rc::downgrade(&this));
        this.prepare(mtm, wake);
        Ok(this)
    }

    fn create_layer(&self) {
        self.view.setWantsLayer(true);
        // SAFETY: a plain query. There is a layer, because it was asked for.
        if let Some(layer) = unsafe { self.view.layer() } {
            self.frames.set_layer(&layer, !self.options.transparent);
        }
    }

    pub(super) fn set_presentation(&self, presentation: Presentation) {
        self.frames.set_presentation(presentation);
        self.create_layer();
        self.request_frame();
    }

    fn prepare(&self, mtm: MainThreadMarker, wake: Arc<Wake>) {
        let options = &self.options;
        if options.presentation == Presentation::Pixels {
            self.create_layer();
        }
        #[cfg(feature = "accessibility")]
        self.create_adapter(wake.clone());
        self.set_limits(options.min_size, options.max_size);
        self.ns.setContentView(Some(&self.view));
        self.ns.makeFirstResponder(Some(&self.view));
        self.ns
            .setDelegate(Some(ProtocolObject::from_ref(&*self.view)));
        if let Some(screen) = self.ns.screen().or_else(|| NSScreen::mainScreen(mtm)) {
            // Without the menu bar, the Dock and the title bar.
            let room = self.ns.contentRectForFrameRect(screen.visibleFrame()).size;
            let room = Size::new(room.width as f32, room.height as f32);
            let first = options.first_size(room);
            if first != options.size {
                self.ns.setContentSize(size(first));
            }
        }
        let frame = self.ns.frame();
        if let Some(position) = options.position {
            let top = desktop_height(mtm) - f64::from(position.y);
            // From the upper left corner of the content to that of the frame.
            let title = frame.size.height - self.ns.contentRectForFrameRect(frame).size.height;
            self.ns
                .setFrameTopLeftPoint(NSPoint::new(position.x.into(), top + title));
        } else {
            self.ns.center();
        }
        if options.maximized
            && let Some(screen) = self.ns.screen().or_else(|| NSScreen::mainScreen(mtm))
        {
            self.ns.setFrame_display(screen.visibleFrame(), false);
        }
        self.create_link(wake);
        self.update_metrics();
        self.known.set(true);
    }

    /// Asks to be called with every picture of the display that the window is on.
    fn create_link(&self, wake: Arc<Wake>) {
        if !self
            .view
            .respondsToSelector(sel!(displayLinkWithTarget:selector:))
        {
            return;
        }
        let link = Link::new(wake, |target, selector| {
            // SAFETY: the method exists and has these types, and so has the one that will be called.
            unsafe { msg_send_id![&*self.view, displayLinkWithTarget: target, selector: selector] }
        });
        if let Some(link) = link {
            self.frames.set_link(link);
            self.frames.set_rate(self.rate());
        }
    }

    pub(super) fn close(&self) {
        if self.closed.replace(true) {
            return;
        }
        self.frames.end();
        #[cfg(feature = "accessibility")]
        self.adapter.replace(None);
        self.ns.setDelegate(None);
        // SAFETY: both windows exist.
        unsafe {
            if let Some(parent) = self.ns.parentWindow() {
                parent.removeChildWindow(&self.ns);
            }
        }
        self.ns.close();
    }

    pub(super) fn set_title(&self, title: &str) {
        self.ns.setTitle(&NSString::from_str(title));
    }

    pub(super) fn set_size(&self, new: Size) {
        let frame = self.ns.frame();
        let state = self.state.get();
        if state.fullscreen {
            return;
        }
        let content = NSRect::new(NSPoint::new(0.0, 0.0), size(self.within_limits(new)));
        // SAFETY: a plain calculation.
        let outer = unsafe { self.ns.frameRectForContentRect(content) }.size;
        // The upper left corner stays.
        let top = frame.origin.y + frame.size.height;
        let origin = NSPoint::new(frame.origin.x, top - outer.height);
        self.ns.setFrame_display(NSRect::new(origin, outer), true);
    }

    fn within_limits(&self, new: Size) -> Size {
        // SAFETY: plain queries.
        let (min, max): (NSSize, NSSize) = unsafe {
            (
                msg_send![&*self.ns, contentMinSize],
                msg_send![&*self.ns, contentMaxSize],
            )
        };
        let limit = |v: f32, min: f64, max: f64| v.max(min as f32).min(max as f32);
        Size::new(
            limit(new.width, min.width, max.width),
            limit(new.height, min.height, max.height),
        )
    }

    pub(super) fn set_limits(&self, min: Option<Size>, max: Option<Size>) {
        // What a window without limits has.
        let most = f64::from(f32::MAX);
        // SAFETY: plain sizes.
        unsafe {
            self.ns
                .setContentMinSize(min.map_or(NSSize::new(1.0, 1.0), size));
            self.ns
                .setContentMaxSize(max.map_or(NSSize::new(most, most), size));
        }
    }

    pub(super) fn set_maximized(&self, on: bool) {
        if self.is_maximized() != on {
            self.ns.zoom(None);
        }
    }

    fn is_maximized(&self) -> bool {
        // Windows with a fixed size always say yes.
        self.options.resizable && !self.is_fullscreen() && self.ns.isZoomed()
    }

    fn is_fullscreen(&self) -> bool {
        self.ns.styleMask().contains(NSWindowStyleMask::FullScreen)
    }

    pub(super) fn set_fullscreen(&self, on: bool) {
        if self.is_fullscreen() != on {
            self.ns.toggleFullScreen(None);
        }
    }

    pub(super) fn minimize(&self) {
        self.ns.miniaturize(None);
    }

    pub(super) fn focus(&self) {
        self.ns.makeKeyAndOrderFront(None);
        let mtm = MainThreadMarker::from(&*self.view);
        // Since macOS 14, the system can refuse to take the place of another program. This moves the icon in the Dock for a second, and does nothing
        // in a program that is in front, or gets there now.
        super::application(mtm)
            .requestUserAttention(NSRequestUserAttentionType::NSInformationalRequest);
        super::activate(mtm);
    }

    pub(super) fn start_move(&self) {
        let press = self.view.ivars().press.take();
        if let Some(event) = press {
            self.ns.performWindowDragWithEvent(&event);
            // The release goes to the system.
            self.view.cancel_buttons();
        }
    }

    pub(super) fn start_resize(&self, edge: Edge) {
        // SAFETY: a plain query.
        let mouse = unsafe { NSEvent::mouseLocation() };
        self.held.set(Some((edge, mouse, self.ns.frame())));
    }

    /// The mouse moved with its button held. True when that resized the window.
    pub(super) fn on_drag(&self) -> bool {
        let Some((edge, start, frame)) = self.held.get() else {
            return false;
        };
        // SAFETY: a plain query.
        let mouse = unsafe { NSEvent::mouseLocation() };
        let (dx, dy) = ((mouse.x - start.x) as f32, (mouse.y - start.y) as f32);
        let (left, right, top, bottom) = match edge {
            Edge::Left => (true, false, false, false),
            Edge::Right => (false, true, false, false),
            Edge::Top => (false, false, true, false),
            Edge::Bottom => (false, false, false, true),
            Edge::TopLeft => (true, false, true, false),
            Edge::TopRight => (false, true, true, false),
            Edge::BottomLeft => (true, false, false, true),
            Edge::BottomRight => (false, true, false, true),
        };
        let part =
            |plus: bool, minus: bool, d: f32| f32::from(i8::from(plus) - i8::from(minus)) * d;
        let new = self.within_limits(Size::new(
            frame.size.width as f32 + part(right, left, dx),
            // Up is positive.
            frame.size.height as f32 + part(top, bottom, dy),
        ));
        let new = size(new);
        let x = if left {
            frame.origin.x + frame.size.width - new.width
        } else {
            frame.origin.x
        };
        let y = if bottom {
            frame.origin.y + frame.size.height - new.height
        } else {
            frame.origin.y
        };
        self.ns
            .setFrame_display(NSRect::new(NSPoint::new(x, y), new), true);
        true
    }

    /// The button was released, whatever it was held for.
    pub(super) fn end_drag(&self) {
        self.held.set(None);
    }

    pub(super) fn set_cursor(&self, cursor: Cursor) {
        self.cursor.set(cursor);
        if self.inside.get() {
            self.show_cursor();
        }
    }

    pub(super) fn show_cursor(&self) {
        // SAFETY: a valid cursor.
        unsafe { cursor::get(self.cursor.get()).set() };
    }

    pub(super) fn set_text_input(&self, input: Option<TextInput>) {
        self.view.set_field(input);
    }

    pub(super) fn raw(&self) -> RawWindow {
        let view = NonNull::from(&*self.view).cast();
        RawWindow {
            window: AppKitWindowHandle::new(view).into(),
            display: AppKitDisplayHandle::new().into(),
        }
    }

    /// For dialogs.
    pub(super) fn ns(&self) -> &NSWindow {
        &self.ns
    }

    pub(super) fn event(&self, event: Event) {
        self.queue(event);
        reactor::drain();
    }

    fn queue(&self, event: Event) {
        if self.known.get() && !self.closed.get() {
            reactor::queue(Item::Event(self.id, event));
        }
    }

    /// Reads size and scale. True if they changed.
    fn update_metrics(&self) -> bool {
        let content = self.view.bounds().size;
        let scale = self.ns.backingScaleFactor();
        let new = Metrics {
            size: Size::new(content.width as f32, content.height as f32),
            width: (content.width * scale).round().max(0.0) as u32,
            height: (content.height * scale).round().max(0.0) as u32,
            scale: scale as f32,
            ..Metrics::default()
        };
        if new == self.metrics.get() {
            return false;
        }
        self.metrics.set(new);
        self.frames.invalidate();
        self.reshaped.set(true);
        self.queue(Event::Resized(new));
        true
    }

    /// The view has another size, or another scale.
    pub(super) fn on_resize(&self) {
        // While the window is made this is called before it is complete.
        if !self.known.get() || self.closed.get() {
            return;
        }
        let resized = self.update_metrics();
        self.update_state();
        if resized && self.shown.get() {
            // The system shows the new size with this turn of the run loop.
            self.draw(None);
        }
        reactor::drain();
    }

    /// It is on another display.
    pub(super) fn on_screen(&self) {
        self.frames.set_rate(self.rate());
        self.on_resize();
    }

    pub(super) fn on_move(&self) {
        let mtm = MainThreadMarker::from(&*self.view);
        let content = self.ns.contentRectForFrameRect(self.ns.frame());
        let top = desktop_height(mtm) - content.origin.y - content.size.height;
        self.event(Event::Moved(Point::new(
            content.origin.x as f32,
            top as f32,
        )));
    }

    pub(super) fn on_occlusion(&self) {
        self.occluded.set(
            !self
                .ns
                .occlusionState()
                .contains(NSWindowOcclusionState::Visible),
        );
        self.on_state();
    }

    pub(super) fn on_state(&self) {
        self.update_state();
        reactor::drain();
    }

    fn update_state(&self) {
        let hidden = self.shown.get() && (self.ns.isMiniaturized() || self.occluded.get());
        let new = WindowState {
            maximized: self.is_maximized(),
            fullscreen: self.is_fullscreen(),
            hidden,
            // One that is minimized, or whose program was hidden, isn't on the screen for the system either.
            covered: hidden && !self.ns.isMiniaturized() && self.ns.isVisible(),
        };
        if self.state.replace(new) != new {
            self.frames.stop(new.hidden);
            self.queue(Event::State(new));
        }
    }

    pub(super) fn on_focus(&self, on: bool) {
        #[cfg(feature = "accessibility")]
        {
            let events = self
                .adapter
                .borrow_mut()
                .as_mut()
                .and_then(|a| a.update_view_focus_state(on));
            if let Some(events) = events {
                events.raise();
            }
        }
        if !on {
            self.held.set(None);
            self.view.cancel_buttons();
        }
        self.event(Event::Focus(on));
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

    /// When the picture will be seen that the display has asked for since the last call.
    pub(super) fn asked(&self) -> Option<f64> {
        self.frames.asked()
    }

    /// When a frame is due that no display link announces.
    pub(super) fn due(&self) -> Option<f64> {
        self.frames.due(self.period())
    }

    /// Pictures per second of the display that the window is on.
    fn rate(&self) -> f32 {
        // SAFETY: a plain query, which exists from macOS 12 on.
        let rate = self
            .ns
            .screen()
            .filter(|s| s.respondsToSelector(sel!(maximumFramesPerSecond)))
            .map_or(60, |s| unsafe { s.maximumFramesPerSecond() });
        rate.clamp(24, 1000) as f32
    }

    /// Milliseconds from one of them to the next.
    fn period(&self) -> f64 {
        1000.0 / f64::from(self.rate())
    }

    /// Draws and shows a frame now, unless the program is running already.
    pub(super) fn draw(&self, time: Option<f64>) {
        // First what the program may not know yet, such as the size.
        reactor::drain();
        if self.closed.get()
            || !self.frames.draw(&self.metrics.get(), time, self.period())
            || self.closed.get()
        {
            return;
        }
        if !self.shown.replace(true) {
            self.ns.makeKeyAndOrderFront(None);
            if let Some(parent) = self.parent.take() {
                // SAFETY: both windows exist.
                unsafe {
                    parent.addChildWindow_ordered(&self.ns, NSWindowOrderingMode::NSWindowAbove)
                };
            }
            if self.options.fullscreen {
                self.set_fullscreen(true);
            }
        }
        if self.reshaped.take() && self.options.transparent {
            // The shadow follows the outline of what is drawn, but doesn't notice changes.
            // SAFETY: no requirements.
            unsafe { self.ns.invalidateShadow() };
        }
    }

    #[cfg(feature = "accessibility")]
    fn create_adapter(&self, wake: Arc<Wake>) {
        use std::ffi::c_void;
        let view: *const View = &*self.view;
        let activation = Activation {
            window: self.id,
            status: self.accessible.clone(),
        };
        let actions = Actions {
            window: self.id,
            wake,
        };
        // SAFETY: the view exists, and isn't shown or observed yet.
        let adapter = unsafe {
            accesskit_macos::SubclassingAdapter::new(
                view.cast::<c_void>().cast_mut(),
                activation,
                actions,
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
        let events = self
            .adapter
            .borrow_mut()
            .as_mut()
            .and_then(|a| a.update_if_active(|| update));
        if let Some(events) = events {
            events.raise();
        }
    }
}
