//! Connects a scene with the terminal, as whatever runs Mosaic programs does.

use mosaic_abi::NodeKind;
use mosaic_scene::{Host, Input, Key, NamedKey, Scene};
use mosaic_tui::{App, Event, Notice, RequestId, Shell, Target};

use super::{DARK, LIGHT, Look};

/// What an example has to say.
pub trait Program: Host {
    /// Makes the views.
    fn start(&mut self, scene: &mut Scene, look: &'static Look);

    /// A key that no view has used. Returns whether the program did.
    fn key(&mut self, scene: &mut Scene, key: &Key) -> bool;

    /// It has done what it is for.
    fn is_done(&self) -> bool;
}

/// A program and its scene.
pub struct Window<P> {
    pub program: P,
    scene: Option<Scene>,
    paste: Option<RequestId>,
}

impl<P: Program> Window<P> {
    pub fn new(program: P) -> Self {
        Self {
            program,
            scene: None,
            paste: None,
        }
    }

    /// Makes everything again: for the first time, or with other colors.
    fn make(&mut self, cx: &mut Shell) {
        let mut scene = Scene::new(cx.fonts());
        scene.set_reduced_motion(cx.appearance().reduced_motion);
        let look = if cx.appearance().dark { &DARK } else { &LIGHT };
        self.program.start(&mut scene, look);
        self.scene = Some(scene);
    }

    fn input(&mut self, cx: &mut Shell, input: Input) -> bool {
        let Some(scene) = &mut self.scene else {
            return false;
        };
        let key = match &input {
            Input::Key { key, .. } => Some(key.clone()),
            _ => None,
        };
        let mut is_used = scene.input(input, &mut self.program);
        if let Some(key) = key.filter(|_| !is_used) {
            // What types goes to the field with the focus. What it types comes next.
            let types = key.named == NamedKey::Character && !key.command && !key.modifiers.alt;
            let is_typing = types
                && scene
                    .focused()
                    .is_some_and(|n| scene.kind(n) == Some(NodeKind::TextInput));
            is_used = !is_typing && self.program.key(scene, &key);
        }
        self.paste = cx.answer(scene.take_asks()).or(self.paste);
        if self.program.is_done() {
            cx.quit();
        }
        cx.request_frame();
        is_used
    }
}

impl<P: Program> App for Window<P> {
    fn start(&mut self, cx: &mut Shell) {
        self.make(cx);
    }

    fn event(&mut self, cx: &mut Shell, event: Event) -> bool {
        match event {
            Event::Input(input) => self.input(cx, input),
            Event::CloseRequested => {
                cx.quit();
                true
            }
        }
    }

    fn frame(&mut self, cx: &mut Shell, mut target: Target<'_>) {
        if let Some(scene) = &mut self.scene {
            let frame = scene.frame(target.time, &mut self.program);
            target.show(scene, &frame);
            self.paste = cx.answer(scene.take_asks()).or(self.paste);
            cx.follow(&frame, target.time);
        }
    }

    fn wake(&mut self, cx: &mut Shell) {
        cx.request_frame();
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        match notice {
            Notice::Appearance => {
                self.make(cx);
                let (columns, rows) = cx.cells();
                let size = mosaic_scene::Size::new(
                    columns as f32 * mosaic_tui::CELL_WIDTH,
                    rows as f32 * mosaic_tui::CELL_HEIGHT,
                );
                self.input(
                    cx,
                    Input::Resize {
                        size,
                        scale: 1.0,
                        insets: [0.0; 4],
                    },
                );
            }
            Notice::Fonts => {
                if let Some(scene) = &mut self.scene {
                    *scene.fonts() = cx.fonts();
                    scene.fonts_changed();
                }
            }
            Notice::Clipboard(id, Some(text)) if self.paste == Some(id) => {
                self.input(cx, Input::Paste(text.as_str().into()));
            }
            _ => return,
        }
        cx.request_frame();
    }
}
