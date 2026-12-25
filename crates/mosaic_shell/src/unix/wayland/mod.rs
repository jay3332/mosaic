//! Windows on Wayland.
//!
//! The server tells a window its size and when to draw. Title bars are the server's where it offers them, and ours where it doesn't.

mod board;
mod buffer;
mod cursor;
mod data;
#[allow(missing_docs)]
mod ffi;
mod frame;
mod input;
#[allow(missing_docs)]
#[rustfmt::skip]
mod protocol;
mod text;
mod touch;
mod window;

use std::ptr::NonNull;
use std::rc::Rc;

use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};

use super::exchange::{Copied, Done, TypesDone};
use super::{Canvas, Common, Desktop, Place, Settings, event_time, now};
use crate::app::App;
use crate::event::{Appearance, Event, Notice, RequestId, WindowState};
use crate::geometry::{Damage, Metrics, Size};
use crate::options::{
    Cursor, Dialog, Edge, Options, Presentation, TextInput, WindowId, WindowOptions,
};
use crate::shell::{Backend, Error, RawWindow, Waker};
use ffi::{Arg, Connection, Incoming, Interface, Proxy};
use protocol::*;
use window::{Abilities, States, WWindow};

/// What the server offers. Only the first three are certain.
struct Globals {
    compositor: Proxy,
    shm: Proxy,
    wm_base: Proxy,
    subcompositor: Option<Proxy>,
    decorations: Option<Proxy>,
    viewporter: Option<Proxy>,
    fractional_scale: Option<Proxy>,
    cursor_shapes: Option<Proxy>,
    text_input: Option<Proxy>,
    tablets: Option<Proxy>,
    activation: Option<Proxy>,
    exporter: Option<Proxy>,
    /// Whether it is GNOME's Mutter.
    mutter: bool,
}

struct Output {
    proxy: Proxy,
    name: u32,
    scale: i32,
    /// Milliseconds between two pictures.
    period: f64,
}

pub(super) struct Wayland {
    common: Common,
    windows: Vec<WWindow>,
    globals: Globals,
    registry: Proxy,
    outputs: Vec<Output>,
    seat: Option<input::Seat>,
    /// Names and versions of seats that wait until ours is gone.
    other_seats: Vec<(u32, u32)>,
    text: text::Text,
    data: data::Data,
    cursors: cursor::Cursors,
    /// From the program that started this one, for getting the focus.
    activation_token: Option<String>,
    /// The window that knows that it has the focus.
    focus: Option<WindowId>,
    /// The server doesn't read as fast as we send.
    blocked: bool,
    // Last, because the others use it until they are dropped.
    c: Connection,
}

