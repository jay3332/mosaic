//! `mosaic tree`: what is on the screen, as text.
//!
//! The scene knows every view. What a component of the library is made of tells nothing to somebody who uses it, so of that, only
//! what people can read or use is left: a button is one line.

use std::fmt;

use mosaic_base::json::Json;
use mosaic_base::{SourceMap, Span};
use mosaic_interp::tools::Session;
use mosaic_abi::Role;
use mosaic_scene::{Called, Line, Place, Point, Size, Str};

use super::for_now;
use super::{Play, Subject};

/// What is on the screen: every view in a line, in the order in which they are painted.
///
/// ```text
/// Row 0,0 390x64 pad 16 gap 12
///   Avatar image "Ana de Vries" 16,12 40x40
///   Text "Ana de Vries" 68,20 206x24
///   Button button "Invite" 286,10 88x44  on click
/// ```
///
/// These are the name of its component or kind, its role, `#id` and words, the place of its top left corner in the window, its size
/// in px, space inside, states, and events that the program listens to. What the program doesn't make itself is left out if it
/// says nothing: what is inside a button of the library, for example.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Tree {
    /// All views, each before what is inside it.
    pub lines: Vec<TreeLine>,
}

/// One view of a [`Tree`].
#[derive(Clone, Debug, PartialEq)]
pub struct TreeLine {
    /// Everything about it. As text, that is a line without an end.
    pub view: Line,
    /// Where the program makes it.
    pub source: Option<Span>,
}

/// A line that is shown, around the next ones.
struct Around {
    /// How deep it is in the scene.
    depth: usize,
    /// Its place in the answer.
    at: usize,
}

impl Tree {
    /// What the window of a stage shows now.
    pub(super) fn of(session: &Session, play: &Play) -> Self {
        let looked_at = match &play.subject {
            Subject::Component { file, .. } => Some(file.as_str()),
            Subject::App(_) => None,
        };
        let is_own = |span: Span| {
            let path = &play.sources.file(span.file).path;
            !path.starts_with("std/") || Some(path.as_str()) == looked_at
        };
        // Its name is above the tree already.
        let shown = session.component().filter(|_| looked_at.is_some());
        let program = session.program();
        let all = session.lines(&mut |comps| {
            let mut names: Vec<&str> = Vec::new();
            let comps = comps.iter().filter(|comp| Some(**comp) != shown);
            for comp in comps.map(|comp| &program.comps[*comp]).filter(|comp| !for_now::is_added(comp)) {
                names.push(comp.name.as_str());
                if !is_own(comp.span) {
                    break;
                }
            }
            (!names.is_empty()).then(|| Called {
                name: Str::new(&names.join(" ")),
                closed: false,
            })
        });
        let mut lines: Vec<TreeLine> = Vec::new();
        let mut around: Vec<Around> = Vec::new();
        // The depth of something that is left out with all that the library has in it.
        let mut skipped: Option<usize> = None;
        for mut view in all.into_iter().skip(1) {
            skipped = skipped.filter(|depth| view.depth > *depth);
            while around.last().is_some_and(|last| last.depth >= view.depth) {
                around.pop();
            }
            let source = session.source_of(view.node);
            if !source.is_none_or(is_own) {
                if skipped.is_some() {
                    continue;
                }
                if view.states.contains(&"hidden") || view.place == Place::Closed {
                    skipped = Some(view.depth);
                    continue;
                }
                let is_only_text = matches!(view.role, Role::None | Role::Text) && view.id.is_empty();
                if is_only_text {
                    let mut outside = around.iter().rev().map(|around| around.at);
                    let says = |at: &usize| {
                        let label = &lines[*at].view.label;
                        !label.is_empty() && (view.text.is_empty() || label.contains(&view.text))
                    };
                    let told = outside.find(says);
                    if let Some(at) = told.filter(|_| !view.text.is_empty()) {
                        lines[at].view.label_is_inside = false;
                    }
                    if view.text.is_empty() || told.is_some() {
                        continue;
                    }
                }
            }
            around.push(Around {
                depth: view.depth,
                at: lines.len(),
            });
            view.depth = around.len() - 1;
            lines.push(TreeLine { view, source });
        }
        for at in 0..lines.len() {
            let is_last = lines.get(at + 1).is_none_or(|next| next.view.depth <= lines[at].view.depth);
            shorten(&mut lines[at].view, is_last);
        }
        Self { lines }
    }

