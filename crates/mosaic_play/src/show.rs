//! The program as people see it: it runs here, is painted into a picture, and hears what is done to it.
//!
//! The interpreter runs it and the engine paints it, the same as in tests and in the windows of a desktop. So all of it works before the
//! generator for the web can do everything, and nothing that the program does can reach the page.

mod choices;
mod input;
mod outside;

use std::rc::Rc;
use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_interp::platform::Nowhere;
use mosaic_interp::tools::{Lost, Session, Setup, Wrong};
use mosaic_interp::{Options, Trap};
use mosaic_paint::{IRect, Pixmap, Renderer};
use mosaic_scene::{Ask, Input, Point, Size};
use mosaic_text::{FontData, FontDb, Generic, assets};
use mosaic_tools::stage::{self, Extent, Refusal, Subject, Surroundings, Time};
use mosaic_tools::{Failure, View};

use crate::components::{Component, NOTHING, called};
use crate::play::{Play, Result, optional, place, problems};
use outside::Outside;

/// How much of the module's stack the program may use, of 4 MB. Browsers have less for the calls themselves, which nobody can count, and with
/// this much it is the program that stops, with its place, and not the module.
const STACK: usize = 512 << 10;

/// The longest side of a picture, in pixels. More than any screen has, and the picture still fits in memory.
const LONGEST: f64 = 8192.0;

/// A program that runs, and its picture.
pub(crate) struct Shown {
    session: Session,
    /// What runs, and what is around it. Its texts are those of the program that runs, and the ones of the workspace can be newer.
    play: stage::Play,
    /// Its path, or nothing for the app of the program.
    component: Option<String>,
    /// Which state of the files it is from.
    version: u64,
    /// When it was started, on the clock of the page.
    start: f64,
    renderer: Renderer,
    picture: Pixmap,
    /// Nothing of the picture is right any more.
    is_stale: bool,
    /// How far down what is in the window reaches, if the window is as high as that.
    bottom: Option<f32>,
}

impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shown")
            .field("component", &self.component)
            .finish_non_exhaustive()
    }
}

/// How somebody wants to see it.
struct Wanted<'a> {
    component: Option<&'a str>,
    around: Surroundings,
    /// Services have stand-ins, and the answer says what can be chosen.
    is_on_stage: bool,
    seed: u64,
    now: f64,
}

impl<'a> Wanted<'a> {
    fn read(request: &'a Json) -> Result<Self> {
        let maybe = |name| optional(request, name, Json::as_f64, "a number");
        let number = |name, usual: f64| maybe(name).map(|n| n.unwrap_or(usual));
        let maybe_flag = |name| optional(request, name, Json::as_bool, "true or false");
        let flag = |name| maybe_flag(name).map(Option::unwrap_or_default);
        let text = |name| optional(request, name, Json::as_str, "a string");
        let fields = |name| optional(request, name, fields, "an object");

        let is_on_stage = flag("stage")?;
        let text_scale = maybe("text_scale")?.map(|scale| scale.to_string());
        // These are written as for `mosaic render`.
        let words = [
            ("size", text("size")?),
            ("locale", text("locale")?),
            ("text-scale", text_scale.as_deref()),
        ];
        let words = words
            .into_iter()
            .filter_map(|(name, word)| Some((name, word?)));
        let mut around = Surroundings::read(words)?.swap_remove(0);

        let scale = number("scale", 1.0)?.clamp(0.25, 8.0);
        let side = |side: f64| side.clamp(1.0, LONGEST / scale) as f32;
        let (width, height) = (maybe("width")?, maybe("height")?);
        if let Some(size) = &mut around.size {
            size.width = side(size.width.into());
            size.height = size.height.map(|height| side(height.into()));
        } else if !is_on_stage || width.is_some() || height.is_some() {
            around.size = Some(Extent {
                width: side(width.unwrap_or(400.0)),
                height: Some(side(height.unwrap_or(600.0))),
            });
        }
        if let Some(language) = text("language")?.or((!is_on_stage).then_some("en"))
            && text("locale")?.is_none()
        {
            around.language = language.to_owned();
        }
        let services = fields("with")?.unwrap_or_default().iter();
        let services = services.map(|(service, by)| match by.as_str() {
            Some(by) => Ok((service.clone(), by.to_owned())),
            None => Err(Failure::usage(format!(
                "`with` has no name for `{service}`"
            ))),
        });
        Ok(Self {
            component: text("component")?,
            around: Surroundings {
                props: fields("props")?.unwrap_or_default().to_vec(),
                scale: scale as f32,
                dark: flag("dark")?,
                theme: text("theme")?.map(str::to_owned),
                rtl: maybe_flag("rtl")?,
                reduced_motion: flag("reduced_motion")?,
                touch: flag("touch")?,
                services: services.collect::<Result<_>>()?,
                time: Time {
                    at: number("epoch", 0.0)?,
                    offset: number("offset", 0.0)?,
                },
                ..around
            },
            is_on_stage,
            seed: number("seed", 1.0)?.to_bits(),
            now: number("now", 0.0)?,
        })
    }
}