impl Wayland {
    pub(super) fn connect(options: Options) -> Result<Self, Error> {
        let c = Connection::open()?;
        let registry = c.registry();
        if !c.round_trip() {
            return Err(c.error());
        }
        let mut found = Vec::new();
        while let Some(e) = c.next() {
            if e.object == registry && e.opcode == wl_registry::ON_GLOBAL {
                found.push((
                    e.uint(0),
                    e.text(1).unwrap_or_default().to_owned(),
                    e.uint(2),
                ));
            }
        }
        let bind = |interface: &'static Interface| {
            let wanted = interface.name().to_str().unwrap_or_default();
            let known = found.iter().find(|f| f.1 == wanted);
            known.map(|&(name, _, version)| c.bind(registry, name, interface, version))
        };
        let need = |interface: &'static Interface| {
            let error = || {
                Error::new(format!(
                    "the Wayland server has no {}",
                    interface.name().to_string_lossy()
                ))
            };
            bind(interface).ok_or_else(error)
        };
        let has = |name| found.iter().any(|f| f.1 == name);
        let clipboard = bind(&WL_DATA_DEVICE_MANAGER);
        let primary = &ZWP_PRIMARY_SELECTION_DEVICE_MANAGER_V1;
        let primary = options.primary_selection.then(|| bind(primary)).flatten();
        let globals = Globals {
            compositor: need(&WL_COMPOSITOR)?,
            shm: need(&WL_SHM)?,
            wm_base: need(&XDG_WM_BASE)?,
            subcompositor: bind(&WL_SUBCOMPOSITOR),
            decorations: if own_title_bars() {
                None
            } else {
                bind(&ZXDG_DECORATION_MANAGER_V1)
            },
            viewporter: bind(&WP_VIEWPORTER),
            fractional_scale: bind(&WP_FRACTIONAL_SCALE_MANAGER_V1),
            cursor_shapes: bind(&WP_CURSOR_SHAPE_MANAGER_V1),
            text_input: bind(&ZWP_TEXT_INPUT_MANAGER_V3),
            tablets: bind(&ZWP_TABLET_MANAGER_V2),
            activation: bind(&XDG_ACTIVATION_V1),
            exporter: bind(&ZXDG_EXPORTER_V2),
            // Phoc and Wayfire know the first of these, too, but Mutter doesn't know the second.
            mutter: has("gtk_shell1") && !has("zwlr_layer_shell_v1"),
        };
        ignore_broken_pipes();
        let mut this = Self {
            common: Common::new(options, Settings::default())?,
            windows: Vec::new(),
            globals,
            registry,
            outputs: Vec::new(),
            seat: None,
            other_seats: Vec::new(),
            text: text::Text::default(),
            data: data::Data::new(clipboard, primary),
            cursors: cursor::Cursors::default(),
            activation_token: std::env::var("XDG_ACTIVATION_TOKEN")
                .ok()
                .filter(|t| !t.is_empty()),
            focus: None,
            blocked: false,
            c,
        };
        for (name, interface, version) in &found {
            this.global_added(*name, interface, *version);
        }
        // For the scale of the displays, so that the first picture has the right size.
        if !this.c.round_trip() {
            return Err(this.c.error());
        }
        this.handle_events();
        Ok(this)
    }

    /// Something that there may be several of, or that can appear later.
    fn global_added(&mut self, name: u32, interface: &str, version: u32) {
        match interface {
            "wl_output" => {
                let proxy = self.c.bind(self.registry, name, &WL_OUTPUT, version);
                self.outputs.push(Output {
                    proxy,
                    name,
                    scale: 1,
                    period: 1000.0 / 60.0,
                });
            }
            "wl_seat" if self.seat.is_some() => self.other_seats.push((name, version)),
            "wl_seat" => {
                let proxy = self.c.bind(self.registry, name, &WL_SEAT, version);
                self.seat = Some(input::Seat::new(proxy, name));
                self.data.connect(&self.c, proxy);
                if let Some(manager) = self.globals.text_input {
                    self.text.connect(&self.c, manager, proxy);
                }
                self.listen_to_pens();
            }
            _ => {}
        }
    }

    fn global_removed(&mut self, name: u32) {
        if let Some(i) = self.outputs.iter().position(|o| o.name == name) {
            let output = self.outputs.remove(i);
            for w in &mut self.windows {
                w.outputs.retain(|o| *o != output.proxy);
            }
            if self.c.version(output.proxy) >= 3 {
                self.c.end(output.proxy, wl_output::RELEASE);
            } else {
                self.c.destroy(output.proxy);
            }
        }
        self.other_seats.retain(|s| s.0 != name);
        if self.seat.as_ref().is_some_and(|s| s.name == name) {
            self.devices_lost(true, true, true);
        }
        if let Some(seat) = self.seat.take_if(|s| s.name == name) {
            self.data.disconnect(&self.c);
            self.text.destroy(&self.c);
            seat.destroy(&self.c);
            if let Some((name, version)) = self.other_seats.pop() {
                self.global_added(name, "wl_seat", version);
            }
        }
        self.update_focus();
    }

    fn window(&self, id: WindowId) -> Option<&WWindow> {
        self.windows.iter().find(|w| w.id == id)
    }

    fn window_mut(&mut self, id: WindowId) -> Option<&mut WWindow> {
        self.windows.iter_mut().find(|w| w.id == id)
    }

    fn handle_events(&mut self) {
        while let Some(e) = self.c.next() {
            self.handle(&e);
        }
    }

    fn handle(&mut self, e: &Incoming) {
        if e.is(&WL_POINTER) {
            self.on_pointer(e);
        } else if e.is(&WL_CALLBACK) {
            self.on_answer(e);
            if let Some(w) = self
                .windows
                .iter_mut()
                .find(|w| w.callback == Some(e.object))
            {
                w.callback = None;
                w.refreshed = event_time(e.uint(0));
                self.c.destroy(e.object);
            }
        } else if e.is(&WL_BUFFER) {
            for w in &mut self.windows {
                if w.buffers.released(e.object)
                    || w.frame.as_mut().is_some_and(|f| f.released(e.object))
                {
                    break;
                }
            }
        } else if e.is(&WL_KEYBOARD) {
            self.on_keyboard(e);
        } else if e.is(&WL_TOUCH) {
            self.on_touch(e);
        } else if e.is(&ZWP_TEXT_INPUT_V3) {
            self.on_text_input(e);
        } else if e.is(&ZWP_TABLET_TOOL_V2) {
            self.on_tool(e);
        } else if e.is(&ZWP_TABLET_SEAT_V2) {
            self.on_tablet_seat(e);
        } else if e.is(&WL_DATA_DEVICE) {
            self.on_data_device(e);
        } else if e.is(&WL_DATA_OFFER) {
            self.data.clipboard.on_type(e);
        } else if e.is(&WL_DATA_SOURCE) {
            self.on_source(Place::Clipboard, e);
        } else if e.is(&ZWP_PRIMARY_SELECTION_DEVICE_V1) {
            self.on_primary_device(e);
        } else if e.is(&ZWP_PRIMARY_SELECTION_OFFER_V1) {
            self.data.primary.on_type(e);
        } else if e.is(&ZWP_PRIMARY_SELECTION_SOURCE_V1) {
            self.on_source(Place::Primary, e);
        } else if e.is(&WL_SEAT) {
            self.on_seat(e);
        } else if e.is(&WL_OUTPUT) {
            self.on_output(e);
        } else if e.is(&XDG_WM_BASE) {
            // Proves that the program is alive.
            self.c
                .call(e.object, xdg_wm_base::PONG, &[Arg::Uint(e.uint(0))]);
        } else if e.is(&WL_REGISTRY) {
            if e.opcode == wl_registry::ON_GLOBAL {
                self.global_added(e.uint(0), e.text(1).unwrap_or_default(), e.uint(2));
            } else {
                self.global_removed(e.uint(0));
            }
        } else if let Some(i) = self.windows.iter().position(|w| w.owns(e.object)) {
            self.on_window(i, e);
        }
    }

    fn on_output(&mut self, e: &Incoming) {
        let Some(output) = self.outputs.iter_mut().find(|o| o.proxy == e.object) else {
            return;
        };
        match e.opcode {
            wl_output::ON_SCALE => {
                output.scale = e.int(0).clamp(1, 16);
                for i in 0..self.windows.len() {
                    self.update_scale(i, None);
                }
            }
            wl_output::ON_MODE => {
                const CURRENT: u32 = 1;
                let millihertz = e.int(3);
                if e.uint(0) & CURRENT != 0 && millihertz > 1000 {
                    output.period = 1_000_000.0 / f64::from(millihertz);
                }
            }
            _ => {}
        }
    }

    fn on_window(&mut self, i: usize, e: &Incoming) {
        let w = &mut self.windows[i];
        if e.is(&XDG_TOPLEVEL) {
            match e.opcode {
                xdg_toplevel::ON_CONFIGURE => {
                    let size = Size::new(e.int(0) as f32, e.int(1) as f32);
                    w.pending = Some((size, States::from_list(&e.array(2))));
                }
                xdg_toplevel::ON_CONFIGURE_BOUNDS => {
                    w.bounds = Size::new(e.int(0) as f32, e.int(1) as f32);
                }
                xdg_toplevel::ON_WM_CAPABILITIES => {
                    w.abilities = Abilities::from_list(&e.array(0));
                    if let Some(frame) = &mut w.frame {
                        frame.changed();
                    }
                }
                xdg_toplevel::ON_CLOSE => self.common.event(w.id, Event::CloseRequested),
                _ => {}
            }
        } else if e.is(&XDG_SURFACE) {
            let first = !w.configured;
            let (resized, changed) = w.configure(&self.c, &self.globals, e.uint(0));
            let (id, metrics, surface) = (w.id, w.metrics, w.surface);
            if resized {
                self.resized(id, metrics);
            }
            if changed {
                let state = self.state(id);
                self.common.event(id, Event::State(state));
            }
            if first
                && let (Some(token), Some(activation)) =
                    (self.activation_token.take(), self.globals.activation)
            {
                let args = [Arg::Text(&window::text(&token)), Arg::Object(surface)];
                self.c.call(activation, xdg_activation_v1::ACTIVATE, &args);
            }
            self.update_focus();
        } else if e.is(&ZXDG_TOPLEVEL_DECORATION_V1) {
            const SERVER: u32 = 2;
            w.server_decorations = e.uint(0) == SERVER;
        } else if e.is(&WP_FRACTIONAL_SCALE_V1) {
            self.update_scale(i, Some(e.uint(0) as f32 / 120.0));
        } else if e.is(&WL_SURFACE) {
            match e.opcode {
                wl_surface::ON_ENTER => w.outputs.extend(e.object(0)),
                wl_surface::ON_LEAVE => w.outputs.retain(|o| Some(*o) != e.object(0)),
                wl_surface::ON_PREFERRED_BUFFER_SCALE => {
                    w.preferred_scale = Some(e.int(0).clamp(1, 16));
                }
                _ => return,
            }
            self.update_scale(i, None);
        }
    }

    /// The scale that the displays need, or `exact` when the server says it.
    fn update_scale(&mut self, i: usize, exact: Option<f32>) {
        let w = &mut self.windows[i];
        if exact.is_none() && w.has_exact_scale() {
            return;
        }
        let on = |o: &&Output| w.outputs.contains(&o.proxy);
        let displays = self.outputs.iter().filter(on).map(|o| o.scale).max();
        let scale = exact.or(w.preferred_scale.or(displays).map(|s| s as f32));
        if let Some(scale) = scale.filter(|s| *s > 0.0)
            && w.rescale(scale)
            && w.configured
        {
            let (id, metrics) = (w.id, w.metrics);
            self.resized(id, metrics);
        }
    }

    fn resized(&mut self, id: WindowId, metrics: Metrics) {
        // Many may arrive at once; the last one counts.
        self.common
            .queue
            .retain(|item| !matches!(item, super::Item::Event(w, Event::Resized(_)) if *w == id));
        self.common.event(id, Event::Resized(metrics));
    }

    /// A token that lets another window or program get the focus. It says that the user asked for it, with a key or a click.
    fn activation_token(&mut self) -> Option<String> {
        let manager = self.globals.activation?;
        let seat = self.seat.as_ref()?;
        let c = &self.c;
        let opcode = xdg_activation_v1::GET_ACTIVATION_TOKEN;
        let token = c.create(manager, opcode, &XDG_ACTIVATION_TOKEN_V1, &[Arg::New]);
        // Mutter looks at it when the other program is ready, and forgets a key when the next one is released. It remembers which
        // window has the keyboard. Others want the latest.
        let serial = if self.globals.mutter && seat.serial == seat.typed {
            seat.focused
        } else {
            seat.serial
        };
        let args = [Arg::Uint(serial), Arg::Object(seat.proxy)];
        c.call(token, xdg_activation_token_v1::SET_SERIAL, &args);
        let focus = self.focus.or(self.windows.first().map(|w| w.id));
        if let Some(w) = focus.and_then(|id| self.window(id)) {
            c.call(
                token,
                xdg_activation_token_v1::SET_SURFACE,
                &[Arg::Object(w.surface)],
            );
        }
        c.call(token, xdg_activation_token_v1::COMMIT, &[]);
        let text = self.answer(token);
        self.c.end(token, xdg_activation_token_v1::DESTROY);
        text
    }

    /// The text in the first event of a new object. Servers send it at once.
    fn answer(&self, object: Proxy) -> Option<String> {
        self.c.round_trip();
        self.c.find(object, |e| e.text(0).map(str::to_owned))
    }

    /// The name of a window for the desktop's services.
    fn parent_name(&mut self, id: Option<WindowId>) -> String {
        let name = |handle: &str| format!("wayland:{handle}");
        let (Some(id), Some(exporter)) = (id, self.globals.exporter) else {
            return String::new();
        };
        let Some(w) = self.window(id) else {
            return String::new();
        };
        if let Some((_, handle)) = &w.exported {
            return name(handle);
        }
        let args = [Arg::New, Arg::Object(w.surface)];
        let opcode = zxdg_exporter_v2::EXPORT_TOPLEVEL;
        let exported = self.c.create(exporter, opcode, &ZXDG_EXPORTED_V2, &args);
        let Some(handle) = self.answer(exported) else {
            self.c.end(exported, zxdg_exported_v2::DESTROY);
            return String::new();
        };
        let parent = name(&handle);
        if let Some(w) = self.window_mut(id) {
            w.exported = Some((exported, handle));
        }
        parent
    }

    /// Time between two pictures of a window.
    fn period(&self, w: &WWindow) -> f64 {
        let on = self.outputs.iter().filter(|o| w.outputs.contains(&o.proxy));
        on.map(|o| o.period)
            .reduce(f64::min)
            .unwrap_or(1000.0 / 60.0)
    }
}

