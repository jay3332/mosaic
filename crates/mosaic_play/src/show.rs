//! The program as people see it: it runs here, is painted into a picture, and hears what is done to it.
//!
//! The interpreter runs it and the engine paints it, the same as in tests and in the windows of a desktop. So all of it works before the
//! generator for the web can do everything, and nothing that the program does can reach the page.

mod input;
mod outside;

use std::rc::Rc;
use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, SourceMap, Symbol, obj};
use mosaic_interp::tools::{Lost, Session, Setup};
use mosaic_interp::{Look, Options, Trap};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{App, Program};
use mosaic_paint::{IRect, Pixmap, Renderer};
use mosaic_scene::{Ask, Input, Size};
use mosaic_text::{FontData, FontDb, Generic, assets};
use mosaic_tools::{Failure, Report, View};

use crate::components::{NOTHING, called};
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
    /// For the places of mistakes. The texts can be newer.
    sources: SourceMap,
    /// Its path, or nothing for the app of the program.
    component: Option<String>,
    /// When it was started, on the clock of the page.
    start: f64,
    renderer: Renderer,
    picture: Pixmap,
    /// Nothing of the picture is right any more.
    is_stale: bool,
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
    size: Size,
    scale: f32,
    look: Look,
    language: &'a str,
    seed: u64,
    epoch: f64,
    offset: f64,
    now: f64,
}

impl<'a> Wanted<'a> {
    fn read(request: &'a Json) -> Result<Self> {
        let number = |name, usual: f64| {
            optional(request, name, Json::as_f64, "a number").map(|n| n.unwrap_or(usual))
        };
        let flag = |name| {
            optional(request, name, Json::as_bool, "true or false").map(Option::unwrap_or_default)
        };
        let scale = number("scale", 1.0)?.clamp(0.25, 8.0);
        let side = |name, usual| number(name, usual).map(|n| n.clamp(1.0, LONGEST / scale) as f32);
        Ok(Self {
            component: optional(request, "component", Json::as_str, "a string")?,
            size: Size::new(side("width", 400.0)?, side("height", 600.0)?),
            scale: scale as f32,
            look: Look {
                dark: flag("dark")?,
                reduced_motion: flag("reduced_motion")?,
                rtl: optional(request, "rtl", Json::as_bool, "true or false")?,
                can_hover: !flag("touch")?,
            },
            language: optional(request, "language", Json::as_str, "a string")?.unwrap_or("en"),
            seed: number("seed", 1.0)?.to_bits(),
            epoch: number("epoch", 0.0)?,
            offset: number("offset", 0.0)?,
            now: number("now", 0.0)?,
        })
    }
}