    /// As text, with where each view is in the source at the end of its line.
    pub fn with_places(&self, sources: &SourceMap) -> String {
        let mut out = String::new();
        for line in &self.lines {
            let place = line.source.map(|span| format!("  at {}", sources.locate(span)));
            out.push_str(&format!("{}{}\n", line.view, place.unwrap_or_default()));
        }
        out
    }
}

impl fmt::Display for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.lines.iter().try_for_each(|line| writeln!(f, "{}", line.view))
    }
}

/// Leaves out what nobody asks for.
fn shorten(view: &mut Line, is_last: bool) {
    if is_last {
        // There is nothing that the space could be around or between.
        view.gap = 0.0;
        if view.text.is_empty() {
            view.pad = [0.0; 4];
        }
    }
    if view.states.contains(&"disabled") {
        // This is how it looks.
        view.opacity = 1.0;
    }
    if let Place::At(at, size) = &mut view.place {
        *at = Point::new(at.x.round(), at.y.round());
        // Thin lines would be gone or twice as thick.
        let side = |side: f32| if side < 2.0 { side } else { side.round() };
        *size = Size::new(side(size.width), side(size.height));
    }
}

impl TreeLine {
    /// For programs, without what is inside.
    fn json(&self, sources: &SourceMap) -> Json {
        let view = &self.view;
        let mut fields: Vec<(String, Json)> = Vec::new();
        let mut add = |name: &str, value: Json| fields.push((name.into(), value));
        add("name", view.name.to_string().into());
        if view.role != Role::None {
            add("role", view.role.name().into());
        }
        let texts = [
            ("id", &*view.id),
            ("label", &view.label),
            ("text", &view.text),
            ("value", &view.value),
            ("placeholder", &view.placeholder),
            ("hint", &view.hint),
        ];
        for (name, text) in texts.into_iter().filter(|(_, text)| !text.is_empty()) {
            add(name, text.into());
        }
        if let Place::At(at, size) = view.place {
            add("x", number(at.x));
            add("y", number(at.y));
            add("width", number(size.width));
            add("height", number(size.height));
        }
        if view.pad != [0.0; 4] {
            add("pad", Json::Arr(view.pad.map(number).into()));
        }
        if view.gap > 0.0 {
            add("gap", number(view.gap));
        }
        if !view.states.is_empty() {
            add("states", Json::Arr(view.states.iter().map(|state| (*state).into()).collect()));
        }
        if view.opacity != 1.0 {
            add("opacity", number(view.opacity));
        }
        if let Some(scroll) = view.scroll {
            add("scrolled", Json::Arr(vec![number(scroll.at.x), number(scroll.at.y)]));
            add("scrolls_to", Json::Arr(vec![number(scroll.most.x), number(scroll.most.y)]));
        }
        if let Some((here, count)) = &view.items {
            add("items", Json::Arr(vec![here.start.into(), here.end.into()]));
            add("items_of", (*count).into());
        }
        if !view.events.is_empty() {
            add("on", Json::Arr(view.events.iter().map(|event| event.name().into()).collect()));
        }
        if let Some(span) = self.source {
            add("source", sources.locate(span).into());
        }
        Json::Obj(fields)
    }
}

/// With at most two digits after the point.
fn number(value: f32) -> Json {
    Json::from((f64::from(value) * 100.0).round() / 100.0)
}

impl Tree {
    /// For programs: a list of views, each with those `inside` it.
    pub fn json(&self, sources: &SourceMap) -> Json {
        fn level(lines: &[TreeLine], sources: &SourceMap) -> Json {
            let mut views = Vec::new();
            let mut rest = lines;
            while let Some((first, after)) = rest.split_first() {
                let inside = after.iter().take_while(|line| line.view.depth > first.view.depth);
                let (inside, others) = after.split_at(inside.count());
                let mut view = first.json(sources);
                if let (Json::Obj(fields), false) = (&mut view, inside.is_empty()) {
                    fields.push(("inside".into(), level(inside, sources)));
                }
                views.push(view);
                rest = others;
            }
            Json::Arr(views)
        }
        level(&self.lines, sources)
    }
}