/// Whether to draw title bars even where the server would: to see on any desktop how they look on GNOME.
fn own_title_bars() -> bool {
    std::env::var_os("MOSAIC_TITLE_BAR").is_some_and(|v| v == "own")
}

/// A program that stops reading our text mustn't end this one, which is what the system does unless it is told otherwise.
fn ignore_broken_pipes() {
    // SAFETY: only changes how the process reacts to a signal. When something else handles it, that is put back.
    unsafe {
        let before = libc::signal(libc::SIGPIPE, libc::SIG_IGN);
        if before != libc::SIG_DFL && before != libc::SIG_ERR {
            libc::signal(libc::SIGPIPE, before);
        }
    }
}

impl Desktop for Wayland {
    fn theme_changed(&mut self) {
        for frame in self.windows.iter_mut().filter_map(|w| w.frame.as_mut()) {
            frame.changed();
        }
        let style = &self.common.portal.settings.style;
        if self.cursors.follow(&self.c, style) {
            self.update_cursor();
        }
    }

    fn descriptor(&self) -> i32 {
        self.c.descriptor()
    }

    fn pump(&mut self) -> Result<(), Error> {
        if !self.c.read() {
            return Err(self.c.error());
        }
        self.handle_events();
        self.data.pump(&self.c, &mut self.common.queue);
        self.common.retrieve(&mut self.data.keyed);
        Ok(())
    }

