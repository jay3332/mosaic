//! A running program that is replaced when it is saved, without anything of the window around it.

use std::rc::Rc;

use mosaic_base::json::Json;
use mosaic_base::{SourceMap, obj};
use mosaic_interp::data::Data;
use mosaic_interp::platform::{Answer, OperationId};
use mosaic_interp::tools::{Given, Session, Setup, Wrong};
use mosaic_interp::{Look, Options, Value};
use mosaic_ir::Program;
use mosaic_paint::{IRect, Painter};
#[cfg(test)]
use mosaic_paint::{Pixmap, Renderer};
use mosaic_scene::{Ask, DropItem, Frame, Input, Point, Scene, Size, Str};
use mosaic_shell::{Drop, Event, WindowOptions};
use mosaic_text::FontDb;
use mosaic_tools::report::count;

use crate::source::{self, Loaded};
use crate::trouble::Trouble;
use crate::world::{Wish, World};
use crate::{keys, tell};

/// What is around a program when it starts.
#[derive(Clone)]
pub struct Around {
    pub look: Look,
    /// Makes the fonts for a window: those of the system, or that of the terminal.
    pub fonts: Rc<dyn Fn() -> FontDb>,
    /// Values for properties of the component. The others get samples.
    pub props: Vec<(String, Json)>,
    /// Of the window, instead of what the program says.
    pub size: Option<Size>,
    /// Motion takes no time.
    pub still: bool,
}

/// A program with its window's content. All times are those of the caller's clock, in ms.
pub struct Preview {
    session: Session,
    sources: SourceMap,
    around: Around,
    /// When the program started.
    start: f64,
    /// How large the window is, once somebody has said it.
    resize: Option<Input>,
    /// The next frame has nothing in common with the last one.
    is_new: bool,
    /// Why the program has stopped, until somebody has asked, and whether it was told.
    stop: Option<Trouble>,
    is_told: bool,
    /// What is behind shows through: this lies over another one.
    is_clear: bool,
    /// When the scene wants its next frame.
    next: Option<f64>,
    /// The text of the field that has the focus, as input methods were told.
    field: String,
}

impl Preview {
    /// Starts a program at the time `now`.
    pub fn start(
        loaded: Loaded,
        around: Around,
        world: &dyn Fn() -> World,
        now: f64,
    ) -> Result<Self, Wrong> {
        let mut here = world();
        (here.assets, here.folder) = (loaded.assets, loaded.folder);
        let setup = Setup {
            component: loaded.component,
            props: around
                .props
                .iter()
                .map(|(name, value)| (name.clone(), Given::Json(value.clone())))
                .collect(),
            services: loaded.services,
            size: around.size.unwrap_or(usual_size()),
            look: around.look,
            still: around.still,
            ..Setup::default()
        };
        let options = Options {
            fonts: around.fonts.clone(),
            ..Options::default()
        };
        let session = Session::start(Rc::new(loaded.program), Box::new(here), setup, options)?;
        let mut preview = Self {
            session,
            sources: loaded.sources,
            around,
            start: now,
            resize: None,
            is_new: true,
            stop: None,
            is_told: false,
            is_clear: false,
            next: None,
            field: String::new(),
        };
        if preview.around.size.is_none() {
            let size = preview.window().size;
            preview.session.resize(Size::new(size.width, size.height));
        }
        preview.settle();
        Ok(preview)
    }

    /// Goes on with a changed program, with the state that still has a place. A program that has stopped starts anew.
    pub fn load(
        &mut self,
        loaded: Loaded,
        world: &dyn Fn() -> World,
        now: f64,
    ) -> Result<(), Wrong> {
        let is_same = self.session.setup().component == loaded.component;
        if !is_same || self.session.stopped().is_some() {
            self.session.runtime().end();
            let resize = self.resize.take();
            *self = Self::start(loaded, self.around.clone(), world, now)?;
            tell::event("loaded", obj! { "again" => true }, |style| {
                format!("{}\n", style.dim("Started anew."))
            });
            if let Some(resize) = resize {
                self.input(resize);
            }
            return Ok(());
        }
        if let Some(Input::Resize { size, .. }) = &self.resize {
            // The changed program is laid out for this size from the start.
            self.session.resize(*size);
        }
        let world = self.world();
        (world.assets, world.folder) = (loaded.assets, loaded.folder);
        let restored = self.session.reload(Rc::new(loaded.program))?;
        tell_kept(restored.kept, restored.lost.len());
        self.sources = loaded.sources;
        self.is_new = true;
        match self.resize.clone() {
            Some(resize) => drop(self.input(resize)),
            None => self.settle(),
        }
        Ok(())
    }

    /// Ends the program, as when its window is closed.
    pub fn end(&mut self) {
        self.session.runtime().end();
        self.settle();
    }

