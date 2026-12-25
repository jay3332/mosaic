//! A running program that is replaced when it is saved, without anything of the window around it.

use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mosaic_abi::Cursor;
use mosaic_base::json::Json;
use mosaic_base::{SourceMap, obj};
use mosaic_interp::data::Data;
use mosaic_interp::platform::{Answer, OperationId};
use mosaic_interp::tools::{Beside, Given, Lookout, Session, Setup, Waited, Wrong};
use mosaic_interp::{Look, Options, Value};
use mosaic_live::{Act, Moment, Pixels, Question, Refused};
use mosaic_paint::{IRect, Painter};
use mosaic_scene::{Ask, DropItem, Frame, Input, Point, Scene, Size, Str, TextInputState};
use mosaic_shell::{Drop, Event, WindowOptions};
use mosaic_text::FontDb;
use mosaic_tools::live::{self, Journal, Origin, Trace, Watched};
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
    /// Of the window, instead of what the program says.
    pub size: Option<Size>,
    pub place: Place,
    /// Stops a program that is busy for too long. What this command itself lays over a program has none, and prints for [`Preview::heard`].
    pub dog: Option<Rc<Watchdog>>,
    /// How much of the stack of this thread the program may use.
    pub stack: usize,
    /// Notes for tools what goes out of the program.
    pub trace: Trace,
}

/// How long a program may be busy with one thing. Nothing else could stop it, and nobody could close its window.
pub const PATIENCE: Duration = Duration::from_secs(10);

/// A program with its window's content. All times are those of the caller's clock, in ms.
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
    /// How large the window is, once somebody has said it.
    resize: Option<Input>,
    /// The next frame has nothing in common with the last one.
    is_new: bool,
    /// Why the program has stopped, until somebody has asked, and whether it was told.
    stop: Option<Trouble>,
    is_told: bool,
    /// How many warnings were told.
    warned: usize,
    /// It was told that only the first window is shown.
    has_more: bool,
    /// What is behind shows through: this lies over another one.
    is_clear: bool,
    /// When the scene wants its next frame.
    next: Option<f64>,
    /// What was moved or changed in frames that nobody has painted.
    unpainted: Vec<IRect>,
    /// What the program calls its window, once it has another name than at the start.
    title: Option<String>,
    /// How the clocks here differ from UTC, now and in half a year, and when to look again.
    offsets: Option<([f64; 2], f64)>,
    /// The pointer and the field that has the focus, as the window was told last.
    cursor: Cursor,
    field: Option<TextInputState>,
}

impl Preview {
    /// Starts a program at the time `now`.
    pub fn start(loaded: Loaded, around: Around, now: f64) -> Result<Self, Wrong> {
        around.trace.anew();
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
        let system = Watched::new(system, around.trace.clone());
        let begin = || Session::start(program, Box::new(system), setup, options);
        let session = during(around.dog.as_deref(), begin)?;
        let mut preview = Self {
            session,
            desk,
            sources: loaded.sources,
            missing: loaded.missing,
            around,
            start: now,
            resize: None,
            is_new: true,
            stop: None,
            is_told: false,
            warned: 0,
            has_more: false,
            is_clear: false,
            next: None,
            unpainted: Vec::new(),
            title: None,
            offsets: None,
            cursor: Cursor::Auto,
            field: None,
        };
        if preview.around.size.is_none() {
            let size = preview.window().size;
            preview.run(|session| session.resize(Size::new(size.width, size.height)));
        }
        if let Some(address) = &loaded.address {
            preview.run(|session| session.open_place(address));
        }
        preview.settle();
        Ok(preview)
    }