    fn flush(&mut self) -> bool {
        self.blocked = !self.c.flush();
        let now = now();
        self.c.has_events() || self.ready(now).is_some()
    }

    fn copy(&mut self, what: Rc<dyn Copied>) {
        self.write(Place::Clipboard, what);
    }

    fn read_types(&mut self, done: TypesDone) {
        self.read_clipboard_types(done);
    }

    fn read_as(&mut self, names: Vec<String>, done: Done) {
        self.read_clipboard_as(names, done);
    }

    fn transfers(&self) -> Vec<libc::pollfd> {
        self.data.transfers()
    }

    fn timers(&mut self, now: f64) -> Option<f64> {
        self.repeat_key(now);
        let key = self.seat.as_ref().and_then(input::Seat::deadline);
        // The server is slow to read: sending goes on in a moment.
        let send = self.blocked.then_some(now + 4.0);
        [key, send, self.data.deadline()]
            .into_iter()
            .flatten()
            .reduce(f64::min)
    }

    fn ready(&mut self, _now: f64) -> Option<WindowId> {
        let ready = |w: &&WWindow| {
            w.wants_frame
                && w.configured
                && (w.is_external() || w.buffers.has_free())
                && (w.urgent || w.callback.is_none())
        };
        self.windows.iter().find(ready).map(|w| w.id)
    }

