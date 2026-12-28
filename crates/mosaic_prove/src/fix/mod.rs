//! Small changes of the source that make a statement right.
//!
//! A person who sees that a text sticks out of a row knows a handful of remedies. This tries the same ones at the views that the example is
//! about, and offers a change only if the statement is *proved* with it and everything that was proved before still is. So a fix is never a
//! guess, though it may not be what somebody wants: which of two texts should be cut is for a person to say.

mod change;
mod text;

use std::mem::discriminant;

use mosaic_abi::{Axis, NodeKind, PropId};
use mosaic_base::{Edit, Fix, FixStatus, SourceMap};
use mosaic_ir::{Attr, Code, CompId, Const, ExprKind, Program, TokenId};

use crate::answer::{Fact, Refutation, Shown, Side, ViewBox};
use crate::check::Places;
use crate::prove::{Assumed, Met, Prover, Shared};
use change::{Change, apply, is_string, name_of_string};
use text::Written;

/// How many fixes are offered.
const MOST_OFFERED: usize = 2;

/// How many changes are tried.
const MOST_TRIED: usize = 16;

/// Steps that the solver may take for one question about a change. A fix that is hard to prove isn't worth the wait.
const STEPS: u64 = 400_000;

/// The most texts for which it is tried to change only one.
const MOST_ALONE: usize = 4;

/// The most texts that are changed together.
const MOST_TOGETHER: usize = 6;

const GAP: &[PropId] = &[PropId::Gap];
const PAD: &[PropId] = &[
    PropId::PadTop,
    PropId::PadEnd,
    PropId::PadBottom,
    PropId::PadStart,
];
const PAD_X: &[PropId] = &[PropId::PadStart, PropId::PadEnd];

/// What a fix has to achieve.
pub(crate) struct Wanted<'a> {
    pub comp: CompId,
    pub givens: &'a [Code],
    /// The statement that is wrong.
    pub statement: &'a Code,
    /// Statements that are proved, with their conditions, and have to stay it.
    pub kept: &'a [(&'a [Code], &'a Code)],
    pub assumed: Assumed,
}

/// Something to try.
struct Candidate {
    /// Views with what becomes of them.
    changes: Vec<(String, Change)>,
    title: String,
    edits: Vec<Edit>,
}

impl Candidate {
    /// Whether it says nothing new after another one: that and more, or the same for a view beside it.
    fn is_like(&self, other: &Self) -> bool {
        other.changes.iter().all(|(view, change)| {
            self.changes.iter().any(|(own_view, own)| {
                // Which text is cut and which space gets smaller makes a difference to the reader.
                let is_about_view = matches!(own, Change::Ellipsis | Change::Token(..));
                discriminant(own) == discriminant(change) && (view == own_view || !is_about_view)
            })
        })
    }
}

/// A view that can be changed.
struct Target<'b> {
    /// Its name in the component.
    name: String,
    /// `Text`, or the name of a component.
    kind: String,
    view: &'b ViewBox,
    /// The code is in the component. Otherwise `view` is the outermost one of a component that is used.
    is_own: bool,
}

/// Changes that make a statement right, best first.
pub(crate) fn fixes(
    prover: &Prover<'_>,
    sources: &SourceMap,
    wanted: &Wanted<'_>,
    places: &Places<'_>,
    r: &Refutation,
) -> Vec<Fix> {
    let mut found = Vec::new();
    let mut offered: Vec<Candidate> = Vec::new();
    let search = Search {
        program: prover.program,
        sources,
        places,
        r,
    };
    let mut tried = 0;
    let mut program = prover.program.clone();
    for candidate in search.candidates() {
        if offered.iter().any(|other| candidate.is_like(other)) {
            continue;
        }
        if tried == MOST_TRIED {
            break;
        }
        tried += 1;
        if !helps(prover, &mut program, wanted, &candidate.changes) {
            continue;
        }
        found.push(Fix {
            title: candidate.title.clone(),
            edits: candidate.edits.clone(),
            status: FixStatus::Proved,
        });
        offered.push(candidate);
        if found.len() == MOST_OFFERED {
            break;
        }
    }
    found
}