fn fields(json: &Json) -> Option<&[(String, Json)]> {
    match json {
        Json::Obj(fields) => Some(fields),
        _ => None,
    }
}

/// Why there is nothing to see, which is no mistake of the page.
fn because(reason: String) -> Json {
    obj! { "ok" => false, "reason" => reason, "missing" => Json::Arr(Vec::new()) }
}

impl Play {
    /// Starts the program, or lets it go on with its changed code.
    ///
    /// # Errors
    /// When the request makes no sense.
    pub fn show(&mut self, request: &Json) -> Result {
        let mut wanted = Wanted::read(request)?;
        let all = self.components();
        let component = match self.component(&all, wanted.component) {
            Ok(component) => component,
            Err(reason) => {
                // What is wrong with the program says more.
                let report = self.workspace.report(View::default());
                return Ok(match report.is_ok() {
                    true => because(reason),
                    false => problems(&report),
                });
            }
        };
        let subject = component.map_or(Subject::App(None), |component| Subject::Component {
            file: self.workspace.sources().file(component.file).path.clone(),
            name: component.name.clone(),
        });
        let prepared = match wanted.is_on_stage {
            true => self.with_stand_ins(&subject, &mut wanted.around),
            false => self.prepare(&subject, &wanted.around, false),
        };
        let mut play = match prepared {
            Ok(play) => play,
            Err(answer) => return answer,
        };
        if !wanted.is_on_stage && !play.left_out.is_empty() {
            // Whoever isn't told which files are left out has to hear what is wrong with them.
            return Ok(problems(&self.workspace.report(View::default())));
        }
        play.setup.still = false;
        // What was chosen for a property that is gone isn't wrong. It can come back.
        let props = choices::properties(&play);
        play.setup
            .props
            .retain(|(name, _)| props.iter().any(|prop| prop.name == *name));
        let mut wrong = Vec::new();
        if play.around.text_scale != 1.0 {
            play.setup.tokens = larger_text(&play)?;
        }

        let path = component.map(|component| component.path.as_str());
        let lost = match &mut self.shown {
            Some(shown)
                if shown.component.as_deref() == path && shown.session.stopped().is_none() =>
            {
                shown.go_on(play, self.version, &mut wrong)?
            }
            shown => {
                *shown = Some(Shown::start(play, path, self.version, &wanted, &mut wrong)?);
                Vec::new()
            }
        };
        let paths: Vec<_> = all
            .iter()
            .map(|component| component.path.as_str())
            .collect();
        let has_app = self.has_app();
        let mut answer =
            obj! { "ok" => true, "component" => path, "components" => paths, "lost" => lost };
        if let (true, Some(shown), Json::Obj(fields)) =
            (wanted.is_on_stage, &mut self.shown, &mut answer)
        {
            fields.push(("has_app".into(), has_app.into()));
            let left_out = shown.play.left_out.clone();
            fields.push(("left_out".into(), left_out.into()));
            fields.push(("wrong".into(), wrong.into()));
            fields.push(("choices".into(), shown.choices(&self.workspace)));
            fields.push(("stand_ins".into(), shown.stand_ins()));
        }
        Ok(answer)
    }