    fn begin_frame(&mut self, id: WindowId) -> Option<Canvas> {
        let now = now();
        let i = self.windows.iter().position(|w| w.id == id)?;
        let period = self.period(&self.windows[i]);
        let (c, g) = (&self.c, &self.globals);
        let w = &mut self.windows[i];
        w.wants_frame = false;
        w.urgent = false;
        let Metrics {
            width,
            height,
            scale,
            ..
        } = w.metrics;
        // The picture that this one follows was shown when the last callback came.
        let next = w.refreshed + period;
        let mut canvas = Canvas {
            memory: None,
            previous: None,
            width,
            height,
            stride: 0,
            scale,
            age: 0,
            stale: Damage::ALL,
            time: if next > now { next } else { now + period },
        };
        if w.is_external() {
            w.prepare_external(c, g);
        } else {
            let drawing = w.buffers.acquire(c, g.shm, width, height)?;
            canvas.memory = Some(drawing.memory);
            canvas.previous = drawing.previous;
            canvas.stride = drawing.stride;
            canvas.age = drawing.age;
            canvas.stale = drawing.stale;
            w.drawing = drawing.slot;
        }
        Some(canvas)
    }

    fn end_frame(&mut self, id: WindowId, canvas: Canvas, damage: Damage) {
        let (c, g) = (&self.c, &self.globals);
        let Some(w) = self.windows.iter_mut().find(|w| w.id == id) else {
            return;
        };
        if canvas.memory.is_some() {
            // The first picture is all new, whatever the program says. New memory isn't, when the program could see the last frame.
            let known = canvas.age != 0 || canvas.previous.is_some();
            let damage = if w.buffers.has_picture() && known {
                damage
            } else {
                Damage::ALL
            };
            w.present(c, g, w.drawing, &damage);
        } else if damage.is_none() {
            // The program has shown nothing, but the time of the next frame was asked for.
            c.call(w.surface, wl_surface::COMMIT, &[]);
        }
        c.flush();
    }

