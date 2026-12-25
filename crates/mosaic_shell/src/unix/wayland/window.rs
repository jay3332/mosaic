//! Windows of Wayland.

use std::ffi::CString;

use super::Globals;
use super::buffer::Buffers;
use super::ffi::{Arg, Connection, Proxy};
use super::frame::{BAR, Frame, LEAST_WIDTH, Sides};
use super::protocol::*;
use crate::event::WindowState;
use crate::geometry::{Damage, Metrics, Size};
use crate::options::{Cursor, Options, Presentation, TextInput, WindowId, WindowOptions};
use crate::platform::settings::{TitleButton, TitleButtons};

/// States of a window as the server names them in `xdg_toplevel.configure`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct States {
    pub(super) maximized: bool,
    pub(super) fullscreen: bool,
    pub(super) active: bool,
    /// The edges that touch another window or the end of the screen.
    pub(super) tiled: Sides,
    pub(super) suspended: bool,
    /// The user is dragging an edge.
    resizing: bool,
}

impl Default for States {
    fn default() -> Self {
        Self {
            maximized: false,
            fullscreen: false,
            active: false,
            tiled: Sides::all(false),
            suspended: false,
            resizing: false,
        }
    }
}

impl States {
    pub(super) fn from_list(list: &[u32]) -> Self {
        let mut states = Self::default();
        for state in list {
            match state {
                1 => states.maximized = true,
                2 => states.fullscreen = true,
                3 => states.resizing = true,
                4 => states.active = true,
                5 => states.tiled.left = true,
                6 => states.tiled.right = true,
                7 => states.tiled.top = true,
                8 => states.tiled.bottom = true,
                9 => states.suspended = true,
                _ => {}
            }
        }
        states
    }

    /// Whether the server decides about the size, because the window fills a part of the screen.
    pub(super) fn fills(self) -> bool {
        self.maximized || self.fullscreen || self.tiled != Sides::all(false)
    }

    /// What the program hears of it. Tiled is something else: such a window can still be maximized, and in some desktops all of them are tiled.
    pub(super) fn state(self) -> WindowState {
        WindowState {
            maximized: self.maximized && !self.fullscreen,
            fullscreen: self.fullscreen,
            hidden: self.suspended,
        }
    }

    /// The edges with a shadow, which the user can drag.
    pub(super) fn free(self) -> Sides {
        let free = !self.maximized && !self.fullscreen;
        Sides {
            left: free && !self.tiled.left,
            right: free && !self.tiled.right,
            top: free && !self.tiled.top,
            bottom: free && !self.tiled.bottom,
        }
    }
}

/// What the server can do with a window, as in `xdg_toplevel.wm_capabilities`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Abilities {
    maximize: bool,
    minimize: bool,
}

impl Abilities {
    pub(super) fn from_list(list: &[u32]) -> Self {
        Self {
            maximize: list.contains(&2),
            minimize: list.contains(&4),
        }
    }
}

pub(super) struct WWindow {
    pub(super) id: WindowId,
    pub(super) surface: Proxy,
    xdg_surface: Proxy,
    pub(super) toplevel: Proxy,
    decoration: Option<Proxy>,
    viewport: Option<Proxy>,
    fractional: Option<Proxy>,
    pub(super) options: WindowOptions,
    pub(super) metrics: Metrics,
    pub(super) states: States,
    /// Older servers don't say it.
    pub(super) abilities: Abilities,
    /// The largest size that makes sense, with the title bar. Zero when it isn't known.
    pub(super) bounds: Size,
    /// What the server asked for since the last `xdg_surface.configure`.
    pub(super) pending: Option<(Size, States)>,
    /// To be acknowledged with the next picture.
    ack: Option<u32>,
    pub(super) configured: bool,
    /// The size to go back to from maximized and full screen.
    floating: Size,
    pub(super) wants_frame: bool,
    /// The next frame can't wait for the display: the window has just appeared or was resized.
    pub(super) urgent: bool,
    /// Comes when the display is ready for another frame.
    pub(super) callback: Option<Proxy>,
    /// When it came last.
    pub(super) refreshed: f64,
    /// For the desktop's services: what they know the window by.
    pub(super) exported: Option<(Proxy, String)>,
    pub(super) buffers: Buffers,
    pub(super) frame: Option<Frame>,
    /// Wanted, and whether the server draws it.
    pub(super) server_decorations: bool,
    /// The displays it is on.
    pub(super) outputs: Vec<Proxy>,
    /// The scale that servers without fractional ones recommend.
    pub(super) preferred_scale: Option<i32>,
    /// The buffer that is being drawn.
    pub(super) drawing: usize,
    pub(super) cursor: Cursor,
    pub(super) text_input: Option<TextInput>,
    /// The size and the frame that the server knows about.
    sent: Option<(Size, f32, bool)>,
    mapped: bool,
}