/// Whether the program says what is wanted after some changes. `program` is a copy of it that may have been changed before.
fn helps(
    prover: &Prover<'_>,
    program: &mut Program,
    wanted: &Wanted<'_>,
    changes: &[(String, Change)],
) -> bool {
    program.comps[wanted.comp] = prover.program.comps[wanted.comp].clone();
    // Strings become a `Text` of their own, which would give the others new numbers.
    let (strings, others): (Vec<_>, _) = changes.iter().partition(|(view, _)| is_string(view));
    for (view, change) in others.into_iter().chain(strings) {
        if !apply(program, wanted.comp, view, change) {
            return false;
        }
    }
    let mut changed = Prover::new(program).assuming(wanted.assumed);
    changed.options = prover.options.clone();
    changed.options.steps = changed.options.steps.min(STEPS);
    // What is known about states is about the program as it was.
    changed.options.more = None;
    let is_right = |changed: &Prover<'_>, givens: &[Code], statement: &Code| {
        changed.proves(wanted.comp, givens, statement)
    };
    if !is_right(&changed, wanted.givens, wanted.statement) {
        return false;
    }
    // Of a view that can't be laid out everything would be true.
    let mut shared = Shared::new([]);
    if changed.met(wanted.comp, wanted.givens, &mut shared) == Met::No {
        return false;
    }
    let changed = changed.assuming(Assumed::default());
    let mut kept = wanted.kept.iter();
    kept.all(|(givens, statement)| is_right(&changed, givens, statement))
}

struct Search<'a> {
    program: &'a Program,
    sources: &'a SourceMap,
    places: &'a Places<'a>,
    r: &'a Refutation,
}

/// What a refutation is about.
struct Involved<'b> {
    /// The views that it names, then the others, the nearest first.
    views: Vec<&'b ViewBox>,
    /// How many of them it names.
    main: usize,
    /// Where one sticks out.
    side: Option<Side>,
}

/// Keeps the first of each. Returns how many there are.
fn without_repeats(views: &mut Vec<&ViewBox>) -> usize {
    let mut seen: Vec<&str> = Vec::new();
    views.retain(|view| {
        let is_new = !seen.contains(&&*view.path);
        seen.push(&view.path);
        is_new
    });
    views.len()
}