    /// What to show, or why there is nothing.
    fn component<'a>(
        &self,
        all: &'a [Component],
        wanted: Option<&str>,
    ) -> std::result::Result<Option<&'a Component>, String> {
        if let Some(name) = wanted {
            // Somebody may have given it another name.
            let found = called(all, name);
            return match found {
                Some(_) => Ok(found),
                None => Err(format!("the program has no component `{name}`")),
            };
        }
        if self.has_app() {
            return Ok(None);
        }
        // What was shown goes on, if it is still there.
        let before = self
            .shown
            .as_ref()
            .and_then(|shown| shown.component.as_deref());
        let found = before.and_then(|name| called(all, name)).or(all.last());
        found.map(Some).ok_or_else(|| NOTHING.to_owned())
    }

    /// The program as [`prepare`](Self::prepare) makes it, with stand-ins for the services that it uses and nothing provides, which are then in
    /// `around`.
    fn with_stand_ins(
        &self,
        subject: &Subject,
        around: &mut Surroundings,
    ) -> std::result::Result<stage::Play, Result> {
        let chosen = around.services.clone();
        let is_free = |service: &str| !chosen.iter().any(|(known, _)| known == service);
        // Most often they are those from before, and then the program is made only once.
        let before = self.shown.as_ref().map(|shown| &shown.play);
        let before = before.filter(|play| play.subject == *subject);
        let missing = before.map(|play| choices::missing_services(play, is_free));
        let mut stand_ins = missing.unwrap_or_default();
        for _ in 0..3 {
            around.services.clone_from(&chosen);
            around.services.extend(stand_ins.iter().cloned());
            match self.prepare(subject, around, true) {
                Ok(play) => {
                    // They can need others.
                    let missing = choices::missing_services(&play, is_free);
                    if missing == stand_ins {
                        return Ok(play);
                    }
                    stand_ins = missing;
                }
                Err(_) if !stand_ins.is_empty() => stand_ins.clear(),
                Err(answer) => return Err(answer),
            }
        }
        self.prepare(subject, around, true)
    }

    /// The program with only what is shown, or what to answer if it can't be. If only something around it is different, nothing is
    /// done again.
    fn prepare(
        &self,
        subject: &Subject,
        around: &Surroundings,
        is_quick: bool,
    ) -> std::result::Result<stage::Play, Result> {
        let is_chosen = around.theme.is_some() || !around.services.is_empty();
        let known = self
            .shown
            .as_ref()
            .map(|shown| (&shown.play, shown.version));
        let play = match known {
            Some((play, version)) if version == self.version && play.subject == *subject => {
                play.with(&self.workspace, around)
            }
            // Nobody waits for more than that after every letter.
            _ if is_quick => stage::Play::quickly(&self.workspace, subject, around),
            _ => stage::Play::new(&self.workspace, subject, around),
        };
        play.map_err(|refusal| match refusal {
            Refusal::Errors(view) => Ok(problems(&self.workspace.report(view))),
            // It was chosen for another program. Whoever asked can do so again without it.
            Refusal::Failure(failure) if is_chosen => Err(failure),
            Refusal::Failure(failure) => Ok(because(failure.message)),
        })
    }

    /// Something that a person did to the program that is shown.
    ///
    /// # Errors
    /// When the request makes no sense.
    pub fn input(&mut self, events: &[Json]) -> Result {
        let shown = self.shown.as_mut().ok_or_else(nothing_shown)?;
        let mut used = false;
        for event in events {
            for input in input::read(event, shown.start)? {
                let is_used = shown.input(input);
                used |= is_used;
                // A key that somebody has used types nothing.
                if is_used {
                    break;
                }
            }
        }
        Ok(obj! { "ok" => true, "used" => used })
    }

    /// Lets the program go on until a time in ms, on the clock that `show` had, and paints what is different then.
    ///
    /// # Errors
    /// When nothing is shown.
    pub fn frame(&mut self, now: f64) -> Result {
        Ok(self.shown.as_mut().ok_or_else(nothing_shown)?.frame(now))
    }

    /// The picture of the program, as of the last [`frame`](Self::frame): premultiplied, with the bytes of each pixel in the order R, G, B, A.
    pub fn picture(&self) -> &[u8] {
        self.shown
            .as_ref()
            .map_or(&[], |shown| shown.picture.bytes())
    }

    /// What in the source the view at a point is, in px, or without a point the view that has the focus.
    ///
    /// # Errors
    /// When nothing is shown, or the request makes no sense.
    pub fn at(&mut self, request: &Json) -> Result {
        let side = |name| optional(request, name, Json::as_f64, "a number");
        let shown = self.shown.as_mut().ok_or_else(nothing_shown)?;
        let project = self.workspace.project();
        let mut node = match (side("x")?, side("y")?) {
            (Some(x), Some(y)) => shown
                .session
                .scene()
                .view_at(Point::new(x as f32, y as f32)),
            (None, None) => shown.session.scene().focused(),
            _ => return Err(Failure::usage("`x` and `y` belong together")),
        };
        while let Some(view) = node {
            // Inside of a view of the library, it is that view.
            let own = shown.session.source_of(view);
            let own = own.filter(|span| !span.is_empty() && !project.is_std(span.file));
            let scene = shown.session.scene();
            if let Some(span) = own {
                let mut answer = place(&shown.play.sources, span);
                if let Json::Obj(fields) = &mut answer {
                    fields.insert(0, ("ok".into(), true.into()));
                    let area = scene.rect(view).map(|(at, size)| {
                        [at.x, at.y, size.width, size.height].map(|side| Json::Num(side.into()))
                    });
                    fields.extend(area.map(|area| ("area".into(), Json::Arr(area.into()))));
                }
                return Ok(answer);
            }
            node = scene.parent(view);
        }
        Ok(obj! { "ok" => true })
    }
}