    /// The window that the program wants.
    pub fn window(&mut self) -> WindowOptions {
        let app = self.session.program().app.as_ref();
        let title = app.map(|app| app.title.clone());
        let mut options = WindowOptions::default();
        let Ok(info) = self.session.runtime().window_info(0) else {
            return options;
        };
        options.title = title.unwrap_or_else(|| info.name.to_string());
        let mut least = mosaic_shell::Size::new(1.0, 1.0);
        for (name, value) in &info.args {
            match (name.as_str(), value) {
                ("title", Value::Str(title)) => options.title = title.to_string(),
                ("width", Value::Float(width)) => options.size.width = *width as f32,
                ("height", Value::Float(height)) => options.size.height = *height as f32,
                ("min_width", Value::Float(width)) => least.width = *width as f32,
                ("min_height", Value::Float(height)) => least.height = *height as f32,
                _ => {}
            }
        }
        options.min_size = Some(least);
        if let Some(size) = self.around.size {
            options.size = mosaic_shell::Size::new(size.width, size.height);
        }
        options
    }

    /// Something happened to the window. Gives whether that was something for the program.
    pub fn event(&mut self, event: Event) -> bool {
        let point = |p: mosaic_shell::Point| Point::new(p.x, p.y);
        let inputs = match event {
            Event::Resized(metrics) => vec![keys::resize(&metrics)],
            Event::Focus(on) => vec![Input::WindowFocus(on)],
            Event::Pointer(pointer) => keys::pointer(&pointer).into_iter().collect(),
            Event::Wheel(wheel) => vec![keys::wheel(&wheel)],
            Event::Key(key) => {
                let Some((input, typed)) = keys::key(&key) else {
                    return false;
                };
                // What a key types counts only if nothing has a use for the key itself.
                if self.input(input) {
                    return true;
                }
                typed.into_iter().collect()
            }
            Event::Ime(event) => keys::ime(&event, &self.field),
            Event::Drop(Drop::Over(position)) => vec![Input::DragOver(Some(point(position)))],
            Event::Drop(Drop::Left) => vec![Input::DragOver(None)],
            Event::Drop(Drop::Dropped {
                position,
                files,
                text,
            }) => {
                let files = World::read_all(&files).into_iter();
                let mut items: Vec<_> = files
                    .map(|(name, _, data)| DropItem::File {
                        name,
                        data: data.into(),
                    })
                    .collect();
                items.extend(text.map(|text| DropItem::Text(Str::new(&text))));
                let position = point(position);
                vec![Input::Drop { position, items }]
            }
            _ => Vec::new(),
        };
        let is_something = !inputs.is_empty();
        for input in inputs {
            self.input(input);
        }
        is_something
    }

    /// The same in the words of the scene. Gives whether something had a use for it.
    pub fn input(&mut self, mut input: Input) -> bool {
        match &mut input {
            Input::Pointer { time, .. } | Input::Wheel { time, .. } | Input::Key { time, .. } => {
                *time -= self.start;
            }
            Input::Resize { .. } => self.resize = Some(input.clone()),
            _ => {}
        }
        let is_used = self.session.runtime().input(0, input);
        self.settle();
        is_used
    }

    /// The person prefers something else now.
    pub fn set_look(&mut self, look: Look) {
        self.around.look = look;
        self.session.set_look(look);
        // The session has made a frame that nobody has painted.
        self.is_new = true;
        self.settle();
    }

    /// What the program has asked for is there.
    pub fn answer(&mut self, id: OperationId, answer: Answer) {
        self.session.runtime().finished(id, answer);
        self.settle();
    }

    /// Lets the program go on that has waited until now.
    pub fn pass(&mut self, now: f64) {
        let now = now - self.start;
        self.session.runtime().wake(now);
        self.settle();
    }

    /// Gives the program what is there already, and says why it has stopped, if it has.
    fn settle(&mut self) {
        let runtime = self.session.runtime();
        while let Some((id, answer)) = runtime.platform().finished() {
            runtime.finished(id, answer);
        }
        for (image, picture) in std::mem::take(&mut self.world().pictures) {
            self.session.runtime().set_picture(image, Some(picture));
        }
        if let Some(trap) = self.session.stopped()
            && !self.is_told
        {
            self.stop = Some(source::stop(&self.sources, trap));
            self.is_told = true;
        }
    }

    /// Why the program has stopped, once.
    pub fn new_stop(&mut self) -> Option<Trouble> {
        self.stop.take()
    }

    /// Starts the same program anew.
    pub fn again(&mut self, world: &dyn Fn() -> World, now: f64) -> Result<(), Wrong> {
        let setup = self.session.setup();
        let (component, services) = (setup.component.clone(), setup.services.clone());
        let program = Program::clone(self.session.program());
        let world_now = self.world();
        let (assets, folder) = (world_now.assets.clone(), world_now.folder.clone());
        let loaded = Loaded {
            program,
            component,
            services,
            sources: self.sources.clone(),
            assets,
            folder,
        };
        let resize = self.resize.take();
        *self = Self::start(loaded, self.around.clone(), world, now)?;
        if let Some(resize) = resize {
            self.input(resize);
        }
        Ok(())
    }

    /// This lies over another one, which shows through where nothing is.
    pub fn is_over_another(&mut self) {
        self.is_clear = true;
    }

