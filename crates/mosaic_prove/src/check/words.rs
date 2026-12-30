//! Puts answers into words: first what fails, then for which input, then why.

use mosaic_abi::NodeKind;
use mosaic_base::{Diagnostic, SourceMap, Span};
use mosaic_ir::const_intrinsics::{dimension_to_string, float_to_string};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{BinaryOp, Code, Dim, Expr, ExprKind, Program};

use super::place::Places;
use crate::answer::{
    Fact, Input, Part, ROOM, Reason, Refutation, Shown, Side, Verdict, ViewBox, Why,
};
use crate::exec::locale::Speech;
use crate::scene::MORE_LINES;

/// How many inputs the first sentence names. The others are in a note.
const MOST_IN_SENTENCE: usize = 2;

/// How a sentence about the sizes of all views of a line starts.
pub(super) const LINE: &str = "the views in the";

/// The most inputs that are named at all.
const MOST_INPUTS: usize = 8;

/// The most views next to each other whose sizes are listed.
const MOST_SIBLINGS: usize = 8;

/// Finds words for the answers about one component.
pub(super) struct Words<'a, 'p> {
    pub(super) program: &'p Program,
    pub(super) sources: &'a SourceMap,
    pub(super) places: Places<'p>,
}

/// What one input of an example is.
struct Said {
    /// `` `title` is 311px wide ``
    short: String,
    /// `` `title` is "Maximiliane Oberhauser" ``, if that is more.
    long: Option<String>,
}

/// What goes wrong in an example.
struct Failure {
    /// `` `Text` sticks out of its `Row` by 23px ``
    what: String,
    /// It depends on sizes.
    is_about_sizes: bool,
}

/// A length for people. The engine computes with 32 bits, and what comes after two digits is noise.
pub(super) fn px(value: f64) -> String {
    let value = (value * 100.0).round() / 100.0;
    dimension_to_string(Dim::Px, value + 0.0)
}

fn shown(value: &Shown) -> String {
    match value {
        Shown::Number(value, Some(Dim::Px)) => px(*value),
        Shown::Number(value, None) => float_to_string((value * 1e4).round() / 1e4)
            .trim_end_matches(".0")
            .to_owned(),
        other => other.to_string(),
    }
}

fn is_length(value: &Shown) -> bool {
    matches!(value, Shown::Number(_, Some(Dim::Px)))
}

/// `a, b and c`
pub(super) fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The expression at a place, in a statement or in a function that it calls.
fn expr_at(program: &Program, statement: &Code, span: Span) -> Option<Expr> {
    struct Finder {
        span: Span,
        found: Option<Expr>,
    }
    impl Visitor for Finder {
        fn expr(&mut self, e: &Expr) {
            if self.found.is_some() {
                return;
            }
            if e.span == self.span && !matches!(e.kind, ExprKind::Block(..)) {
                self.found = Some(e.clone());
                return;
            }
            read::walk_expr(self, e);
        }
    }
    let mut finder = Finder { span, found: None };
    finder.expr(&statement.expr);
    if finder.found.is_none() {
        let funcs = program.funcs.iter();
        let near = |of: &Span| of.file == span.file && of.start <= span.start && span.end <= of.end;
        for func in funcs.filter(|func| near(&func.span)) {
            finder.func(func);
        }
    }
    finder.found
}

/// The fact of a view that an expression asks for.
fn attribute(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::SpecAttr(_, name) => Some(name.as_str()),
        _ => None,
    }
}

/// Whether an input only says which theme isn't in use. That is a condition of the prover, and nothing that a person can write.
fn is_other_theme(input: &Input) -> bool {
    input.path.starts_with("theme ") && matches!(input.value, Shown::Truth(false))
}

