//! A running program that is replaced when it is saved, without anything of the window around it.

use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mosaic_abi::Cursor;
use mosaic_base::json::Json;
use mosaic_base::{SourceMap, obj};
use mosaic_interp::data::Data;
use mosaic_interp::platform::{Answer, OperationId};
use mosaic_interp::tools::{Given, Session, Setup, Wrong};
use mosaic_interp::{Look, Options, Value};
use mosaic_paint::{IRect, Painter};
use mosaic_scene::{Ask, DropItem, Frame, Input, Point, Scene, Size, Str, TextInputState};
use mosaic_shell::{Drop, Event, WindowOptions};
use mosaic_text::FontDb;
use mosaic_tools::report::count;
use mosaic_tools::run::system::{Desk, Wish};
use mosaic_tools::run::watchdog::Watchdog;

use crate::source::{self, Loaded};
use crate::trouble::Trouble;
use crate::world::{self, Place};
use crate::{keys, tell};

/// What is around a program when it starts.
#[derive(Clone)]
pub struct Around {
    pub look: Look,
    /// Makes the fonts for a window: those of the system, or that of the terminal.
    pub fonts: Rc<dyn Fn() -> FontDb>,
    /// Values for properties of the component. The others get samples.
    pub props: Vec<(String, Json)>,
    /// Of the first window, instead of what the program says.
    pub size: Option<Size>,
    pub place: Place,
    /// Stops a program that is busy for too long. What this command itself lays over a program has none, and prints for [`Preview::heard`].
    pub dog: Option<Rc<Watchdog>>,
    /// How much of the stack of this thread the program may use.
    pub stack: usize,
}

/// How long a program may be busy with one thing. Nothing else could stop it, and nobody could close its window.
pub const PATIENCE: Duration = Duration::from_secs(10);

/// A program with what is in its windows. All times are those of the caller's clock, in ms.
///
/// A program can have several windows. What a person does, what is painted and what a scene wants is then about the one that
/// [`use_window`](Self::use_window) says.
pub struct Preview {
    pub session: Session,
    /// What the program wants from here, and what it gets.
    desk: Desk,
    sources: SourceMap,
    /// Services that nothing provides, each with what to do about it.
    missing: Vec<(String, String)>,
    around: Around,
    /// When the program started.
    start: f64,
    /// What there is for each window, by its number.
    views: Vec<View>,
    /// Why the program has stopped, until somebody has asked, and whether it was told.
    stop: Option<Trouble>,
    is_told: bool,
    /// How many warnings were told.
    warned: usize,
    /// It was told that a terminal has only the first window.
    has_more: bool,
    /// What is behind shows through: this lies over another one.
    is_clear: bool,
    /// How the clocks here differ from UTC, now and in half a year, and when to look again.
    offsets: Option<([f64; 2], f64)>,
}

/// What belongs to one window of a program.
struct View {
    /// The last frame is on the screen. Otherwise the next one has nothing in common with it.
    is_painted: bool,
    /// When the scene wants its next frame.
    next: Option<f64>,
    /// The pointer and the field that has the focus, as the window was told last.
    cursor: Cursor,
    field: Option<TextInputState>,
}

impl View {
    fn new() -> Self {
        Self {
            is_painted: false,
            next: None,
            cursor: Cursor::Auto,
            field: None,
        }
    }
}