impl WWindow {
    pub(super) fn create(
        c: &Connection,
        g: &Globals,
        id: WindowId,
        app: &Options,
        options: WindowOptions,
        parent: Option<Proxy>,
        scale: f32,
    ) -> Self {
        let surface = c.create(
            g.compositor,
            wl_compositor::CREATE_SURFACE,
            &WL_SURFACE,
            &[Arg::New],
        );
        let on_surface = [Arg::New, Arg::Object(surface)];
        let xdg_surface = c.create(
            g.wm_base,
            xdg_wm_base::GET_XDG_SURFACE,
            &XDG_SURFACE,
            &on_surface,
        );
        let toplevel = c.create(
            xdg_surface,
            xdg_surface::GET_TOPLEVEL,
            &XDG_TOPLEVEL,
            &[Arg::New],
        );
        let fractional = g
            .fractional_scale
            .filter(|_| g.viewporter.is_some())
            .map(|manager| {
                c.create(
                    manager,
                    wp_fractional_scale_manager_v1::GET_FRACTIONAL_SCALE,
                    &WP_FRACTIONAL_SCALE_V1,
                    &on_surface,
                )
            });
        let viewport = g
            .viewporter
            .map(|v| c.create(v, wp_viewporter::GET_VIEWPORT, &WP_VIEWPORT, &on_surface));
        let decoration = g.decorations.map(|manager| {
            let on_toplevel = [Arg::New, Arg::Object(toplevel)];
            let decoration = c.create(
                manager,
                zxdg_decoration_manager_v1::GET_TOPLEVEL_DECORATION,
                &ZXDG_TOPLEVEL_DECORATION_V1,
                &on_toplevel,
            );
            // Drawn by the program, or by the server.
            let mode = if options.decorations { 2 } else { 1 };
            c.call(
                decoration,
                zxdg_toplevel_decoration_v1::SET_MODE,
                &[Arg::Uint(mode)],
            );
            decoration
        });
        let title = text(&options.title);
        c.call(toplevel, xdg_toplevel::SET_TITLE, &[Arg::Text(&title)]);
        if !app.id.is_empty() {
            c.call(
                toplevel,
                xdg_toplevel::SET_APP_ID,
                &[Arg::Text(&text(&app.id))],
            );
        }
        if let Some(parent) = parent {
            c.call(toplevel, xdg_toplevel::SET_PARENT, &[Arg::Object(parent)]);
        }
        if options.maximized {
            c.call(toplevel, xdg_toplevel::SET_MAXIMIZED, &[]);
        }
        if options.fullscreen {
            c.call(toplevel, xdg_toplevel::SET_FULLSCREEN, &[Arg::Null]);
        }
        let floating = Size::new(
            options.size.width.round().max(1.0),
            options.size.height.round().max(1.0),
        );
        let mut this = Self {
            id,
            surface,
            xdg_surface,
            toplevel,
            decoration,
            viewport,
            fractional,
            metrics: metrics(floating, scale),
            states: States::default(),
            abilities: Abilities {
                maximize: true,
                minimize: true,
            },
            bounds: Size::default(),
            pending: None,
            ack: None,
            configured: false,
            floating,
            wants_frame: true,
            urgent: true,
            callback: None,
            refreshed: 0.0,
            exported: None,
            buffers: Buffers::new(options.transparent),
            frame: None,
            // Until the server says otherwise.
            server_decorations: decoration.is_some(),
            outputs: Vec::new(),
            preferred_scale: None,
            drawing: 0,
            cursor: Cursor::Arrow,
            text_input: None,
            sent: None,
            mapped: false,
            options,
        };
        this.update_frame(c, g);
        this.send_limits(c);
        // Without a buffer: this asks for the first size.
        c.call(surface, wl_surface::COMMIT, &[]);
        this
    }