fn nothing_shown() -> Failure {
    Failure::usage("no program is shown").hint("`show` starts one.")
}

/// The tokens for text of another size, which is what the program makes of its themes.
fn larger_text(play: &stage::Play) -> Result<Vec<(String, mosaic_interp::data::Data)>> {
    let nowhere = Box::new(Nowhere::default());
    let session = Session::start(
        play.program.clone(),
        nowhere,
        play.setup.clone(),
        options(play),
    );
    let mut session = session.map_err(|wrong| Failure::usage(wrong.0))?;
    Ok(stage::larger_text(&mut session, play.around.text_scale))
}

fn options(play: &stage::Play) -> Options {
    let sources = play.sources.clone();
    // All of them are written here, because the usual ones would bring all fonts with them.
    Options {
        fonts: Rc::new(fonts),
        step_limit: None,
        pixel_limit: None,
        before_act: None,
        counts: None,
        traces: false,
        cancel: Arc::default(),
        most_calls: 10_000,
        stack_limit: STACK,
        is_live: true,
        look: play.setup.look,
        // `pixel` of a drawing runs in the interpreter.
        shaders: None,
        checks_proofs: false,
        spirv: None,
        places: Some(Rc::new(move |span| sources.locate(span))),
    }
}

/// Tries something with a setup, without the properties that can't have the values that were chosen for them.
fn with_what_fits<T>(
    setup: &mut Setup,
    wrong: &mut Vec<Json>,
    mut start: impl FnMut(Setup) -> std::result::Result<T, Wrong>,
) -> Result<T> {
    loop {
        let Wrong(why) = match start(setup.clone()) {
            Ok(done) => return Ok(done),
            Err(wrong) => wrong,
        };
        let why_of = |name: &str| why.strip_prefix(&format!("this can't be `{name}`: "));
        let found = setup
            .props
            .iter()
            .position(|(name, _)| why_of(name).is_some());
        let Some(at) = found else {
            return Err(Failure::usage(why));
        };
        let (name, _) = setup.props.remove(at);
        wrong.push(obj! { "name" => name.as_str(), "why" => why_of(&name) });
    }
}