impl Preview {
    /// Starts a program at the time `now`.
    pub fn start(loaded: Loaded, around: Around, now: f64) -> Result<Self, Wrong> {
        let desk = Desk::new(loaded.assets);
        let system = around
            .place
            .system(&loaded.program, loaded.data, desk.clone());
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
            still: false,
            ..Setup::default()
        };
        let sources = loaded.sources.clone();
        let options = Options {
            places: Some(Rc::new(move |span| sources.locate(span))),
            fonts: around.fonts.clone(),
            cancel: around
                .dog
                .as_ref()
                .map(|dog| dog.leash())
                .unwrap_or_default(),
            stack_limit: around.stack,
            ..Options::default()
        };
        let program = Rc::new(loaded.program);
        let begin = || Session::start(program, Box::new(system), setup, options);
        let session = during(around.dog.as_deref(), begin)?;
        let mut preview = Self {
            session,
            desk,
            sources: loaded.sources,
            missing: loaded.missing,
            around,
            start: now,
            views: Vec::new(),
            stop: None,
            is_told: false,
            warned: 0,
            has_more: false,
            is_clear: false,
            offsets: None,
        };
        preview.begin_anew(&[]);
        if let Some(address) = &loaded.address {
            preview.run(|session| session.open_place(address));
        }
        preview.settle();
        Ok(preview)
    }

    fn start_anew(&mut self, loaded: Loaded, now: f64) -> Result<(), Wrong> {
        self.end();
        *self = Self::start(loaded, self.around.clone(), now)?;
        tell::event("loaded", obj! { "again" => true }, |style| {
            format!("{}\n", style.dim("Started anew."))
        });
        Ok(())
    }

    /// All windows are new ones that nobody has painted. Those with other names than these get the size that the program says.
    fn begin_anew(&mut self, known: &[(u32, String)]) {
        let windows = self.windows();
        let most = windows.last().map_or(0, |(number, _)| *number as usize);
        self.views.clear();
        self.views.resize_with(most + 1, View::new);
        for (number, name) in windows {
            let is_given = number == 0 && self.around.size.is_some();
            if is_given || known.iter().any(|(_, other)| *other == name) {
                continue;
            }
            self.use_window(number);
            let size = self.window().size;
            let scale = self.session.setup().scale;
            self.run(|session| {
                session.input(Input::Resize {
                    size: Size::new(size.width, size.height),
                    scale,
                    insets: [0.0; 4],
                })
            });
        }
        self.use_window(0);
    }

    /// Goes on with a changed program, with the state that still has a place. If that state is what stops the program again, it starts anew.
    pub fn load(&mut self, loaded: Loaded, now: f64) -> Result<(), Wrong> {
        let is_same = self.session.setup().component == loaded.component;
        if !is_same {
            return self.start_anew(loaded, now);
        }
        let had_stopped = self.session.stopped().is_some();
        let again = had_stopped.then(|| loaded.clone());
        if had_stopped {
            if let Some(dog) = &self.around.dog {
                dog.forgive();
            }
            (self.stop, self.is_told) = (None, false);
        }
        let known = self.windows();
        self.desk.go_on(loaded.assets);
        let restored = self.run(|session| session.reload(Rc::new(loaded.program)))?;
        if let (Some(loaded), Some(_)) = (again, self.session.stopped()) {
            return self.start_anew(loaded, now);
        }
        tell_kept(restored.kept, restored.lost.len());
        self.sources = loaded.sources;
        self.missing = loaded.missing;
        self.warned = 0;
        self.begin_anew(&known);
        self.settle();
        Ok(())
    }

    /// Ends the program, as when its window is closed.
    pub fn end(&mut self) {
        self.run(|session| session.runtime().end());
        self.settle();
    }

    /// Does something with the program, which has to end.
    fn run<R>(&mut self, work: impl FnOnce(&mut Session) -> R) -> R {
        during(self.around.dog.as_deref(), || work(&mut self.session))
    }

    /// The open windows by their numbers, each with its name in the program. The first has none, because it stays the first one, whatever it is
    /// called.
    pub fn windows(&self) -> Vec<(u32, String)> {
        let app = self.session.program().app.as_ref();
        let name = |number: u32| {
            let declared = app.and_then(|app| app.windows.get(number as usize));
            let declared = declared.filter(|_| number > 0);
            declared.map_or(String::new(), |window| window.name.to_string())
        };
        let open = self.session.windows().into_iter();
        open.map(|number| (number, name(number))).collect()
    }

    /// The window that everything is about from now on, if there is one with this number.
    pub fn use_window(&mut self, number: u32) {
        self.session.use_window(number);
    }

    /// Whether the program has something in this window. If it has stopped at its start, it may not have come that far.
    pub fn has_content(&self) -> bool {
        self.session.component().is_some()
    }

    /// Closes the window. If it is the first one, the program ends.
    pub fn close(&mut self) {
        let number = self.session.window();
        self.run(|session| session.runtime().close(number));
        self.settle();
    }

    fn view(&mut self) -> &mut View {
        &mut self.views[self.session.window() as usize]
    }

    /// The window that the program wants.
    pub fn window(&mut self) -> WindowOptions {
        let number = self.session.window();
        let app = self.session.program().app.as_ref();
        let title = app.map(|app| app.title.clone());
        let mut options = WindowOptions {
            title: title.unwrap_or_default(),
            ..WindowOptions::default()
        };
        let Ok(info) = self.session.runtime().window_info(number) else {
            return options;
        };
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
        if let Some(size) = self.around.size.filter(|_| number == 0) {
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
            Event::Ime(event) => {
                let field = self.view().field.as_ref();
                vec![keys::ime(&event, field.map_or("", |field| &*field.text))]
            }
            Event::Drop(Drop::Over(position)) => vec![Input::DragOver(Some(point(position)))],
            Event::Drop(Drop::Left) => vec![Input::DragOver(None)],
            Event::Drop(Drop::Dropped {
                position,
                files,
                text,
            }) => {
                let files = world::read_all(&files).into_iter();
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
        if let Input::Pointer { time, .. } | Input::Wheel { time, .. } | Input::Key { time, .. } =
            &mut input
        {
            *time -= self.start;
        }
        let number = self.session.window();
        let is_used = self.run(|session| session.runtime().input(number, input));
        self.settle();
        is_used
    }

    /// The person prefers something else now.
    pub fn set_look(&mut self, look: Look) {
        self.around.look = look;
        self.run(|session| session.set_look(look));
        self.paint_all();
        self.settle();
    }

    /// The session has made frames that nobody has painted.
    fn paint_all(&mut self) {
        let views = self.views.iter_mut();
        views.for_each(|view| view.is_painted = false);
    }

    /// What the program has asked for is there.
    pub fn answer(&mut self, id: OperationId, answer: Answer) {
        self.run(|session| session.runtime().finished(id, answer));
        self.settle();
    }

    /// Lets the program go on that has waited until now.
    pub fn pass(&mut self, now: f64) {
        let now = now - self.start;
        self.run(|session| session.runtime().wake(now));
        self.follow_clocks(now);
        self.settle();
    }

    /// Tells the program when the computer has got to another time zone. Nothing says so by itself, so it is looked for once a second, but only
    /// when something else happens too.
    fn follow_clocks(&mut self, now: f64) {
        const HALF_A_YEAR: f64 = 182.0 * 86_400_000.0;
        if self.offsets.is_some_and(|(_, next)| now < next) {
            return;
        }
        let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH);
        let at = since_1970.unwrap_or_default().as_secs_f64() * 1000.0;
        // Both, because two places can have the same time in one half of the year only.
        let offsets = [at, at + HALF_A_YEAR].map(mosaic_tui::utc_offset);
        let before = self.offsets.replace((offsets, now + 1000.0));
        if before.is_some_and(|(before, _)| before != offsets) {
            self.run(Session::travelled);
            self.paint_all();
        }
    }

    /// Gives the program what is there already, tells what it has printed, and says why it has stopped, if it has.
    fn settle(&mut self) {
        self.run(|session| {
            let runtime = session.runtime();
            while let Some((id, answer)) = runtime.platform().finished() {
                runtime.finished(id, answer);
            }
        });
        for (image, picture) in self.desk.pictures() {
            self.session.runtime().set_picture(image, picture);
        }
        if self.around.dog.is_none() {
            return;
        }
        self.desk
            .printed()
            .iter()
            .for_each(|line| tell::printed(line));
        let warnings = self.session.runtime().warnings();
        for warning in &warnings[self.warned.min(warnings.len())..] {
            let at = self.sources.locate(warning.span);
            tell::note(&format!("{at}: {}", warning.message));
        }
        self.warned = warnings.len();
        let app = self.session.program().app.as_ref();
        let has_more =
            self.around.place.name == "terminal" && app.is_some_and(|app| app.windows.len() > 1);
        if has_more && !self.has_more {
            self.has_more = true;
            tell::note(
                "In a terminal, an app has only its first window. What is in another one shows with `mosaic run <file>:<Component>`.",
            );
        }
        if let Some(trap) = self.session.stopped()
            && !self.is_told
        {
            let was_ended = self.around.dog.as_ref().is_some_and(|dog| dog.was_ended());
            let missing = &self.missing;
            self.stop = Some(source::stop(&self.sources, trap, missing, was_ended));
            self.is_told = true;
        }
    }

    /// Why the program has stopped, once.
    pub fn new_stop(&mut self) -> Option<Trouble> {
        self.stop.take()
    }

    /// This lies over another one, which shows through where nothing is.
    pub fn is_over_another(&mut self) {
        self.is_clear = true;
    }

    /// What was printed, by something that isn't a program of the person.
    pub fn heard(&self) -> Vec<String> {
        self.desk.printed()
    }

    /// What the program wants from the window since the last call.
    pub fn wishes(&self) -> Vec<Wish> {
        self.desk.wishes()
    }

    /// What its scene wants from the window since the last call.
    pub fn asks(&mut self) -> Vec<Ask> {
        let asks = self.session.scene().take_asks();
        let view = self.view();
        for ask in &asks {
            match ask {
                Ask::TextInput(field) => view.field.clone_from(field),
                Ask::Cursor(cursor) => view.cursor = *cursor,
                _ => {}
            }
        }
        asks
    }

    /// The pointer that it wants, and where text goes.
    pub fn pointed(&mut self) -> (Cursor, Option<TextInputState>) {
        let view = self.view();
        (view.cursor, view.field.clone())
    }

    /// When a frame is due without anything happening in this window. A time long ago means with the next picture of the display.
    pub fn next(&mut self) -> Option<f64> {
        let number = self.session.window();
        if !self.view().is_painted || self.session.runtime().is_stale(number) {
            return Some(f64::MIN);
        }
        let code = self.session.runtime().wake_at();
        let code = code.filter(|_| self.session.stopped().is_none());
        let next = [self.view().next, code]
            .into_iter()
            .flatten()
            .reduce(f64::min);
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
        let time = time - self.start;
        let number = self.session.window();
        let mut frame = self.run(|session| session.runtime().frame(number, time));
        self.settle();
        let view = self.view();
        view.next = frame.next;
        if !std::mem::replace(&mut view.is_painted, true) {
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
        let scene = self.session.scene();
        let scale = scene.scale();
        let Size { width, height } = scene.window_size();
        let side = |side: f32| (side * scale).round().max(0.0) as u32;
        (side(width), side(height))
    }
}

/// Does something that a watchdog looks at, if there is one.
fn during<R>(dog: Option<&Watchdog>, work: impl FnOnce() -> R) -> R {
    match dog {
        Some(dog) => dog.during(work),
        None => work(),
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