impl Search<'_> {
    /// Changes to try, the most usual remedies first.
    fn candidates(&self) -> Vec<Candidate> {
        let Involved { views, main, side } = self.involved();
        let targets = self.targets(&views);
        let sideways = !matches!(side, Some(Side::Top | Side::Bottom));
        let upright = !matches!(side, Some(Side::Start | Side::End));
        let mut all = Vec::new();
        let texts: Vec<&Target<'_>> = targets
            .iter()
            .filter(|target| target.is_own && target.view.kind == NodeKind::Text)
            .collect();
        let one = |target: &Target<'_>, change: Change, title: String| {
            let edits = self.edits(target, &change)?;
            Some(Candidate {
                changes: vec![(target.name.clone(), change)],
                title,
                edits,
            })
        };
        let ellipsis = |target: &Target<'_>| {
            let title = format!("cut {} with `overflow: .ellipsis`", self.text(target));
            one(target, Change::Ellipsis, title)
        };
        all.extend(texts.iter().take(1).map(|text| ellipsis(text)));
        if sideways {
            all.extend(texts.iter().take(1).map(|text| {
                let title = format!(
                    "let long words of {} break with `min_width: 0px`",
                    self.text(text)
                );
                one(text, Change::MayBeNarrow, title)
            }));
        }
        all.extend(
            texts
                .iter()
                .take(MOST_ALONE)
                .skip(1)
                .map(|text| ellipsis(text)),
        );
        if (2..=MOST_TOGETHER).contains(&texts.len()) {
            let each = texts.iter().map(|text| ellipsis(text));
            all.push(each.collect::<Option<Vec<_>>>().map(|each| {
                let (mut changes, mut edits) = (Vec::new(), Vec::new());
                for one in each {
                    changes.extend(one.changes);
                    edits.extend(one.edits);
                }
                Candidate {
                    changes,
                    title: "cut each of these texts with `overflow: .ellipsis`".into(),
                    edits,
                }
            }));
        }
        for target in &targets {
            let Target { kind, .. } = target;
            if upright && let Some(height) = self.value(target, "height") {
                let title = format!("let the `{kind}` grow: `min_height: {height}`");
                all.push(one(target, Change::HeightIsLeast, title));
            }
            if sideways && let Some(width) = self.value(target, "width") {
                let title = format!(
                    "let the `{kind}` be narrower than {width}: `width: .fill, max_width: {width}`"
                );
                all.push(one(target, Change::WidthIsLimit, title));
            }
        }
        let around = targets.iter().filter(|target| {
            let is_around = |view: &ViewBox| {
                let mut at = view.parent;
                while let Some(parent) = at {
                    if r_box(self.r, parent).path == target.view.path {
                        return true;
                    }
                    at = r_box(self.r, parent).parent;
                }
                false
            };
            target.is_own && views[..main].iter().any(|view| is_around(view))
        });
        let around: Vec<_> = around.collect();
        for target in &around {
            for (what, props) in [("gap", GAP), ("pad", PAD), ("pad_x", PAD_X)] {
                if let Some((token, name)) = self.smaller(target, props) {
                    let title =
                        format!("use a smaller `{what}` for the `{}`: `{name}`", target.kind);
                    all.push(one(target, Change::Token(props, token), title));
                }
            }
        }
        for target in &around {
            if sideways && target.kind == "Row" {
                let title = "continue on the next line: `Flow` instead of `Row`".to_owned();
                all.push(one(target, Change::Flow, title));
            }
        }
        for target in &around {
            let is_line = matches!(target.view.kind, NodeKind::Row | NodeKind::Column);
            if !is_line {
                continue;
            }
            let kind = &target.kind;
            if sideways {
                let title = format!("let the `{kind}` scroll sideways");
                all.push(one(target, Change::Scroll(Axis::Horizontal), title));
            }
            if side == Some(Side::Bottom) {
                let title = format!("let the `{kind}` scroll");
                all.push(one(target, Change::Scroll(Axis::Vertical), title));
            }
        }
        all.into_iter().flatten().collect()
    }

    /// The views that a refutation is about.
    fn involved(&self) -> Involved<'_> {
        let boxes = &self.r.boxes;
        let find = |path: &str| Places::find(boxes, path);
        let mut views: Vec<&ViewBox> = Vec::new();
        let mut side = None;
        for part in &self.r.parts {
            match &part.fact {
                Fact::SticksOut(view, _, at, _) => {
                    side = Some(*at);
                    views.extend(find(view));
                }
                Fact::Named(_, Shown::View(view)) => views.extend(find(view)),
                Fact::Related(Shown::View(view), _, args, _) => {
                    views.extend(find(view));
                    for arg in args {
                        if let Shown::View(view) = arg {
                            views.extend(find(view));
                        }
                    }
                }
                _ => {}
            }
        }
        if views.is_empty() {
            views.extend(boxes);
        }
        let main = without_repeats(&mut views);
        let mut near = Vec::new();
        for view in &views {
            // What is inside of it, then what is beside it with what is inside of that, and so on.
            let mut at = boxes.iter().position(|b| b.path == view.path);
            while let Some(around) = at {
                near.extend(boxes.iter().filter(|b| self.is_inside(b, around)));
                at = boxes[around].parent;
                near.extend(at.map(|parent| &boxes[parent]));
            }
        }
        views.extend(near);
        without_repeats(&mut views);
        Involved { views, main, side }
    }

    fn is_inside(&self, view: &ViewBox, around: usize) -> bool {
        let mut at = view.parent;
        while let Some(parent) = at {
            if parent == around {
                return true;
            }
            at = self.r.boxes[parent].parent;
        }
        false
    }

    /// What the component has code for. Items of a list are one view there.
    fn targets<'b>(&self, views: &[&'b ViewBox]) -> Vec<Target<'b>> {
        let mut all: Vec<Target<'b>> = Vec::new();
        for view in views {
            let is_own = self.places.is_own(view);
            let mut steps = view.path.split('/');
            let step = if is_own {
                steps.next_back()
            } else {
                steps.next()
            };
            let name = step
                .unwrap_or_default()
                .split('[')
                .next()
                .unwrap_or_default();
            let name = match name {
                "text" => name_of_string(view.span),
                name => name.to_owned(),
            };
            if name.is_empty() || all.iter().any(|other| other.name == name) {
                continue;
            }
            let kind = match view.kind {
                NodeKind::Text if is_own => "Text",
                _ => name.split('#').next().unwrap_or(&name),
            };
            all.push(Target {
                kind: kind.to_owned(),
                name,
                view,
                is_own,
            });
        }
        all
    }

    fn written(&self, target: &Target<'_>) -> Option<Written<'_>> {
        let written = Written::new(self.sources, self.places.span(target.view))?;
        let is_it = match written.callee() {
            Some(name) => name == target.kind,
            None => written.is_string() && target.kind == "Text",
        };
        is_it.then_some(written)
    }

    /// The code of an argument that is a length.
    fn value(&self, target: &Target<'_>, name: &str) -> Option<String> {
        let value = self.written(target)?.value(name)?;
        value.ends_with("px").then(|| value.to_owned())
    }

    /// A text for a title: with what it shows if that is code.
    fn text(&self, target: &Target<'_>) -> String {
        let code = self.sources.slice(self.places.span(target.view));
        let shown = code.strip_prefix("Text(").and_then(|rest| {
            let end = rest.find([',', ')', '('])?;
            let is_end = !rest[end..].starts_with('(');
            is_end.then(|| rest[..end].trim())
        });
        match shown {
            Some(shown) if !shown.is_empty() => format!("`{shown}`"),
            _ if !code.contains('\n') && code.starts_with('"') => format!("`{code}`"),
            _ => "the `Text`".into(),
        }
    }

    fn edits(&self, target: &Target<'_>, change: &Change) -> Option<Vec<Edit>> {
        let written = self.written(target)?;
        Some(match change {
            Change::Ellipsis => {
                if written.value("overflow") == Some(".ellipsis") {
                    return None;
                }
                vec![written.set("overflow", ".ellipsis")]
            }
            Change::MayBeNarrow => vec![written.set("min_width", "0px")],
            Change::WidthIsLimit => {
                if written.value("max_width").is_some() {
                    return None;
                }
                let width = written.value("width")?;
                vec![written.set("width", &format!(".fill, max_width: {width}"))]
            }
            Change::HeightIsLeast => {
                if written.value("min_height").is_some() {
                    return None;
                }
                vec![written.rename("height", "min_height")?]
            }
            Change::Flow => {
                // It has no single line to share space on.
                if written.value("justify").is_some() {
                    return None;
                }
                vec![written.call("Flow")?]
            }
            Change::Scroll(Axis::Vertical) => written.wrap("Scroll { ", " }"),
            Change::Scroll(_) => written.wrap("Scroll(axis: .horizontal) { ", " }"),
            Change::Token(props, token) => {
                let name = match props {
                    [_] => "gap",
                    [_, _] => "pad_x",
                    _ => "pad",
                };
                written.value(name)?;
                vec![written.set(name, self.program.tokens[*token].name.as_str())]
            }
        })
    }

    /// The next smaller token of the same family for some lengths that are all the same one.
    fn smaller(&self, target: &Target<'_>, props: &[PropId]) -> Option<(TokenId, &str)> {
        let node = self.attrs(&target.name)?;
        let token = |prop: PropId| {
            let attr = node.iter().find(|attr| attr.prop == prop)?;
            let mut value = &attr.value.expr;
            while let ExprKind::Some(inner) = &value.kind {
                value = inner;
            }
            match value.kind {
                ExprKind::Token(id) => Some(id),
                _ => None,
            }
        };
        let now = token(props[0])?;
        if props.iter().any(|prop| token(*prop) != Some(now)) {
            return None;
        }
        let theme = self.program.themes.iter().next()?;
        let size = |id: TokenId| match &theme.values.get(id)?.kind {
            ExprKind::Const(Const::Float(value)) => Some(*value),
            _ => None,
        };
        let family = |id: TokenId| {
            let name = self.program.tokens[id].name.as_str();
            name.split_once('.').map(|(family, _)| family.to_owned())
        };
        let current = size(now)?;
        // Some packages have a token of their own beside one of the library, and which of them a file means isn't known here.
        let is_clear = |id: TokenId| {
            let name = self.program.tokens[id].written();
            let mut tokens = self.program.tokens.iter();
            tokens.all(|token| token.written() != name || token.name == name)
        };
        let others = self.program.tokens.indices().filter_map(|id| {
            let is_smaller = family(id) == family(now) && size(id)? < current && is_clear(id);
            is_smaller.then_some((id, size(id)?))
        });
        let (next, _) = others.max_by(|a, b| a.1.total_cmp(&b.1))?;
        Some((next, self.program.tokens[next].name.as_str()))
    }

    /// The attributes of a view of the component.
    fn attrs(&self, name: &str) -> Option<Vec<Attr>> {
        self.places.attrs(self.program, name)
    }
}

fn r_box(r: &Refutation, at: usize) -> &ViewBox {
    &r.boxes[at]
}