    /// Whether the server says the scale instead of leaving it to the displays' whole numbers.
    pub(super) fn has_exact_scale(&self) -> bool {
        self.fractional.is_some()
    }

    pub(super) fn is_external(&self) -> bool {
        self.options.presentation == Presentation::External
    }

    /// Whether we have to draw a title bar.
    fn needs_frame(&self) -> bool {
        self.options.decorations && !self.server_decorations && !self.states.fullscreen
    }

    /// Makes or removes the title bar and the edges.
    pub(super) fn update_frame(&mut self, c: &Connection, g: &Globals) {
        match (self.needs_frame(), self.frame.is_some()) {
            (true, false) => {
                if let Some(subcompositor) = g.subcompositor {
                    let resizable = self.options.resizable;
                    let frame = Frame::new(c, g, subcompositor, self.surface, resizable);
                    self.frame = Some(frame);
                }
            }
            (false, true) => {
                if let Some(frame) = self.frame.take() {
                    frame.destroy(c);
                }
            }
            _ => {}
        }
    }

    /// The buttons that this window can have, of those that the user wants.
    pub(super) fn title_buttons(&self, wanted: &TitleButtons) -> TitleButtons {
        let works = |button: &TitleButton| match button {
            TitleButton::Minimize => self.abilities.minimize,
            TitleButton::Maximize => self.abilities.maximize && self.options.resizable,
            TitleButton::Close => true,
        };
        let side = |buttons: &[TitleButton]| buttons.iter().copied().filter(works).collect();
        TitleButtons {
            left: side(&wanted.left),
            right: side(&wanted.right),
        }
    }

    /// Height of our title bar.
    pub(super) fn bar(&self) -> f32 {
        if self.frame.is_some() { BAR } else { 0.0 }
    }

    /// Follows what the server asked for. Returns whether the size changed and whether the state did.
    pub(super) fn configure(&mut self, c: &Connection, g: &Globals, serial: u32) -> (bool, bool) {
        let first = !self.configured;
        self.configured = true;
        self.ack = Some(serial);
        let (asked, states) = self
            .pending
            .take()
            .unwrap_or((Size::default(), self.states));
        let old = self.states;
        self.states = states;
        self.update_frame(c, g);
        let bar = self.bar();
        // A tiled window may get less than the title bar needs.
        let mut size = Size::new(asked.width, (asked.height - bar).max(1.0));
        // Zero leaves the choice to us.
        if asked.width <= 0.0 || asked.height <= 0.0 {
            size = if first && self.options.resizable {
                self.within_bounds(self.floating)
            } else if old.fills() {
                self.floating
            } else {
                self.metrics.size
            };
        }
        if !states.fills() {
            size = self.limited(size, self.metrics.scale);
            self.floating = size;
        }
        let resized = self.resize(size, self.metrics.scale);
        if !resized && !first {
            // Nothing to wait for.
            self.commit(c, g);
        }
        if let Some(frame) = &mut self.frame {
            frame.changed();
        }
        if first || resized || (old.suspended && !states.suspended) {
            self.wants_frame = true;
            self.urgent = true;
        }
        (resized || first, old.state() != states.state())
    }

    /// As much of a size as fits on the screen.
    fn within_bounds(&self, size: Size) -> Size {
        let within = |v: f32, bound: f32| {
            if bound > 0.0 {
                v.min(bound.max(1.0))
            } else {
                v
            }
        };
        let bar = if self.bounds.height > 0.0 {
            self.bar()
        } else {
            0.0
        };
        Size::new(
            within(size.width, self.bounds.width),
            within(size.height, self.bounds.height - bar),
        )
    }