impl Words<'_, '_> {
    /// A statement that is wrong.
    pub(super) fn refuted(&self, statement: &Code, r: &Refutation) -> Diagnostic {
        let failure = self.failure(statement, r);
        let inputs = self.inputs(r, failure.is_about_sizes);
        let mut message = failure.what;
        if !inputs.is_empty() {
            let first = inputs.iter().take(MOST_IN_SENTENCE);
            let first: Vec<_> = first.map(|said| said.short.clone()).collect();
            message = format!("{message} when {}", list(&first));
        }
        let span = r.parts.iter().rev().map(|part| part.span);
        let span = span
            .into_iter()
            .find(|span| within(*span, statement.expr.span))
            .unwrap_or(statement.expr.span);
        let mut diagnostic = Diagnostic::error("spec.refuted", span, message);
        let more = inputs.iter().enumerate().filter_map(|(at, said)| {
            let is_new = at >= MOST_IN_SENTENCE;
            said.long
                .clone()
                .or_else(|| is_new.then(|| said.short.clone()))
        });
        let more: Vec<_> = more.take(MOST_INPUTS).collect();
        if !more.is_empty() {
            diagnostic = diagnostic.note(format!("in this example, {}", list(&more)));
        }
        if !r.steps.is_empty() {
            diagnostic = diagnostic.note(format!(
                "it gets there like this: {}",
                r.steps.join(", then ")
            ));
        }
        diagnostic = self.why(diagnostic, statement, r);
        let json = Verdict::Refuted(Box::new(r.clone())).to_json();
        diagnostic.with_data("counterexample", json.to_string())
    }

    /// What fails, in a sentence without the inputs.
    fn failure(&self, statement: &Code, r: &Refutation) -> Failure {
        let view_of = |shown: &Shown| match shown {
            Shown::View(path) => Places::find(&r.boxes, path),
            _ => None,
        };
        let noun = |view: &ViewBox| self.places.noun(&r.boxes, view);
        // What the names of quantifiers stand for, and what is wrong with it.
        let named = r.parts.iter().filter_map(|part| match &part.fact {
            Fact::Named(name, value) => Some((name, value)),
            _ => None,
        });
        let named: Vec<_> = named.collect();
        let decisive = r
            .parts
            .iter()
            .find(|part| matches!(part.fact, Fact::Stops(_)))
            .or_else(|| r.parts.iter().find(|p| !matches!(p.fact, Fact::Named(..))));
        let sizes = |what: String| Failure {
            what,
            is_about_sizes: true,
        };
        let other = |what: String| Failure {
            what,
            is_about_sizes: false,
        };
        let Some(part) = decisive else {
            return other(format!("{} is false", self.quoted(statement.expr.span)));
        };
        let of_view = named.iter().rev().find_map(|(_, value)| view_of(value));
        // `… is false for the …`
        let mut of_whom = String::new();
        let who = named
            .iter()
            .filter_map(|(name, value)| match view_of(value) {
                Some(view) => Some(noun(view)),
                None => match value {
                    Shown::Nothing => None,
                    value => Some(format!("`{name}` = {}", shown(value))),
                },
            });
        let who: Vec<_> = who.collect();
        if !who.is_empty() {
            of_whom = format!(" for {}", list(&who));
        }
        let expr = expr_at(self.program, statement, part.span);
        match &part.fact {
            Fact::Named(..) => unreachable!("these were left out"),
            Fact::Stops(why) => other(format!("the condition stops with an error: {why}")),
            Fact::SticksOut(view, around, side, by) => {
                let found = |path: &str| Places::find(&r.boxes, path);
                let (Some(view), Some(around)) = (found(view), found(around)) else {
                    return sizes(format!("{} is false", self.quoted(part.span)));
                };
                let is_parent = view.parent.is_some_and(|p| r.boxes[p].path == around.path);
                let around = noun(around);
                let of = if is_parent {
                    format!("its {around}")
                } else {
                    around
                };
                let by = if *by < 0.05 { "a bit".into() } else { px(*by) };
                let at = match side {
                    Side::End => "",
                    Side::Start => " at the start",
                    Side::Top => " at the top",
                    Side::Bottom => " at the bottom",
                };
                sizes(format!("{} sticks out of {of} by {by}{at}", noun(view)))
            }
            Fact::Related(view, name, args, holds) => {
                let first = args.first();
                match (name.as_str(), view_of(view), first.and_then(view_of), holds) {
                    ("overlaps", Some(view), Some(other), true) => {
                        sizes(format!("{} and {} overlap", noun(view), noun(other)))
                    }
                    ("overlaps", Some(view), Some(other), false) => {
                        sizes(format!("{} and {} don't overlap", noun(view), noun(other)))
                    }
                    ("inside", Some(view), Some(other), true) => {
                        sizes(format!("{} is inside of {}", noun(view), noun(other)))
                    }
                    ("handles", Some(view), _, holds) => {
                        let event = match first {
                            Some(Shown::Text(event)) => event.as_str(),
                            _ => "the event",
                        };
                        let does = if *holds { "handles" } else { "doesn't handle" };
                        other(format!("{} {does} `{event}`", noun(view)))
                    }
                    (_, _, _, holds) => {
                        other(format!("{} is {holds}{of_whom}", self.quoted(part.span)))
                    }
                }
            }
            Fact::Compared(op, a, b, holds) => {
                let sides = match expr.as_ref().map(|e| &e.kind) {
                    Some(ExprKind::Binary(_, x, y)) => (attribute(x), attribute(y)),
                    _ => (None, None),
                };
                match (of_view, sides, op, holds) {
                    (Some(view), (Some("label"), None), BinaryOp::Ne, false) => {
                        other(format!("{} has no label", noun(view)))
                    }
                    (Some(view), (Some("width"), Some("natural_width")), _, false) => {
                        sizes(format!(
                            "{} is cut: it is {} wide and needs {}",
                            noun(view),
                            shown(a),
                            shown(b)
                        ))
                    }
                    (Some(view), (Some("contrast"), None), BinaryOp::Ge | BinaryOp::Gt, false) => {
                        other(format!(
                            "{} is hard to read: its contrast is {}, and {} is needed",
                            noun(view),
                            round_down(a),
                            shown(b)
                        ))
                    }
                    _ => Failure {
                        what: format!("{} is {holds}{of_whom}", self.quoted(part.span)),
                        is_about_sizes: is_length(a) || is_length(b),
                    },
                }
            }
            Fact::Is(holds) => {
                let name = expr.as_ref().and_then(attribute);
                match (of_view, name, holds) {
                    (Some(view), Some("reachable_by_keyboard"), false) => {
                        other(format!("{} can't be reached with the keyboard", noun(view)))
                    }
                    (Some(view), Some("visible"), holds) => {
                        let is = if *holds { "is" } else { "isn't" };
                        sizes(format!("{} {is} visible", noun(view)))
                    }
                    _ => other(format!("{} is {holds}{of_whom}", self.quoted(part.span))),
                }
            }
        }
    }

