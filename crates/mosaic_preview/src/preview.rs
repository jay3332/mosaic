//! A running program that is replaced when it is saved, without anything of the window around it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mosaic_abi::{Cursor, Day};
use mosaic_base::json::Json;
use mosaic_base::{SourceMap, obj};
use mosaic_interp::data::Data;
use mosaic_interp::platform::{Answer, OperationId, TapeCall};
use mosaic_interp::tools::{Beside, Given, Lookout, Session, Setup, Turn, Waited, Wrong};
use mosaic_interp::{Look, Options, Value};
use mosaic_live::{Act, Happened, Moment, Pixels, Question};
use mosaic_paint::{IRect, Painter};
use mosaic_scene::{Ask, DropItem, Frame, Input, Point, Scene, Size, Str, TextInputState};
use mosaic_shell::{Drop, Event, WindowOptions};
use mosaic_text::FontDb;
use mosaic_tools::live::{self, Acted, Journal, Log, Origin, Trace, Watched};
use mosaic_tools::report::count;
use mosaic_tools::run::system::{Desk, Wish, chosen, hush};
use mosaic_tools::run::watchdog::Watchdog;
use mosaic_tools::stage::OwnFonts;

use crate::source::{self, Loaded};
use crate::trouble::Trouble;
use crate::world::Place;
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
    /// Notes for tools what goes out of the program.
    pub trace: Trace,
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
    /// The fonts of the package, for each window that is made.
    fonts: Rc<RefCell<OwnFonts>>,
    /// Why the program has stopped, until somebody has asked, and whether it was told.
    stop: Option<Trouble>,
    is_told: bool,
    /// How many warnings were told.
    warned: usize,
    /// What is behind shows through: this lies over another one.
    is_clear: bool,
    /// What it wants from the system, and nobody has done yet.
    wishes: Vec<Wish>,
    clocks: Option<Clocks>,
}

/// What the clocks here say.
#[derive(Clone, Copy)]
struct Clocks {
    /// How they differ from UTC, now and in half a year.
    offsets: [f64; 2],
    /// The number of the day.
    day: i64,
    /// When the next one begins.
    midnight: f64,
    /// When to look again.
    next: f64,
}

/// What belongs to one window of a program.
struct View {
    /// Its name: see [`windows`](Preview::windows). Nothing if it isn't open.
    name: Option<String>,
    /// The title that the source gives it, and what the program has called it since.
    declared: String,
    title: Option<String>,
    /// The last frame is on the screen. Otherwise the next one has nothing in common with it.
    is_painted: bool,
    /// What was moved or changed in frames that nobody has painted.
    unpainted: Vec<IRect>,
    /// When the scene wants its next frame.
    next: Option<f64>,
    /// The pointer and the field that has the focus, as the window was told last.
    cursor: Cursor,
    field: Option<TextInputState>,
}

impl View {
    fn new() -> Self {
        Self {
            name: None,
            declared: String::new(),
            title: None,
            is_painted: false,
            unpainted: Vec::new(),
            next: None,
            cursor: Cursor::Auto,
            field: None,
        }
    }
}

impl Preview {
    /// Starts a program at the time `now`.
    pub fn start(loaded: Loaded, around: Around, now: f64) -> Result<Self, Wrong> {
        around.trace.anew();
        let fonts = Rc::new(RefCell::new(OwnFonts::among(&loaded.assets)));
        let (usual, own) = (around.fonts.clone(), fonts.clone());
        let all = Rc::new(move || {
            let mut fonts = usual();
            own.borrow().add_to(&mut fonts);
            fonts
        });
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
            fonts: all,
            cancel: around
                .dog
                .as_ref()
                .map(|dog| dog.leash())
                .unwrap_or_default(),
            stack_limit: around.stack,
            is_live: true,
            ..Options::default()
        };
        let program = Rc::new(loaded.program);
        let system = Watched::new(system, around.trace.clone());
        let begin = || Session::start(program, Box::new(system), setup, options);
        let session = during(around.dog.as_deref(), begin)?;
        let mut preview = Self {
            session,
            desk,
            fonts,
            sources: loaded.sources,
            missing: loaded.missing,
            around,
            start: now,
            views: Vec::new(),
            stop: None,
            is_told: false,
            warned: 0,
            is_clear: false,
            wishes: Vec::new(),
            clocks: None,
        };
        preview.begin_anew();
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