    /// The nearest size that the window can have at a scale.
    fn limited(&self, size: Size, scale: f32) -> Size {
        let min = self.options.min_size.unwrap_or(Size::new(1.0, 1.0));
        let max = self
            .options
            .max_size
            .unwrap_or(Size::new(f32::MAX, f32::MAX));
        let least = self.least_width();
        // One that can't be resized may have no space for more or less.
        let step = if self.options.resizable {
            whole_step(scale)
        } else {
            1.0
        };
        let one = |v: f32, min: f32, max: f32| {
            let v = v.min(max).max(min);
            // While an edge is dragged, what the server says is the most.
            let near = if self.states.resizing {
                (v / step).floor()
            } else {
                (v / step).round()
            } * step;
            let near = if near > max { near - step } else { near };
            if near < min { near + step } else { near }
        };
        Size::new(
            one(size.width, min.width.max(least), max.width),
            one(size.height, min.height.max(1.0), max.height),
        )
    }

    /// What the title bar needs.
    fn least_width(&self) -> f32 {
        if self.frame.is_some() {
            LEAST_WIDTH
        } else {
            1.0
        }
    }

    /// Follows the display to another scale. True if something is different.
    pub(super) fn rescale(&mut self, scale: f32) -> bool {
        let size = self.metrics.size;
        let free = self.configured && !self.states.fills();
        let size = if free {
            self.limited(size, scale)
        } else {
            size
        };
        self.resize(size, scale)
    }

    /// Changes the size or the scale. True if something is different.
    pub(super) fn resize(&mut self, size: Size, scale: f32) -> bool {
        let new = metrics(size, scale);
        if new == self.metrics {
            return false;
        }
        self.metrics = new;
        self.wants_frame = true;
        self.urgent = true;
        if let Some(frame) = &mut self.frame {
            frame.changed();
        }
        true
    }

    /// The program asks for another size.
    pub(super) fn set_size(&mut self, c: &Connection, size: Size) -> bool {
        let size = Size::new(size.width.round(), size.height.round());
        self.options.size = size;
        self.floating = self.limited(size, self.metrics.scale);
        self.send_limits(c);
        !self.states.fills() && self.configured && self.resize(self.floating, self.metrics.scale)
    }

    pub(super) fn send_limits(&self, c: &Connection) {
        let bar = self.bar();
        let least = self.least_width();
        let whole = |s: Size| {
            let height = s.height.max(1.0) + bar;
            [s.width.max(least).ceil() as i32, height.ceil() as i32]
        };
        let fixed = (!self.options.resizable).then_some(self.options.size);
        let min = self.options.min_size;
        let min = min.or(self.frame.is_some().then_some(Size::new(least, 1.0)));
        // Zero means that there is none.
        let min = fixed.or(min).map_or([0; 2], whole);
        // The server ends programs that want more at least than at most.
        let max = fixed.or(self.options.max_size).map_or([0; 2], |max| {
            let max = whole(max);
            [max[0].max(min[0]), max[1].max(min[1])]
        });
        c.call(
            self.toplevel,
            xdg_toplevel::SET_MIN_SIZE,
            &min.map(Arg::Int),
        );
        c.call(
            self.toplevel,
            xdg_toplevel::SET_MAX_SIZE,
            &max.map(Arg::Int),
        );
    }