    fn start_anew(&mut self, loaded: Loaded, now: f64) -> Result<(), Wrong> {
        self.end();
        let resize = self.resize.take();
        *self = Self::start(loaded, self.around.clone(), now)?;
        tell::event("loaded", obj! { "again" => true }, |style| {
            format!("{}\n", style.dim("Started anew."))
        });
        if let Some(resize) = resize {
            self.input(resize);
        }
        Ok(())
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
        if let Some(Input::Resize { size, .. }) = &self.resize {
            // The changed program is laid out for this size from the start.
            self.session.resize(*size);
        }
        self.desk.go_on(loaded.assets);
        self.around.trace.forget_pictures();
        let restored = self.run(|session| session.reload(Rc::new(loaded.program)))?;
        if let (Some(loaded), Some(_)) = (again, self.session.stopped()) {
            return self.start_anew(loaded, now);
        }
        tell_kept(restored.kept, restored.lost.len());
        self.sources = loaded.sources;
        self.missing = loaded.missing;
        self.warned = 0;
        self.is_new = true;
        match self.resize.clone() {
            Some(resize) => drop(self.input(resize)),
            None => self.settle(),
        }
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

    /// The window that the program wants.
    pub fn window(&mut self) -> WindowOptions {
        let app = self.session.program().app.as_ref();
        let title = app.map(|app| app.title.clone());
        let mut options = WindowOptions {
            title: title.unwrap_or_default(),
            ..WindowOptions::default()
        };
        let Ok(info) = self.session.runtime().window_info(0) else {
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
            Event::Ime(event) => {
                let text = self.field.as_ref().map_or("", |field| &*field.text);
                vec![keys::ime(&event, text)]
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
        match &mut input {
            Input::Pointer { time, .. } | Input::Wheel { time, .. } | Input::Key { time, .. } => {
                *time -= self.start;
            }
            Input::Resize { .. } => self.resize = Some(input.clone()),
            _ => {}
        }
        let is_used = self.run(|session| session.runtime().input(0, input));
        self.settle();
        is_used
    }

    /// The person prefers something else now.
    pub fn set_look(&mut self, look: Look) {
        self.around.look = look;
        self.run(|session| session.set_look(look));
        // The session has made a frame that nobody has painted.
        self.is_new = true;
        self.settle();
    }

    /// What the program has asked for is there.
    pub fn answer(&mut self, id: OperationId, answer: Answer) {
        self.around.trace.answered(id);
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
            self.around.trace.arrived(image);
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
        if !self.has_more && self.session.windows().len() > 1 {
            self.has_more = true;
            tell::note(
                "This program has more than one window. `mosaic run` shows only the first yet.",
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
    pub fn wishes(&mut self) -> Vec<Wish> {
        let wishes = self.desk.wishes();
        for wish in &wishes {
            if let Wish::Title(0, title) = wish {
                self.title = Some(title.clone());
            }
        }
        wishes
    }

    /// Does something for a tool as a person would, and says why if that can't be done.
    pub fn act(&mut self, act: &Act) -> Option<Refused> {
        let origin = origin(&self.session, &self.sources, self.is_touched());
        let dog = self.around.dog.as_deref();
        let refused = during(dog, || live::act(&mut self.session, origin, act));
        // The session has made frames that nobody has painted, and more can be due.
        self.is_new = true;
        self.next = Some(self.session.now());
        self.settle();
        refused
    }

    /// Gives everything its place as of now. The next picture has it too.
    fn arrange(&mut self, now: f64) {
        let frame = self.frame(now);
        let moved = frame.moves.iter().map(|moved| moved.area);
        self.unpainted.extend(moved.chain(frame.damage));
    }

    /// Looks whether something is there that a tool waits for.
    pub fn look_out(&mut self, lookout: &mut Lookout, now: f64) -> Option<Waited> {
        if lookout.is_due(now) {
            // A window that nobody sees gets no frames, and what moves in it would never come to its end.
            self.arrange(now);
        }
        let beside = Beside {
            pictures: self.around.trace.pictures().len(),
            ..Beside::default()
        };
        lookout.look(&mut self.session, now, beside)
    }

    /// What came of waiting, in the words of the tools.
    pub fn waited(&mut self, waited: Waited) -> mosaic_live::Waited {
        let trace = &self.around.trace;
        let origin = origin(&self.session, &self.sources, self.is_touched());
        let asked = |number| trace.request(OperationId(number));
        live::waited(&mut self.session, origin, waited, &asked, trace.pictures())
    }

    /// What a tool wants to know about the program as it is now.
    pub fn tell(&mut self, journal: &Journal, question: &Question, now: f64) -> Moment {
        // Everything has its place then.
        self.arrange(now);
        let title = self.title.clone();
        let title = title.unwrap_or_else(|| self.window().title);
        let origin = origin(&self.session, &self.sources, self.is_touched());
        let is_elsewhere = question.window.is_some_and(|window| window != 0);
        let nothing = Question::default();
        let asked = if is_elsewhere { &nothing } else { question };
        let mut moment = live::tell(&mut self.session, origin, journal, asked);
        moment.name = self.name();
        moment.around = self.around();
        // The others are open for the program, but nobody sees them.
        moment.windows.retain(|window| window.number == 0);
        for window in &mut moment.windows {
            window.title.clone_from(&title);
        }
        if let Some(stop) = &mut moment.stop {
            let mut missing = self.missing.iter();
            let hint = missing.find(|(service, _)| source::is_about(&stop.message, service));
            stop.hint = hint.map(|(_, hint)| hint.clone());
        }
        if is_elsewhere {
            moment.window = question.window.unwrap_or_default();
            moment.found = vec![Vec::new(); question.find.len()];
            return moment;
        }
        if let Some(paint) = &question.paint {
            let whole = self.session.scene().window_size().height;
            let height = paint.down_to.unwrap_or(whole);
            let picture = self.session.picture_down_to(height);
            moment.picture = Some(Pixels {
                width: picture.width(),
                height: picture.height(),
                scale: self.session.scene().scale(),
                data: picture.bytes().to_vec(),
            });
        }
        moment
    }

    /// `InviteRow`, or `Mail /message/1` for an app and the place in it.
    fn name(&self) -> String {
        let program = self.session.program();
        if let Some(path) = &self.session.setup().component {
            let shown = program.comps.iter().find(|comp| comp.path.as_str() == path);
            return shown.map_or(String::new(), |comp| comp.name.to_string());
        }
        let app = program.app.as_ref();
        let name = app.map_or(String::new(), |app| app.name.to_string());
        match self.session.place() {
            Some(place) if place != "/" => format!("{name} {place}"),
            _ => name,
        }
    }

    /// Whether people use it with their fingers. In a terminal nothing hovers either, but nobody makes its lines larger for that.
    fn is_touched(&self) -> bool {
        !self.around.look.can_hover && self.around.place.name != "terminal"
    }

    /// What is around the program, as options of the tools.
    fn around(&self) -> Vec<(String, String)> {
        let Look {
            dark,
            reduced_motion,
            rtl,
            can_hover: _,
        } = self.around.look;
        let language = self.around.place.language.clone();
        let mut all = vec![("locale".to_owned(), language)];
        for (name, is_so) in [
            ("dark", dark),
            ("rtl", rtl == Some(true)),
            ("reduced-motion", reduced_motion),
            ("touch", self.is_touched()),
        ] {
            all.extend(is_so.then(|| (name.to_owned(), String::new())));
        }
        all
    }

    /// What its scene wants from the window since the last call.
    pub fn asks(&mut self) -> Vec<Ask> {
        let asks = self.session.scene().take_asks();
        for ask in &asks {
            match ask {
                Ask::TextInput(field) => self.field.clone_from(field),
                Ask::Cursor(cursor) => self.cursor = *cursor,
                _ => {}
            }
        }
        asks
    }

    /// The pointer that it wants, and where text goes.
    pub fn pointed(&self) -> (Cursor, Option<TextInputState>) {
        (self.cursor, self.field.clone())
    }

    /// When a frame is due without anything happening. A time long ago means with the next picture of the display.
    pub fn next(&mut self) -> Option<f64> {
        if !self.unpainted.is_empty() {
            return Some(f64::MIN);
        }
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
        let time = time - self.start;
        let mut frame = self.run(|session| session.runtime().frame(0, time));
        self.settle();
        self.next = frame.next;
        if std::mem::take(&mut self.is_new) {
            self.unpainted.clear();
            frame.moves.clear();
            frame.damage = vec![self.bounds()];
        }
        if !self.unpainted.is_empty() {
            // What is to be moved isn't on the screen yet as it was in the frame before.
            let moved = frame.moves.drain(..).map(|moved| moved.area);
            frame.damage.extend(moved);
            frame.damage.append(&mut self.unpainted);
        }
        frame
    }

    /// Where the picture has changed since the last [`frame`](Self::frame), because tools have done something or looked at it.
    pub fn changed_since(&mut self) -> Vec<IRect> {
        if self.is_new {
            self.unpainted = vec![self.bounds()];
        }
        std::mem::take(&mut self.unpainted)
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
}

/// Where a program comes from, for what tools hear about it.
fn origin<'a>(session: &Session, sources: &'a SourceMap, touch: bool) -> Origin<'a> {
    let path = session.setup().component.as_ref();
    let shown = path.and_then(|path| {
        let mut all = session.program().comps.iter();
        all.find(|comp| comp.path.as_str() == path)
    });
    Origin {
        sources,
        looked_at: shown.map(|comp| sources.file(comp.span.file).path.as_str()),
        fits: false,
        touch,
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