    /// Nobody has painted any of the windows. Those that weren't there before get the size that the program says.
    fn begin_anew(&mut self) {
        let mut before = std::mem::take(&mut self.views);
        self.views.push(View::new());
        for (number, name) in self.windows() {
            let known = before
                .iter()
                .position(|view| view.name.as_ref() == Some(&name));
            self.begin_view(number, known.map(|at| before.swap_remove(at)));
        }
        self.use_window(0);
    }

    /// Makes what there is for an open window. One that is new gets the size that the program says.
    fn begin_view(&mut self, number: u32, known: Option<View>) {
        let most = self.views.len().max(number as usize + 1);
        self.views.resize_with(most, View::new);
        self.use_window(number);
        let options = self.window();
        let is_given = number == 0 && self.around.size.is_some();
        if known.is_none() && !is_given {
            let scale = self.session.setup().scale;
            self.run(|session| {
                session.input(Input::Resize {
                    size: Size::new(options.size.width, options.size.height),
                    scale,
                    insets: [0.0; 4],
                })
            });
        }
        let name = self.windows().into_iter().find(|(of, _)| *of == number);
        // What the program has called it stays until the source gives it another title.
        let known = known.filter(|view| view.declared == options.title);
        self.views[number as usize] = View {
            name: name.map(|(_, name)| name),
            declared: options.title,
            title: known.and_then(|view| view.title),
            ..View::new()
        };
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
        let fonts = OwnFonts::among(&loaded.assets);
        self.desk.go_on(loaded.assets);
        self.around.trace.forget_pictures();
        let has_other_fonts = self.fonts.replace(fonts.clone()) != fonts;
        let restored = self.run(|session| session.reload(Rc::new(loaded.program)))?;
        for trap in &restored.stops {
            source::late_stop(&self.sources, trap, &self.missing);
        }
        let usual = has_other_fonts.then(|| (self.around.fonts)());
        if let Some(fonts) = usual.filter(|fonts| fonts.as_cells().is_none()) {
            self.set_fonts(fonts);
        }
        if let (Some(loaded), Some(_)) = (again, self.session.stopped()) {
            return self.start_anew(loaded, now);
        }
        tell_kept(restored.kept, restored.lost.len());
        self.sources = loaded.sources;
        self.missing = loaded.missing;
        self.warned = 0;
        self.begin_anew();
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

    /// The window that everything is about from now on. False if there is none with this number.
    pub fn use_window(&mut self, number: u32) -> bool {
        self.session.use_window(number)
    }

    /// Whether the program has something in this window. If it has stopped at its start, it may not have come that far.
    pub fn has_content(&self) -> bool {
        self.session.component().is_some()
    }

    /// Whether the window with this number may be closed. If not, the program knows now that somebody wants it. `by_program` if it does so itself.
    pub fn may_close(&mut self, number: u32, by_program: bool) -> bool {
        let mut may = true;
        self.run(|session| may = session.may_close(number, by_program));
        self.settle();
        may
    }

    /// Closes the window with this number. If it is the first one, the program ends.
    pub fn close(&mut self, number: u32) {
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
                let pressed = match &input {
                    Input::Key { key, .. } => Some(key.clone()),
                    _ => None,
                };
                // What a key types counts only if nothing has a use for the key itself.
                if self.input(input) || pressed.is_some_and(|pressed| self.key_for_menus(&pressed))
                {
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
            Event::Accessibility(request) => self.scene().accesskit_input(&request),
            Event::Drop(Drop::Dropped {
                position,
                files,
                text,
            }) => {
                let files = chosen(&files).into_iter();
                let mut items: Vec<_> = files.map(DropItem::File).collect();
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
        if let Input::Pointer { time, .. }
        | Input::Wheel { time, .. }
        | Input::Key { time, .. }
        | Input::KeyUp { time, .. } = &mut input
        {
            *time -= self.start;
        }
        let number = self.session.window();
        let is_used = self.run(|session| session.runtime().input(number, input));
        self.settle();
        is_used
    }

    /// Offers a key that nothing in this window has used to the menus of the first one.
    fn key_for_menus(&mut self, key: &mosaic_scene::Key) -> bool {
        let number = self.session.window();
        if number == 0 || !self.scene().leaves_to_menus(key) {
            return false;
        }
        let is_used = self.run(|session| session.runtime().key_for_menus(key));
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
        self.around.trace.answered(id);
        self.run(|session| session.runtime().finished(id, answer));
        self.settle();
    }

    /// Somebody has clicked a message that leads to a place in the program.
    pub fn open_place(&mut self, address: &str) {
        self.run(|session| session.open_place(address));
        self.settle();
    }

    /// Lets the program go on that has waited until now.
    pub fn pass(&mut self, now: f64) {
        let now = now - self.start;
        self.run(|session| session.runtime().wake(now));
        self.follow_clocks(now);
        self.settle();
    }

    /// Tells the program when the computer has got to another time zone, or to another day. Nothing says so by itself, so it is looked for once a
    /// second, but only when something else happens too, and at midnight.
    fn follow_clocks(&mut self, now: f64) {
        const HALF_A_YEAR: f64 = 182.0 * 86_400_000.0;
        if self.clocks.is_some_and(|clocks| now < clocks.next) {
            return;
        }
        let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH);
        let at = since_1970.unwrap_or_default().as_secs_f64() * 1000.0;
        // Both, because two places can have the same time in one half of the year only.
        let offsets = [at, at + HALF_A_YEAR].map(mosaic_tui::utc_offset);
        let day = Day::at(at, mosaic_tui::utc_offset);
        let midnight = now + day.left;
        let before = self.clocks.replace(Clocks {
            offsets,
            day: day.number,
            midnight,
            next: midnight.min(now + 1000.0),
        });
        if before.is_some_and(|before| before.offsets != offsets || before.day != day.number) {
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
        if let Some(trap) = self.session.stopped()
            && !self.is_told
        {
            let was_ended = self.around.dog.as_ref().is_some_and(|dog| dog.was_ended());
            let missing = &self.missing;
            self.stop = Some(source::stop(&self.sources, trap, missing, was_ended));
            self.is_told = true;
            hush();
            (self.session.runtime().platform()).tape(TapeCall::EndAll);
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
        self.hear_wishes();
        std::mem::take(&mut self.wishes)
    }

    /// Notes what the program wants now, and what it calls its windows.
    fn hear_wishes(&mut self) {
        // A window that opens can have wishes, too.
        loop {
            let wishes = self.desk.wishes();
            if wishes.is_empty() {
                return;
            }
            for wish in &wishes {
                match wish {
                    Wish::Title(number, title) => {
                        if let Some(view) = self.views.get_mut(*number as usize) {
                            view.title = Some(title.clone());
                        }
                    }
                    Wish::Window(number) => self.open(*number),
                    _ => {}
                }
            }
            self.wishes.extend(wishes);
        }
    }

    /// Opens a window of the app, unless it is open.
    fn open(&mut self, number: u32) {
        if self.run(|session| session.runtime().open_window(number)) {
            let shown = self.session.window();
            self.begin_view(number, None);
            self.use_window(shown);
            self.settle();
        } else if number != 0 && self.session.setup().component.is_some() {
            self.around.trace.lacks_window();
            tell::note(
                "A component alone has no other windows. `mosaic run <file>` shows the `app` with all of them.",
            );
        }
    }

    /// Writes down what has happened.
    pub fn log(&self, log: &mut Log, turns: &[Turn], happened: &[Happened], by_tool: bool) {
        let origin = origin(&self.session, &self.sources, self.is_touched());
        log.add(turns, self.session.program(), origin, self.start, by_tool);
        log.went_out(happened, self.start + self.session.now());
    }

    /// Does something for a tool as a person would in this window, and says why if that can't be done.
    pub fn act(&mut self, act: &Act) -> Acted {
        let origin = origin(&self.session, &self.sources, self.is_touched());
        let dog = self.around.dog.as_deref();
        let acted = during(dog, || live::act(&mut self.session, origin, act));
        self.paint_all();
        self.settle();
        self.hear_wishes();
        let closed = |wish: &Wish| match wish {
            Wish::Close(number) if *number > 0 => Some(*number),
            _ => None,
        };
        // The tool may ask again before anybody could do what the program wants, and must not see them then.
        let closed: Vec<u32> = self.wishes.iter().filter_map(closed).collect();
        closed.into_iter().for_each(|number| self.close(number));
        acted
    }

    /// Gives everything its place as of now. The next picture has it too.
    fn arrange(&mut self, now: f64) {
        let frame = self.frame(now);
        let moved = frame.moves.iter().map(|moved| moved.area);
        self.view().unpainted.extend(moved.chain(frame.damage));
    }

    /// Looks whether something is there that a tool waits for.
    pub fn look_out(&mut self, lookout: &mut Lookout, now: f64) -> Option<Waited> {
        if lookout.is_due(now) {
            // A window that nobody sees gets no frames, and what moves in it would never come to its end.
            let shown = self.session.window();
            for number in self.session.windows() {
                self.use_window(number);
                self.arrange(now);
            }
            self.use_window(shown);
        }
        let beside = Beside {
            pictures: self.around.trace.pictures().len(),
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
        self.hear_wishes();
        let is_open = self.use_window(asked_about(question));
        // Everything has its place then.
        self.arrange(now);
        let origin = origin(&self.session, &self.sources, self.is_touched());
        // What has happened until a window was closed is told also then.
        let rest = Question {
            since: question.since,
            notes: question.notes,
            ..Question::default()
        };
        let asked = if is_open { question } else { &rest };
        let mut moment = live::tell(&mut self.session, origin, journal, asked);
        moment.name = self.name();
        moment.around = self.around();
        for window in &mut moment.windows {
            let view = &self.views[window.number as usize];
            window.title = view.title.as_ref().unwrap_or(&view.declared).clone();
        }
        if let Some(stop) = &mut moment.stop {
            let mut missing = self.missing.iter();
            let hint = missing.find(|(service, _)| source::is_about(&stop.message, service));
            stop.hint = hint.map(|(_, hint)| hint.clone()).or(stop.hint.take());
        }
        if !is_open {
            moment.window = asked_about(question);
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
            // For the tools it is about every program, also about one that doesn't follow it.
            text_size: _,
            high_contrast: _,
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
        let view = self.view();
        let is_shown = view.is_painted && view.unpainted.is_empty();
        if !is_shown || self.session.runtime().is_stale(number) {
            return Some(f64::MIN);
        }
        let code = self.session.runtime().wake_at();
        let code = code.filter(|_| self.session.stopped().is_none());
        let clocks = self.clocks.filter(|_| self.session.runtime().uses_clocks());
        let midnight = clocks.map(|clocks| clocks.midnight);
        let next = [self.view().next, code, midnight]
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
        let all = self.bounds();
        let view = self.view();
        view.next = frame.next;
        if !std::mem::replace(&mut view.is_painted, true) {
            view.unpainted.clear();
            frame.moves.clear();
            frame.damage = vec![all];
        }
        if !view.unpainted.is_empty() {
            // What is to be moved isn't on the screen yet as it was in the frame before.
            let moved = frame.moves.drain(..).map(|moved| moved.area);
            frame.damage.extend(moved);
            frame.damage.append(&mut view.unpainted);
        }
        frame
    }

    /// Where the picture has changed since the last [`frame`](Self::frame), because tools have done something or looked at it.
    pub fn changed_since(&mut self) -> Vec<IRect> {
        if !self.view().is_painted {
            return vec![self.bounds()];
        }
        std::mem::take(&mut self.view().unpainted)
    }

    /// The scene of the last frame, for a terminal and for assistive programs.
    pub fn scene(&mut self) -> &mut Scene {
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
    pub fn set_fonts(&mut self, mut fonts: FontDb) {
        self.fonts.borrow().add_to(&mut fonts);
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

/// The window that a question is about.
pub fn asked_about(question: &Question) -> u32 {
    question.window.unwrap_or(0)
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
