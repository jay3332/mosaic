//! Sound that nobody has asked for, long recordings as short sounds, and files that a target can't play.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    App, CompId, Const, Expr, ExprKind, Func, FuncBody, Program, Stmt, StmtKind, Ty, View,
};

use super::called::DEEPEST;
use crate::hash::Set;
use crate::text::list_of_names;

/// The length from which a recording is for a `player`, in milliseconds.
const LONG: f64 = 30_000.0;

/// So long, in milliseconds, a sound may be that nobody has asked for: criterion 1.4.2.
const SHORT: f64 = 3_000.0;

/// What needs something of the system that isn't always there, by target.
const NOT_ALWAYS: [(&str, &[&str], &str); 5] = [
    ("linux", &["m4a", "opus", "mp4", "webm"], NEEDS_GSTREAMER),
    ("terminal", &["m4a", "opus", "mp4", "webm"], NEEDS_GSTREAMER),
    ("macos", &["webm"], NOT_BY_APPLE),
    ("ios", &["webm"], NOT_BY_APPLE),
    (
        "windows",
        &["opus"],
        "Windows can't read Opus in a file of its own",
    ),
];
const NEEDS_GSTREAMER: &str = "on Linux, GStreamer has to be installed for it";
const NOT_BY_APPLE: &str = "Apple's systems can't read it outside of a browser";

/// The fields of `Media` that are looked at.
const ADDRESS: usize = 0;
const LENGTH: usize = 5;

/// The function of a service that this calls, with its arguments.
fn called<'p>(program: &'p Program, e: &'p Expr, service: &str) -> Option<(&'p str, &'p [Expr])> {
    let ExprKind::CallService(of, method, args) = &e.kind else {
        return None;
    };
    let of = &program.services[*of];
    if of.name != service {
        return None;
    }
    let func = &program.funcs[*of.methods.get(*method as usize)?];
    let name = func.name.as_str().rsplit('.').next()?;
    Some((name, args))
}

/// The value itself, without what only makes another type of it.
fn plain(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Some(inner) | ExprKind::Convert(_, inner) => plain(inner),
        ExprKind::Block(stmts, Some(last)) if stmts.is_empty() => plain(last),
        _ => e,
    }
}

/// A field of a `Media` that the program has written out, also behind a constant and after `with`.
fn field<'p>(program: &'p Program, media: &'p Expr, of: usize, depth: u32) -> Option<&'p Expr> {
    if depth > DEEPEST {
        return None;
    }
    let (named, last): (&[Stmt], &Expr) = match &media.kind {
        ExprKind::Global(id) => {
            return field(program, &program.globals[*id].value.expr, of, depth + 1);
        }
        ExprKind::Block(stmts, Some(last)) => (stmts, last),
        _ => (&[], media),
    };
    let ExprKind::Struct(fields) = &last.kind else {
        return None;
    };
    match program.types.get(last.ty) {
        Ty::Struct(id, _) if program.structs[*id].name == "Media" => {}
        _ => return None,
    }
    let found = fields.get(of)?;
    let ExprKind::Field(from, _) = &found.kind else {
        return Some(plain(found));
    };
    // `with` takes the other fields from the value before it.
    let before = match &from.kind {
        ExprKind::Local(local) => named.iter().find_map(|stmt| match &stmt.kind {
            StmtKind::Let(of, value) if of == local => Some(value),
            _ => None,
        })?,
        _ => from,
    };
    field(program, before, of, depth + 1)
}

/// How long the recording is that this gets, in milliseconds, if the program says so.
fn length(program: &Program, media: &Expr) -> Option<f64> {
    match field(program, media, LENGTH, 0)?.kind {
        ExprKind::Const(Const::Float(length)) => Some(length),
        _ => None,
    }
}

/// The address of a recording: a text, or that of a file that comes with the program.
fn address(of: &Expr) -> Option<Symbol> {
    match &of.kind {
        ExprKind::Const(Const::Str(text)) => Some(*text),
        ExprKind::Call(_, _, args) => match &args[..] {
            [only] => address(only),
            _ => None,
        },
        _ => None,
    }
}

struct Search<'p> {
    program: &'p Program,
    /// The targets that the app names. Without any it is for all of them, and then nothing is said.
    targets: &'p [Symbol],
    /// Files that something was said about. Another place of the same one needs no message of its own.
    told: Set<Symbol>,
    found: Vec<Diagnostic>,
}

impl Visitor for Search<'_> {
    fn expr(&mut self, e: &Expr) {
        let program = self.program;
        if let Some(("play", args)) = called(program, e, "sounds")
            && let Some(sound) = args.first()
            && let Some(length) = length(program, sound)
            && length > LONG
        {
            let seconds = (length / 1000.0).round();
            let (minutes, seconds) = ((seconds / 60.0).floor(), seconds % 60.0);
            let message =
                format!("this is {minutes}:{seconds:02} long, and `sounds` is for short ones");
            let found = Diagnostic::warning("media.long", sound.span, message)
                .note("`player.play` plays it bit by bit, and lets people pause it");
            self.found.push(found);
        }
        // Each is looked at where it is written, and not again behind the name of a constant.
        if !self.targets.is_empty()
            && let ExprKind::Struct(_) = e.kind
            && let Some(place) = field(program, e, ADDRESS, 0)
            && let Some(name) = address(place)
        {
            self.format(name, place.span);
        }
        read::walk_expr(self, e);
    }
}

