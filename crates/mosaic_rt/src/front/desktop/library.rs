//! Windows for the instances of a library: `mosaic_open_window` and `mosaic_run` of `mosaic/view.h`.

use mosaic_scene::Size;
use mosaic_shell::{Event, Metrics, Shell, WindowId, WindowOptions};

use super::{Program, appearance_of};
use crate::embed;
use crate::turns;

impl Program {
    /// Opens the windows that were asked for before.
    pub(super) fn start_library(&mut self, cx: &mut Shell) {
        turns::pass_time(cx.now());
        let appearance = appearance_of(cx);
        embed::set_appearance(appearance);
        turns::appearance(appearance);
        self.follow(cx);
        if self.views.is_empty() {
            cx.quit();
        }
    }

    /// Something is about to happen to a window. What was set until now comes first.
    pub(super) fn before(&mut self, cx: &mut Shell, window: WindowId, event: &Event) {
        if let Event::Resized(metrics) = event {
            self.tell_size(window, metrics);
        }
        self.follow(cx);
    }

    fn tell_size(&mut self, window: WindowId, metrics: &Metrics) {
        if let Some(item) = self.view(window).and_then(|view| view.item) {
            let size = Size::new(metrics.size.width, metrics.size.height);
            embed::sized(item, size, metrics.scale);
        }
    }

    /// Makes, changes and removes what the other program wants, with the windows.
    pub(super) fn follow(&mut self, cx: &mut Shell) {
        if !self.is_library || !embed::follow() {
            return;
        }
        for wanted in embed::windows() {
            let there = self
                .views
                .iter()
                .find(|view| view.item == Some(wanted.item));
            let there = there.map(|view| view.window);
            match (wanted.open, there) {
                (None, Some(window)) => self.close(cx, window),
                (Some((title, _)), Some(window)) => cx.set_title(window, &title),
                (Some((title, size)), None) if embed::is_there(wanted.item) => {
                    self.open_for(cx, wanted.item, title, size);
                }
                _ => {}
            }
        }
        for at in (0..self.views.len()).rev() {
            let (window, Some(item)) = (self.views[at].window, self.views[at].item) else {
                continue;
            };
            if embed::is_there(item) {
                let place = embed::place_of(item);
                if std::mem::replace(&mut self.views[at].place, place) != place {
                    cx.request_frame(window);
                }
            } else {
                self.close(cx, window);
            }
        }
    }

    fn open_for(&mut self, cx: &mut Shell, item: *mut embed::Item, title: String, size: Size) {
        let usual = WindowOptions::default();
        let or = |wanted: f32, usual: f32| if wanted > 0.0 { wanted } else { usual };
        let (width, height) = (
            or(size.width, usual.size.width),
            or(size.height, usual.size.height),
        );
        let options = WindowOptions {
            title,
            size: mosaic_shell::Size::new(width, height),
            ..usual
        };
        let window = match self.open_window(cx, options, 0) {
            Ok(view) => {
                view.item = Some(item);
                view.window
            }
            Err(error) => {
                if self.views.is_empty() {
                    *self.failed.borrow_mut() = Some(error);
                } else {
                    crate::stop::warn("platform.window", &error);
                }
                return;
            }
        };
        self.tell_size(window, &cx.metrics(window));
        cx.request_frame(window);
    }
}