    /// Code in backticks, on one line.
    fn quoted(&self, span: Span) -> String {
        let code = self.sources.slice(span);
        let code: Vec<_> = code.split_whitespace().collect();
        format!("`{}`", code.join(" "))
    }

    /// The inputs of an example, those that matter most first.
    fn inputs(&self, r: &Refutation, is_about_sizes: bool) -> Vec<Said> {
        let width_of = |text: &str| {
            let name = format!("width of {text:?}");
            r.inputs.iter().find(|input| input.path == name)
        };
        let mut texts = Vec::new();
        let mut all = Vec::new();
        for input in &r.inputs {
            if let Shown::Text(text) = &input.value
                && let Some(width) = width_of(text)
            {
                texts.push(width.path.clone());
                all.push(Said {
                    short: format!("`{}` is {} wide", input.path, shown(&width.value)),
                    long: Some(format!("`{}` is {text:?}", input.path)),
                });
                continue;
            }
            if texts.contains(&input.path) {
                continue;
            }
            if is_other_theme(input) {
                continue;
            }
            let is_size = ["self.width", ROOM, "window.width", "window.height"];
            if is_size.contains(&input.path.as_str()) && !is_about_sizes {
                continue;
            }
            all.push(self.said(input));
        }
        all
    }

    fn said(&self, input: &Input) -> Said {
        let path = input.path.as_str();
        let short = |short: String| Said { short, long: None };
        if path == ROOM {
            return short(format!("{ROOM} is {}", shown(&input.value)));
        }
        if let Some(text) = path.strip_prefix("width of ") {
            return short(format!("{text} is {} wide", shown(&input.value)));
        }
        if let (Some(theme), Shown::Truth(true)) = (path.strip_prefix("theme "), &input.value) {
            return short(format!("the theme is `{theme}`"));
        }
        if let (Some(_), Shown::Text(tag)) = (path.strip_suffix("locale.tag"), &input.value) {
            let language = Speech::new(self.program).name(self.program, tag);
            return short(format!("the language is `{language}`"));
        }
        if let Some((view, size)) = path.rsplit_once('.')
            && view
                .rsplit('/')
                .next()
                .is_some_and(|step| step.starts_with("view["))
            && let Some(how) = [("width", "wide"), ("height", "high")]
                .iter()
                .find(|(name, _)| *name == size)
        {
            let (_, how) = how;
            return short(format!(
                "something passed to it is {} {how}",
                shown(&input.value)
            ));
        }
        if let (Some(view), Shown::Number(more, _)) = (path.strip_suffix(MORE_LINES), &input.value)
        {
            let step = view.rsplit('/').next().unwrap_or(view);
            let kind = step.split('#').next().unwrap_or(step);
            let count = more + 1.0;
            return short(format!("the text in the `{kind}` has {count} lines"));
        }
        if let Some((view, how)) = path.rsplit_once('.')
            && view.contains('#')
            && input.value == Shown::Truth(true)
        {
            let step = view.rsplit('/').next().unwrap_or(view);
            let kind = step.split('#').next().unwrap_or(step);
            let how = match how {
                "focus_visible" => "has the focus",
                "focused" => "has the focus",
                "hovered" => "is hovered",
                "pressed" => "is pressed",
                _ => return short(format!("`{how}` of `{kind}` is true")),
            };
            return short(format!("the `{kind}` {how}"));
        }
        match &input.value {
            Shown::Number(count, None) if path.ends_with(".count") => {
                let list = path.trim_end_matches(".count");
                short(match *count {
                    0.0 => format!("`{list}` is empty"),
                    1.0 => format!("`{list}` has 1 item"),
                    count => format!("`{list}` has {count} items"),
                })
            }
            Shown::Case(name, parts) if name == "some" && parts.is_empty() => {
                short(format!("`{path}` isn't `none`"))
            }
            Shown::Case(..) => short(format!("`{path}` is `{}`", shown(&input.value))),
            value => short(format!("`{path}` is {}", shown(value))),
        }
    }