    fn decorate(&mut self, app: &mut dyn App) {
        let (c, g) = (&self.c, &self.globals);
        let style = &self.common.portal.settings.style;
        for w in &mut self.windows {
            if !w.configured || !w.frame.as_ref().is_some_and(frame::Frame::is_dirty) {
                continue;
            }
            let look = frame::Look {
                title: &w.options.title,
                buttons: &w.title_buttons(&style.buttons),
                metrics: w.metrics,
                dark: self.common.appearance.dark,
                high_contrast: self.common.appearance.high_contrast,
                active: w.states.active,
                maximized: w.states.maximized,
                free: w.states.free(),
            };
            if let Some(frame) = &mut w.frame {
                frame.draw(c, g.shm, app, look);
            }
            // It appears together with the next picture, or alone when there is none.
            if !w.wants_frame {
                w.commit(c, g);
            }
        }
    }

    #[cfg(feature = "accessibility")]
    fn units(&self, id: WindowId) -> (f32, f32) {
        self.window(id)
            .map_or((1.0, 0.0), |w| (w.metrics.scale, w.bar()))
    }

    fn finish(&mut self) {
        for w in std::mem::take(&mut self.windows) {
            w.destroy(&self.c);
        }
        self.c.round_trip();
        self.hand_over_copy();
    }
}