impl Search<'_> {
    fn format(&mut self, name: Symbol, at: Span) {
        let path = name.as_str().split(['?', '#']).next().unwrap_or_default();
        let Some((_, ending)) = path.rsplit_once('.') else {
            return;
        };
        let ending = ending.to_ascii_lowercase();
        let is_meant = |target: &str| self.targets.iter().any(|named| *named == target);
        let lacking = NOT_ALWAYS
            .iter()
            .filter(|(target, endings, _)| is_meant(target) && endings.contains(&ending.as_str()));
        let lacking: Vec<_> = lacking.collect();
        if lacking.is_empty() || !self.told.insert(name) {
            return;
        }
        let names = list_of_names(lacking.iter().map(|(target, ..)| target));
        let message = format!("`.{ending}` can't always be played on {names}");
        let mut found = Diagnostic::warning("media.format", at, message);
        let mut reasons: Vec<&str> = Vec::new();
        for (_, _, reason) in lacking {
            if !reasons.contains(reason) {
                reasons.push(reason);
                found = found.note(*reason);
            }
        }
        found =
            found.note("`.mp3`, `.ogg` with Vorbis, `.flac` and `.wav` can be played everywhere");
        self.found.push(found);
    }
}

/// Looks for a beginning that comes with the start of the program.
struct Start<'p> {
    program: &'p Program,
    seen: Set<CompId>,
    found: Vec<Diagnostic>,
}

impl Start<'_> {
    /// Everything that is there in any case once this component is shown.
    fn comp(&mut self, id: CompId) {
        if !self.seen.insert(id) {
            return;
        }
        let program = self.program;
        let comp = &program.comps[id];
        for mount in &comp.mounts {
            self.mount(&program.funcs[*mount]);
        }
        if let Some(root) = comp.blocks.raw.first() {
            root.views.iter().for_each(|view| self.view(id, view));
        }
    }

    fn view(&mut self, id: CompId, view: &View) {
        match view {
            View::Node(node) => node.children.iter().for_each(|view| self.view(id, view)),
            View::Comp(usage) => self.comp(usage.comp),
            View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                let views = &self.program.comps[id].blocks[*body].views;
                views.iter().for_each(|view| self.view(id, view));
            }
            View::If { .. } | View::Match { .. } | View::For { .. } | View::Slot { .. } => {}
        }
    }

    fn short(&mut self, at: Span) {
        let message = "this sounds as soon as the program starts, for more than 3s";
        let found = Diagnostic::warning("access.unasked_sound", at, message)
            .note(
                "whoever uses a screen reader can't hear it over the sound, and nobody can end it",
            )
            .note("play it when somebody presses a button, or a shorter one");
        self.found.push(found);
    }

    fn mount(&mut self, func: &Func) {
        let mut is_muted = false;
        if let FuncBody::Expr(body) = &func.body {
            self.does(body, &mut is_muted);
        }
    }

    /// Goes through what a function does in any case, one thing after the other.
    fn does(&mut self, e: &Expr, is_muted: &mut bool) {
        match &e.kind {
            ExprKind::Block(stmts, last) => {
                for Stmt { kind, .. } in stmts {
                    match kind {
                        StmtKind::Let(_, e) | StmtKind::Expr(e) => self.does(e, is_muted),
                        StmtKind::Return(e) => {
                            if let Some(e) = e {
                                self.does(e, is_muted);
                            }
                            return;
                        }
                        _ => {}
                    }
                }
                if let Some(last) = last {
                    self.does(last, is_muted);
                }
            }
            ExprKind::Await(inner) | ExprKind::Spawn(inner) => self.does(inner, is_muted),
            _ => match called(self.program, e, "player") {
                // Whatever it is given, somebody has thought of it.
                Some(("set_muted", _)) => *is_muted = true,
                Some(("play" | "play_all" | "resume", _)) if !*is_muted => {
                    let message = "this plays as soon as the program starts";
                    let found = Diagnostic::warning("access.unasked_sound", e.span, message)
                        .note("whoever uses a screen reader can't hear it over the sound, and a browser refuses it")
                        .note("play when somebody presses a button, or call `player.set_muted(true)` before");
                    self.found.push(found);
                }
                _ => {
                    if let Some(("play", [sound, ..])) = called(self.program, e, "sounds")
                        && length(self.program, sound).is_some_and(|length| length > SHORT)
                    {
                        self.short(e.span);
                    }
                }
            },
        }
    }
}

pub(super) fn sounds(program: &Program, is_library: &dyn Fn(Span) -> bool) -> Vec<Diagnostic> {
    // Programs without sound have neither.
    let is_used = |name: &str| program.services.iter().any(|of| of.name == name);
    if !is_used("player") && !is_used("sounds") {
        return Vec::new();
    }
    let app: Option<&App> = program.app.as_ref();
    let mut search = Search {
        program,
        targets: app.map_or(&[], |app| &app.targets),
        told: Set::default(),
        found: Vec::new(),
    };
    for global in program.globals.iter().filter(|of| !is_library(of.span)) {
        search.code(&global.value);
    }
    for func in program.funcs.iter().filter(|of| !is_library(of.span)) {
        search.func(func);
    }
    for comp in program.comps.iter().filter(|of| !is_library(of.span)) {
        search.component(comp);
    }
    let mut start = Start {
        program,
        seen: Set::default(),
        found: search.found,
    };
    for window in app.iter().flat_map(|app| &app.windows) {
        start.comp(window.comp);
    }
    start.found
}