    /// Points at the views that something is wrong with, and says how it comes to that.
    fn why(&self, mut diagnostic: Diagnostic, statement: &Code, r: &Refutation) -> Diagnostic {
        let find = |path: &str| Places::find(&r.boxes, path);
        let own_span = statement.expr.span;
        for part in &r.parts {
            match &part.fact {
                Fact::SticksOut(path, around, side, by) => {
                    let (Some(view), Some(around)) = (find(path), find(around)) else {
                        continue;
                    };
                    diagnostic = self.crowded(diagnostic, r, view, around, *side, *by);
                    break;
                }
                Fact::Related(Shown::View(path), _, args, _) => {
                    let args = args.iter().filter_map(|arg| match arg {
                        Shown::View(path) => Some(path),
                        _ => None,
                    });
                    for view in std::iter::once(path).chain(args).filter_map(|p| find(p)) {
                        diagnostic = diagnostic.label(self.places.span(view), place(view));
                    }
                }
                Fact::Named(_, Shown::View(path)) => {
                    let is_last = !r
                        .parts
                        .iter()
                        .any(|other| matches!(other.fact, Fact::SticksOut(..) | Fact::Related(..)));
                    if let (Some(view), true) = (find(path), is_last) {
                        diagnostic = diagnostic.label(self.places.span(view), place(view));
                    }
                }
                Fact::Compared(_, a, b, _) if within(part.span, own_span) => {
                    if let Some(values) = self.values(statement, part, a, b) {
                        diagnostic = diagnostic.label(part.span, values);
                    }
                }
                _ => {}
            }
        }
        diagnostic
    }