impl Backend for Wayland {
    fn open_window(&mut self, options: WindowOptions) -> Result<WindowId, Error> {
        let id = self.common.window_id();
        let parent = options
            .parent
            .and_then(|p| self.window(p))
            .map(|w| w.toplevel);
        // A guess until the server says more: that of a window that is open, or of the largest display.
        let displays = self.outputs.iter().map(|o| o.scale).max().unwrap_or(1) as f32;
        let scale = self.windows.last().map_or(displays, |w| w.metrics.scale);
        let options_of_app = &self.common.options;
        let window = WWindow::create(
            &self.c,
            &self.globals,
            id,
            options_of_app,
            options,
            parent,
            scale,
        );
        self.windows.push(window);
        Ok(id)
    }

    fn close_window(&mut self, id: WindowId) {
        if let Some(i) = self.windows.iter().position(|w| w.id == id) {
            let w = self.windows.remove(i);
            if let Some(seat) = &mut self.seat {
                seat.surface_gone(w.surface);
                for surface in w.frame.iter().flat_map(frame::Frame::surfaces) {
                    seat.surface_gone(surface);
                }
                if seat.focus == Some(id) {
                    seat.focus = None;
                }
            }
            w.destroy(&self.c);
            self.focus.take_if(|focus| *focus == id);
        }
    }

    fn windows(&self) -> Vec<WindowId> {
        self.windows.iter().map(|w| w.id).collect()
    }

    fn metrics(&self, id: WindowId) -> Option<Metrics> {
        self.window(id).map(|w| w.metrics)
    }

    fn state(&self, id: WindowId) -> WindowState {
        self.window(id)
            .map_or_else(WindowState::default, |w| w.states.state())
    }