    /// Everything that has to be there with the picture: asks for the next frame's time, says what the size means, and acknowledges it.
    pub(super) fn prepare(&mut self, c: &Connection, g: &Globals) {
        if self.callback.is_none() {
            self.callback =
                Some(c.create(self.surface, wl_surface::FRAME, &WL_CALLBACK, &[Arg::New]));
        }
        if let Some(serial) = self.ack.take() {
            c.call(
                self.xdg_surface,
                xdg_surface::ACK_CONFIGURE,
                &[Arg::Uint(serial)],
            );
        }
        let Metrics { size, scale, .. } = self.metrics;
        let sent = Some((size, scale, self.frame.is_some()));
        if self.sent == sent {
            return;
        }
        self.sent = sent;
        let (w, h) = (size.width as i32, size.height as i32);
        if let Some(viewport) = self.viewport {
            c.call(
                viewport,
                wp_viewport::SET_DESTINATION,
                &[Arg::Int(w), Arg::Int(h)],
            );
        } else if c.version(self.surface) >= 3 {
            c.call(
                self.surface,
                wl_surface::SET_BUFFER_SCALE,
                &[Arg::Int(scale as i32)],
            );
        }
        let bar = self.bar() as i32;
        let geometry = [Arg::Int(0), Arg::Int(-bar), Arg::Int(w), Arg::Int(h + bar)];
        c.call(
            self.xdg_surface,
            xdg_surface::SET_WINDOW_GEOMETRY,
            &geometry,
        );
        self.send_limits(c);
        if !self.options.transparent {
            // The server needn't draw what is behind.
            let region = c.create(
                g.compositor,
                wl_compositor::CREATE_REGION,
                &WL_REGION,
                &[Arg::New],
            );
            c.call(
                region,
                wl_region::ADD,
                &[Arg::Int(0), Arg::Int(0), Arg::Int(w), Arg::Int(h)],
            );
            c.call(
                self.surface,
                wl_surface::SET_OPAQUE_REGION,
                &[Arg::Object(region)],
            );
            c.end(region, wl_region::DESTROY);
        }
    }

    /// Makes changes without a new picture take effect.
    pub(super) fn commit(&mut self, c: &Connection, g: &Globals) {
        if self.mapped {
            // A new size needs a new picture, which will take care of it.
            if self
                .sent
                .is_none_or(|s| (s.0, s.1) == (self.metrics.size, self.metrics.scale))
            {
                self.prepare(c, g);
            }
            c.call(self.surface, wl_surface::COMMIT, &[]);
        }
    }

    /// Shows a picture.
    pub(super) fn present(&mut self, c: &Connection, g: &Globals, slot: usize, damage: &Damage) {
        self.prepare(c, g);
        let (width, height) = (self.metrics.width, self.metrics.height);
        let damage = damage.clipped(width, height);
        if let Some(buffer) = self.buffers.present(c, slot, damage) {
            attach(c, self.surface, buffer, &damage, width, height);
        }
        c.call(self.surface, wl_surface::COMMIT, &[]);
        self.mapped = true;
    }

    /// The program is about to commit the surface itself, with a GPU.
    pub(super) fn prepare_external(&mut self, c: &Connection, g: &Globals) {
        self.prepare(c, g);
        self.mapped = true;
    }

    pub(super) fn set_title(&mut self, c: &Connection, title: &str) {
        if self.options.title != title {
            title.clone_into(&mut self.options.title);
            c.call(
                self.toplevel,
                xdg_toplevel::SET_TITLE,
                &[Arg::Text(&text(title))],
            );
            if let Some(frame) = &mut self.frame {
                frame.changed();
            }
        }
    }

    pub(super) fn owns(&self, object: Proxy) -> bool {
        let own = [self.surface, self.xdg_surface, self.toplevel].map(Some);
        own.contains(&Some(object))
            || [self.decoration, self.fractional, self.callback].contains(&Some(object))
    }

    pub(super) fn request_maximized(&self, c: &Connection, on: bool) {
        let opcode = if on {
            xdg_toplevel::SET_MAXIMIZED
        } else {
            xdg_toplevel::UNSET_MAXIMIZED
        };
        c.call(self.toplevel, opcode, &[]);
    }

    pub(super) fn destroy(mut self, c: &Connection) {
        if let Some(frame) = self.frame.take() {
            frame.destroy(c);
        }
        if let Some(callback) = self.callback {
            c.destroy(callback);
        }
        if let Some((exported, _)) = self.exported {
            c.end(exported, zxdg_exported_v2::DESTROY);
        }
        if let Some(decoration) = self.decoration {
            c.end(decoration, zxdg_toplevel_decoration_v1::DESTROY);
        }
        if let Some(fractional) = self.fractional {
            c.end(fractional, wp_fractional_scale_v1::DESTROY);
        }
        if let Some(viewport) = self.viewport {
            c.end(viewport, wp_viewport::DESTROY);
        }
        c.end(self.toplevel, xdg_toplevel::DESTROY);
        c.end(self.xdg_surface, xdg_surface::DESTROY);
        c.end(self.surface, wl_surface::DESTROY);
        self.buffers.destroy(c);
    }
}