impl Shown {
    fn start(
        mut play: stage::Play,
        component: Option<&str>,
        version: u64,
        wanted: &Wanted<'_>,
        wrong: &mut Vec<Json>,
    ) -> Result<Self> {
        let options = options(&play);
        let program = play.program.clone();
        let session = with_what_fits(&mut play.setup, wrong, |setup| {
            let outside = Box::new(Outside::new(wanted));
            Session::start(program.clone(), outside, setup, options.clone())
        })?;
        let mut shown = Self {
            session,
            play,
            component: component.map(str::to_owned),
            version,
            start: wanted.now,
            renderer: Renderer::new(),
            picture: Pixmap::default(),
            is_stale: true,
            bottom: None,
        };
        shown.fit();
        Ok(shown)
    }

    /// Goes on with changed code, or with something else around it. Gives the names of states that couldn't be kept.
    fn go_on(
        &mut self,
        mut play: stage::Play,
        version: u64,
        wrong: &mut Vec<Json>,
    ) -> Result<Vec<Json>> {
        self.version = version;
        let is_same = {
            let (old, new) = (&self.play, &play);
            Rc::ptr_eq(self.session.program(), &new.program)
                && old.around.language == new.around.language
                && old.setup.tokens == new.setup.tokens
                && self.session.setup().props == new.setup.props
                && old.setup.services == new.setup.services
        };
        if is_same {
            // What is around it can change while it runs.
            let size = self.session.scene().window_size();
            let (before, now) = (self.play.around.size, play.around.size);
            let is_resized = match play.size().height {
                Some(_) => size != play.setup.size,
                None => before != now || size.width != play.setup.size.width,
            };
            self.is_stale |= is_resized || self.session.scene().scale() != play.setup.scale;
            self.session.set_look(play.setup.look);
            self.session.rescale(play.setup.scale);
            if is_resized {
                self.session.resize(play.setup.size);
            }
            self.play = play;
            if is_resized {
                self.fit();
            }
            return Ok(Vec::new());
        }
        if let Some(outside) = self.session.platform::<Outside>() {
            outside.set_language(&play.around.language);
        }
        let (session, program) = (&mut self.session, play.program.clone());
        let restored = with_what_fits(&mut play.setup, wrong, |setup| {
            session.reload_with(program.clone(), setup)
        })?;
        (self.play, self.is_stale) = (play, true);
        self.fit();
        let name =
            |lost: &Lost| Some(obj! { "name" => lost.cell?.as_str(), "why" => lost.why.as_str() });
        Ok(restored.lost.iter().filter_map(name).collect())
    }

    /// Makes the window as high as what is in it, if nobody said how high it is.
    fn fit(&mut self) {
        self.bottom = None;
        if self.play.size().height.is_some() {
            return;
        }
        let usual = self.play.setup.size;
        if self.session.scene().window_size() != usual {
            self.session.resize(usual);
        }
        let most = (LONGEST as f32 / self.play.setup.scale).floor();
        let height = stage::height(&mut self.session).min(most);
        if height != usual.height {
            self.session.resize(Size::new(usual.width, height));
        }
        self.is_stale = true;
        self.bottom = Some(stage::height(&mut self.session));
    }

    fn input(&mut self, input: Input) -> bool {
        if let Input::Resize { .. } = input {
            self.is_stale = true;
        }
        match self.session.windows().first() {
            Some(window) => self.session.runtime().input(*window, input),
            None => false,
        }
    }

    fn frame(&mut self, now: f64) -> Json {
        let now = now - self.start;
        let runtime = self.session.runtime();
        runtime.wake(now);
        while let Some((id, answer)) = runtime.platform().finished() {
            runtime.finished(id, answer);
        }
        if let Some(window) = self.session.windows().first().copied()
            && self.bottom.is_some()
        {
            // What has happened since the last picture can have made it higher or lower.
            self.session.runtime().frame(window, now);
            if self.bottom != Some(stage::height(&mut self.session)) {
                self.fit();
            }
        }
        let mut answer = vec![("ok".into(), true.into())];
        let mut next = None;
        if let Some(window) = self.session.windows().first().copied() {
            next = self.paint(window, now, &mut answer);
        }
        let next = [next, self.session.runtime().wake_at()]
            .into_iter()
            .flatten();
        let next = next.reduce(f64::min);
        let next = next.map_or(Json::Null, |next| Json::Num(next + self.start));
        answer.push(("next".into(), next));
        if let Some(outside) = self.session.platform::<Outside>() {
            let printed = std::mem::take(&mut outside.printed);
            answer.push(("printed".into(), printed.into()));
            outside.asked.drain(..).for_each(|ask| answer.push(ask));
            if let Some(unanswered) = outside.unanswered() {
                answer.push(("stand_ins".into(), self.stand_ins()));
                answer.push(("unanswered".into(), unanswered.into()));
            }
        }
        if let Some(trap) = self.session.stopped() {
            answer.push(("stopped".into(), self.reason(trap)));
        }
        Json::Obj(answer)
    }