impl Play {
    /// Starts the program, or lets it go on with its changed code.
    ///
    /// # Errors
    /// When the request makes no sense.
    pub fn show(&mut self, request: &Json) -> Result {
        let wanted = Wanted::read(request)?;
        self.workspace.checked();
        let report = self.workspace.report(View::default());
        if !report.is_ok() {
            return Ok(problems(&report));
        }
        let all = self.components();
        // What was shown goes on, if it is still there.
        let before = self
            .shown
            .as_ref()
            .and_then(|shown| shown.component.as_deref());
        let find = |name: &str| called(&all, name);
        let component = match wanted.component {
            Some(name) => match find(name) {
                Some(component) => Some(component),
                // Somebody has given it another name, which is no mistake of the page.
                None => {
                    let reason = format!("the program has no component `{name}`");
                    return Ok(
                        obj! { "ok" => false, "reason" => reason, "missing" => Json::Arr(Vec::new()) },
                    );
                }
            },
            None if self.workspace.checked().program.app.is_some() => None,
            None => match before.and_then(find).or(all.last()) {
                Some(component) => Some(component),
                None => {
                    return Ok(
                        obj! { "ok" => false, "reason" => NOTHING, "missing" => Json::Arr(Vec::new()) },
                    );
                }
            },
        };
        let component = component.map(String::as_str);
        let sources = self.workspace.sources();
        let program = match self.runnable(component) {
            Ok(program) => program,
            Err(error) => {
                let can_edit = |file| self.workspace.can_edit(file);
                let report = Report::new(sources, "", [&*error], &can_edit, View::default());
                return Ok(problems(&report));
            }
        };
        let sources = sources.clone();
        let lost = match &mut self.shown {
            Some(shown) if shown.component.as_deref() == component && shown.fits(&wanted) => {
                shown.go_on(program, sources)?
            }
            shown => {
                *shown = Some(Shown::start(program, sources, component, &wanted)?);
                Vec::new()
            }
        };
        Ok(
            obj! { "ok" => true, "component" => component.map(str::to_owned), "components" => all, "lost" => lost },
        )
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

    /// The code of the app, and of a component, with all that they need.
    fn runnable(
        &self,
        component: Option<&str>,
    ) -> std::result::Result<Rc<Program>, Box<Diagnostic>> {
        let mut program = self.workspace.checked().program.clone();
        if program.app.is_none() {
            program.app = themes_of_an_app(&program);
        }
        let keep = MonoOptions {
            roots: component.map(Symbol::new).into_iter().collect(),
            // The state of the program before may lack what is new.
            defaults: true,
            ..MonoOptions::app()
        };
        Ok(Rc::new(opt(
            mono_with(program, &keep)?,
            &OptOptions::default(),
        )))
    }
}

/// An app that has nothing but the usual themes, for a component that is shown alone. Without an app, `opt` writes the values of the light theme into the
/// program, and it is never dark.
fn themes_of_an_app(program: &Program) -> Option<App> {
    let called = |name: &str| {
        let mut themes = program.themes.iter_enumerated();
        themes.find(|(_, t)| t.name == name).map(|(id, _)| id)
    };
    let theme = called("Base")?;
    let terminal_theme = called("TerminalTheme").unwrap_or(theme);
    Some(App {
        name: Symbol::new(""),
        id: String::new(),
        title: String::new(),
        titles: Vec::new(),
        version: String::new(),
        icon: None,
        targets: Vec::new(),
        theme,
        dark_theme: called("BaseDark").unwrap_or(theme),
        terminal_theme,
        terminal_dark_theme: called("TerminalThemeDark").unwrap_or(terminal_theme),
        fidelity: Default::default(),
        optimize: Default::default(),
        provides: Vec::new(),
        on_stop: None,
        windows: Vec::new(),
        routes: Vec::new(),
        on_stop: None,
        span: Default::default(),
    })
}

fn nothing_shown() -> Failure {
    Failure::usage("no program is shown").hint("`show` starts one.")
}

impl Shown {
    fn start(
        program: Rc<Program>,
        sources: SourceMap,
        component: Option<&str>,
        wanted: &Wanted<'_>,
    ) -> Result<Self> {
        let setup = Setup {
            component: component.map(str::to_owned),
            size: wanted.size,
            scale: wanted.scale,
            look: wanted.look,
            still: false,
            ..Setup::default()
        };
        // All of them are written here, because the usual ones would bring all fonts with them.
        let places = sources.clone();
        let options = Options {
            fonts: Rc::new(fonts),
            step_limit: None,
            cancel: Arc::default(),
            most_calls: 10_000,
            stack_limit: STACK,
            is_live: true,
            look: wanted.look,
            // `pixel` of a drawing runs in the interpreter.
            shaders: None,
            spirv: None,
            places: Some(Rc::new(move |span| places.locate(span))),
        };
        let outside = Box::new(Outside::new(wanted));
        let session = Session::start(program, outside, setup, options)
            .map_err(|wrong| Failure::usage(wrong.0))?;
        Ok(Self {
            session,
            sources,
            component: component.map(str::to_owned),
            start: wanted.now,
            renderer: Renderer::new(),
            picture: Pixmap::default(),
            is_stale: true,
        })
    }

    /// Whether the program can go on like this. Another size comes with the input, but what the person prefers changes the theme.
    fn fits(&self, wanted: &Wanted<'_>) -> bool {
        self.session.setup().look == wanted.look && self.session.stopped().is_none()
    }

    /// Goes on with changed code. Gives the names of states that couldn't be kept.
    fn go_on(&mut self, program: Rc<Program>, sources: SourceMap) -> Result<Vec<Json>> {
        let restored = self.session.reload(program);
        let restored = restored.map_err(|wrong| Failure::usage(wrong.0))?;
        (self.sources, self.is_stale) = (sources, true);
        let name =
            |lost: &Lost| Some(obj! { "name" => lost.cell?.as_str(), "why" => lost.why.as_str() });
        Ok(restored.lost.iter().filter_map(name).collect())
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
        let mut json = trap
            .span()
            .map_or(obj! {}, |span| place(&self.sources, span));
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
    fonts
}

/// What a scene wants from the page.
fn asked(ask: Ask) -> (String, Json) {
    let (name, json) = match ask {
        Ask::Copy(text) => ("copy", (&*text).into()),
        Ask::Paste => ("paste", true.into()),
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