    /// What was printed, by something that isn't a program of the person.
    pub fn heard(&mut self) -> Vec<String> {
        self.world().heard()
    }

    fn world(&mut self) -> &mut World {
        self.session.platform().expect("it was started with one")
    }

    /// What the program wants from the window since the last call.
    pub fn wishes(&mut self) -> Vec<Wish> {
        std::mem::take(&mut self.world().wishes)
    }

    /// What its scene wants from the window since the last call.
    pub fn asks(&mut self) -> Vec<Ask> {
        let asks = self.session.scene().take_asks();
        for ask in &asks {
            if let Ask::TextInput(state) = ask {
                self.field = state.as_ref().map_or(String::new(), |s| s.text.to_string());
            }
        }
        asks
    }

    /// When a frame is due without anything happening. A time long ago means with the next picture of the display.
    pub fn next(&mut self) -> Option<f64> {
        let code = self.session.runtime().wake_at();
        let code = code.filter(|_| self.session.stopped().is_none());
        let next = [self.next, code].into_iter().flatten().reduce(f64::min);
        // The time of the last frame is when it is seen, which may be later than now.
        let last = self.session.now();
        next.map(|next| match next <= last {
            true => f64::MIN,
            false => next + self.start,
        })
    }

    /// Makes the frame that will be seen at a time, and says what [`paint`](Self::paint) has to paint for it.
    pub fn frame(&mut self, time: f64) -> Frame {
        self.pass(time);
        if self.is_clear {
            // A change of the theme brings it back.
            self.session.scene().remove_backdrop();
        }
        let mut frame = self.session.runtime().frame(0, time - self.start);
        self.settle();
        self.next = frame.next;
        if std::mem::take(&mut self.is_new) {
            frame.moves.clear();
            frame.damage = vec![self.bounds()];
        }
        frame
    }

    /// The scene of the last frame, for a terminal.
    pub fn scene(&mut self) -> &Scene {
        self.session.scene()
    }

    /// The color behind everything, `0xRRGGBBAA`.
    pub fn surface(&mut self) -> Option<u32> {
        match self.session.token("color.surface") {
            Some(Data::Color(color)) => Some(color),
            _ => None,
        }
    }

    /// The terminal measures letters in another way than before.
    pub fn set_fonts(&mut self, fonts: FontDb) {
        let scene = self.session.scene();
        *scene.fonts() = fonts;
        scene.fonts_changed();
    }

    /// Paints a part of the last frame.
    pub fn paint(&mut self, painter: &mut dyn Painter, area: IRect) {
        self.session.scene().paint(painter, area);
    }

    /// The whole picture in device pixels.
    pub fn bounds(&mut self) -> IRect {
        let (width, height) = self.pixels();
        IRect::new(0, 0, width as i32, height as i32)
    }

    /// The size of the picture in device pixels.
    fn pixels(&mut self) -> (u32, u32) {
        let scale = match self.resize {
            Some(Input::Resize { scale, .. }) => scale,
            _ => self.session.setup().scale,
        };
        let Size { width, height } = self.session.scene().window_size();
        let side = |side: f32| (side * scale).round().max(0.0) as u32;
        (side(width), side(height))
    }

    /// Lets `ms` pass at once, without a window, and waits for what is still on its way from elsewhere.
    #[cfg(test)]
    pub fn advance(&mut self, ms: f64) {
        const PAUSE: std::time::Duration = std::time::Duration::from_millis(10);
        // Pictures and answers from the network come within ten seconds, or they aren't in the picture.
        for _ in 0..1000 {
            let _ = self.session.advance(0.0);
            self.settle();
            if self.world().at_work == 0 {
                break;
            }
            std::thread::sleep(PAUSE);
        }
        let _ = self.session.advance(ms);
        self.settle();
    }

    /// What is in the window now.
    #[cfg(test)]
    pub fn picture(&mut self) -> Pixmap {
        self.is_new = true;
        let now = self.start + self.session.now();
        self.frame(now);
        let (width, height) = self.pixels();
        let mut picture = Pixmap::new(width, height);
        let all = picture.bounds();
        self.paint(&mut Renderer::new().paint(&mut picture, all), all);
        picture
    }

    /// Whether the program has stopped by a mistake.
    #[cfg(test)]
    pub fn has_stopped(&self) -> bool {
        self.session.stopped().is_some()
    }
}

/// Tells that a changed program goes on.
fn tell_kept(kept: usize, lost: usize) {
    let fields = obj! { "again" => false, "kept" => kept, "lost" => lost };
    tell::event("loaded", fields, |style| {
        let kept = match kept {
            0 => String::new(),
            kept => format!(", with the {} that it had", count(kept, "value")),
        };
        let lost = match lost {
            0 => String::new(),
            1 => ". One doesn't fit any more, and begins anew".to_owned(),
            lost => format!(". {lost} don't fit any more, and begin anew"),
        };
        format!("{}\n", style.dim(&format!("Changed{kept}{lost}.")))
    });
}

fn usual_size() -> Size {
    let size = WindowOptions::default().size;
    Size::new(size.width, size.height)
}

#[cfg(test)]
mod tests;