/// The smallest logical length that is a whole number of the display's pixels. A window can begin at a part of a pixel, and depending on where that is,
/// the server squeezes or stretches a picture whose size was rounded, which blurs it. Where it would take too long steps, it is 1.
fn whole_step(scale: f32) -> f32 {
    // The protocol has scales in parts of 120.
    let parts = (scale * 120.0).round() as u32;
    let step = (1..=5).find(|step| (parts * step).is_multiple_of(120));
    step.unwrap_or(1) as f32
}

fn metrics(size: Size, scale: f32) -> Metrics {
    let pixels = |v: f32| (v * scale).round().max(1.0) as u32;
    Metrics {
        size,
        ..Metrics::from_pixels(pixels(size.width), pixels(size.height), scale)
    }
}

/// Gives a surface its next picture, and says where it differs from the last one.
pub(super) fn attach(
    c: &Connection,
    surface: Proxy,
    buffer: Proxy,
    damage: &Damage,
    width: u32,
    height: u32,
) {
    c.call(
        surface,
        wl_surface::ATTACH,
        &[Arg::Object(buffer), Arg::Int(0), Arg::Int(0)],
    );
    if c.version(surface) >= 4 {
        for r in damage.rects() {
            let args = [
                Arg::Int(r.x),
                Arg::Int(r.y),
                Arg::Int(r.width),
                Arg::Int(r.height),
            ];
            c.call(surface, wl_surface::DAMAGE_BUFFER, &args);
        }
    } else {
        let args = [
            Arg::Int(0),
            Arg::Int(0),
            Arg::Int(width as i32),
            Arg::Int(height as i32),
        ];
        c.call(surface, wl_surface::DAMAGE, &args);
    }
}

/// Text for the server, without zero bytes inside.
pub(super) fn text(text: &str) -> CString {
    // Longer titles don't fit into a message.
    let mut end = text.len().min(2000);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    CString::new(text[..end].replace('\0', "")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states() {
        let s = States::from_list(&[4, 5, 99]);
        assert!(s.active && s.tiled.left && s.fills() && !s.maximized);
        let free = s.free();
        assert!(!free.left && free.right && free.top && free.bottom);
        assert!(!States::from_list(&[4]).fills());
        assert!(!States::from_list(&[4, 1]).free().right);
        assert!(!s.state().maximized && States::from_list(&[1, 5]).state().maximized);
        let both = States::from_list(&[1, 2]).state();
        assert!(both.fullscreen && !both.maximized);
    }

    #[test]
    fn sizes_with_whole_pixels() {
        let steps = [1.0, 1.25, 1.5, 1.75, 2.0, 1.2, 2.25, 1.1, 3.0];
        assert_eq!(
            steps.map(whole_step),
            [1.0, 4.0, 2.0, 4.0, 1.0, 5.0, 4.0, 1.0, 1.0]
        );
    }

    #[test]
    fn abilities() {
        let all = Abilities::from_list(&[1, 2, 3, 4]);
        assert!(all.maximize && all.minimize);
        let few = Abilities::from_list(&[3]);
        assert!(!few.maximize && !few.minimize);
    }

    #[test]
    fn long_titles_are_cut_between_characters() {
        let long = "ä".repeat(3000);
        assert_eq!(text(&long).as_bytes().len(), 2000);
        assert_eq!(text(&format!("a{long}")).as_bytes().len(), 1999);
        assert_eq!(text("a\0b").as_bytes(), b"ab");
    }

    #[test]
    fn fractional_sizes_are_rounded() {
        let m = metrics(Size::new(101.0, 51.0), 1.5);
        assert_eq!((m.width, m.height), (152, 77));
        assert_eq!(m.size, Size::new(101.0, 51.0));
    }
}