    /// Makes one frame of the window. Says when the next one is due.
    fn paint(&mut self, window: u32, now: f64, answer: &mut Vec<(String, Json)>) -> Option<f64> {
        let runtime = self.session.runtime();
        let frame = runtime.frame(window, now);
        let scene = runtime.window_scene(window);
        let (size, scale) = (scene.window_size(), scene.scale());
        let side = |side: f32| (side * scale).round().max(0.0) as u32;
        let (width, height) = (side(size.width), side(size.height));
        let mut areas = Vec::new();
        if self.is_stale {
            self.is_stale = false;
            self.picture.reset(width, height);
            areas.push(self.picture.bounds());
        } else {
            for part in &frame.moves {
                part.apply(&mut self.picture);
            }
            areas.extend(frame.damage);
        }
        for area in &areas {
            scene.paint(&mut self.renderer.paint(&mut self.picture, *area), *area);
        }
        // Whoever copies the picture needs what has moved, too.
        areas.extend(frame.moves.iter().map(|part| part.area));
        let area = |area: &IRect| Json::from(vec![area.left, area.top, area.right, area.bottom]);
        answer.push(("width".into(), width.into()));
        answer.push(("height".into(), height.into()));
        answer.push(("areas".into(), Json::Arr(areas.iter().map(area).collect())));
        answer.extend(scene.take_asks().into_iter().map(asked));
        frame.next
    }

    /// Why the program has stopped.
    fn reason(&self, trap: &Trap) -> Json {
        let sources = &self.play.sources;
        let at = trap.places(|span| mosaic_tools::report::is_of_program(sources, span));
        let mut json = at.map_or(obj! {}, |(span, _)| place(sources, span));
        if let Json::Obj(fields) = &mut json {
            fields.insert(0, ("message".into(), trap.message().into()));
        }
        json
    }
}

/// The upright fonts that come with Mosaic. The others would be half as much again to load, and letters without an italic are slanted.
fn fonts() -> FontDb {
    let mut fonts = FontDb::new();
    for font in [assets::INTER, assets::JETBRAINS_MONO] {
        let added = fonts.register(FontData::from_static(font));
        added.expect("a font of the repository");
    }
    for generic in Generic::ALL {
        let is_mono = generic == Generic::Mono;
        fonts.set_generic(generic, if is_mono { "JetBrains Mono" } else { "Inter" });
    }
    #[cfg(target_family = "wasm")]
    fonts.set_painter(crate::wasm::PAINTER);
    fonts
}

/// What a scene wants from the page.
fn asked(ask: Ask) -> (String, Json) {
    let (name, json) = match ask {
        Ask::Copy(text) => ("copy", (&*text).into()),
        Ask::Paste { .. } => ("paste", true.into()),
        Ask::Cursor(cursor) => ("cursor", cursor.name().into()),
        Ask::Open(url) => ("open", (&*url).into()),
        Ask::TextInput(None) => ("field", false.into()),
        Ask::TextInput(Some(field)) => {
            let (at, size) = field.caret;
            let (from, to) = field.selection;
            let json = obj! {
                "x" => f64::from(at.x),
                "y" => f64::from(at.y),
                "height" => f64::from(size.height),
                "kind" => field.kind.name(),
                "multiline" => field.multiline,
                "text" => &*field.text,
                "selection" => vec![from, to],
            };
            ("field", json)
        }
    };
    (name.to_owned(), json)
}