    fn set_title(&mut self, id: WindowId, title: &str) {
        let c = &self.c;
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
            w.set_title(c, title);
        }
    }

    fn set_size(&mut self, id: WindowId, size: Size) {
        let c = &self.c;
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id)
            && w.set_size(c, size)
        {
            let metrics = w.metrics;
            self.resized(id, metrics);
        }
    }

    fn set_limits(&mut self, id: WindowId, min: Option<Size>, max: Option<Size>) {
        let c = &self.c;
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
            (w.options.min_size, w.options.max_size) = (min, max);
            w.send_limits(c);
            w.commit(c, &self.globals);
        }
    }

    fn set_maximized(&mut self, id: WindowId, on: bool) {
        if let Some(w) = self.window(id) {
            w.request_maximized(&self.c, on);
        }
    }

    fn set_fullscreen(&mut self, id: WindowId, on: bool) {
        if let Some(w) = self.window(id) {
            if on {
                self.c
                    .call(w.toplevel, xdg_toplevel::SET_FULLSCREEN, &[Arg::Null]);
            } else {
                self.c.call(w.toplevel, xdg_toplevel::UNSET_FULLSCREEN, &[]);
            }
        }
    }

    fn minimize(&mut self, id: WindowId) {
        if let Some(w) = self.window(id) {
            self.c.call(w.toplevel, xdg_toplevel::SET_MINIMIZED, &[]);
        }
    }

    fn focus(&mut self, id: WindowId) {
        let (Some(activation), Some(surface)) =
            (self.globals.activation, self.window(id).map(|w| w.surface))
        else {
            return;
        };
        // The desktop gives one with a click on a notification.
        let given = self.common.token.take();
        if let Some(token) = given.or_else(|| self.activation_token()) {
            let args = [Arg::Text(&window::text(&token)), Arg::Object(surface)];
            self.c.call(activation, xdg_activation_v1::ACTIVATE, &args);
        }
    }

    fn start_move(&mut self, id: WindowId) {
        if let Some(i) = self.windows.iter().position(|w| w.id == id) {
            self.drag_window(i, None);
            self.cancel_pointer(id);
        }
    }

    fn start_resize(&mut self, id: WindowId, edge: Edge) {
        if let Some(i) = self.windows.iter().position(|w| w.id == id) {
            self.drag_window(i, Some(edge));
            self.cancel_pointer(id);
        }
    }

    fn request_frame(&mut self, id: WindowId) {
        if let Some(w) = self.window_mut(id) {
            w.wants_frame = true;
        }
    }

    fn set_presentation(&mut self, id: WindowId, presentation: Presentation) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
            w.options.presentation = presentation;
            w.wants_frame = true;
            // The time of the next frame was asked for together with a picture that didn't come.
            w.urgent = true;
        }
    }

    fn raw_window(&self, id: WindowId) -> Option<RawWindow> {
        let surface = NonNull::new(self.window(id)?.surface.as_ptr())?;
        let display = NonNull::new(self.c.display.as_ptr())?;
        Some(RawWindow {
            window: RawWindowHandle::Wayland(WaylandWindowHandle::new(surface)),
            display: RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display)),
        })
    }

    fn wake_at(&mut self, time: Option<f64>) {
        self.common.wake_at = time;
    }

    fn waker(&self) -> Waker {
        Waker(self.common.wake.clone())
    }

    #[cfg(feature = "gpu")]
    fn is_wayland(&self) -> bool {
        true
    }

    fn quit(&mut self) {
        self.common.quit = true;
    }

    fn set_cursor(&mut self, id: WindowId, cursor: Cursor) {
        let over = self.seat.as_ref().and_then(input::Seat::pointer_surface);
        if let Some(w) = self.window_mut(id)
            && w.cursor != cursor
        {
            w.cursor = cursor;
            if over == Some(w.surface) {
                self.update_cursor();
            }
        }
    }

    fn set_text_input(&mut self, id: WindowId, input: Option<TextInput>) {
        if let Some(w) = self.window_mut(id) {
            w.text_input = input;
            self.update_text_input();
        }
    }

    fn read_clipboard(&mut self, request: RequestId) {
        self.read_text(Place::Clipboard, request);
    }

    fn write_clipboard(&mut self, text: &str) {
        self.write_text(Place::Clipboard, text);
    }

    fn read_primary(&mut self, request: RequestId) {
        if self.common.pastes_primary() {
            self.read_text(Place::Primary, request);
        } else {
            self.common.notice(Notice::Clipboard(request, None));
        }
    }

    fn write_primary(&mut self, text: &str) {
        // Nothing happens when the program hasn't asked for this, because the server hasn't been asked either.
        self.write_text(Place::Primary, text);
    }

    fn open_url(&mut self, url: &str) -> bool {
        let token = self.activation_token();
        let parent = self.parent_name(self.focus);
        self.common.portal.open_url(&parent, url, token.as_deref())
    }

    fn open_dialog(&mut self, window: Option<WindowId>, request: RequestId, dialog: Dialog) {
        let parent = self.parent_name(window);
        self.common.portal.open_dialog(&parent, request, dialog);
    }

    fn common(&mut self) -> &mut Common {
        &mut self.common
    }

    fn appearance(&self) -> Appearance {
        self.common.appearance.clone()
    }

    #[cfg(feature = "accessibility")]
    fn accessibility_active(&self, window: WindowId) -> bool {
        self.common.access.is_active(window)
    }

    #[cfg(feature = "accessibility")]
    fn update_accessibility(&mut self, window: WindowId, update: accesskit::TreeUpdate) {
        self.common.access.update(window, update);
    }
}