    /// `` `v.right` is 338px and `self.right - 16px` is 304px ``. `None` if there is nothing to say that isn't in the code.
    fn values(&self, statement: &Code, part: &Part, a: &Shown, b: &Shown) -> Option<String> {
        let e = expr_at(self.program, statement, part.span)?;
        let ExprKind::Binary(_, x, y) = &e.kind else {
            return None;
        };
        let sides = [(x, a), (y, b)].into_iter().filter_map(|(e, value)| {
            let code = self.quoted(e.span);
            let is_new = code.trim_matches('`') != shown(value) && *value != Shown::Nothing;
            is_new.then(|| format!("{code} is {}", shown(value)))
        });
        let sides: Vec<_> = sides.collect();
        (!sides.is_empty()).then(|| list(&sides))
    }

    /// Why a view doesn't fit into the one around it.
    fn crowded(
        &self,
        diagnostic: Diagnostic,
        r: &Refutation,
        view: &ViewBox,
        around: &ViewBox,
        side: Side,
        by: f64,
    ) -> Diagnostic {
        let sideways = matches!(side, Side::Start | Side::End);
        let size = |view: &ViewBox| if sideways { view.width } else { view.height };
        let (at, what) = match side {
            Side::Start => (view.left, "starts"),
            Side::End => (view.left + view.width, "ends"),
            Side::Top => (view.top, "starts"),
            Side::Bottom => (view.top + view.height, "ends"),
        };
        let room = match side {
            Side::Start | Side::Top => at + by,
            Side::End | Side::Bottom => at - by,
        };
        let dimension = if sideways { "wide" } else { "high" };
        let mut diagnostic = diagnostic
            .label(
                self.places.span(view),
                format!(
                    "this is {} {dimension} and {what} at {}",
                    px(size(view)),
                    px(at)
                ),
            )
            .label(
                self.places.span(around),
                format!("the room inside of this {what} at {}", px(room)),
            );
        let parent = r.boxes.iter().position(|b| b.path == around.path);
        let mut beside: Vec<_> = r.boxes.iter().filter(|b| b.parent == parent).collect();
        let is_line = match around.kind {
            NodeKind::Row => sideways,
            NodeKind::Column => !sideways,
            _ => false,
        };
        if is_line && parent.is_some() && (2..=MOST_SIBLINGS).contains(&beside.len()) {
            let from = |view: &ViewBox| if sideways { view.left } else { view.top };
            beside.sort_by(|a, b| from(a).total_cmp(&from(b)));
            let sizes: Vec<_> = beside.iter().map(|view| px(size(view))).collect();
            let gaps = beside
                .windows(2)
                .map(|two| from(two[1]) - from(two[0]) - size(two[0]));
            let gaps: Vec<f64> = gaps.collect();
            let same = gaps.iter().all(|gap| (gap - gaps[0]).abs() < 0.05);
            let between = if same && gaps[0].abs() >= 0.05 {
                format!(" with {} between them", px(gaps[0]))
            } else {
                String::new()
            };
            let start = match side {
                Side::End | Side::Bottom => from(beside[0]),
                _ => room,
            };
            let there = if matches!(side, Side::End | Side::Bottom) {
                format!(", and there is room for {}", px((room - start).max(0.0)))
            } else {
                String::new()
            };
            let each = match &sizes[..] {
                [first, _, rest @ ..]
                    if rest.iter().all(|size| size == first) && !rest.is_empty() =>
                {
                    format!("{first} {dimension} each")
                }
                sizes => format!("{} {dimension}", list(sizes)),
            };
            let around = self.places.noun(&r.boxes, around);
            diagnostic = diagnostic.note(format!("{LINE} {around} are {each}{between}{there}"));
        }
        if sideways && let Some(note) = long_word(r, view) {
            diagnostic = diagnostic.note(note);
        }
        diagnostic
    }

    /// A statement that couldn't be decided.
    pub(super) fn unknown(&self, statement: &Code, reasons: &[Reason]) -> Diagnostic {
        let message = "it isn't known whether this always holds";
        let diagnostic = self.unsure(statement.expr.span, message, reasons);
        let json = Verdict::Unknown(reasons.to_vec()).to_json();
        diagnostic.with_data("reasons", json.to_string())
    }

    /// Something isn't known, for these reasons. Points at the places that make the question hard, and says what helps.
    pub(super) fn unsure(&self, span: Span, message: &str, reasons: &[Reason]) -> Diagnostic {
        let first = reasons.first().map(|reason| self.reason(reason));
        let message = match &first {
            Some(first) => format!("{message}: {first}"),
            None => message.to_owned(),
        };
        let mut diagnostic = Diagnostic::error("spec.unknown", span, message);
        let mut said: Vec<(Span, String)> = Vec::new();
        for reason in reasons {
            let why = self.reason(reason);
            if said
                .iter()
                .any(|(at, before)| *at == reason.span && *before == why)
            {
                continue;
            }
            if reason.span != span && !self.sources.slice(reason.span).is_empty() {
                let label = match reason.why {
                    Why::TooHard => "it takes too long to decide it for this view".to_owned(),
                    _ => why.clone(),
                };
                diagnostic = diagnostic.label(reason.span, label);
            } else if first.as_ref() != Some(&why) && !diagnostic.notes.contains(&why) {
                diagnostic = diagnostic.note(why.clone());
            }
            said.push((reason.span, why));
        }
        let hint = reasons.iter().find_map(|reason| match &reason.why {
            Why::TooHard | Why::TooManyAtOnce(_) => {
                Some("narrow the inputs with `given`, or assert something simpler that is enough")
            }
            Why::MaybeUnreachable(_) => Some("if this can't happen, say so with a `given`"),
            Why::Loose(_) | Why::Outside(_) | Why::NotReplayed(_) => None,
        });
        match hint {
            Some(hint) => diagnostic.note(hint),
            None => diagnostic,
        }
    }

    fn reason(&self, reason: &Reason) -> String {
        match &reason.why {
            Why::Loose(what) => format!("only limits are known of {what}"),
            Why::Outside(what) => format!("the prover doesn't follow {what}"),
            Why::TooHard => "it takes too long to decide".into(),
            Why::MaybeUnreachable(inputs) => {
                let value = |path: &str| inputs.iter().find(|i| i.path == path).map(|i| &i.value);
                // Ways are only looked for where the component is as wide as the window.
                let window = value("window.width");
                let is_told = |input: &&Input| match input.path.as_str() {
                    "self.width" => window.is_some_and(|window| *window != input.value),
                    path => path != ROOM,
                };
                let inputs = inputs.iter();
                let inputs = inputs.filter(|i| is_told(i) && !is_other_theme(i));
                let inputs: Vec<_> = inputs
                    .take(MOST_INPUTS)
                    .map(|input| self.said(input).short)
                    .collect();
                format!(
                    "it doesn't when {}, and no way to get there was found",
                    list(&inputs)
                )
            }
            Why::TooManyAtOnce(count) => {
                format!("it compares {count} items of a list with each other")
            }
            Why::NotReplayed(what) => {
                format!("there may be an example, but it can't be tried, because {what}")
            }
        }
    }
}

/// Whether a place is inside of another one.
pub(super) fn within(span: Span, around: Span) -> bool {
    span.file == around.file && around.start <= span.start && span.end <= around.end
}

/// `this goes from 8px to 72px and is 20px high`
fn place(view: &ViewBox) -> String {
    format!(
        "this is {} wide and {} high, at {} from the start and {} from the top",
        px(view.width),
        px(view.height),
        px(view.left),
        px(view.top)
    )
}

/// A contrast that is too small must not look as if it were enough.
fn round_down(value: &Shown) -> String {
    match value {
        Shown::Number(value, None) => format!("{}", (value * 100.0).floor() / 100.0),
        other => shown(other),
    }
}

/// Says that a text is as wide as it is because its longest word doesn't break.
fn long_word(r: &Refutation, view: &ViewBox) -> Option<String> {
    let text = view.text.as_ref().filter(|_| view.kind == NodeKind::Text)?;
    let mut widths = r.example.widths.iter();
    let ((..), (_, least)) = widths.find(|((shown, ..), _)| shown == text)?;
    if (least.to_f64() - view.width).abs() > 0.5 {
        return None;
    }
    let word = text
        .split_whitespace()
        .max_by_key(|word| word.chars().count())?;
    Some(format!(
        "a line can't break inside of {word:?} here; `min_width: 0px` on the `Text` allows it, and `overflow: .ellipsis` cuts the text"
    ))
}
