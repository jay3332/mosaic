//! `self.width` and `self.height`, which can only be used where the size doesn't depend on what the component shows.

use std::collections::BTreeMap;

use mosaic_abi::PropId;
use mosaic_base::{Diagnostic, Edit, FixStatus, Span};
use mosaic_ir::{
    BlockId, CellKind, Code, CompId, Const, Expr, ExprKind, FuncBody, FuncId, Program, Ty,
    visit::each_expr,
};

use super::paths::{Path, Said, paths, paths_of_call};
use super::walk::parts;
use crate::checker::Checker;
use crate::hash::{Map, Set};
use crate::text::whole_value;

/// The direction of a size.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(super) enum Axis {
    X,
    Y,
}

impl Axis {
    /// The size, its lower limit and its upper limit.
    pub fn props(self) -> [PropId; 3] {
        match self {
            Self::X => [PropId::Width, PropId::MinWidth, PropId::MaxWidth],
            Self::Y => [PropId::Height, PropId::MinHeight, PropId::MaxHeight],
        }
    }
    /// The limits that aren't lengths.
    fn limits(self) -> [PropId; 2] {
        match self {
            Self::X => [PropId::MinWidthSize, PropId::MaxWidthSize],
            Self::Y => [PropId::MinHeightSize, PropId::MaxHeightSize],
        }
    }
    /// Everything that decides the size.
    fn all_props(self) -> [PropId; 6] {
        let ([size, min, max], [least, most]) = (self.props(), self.limits());
        [size, min, max, least, most, PropId::Fill]
    }
    pub fn word(self) -> &'static str {
        match self {
            Self::X => "width",
            Self::Y => "height",
        }
    }
    fn other(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::X,
        }
    }
    /// Whether a cell is the size of its component.
    pub fn is_of(self, kind: &CellKind) -> bool {
        match self {
            Self::X => matches!(kind, CellKind::SelfWidth),
            Self::Y => matches!(kind, CellKind::SelfHeight),
        }
    }
}

/// Why a size depends on the content.
struct Why {
    /// What to change.
    at: Span,
    message: String,
    /// Where the size of the root view comes from `at`, if that is somewhere else.
    through: Option<Span>,
    /// The size can be replaced or added here.
    kind: Change,
}

enum Change {
    /// The value of the size.
    Value,
    /// The arguments of a call, which lack the size.
    Add,
    None,
}

/// The name of a case of `Extent`.
pub(super) fn case_of(program: &Program, e: &Expr) -> Option<&'static str> {
    match (&e.kind, program.types.get(e.ty)) {
        (ExprKind::Variant(case, _), Ty::Enum(id, _)) => {
            Some(program.enums[*id].cases[*case as usize].name.as_str())
        }
        (ExprKind::Some(e), _) => case_of(program, e),
        // `.fill` is one.
        (ExprKind::Global(id), _) => case_of(program, &program.globals[*id].value.expr),
        _ => None,
    }
}

/// Whether a value of the type `Extent` is one that the parent alone decides.
fn is_fixed(program: &Program, e: &Expr) -> bool {
    match &e.kind {
        // `auto`, `hug`, `weight`, `length`, `part`
        ExprKind::Variant(..) => {
            matches!(case_of(program, e), Some("weight" | "length" | "part"))
        }
        ExprKind::If(_, then, Some(or_else)) => {
            is_fixed(program, then) && is_fixed(program, or_else)
        }
        ExprKind::Match(_, arms) => arms.iter().all(|arm| is_fixed(program, &arm.body)),
        ExprKind::Block(_, Some(e)) | ExprKind::Some(e) | ExprKind::Convert(_, e) => {
            is_fixed(program, e)
        }
        ExprKind::Global(id) => is_fixed(program, &program.globals[*id].value.expr),
        _ => false,
    }
}

/// Whether a limit can be `.hug`.
fn can_hug(program: &Program, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Variant(..) => case_of(program, e) == Some("hug"),
        ExprKind::If(_, then, Some(or_else)) => can_hug(program, then) || can_hug(program, or_else),
        ExprKind::Match(_, arms) => arms.iter().any(|arm| can_hug(program, &arm.body)),
        ExprKind::Block(_, Some(e)) | ExprKind::Some(e) | ExprKind::Convert(_, e) => {
            can_hug(program, e)
        }
        ExprKind::Global(id) => can_hug(program, &program.globals[*id].value.expr),
        _ => true,
    }
}

/// Whether a value of `fill` lets a view fill, if that is certain.
pub(super) fn fills(program: &Program, e: &Expr) -> Option<bool> {
    let both = |a: Option<bool>, b: Option<bool>| a.filter(|_| a == b);
    match &e.kind {
        ExprKind::Const(Const::Float(share)) => Some(*share > 0.0),
        ExprKind::Const(Const::Int(share)) => Some(*share > 0),
        ExprKind::Const(Const::Bool(fill)) => Some(*fill),
        ExprKind::If(_, then, Some(or_else)) => both(fills(program, then), fills(program, or_else)),
        ExprKind::Match(_, arms) => {
            let all = arms.iter().map(|arm| fills(program, &arm.body));
            all.reduce(both).flatten()
        }
        ExprKind::Block(_, Some(e)) | ExprKind::Some(e) | ExprKind::Convert(_, e) => {
            fills(program, e)
        }
        ExprKind::Global(id) => fills(program, &program.globals[*id].value.expr),
        _ => None,
    }
}

/// Whether a value reads a token, itself or in a function.
fn reads_token(program: &Program, e: &Expr) -> bool {
    fn look(program: &Program, e: &Expr, seen: &mut Set<FuncId>) -> bool {
        let mut funcs = Vec::new();
        let mut found = false;
        each_expr(e, &mut |e| match &e.kind {
            ExprKind::Token(_) => found = true,
            ExprKind::Call(func, ..) | ExprKind::Closure(func, _) => funcs.push(*func),
            _ => {}
        });
        found
            || funcs.into_iter().any(|func| {
                let body = &program.funcs[func].body;
                let body = match body {
                    FuncBody::Expr(body) if seen.insert(func) => body,
                    _ => return false,
                };
                look(program, body, seen)
            })
    }
    look(program, e, &mut Set::default())
}

/// Finds out whether the size of a component depends on its content.
struct Sizes<'p> {
    program: &'p Program,
    axis: Axis,
    /// The size in the other direction depends on this one, so what needs that one needs this one too.
    turns: bool,
}

impl<'p> Sizes<'p> {
    fn new(program: &'p Program, axis: Axis, paths: &[Path<'p>]) -> Self {
        let mut sizes = Self {
            program,
            axis,
            turns: false,
        };
        sizes.turns = paths.iter().any(|path| {
            let mut props = axis.other().props().into_iter();
            props.any(|prop| {
                let mut said = path.said(prop).into_iter();
                said.any(|said| sizes.decides(path, &said).is_some())
            })
        });
        sizes
    }

    fn needs(&self, path: &Path<'p>, at: usize, code: &Code) -> Option<Span> {
        let other = self.turns.then_some(self.axis.other());
        let mut axes = [Some(self.axis), other].into_iter().flatten();
        axes.find_map(|axis| path.needs(at, code, axis))
    }

    /// Where the size decides a value for the root view, or when that counts.
    fn decides(&self, path: &Path<'p>, said: &Said<'p>) -> Option<Span> {
        let directly = |said: &Said<'p>| {
            let own = said.attr.value.expr.span;
            if said.at == 0 && self.axis == Axis::X && said.is_for_widths() {
                return Some(own);
            }
            said.codes().into_iter().find_map(|code| {
                let from = self.needs(path, said.at, code)?;
                let is_here = said.at == 0 && from == code.expr.span;
                Some(if is_here { own } else { from })
            })
        };
        directly(said).or_else(|| {
            // The theme of the view decides the tokens in its arguments.
            let themes = path.said(PropId::Theme);
            let is_asked = !themes.is_empty() && reads_token(self.program, &said.attr.value.expr);
            themes.iter().filter(|_| is_asked).find_map(directly)
        })
    }

    /// Why the size of this root view depends on the content, if it does.
    fn why(&self, path: &Path<'p>) -> Option<Why> {
        // Nothing that decides the size may need it.
        for prop in self.axis.all_props() {
            // Rules are looked at in the order in which they are written, and come after what always holds.
            for said in path.said(prop).iter().rev() {
                if let Some(from) = self.decides(path, said) {
                    let own = said.attr.value.expr.span;
                    let word = self.axis.word();
                    return Some(Why {
                        at: from,
                        message: format!("this decides the {word}, and needs `self.{word}` itself"),
                        through: (own != from).then_some(own),
                        kind: Change::None,
                    });
                }
            }
        }
        self.open(path)
    }

    /// Why nothing outside of a root view decides its size, if that is so.
    fn open(&self, path: &Path<'p>) -> Option<Why> {
        let outermost = path.layers.first()?.span;
        for limit in self.axis.limits() {
            let said = path.said(limit).into_iter();
            let mut asking = said.filter(|said| can_hug(self.program, &said.attr.value.expr));
            if let Some(said) = asking.next() {
                let own = said.attr.value.expr.span;
                let at = if said.at == 0 { own } else { outermost };
                return Some(self.depends(at, Change::None));
            }
        }
        let always = |all: &[Said<'p>]| all.last().is_some_and(|said| said.cond.is_none());
        let fill = path.said(PropId::Fill);
        let is_yes = |said: &Said<'p>| fills(self.program, &said.attr.value.expr) == Some(true);
        let is_filled = always(&fill) && fill.iter().all(is_yes);
        // The outermost call wins over what the views inside of it say.
        let until = fill.first().filter(|_| is_filled);
        let until = until.map_or(usize::MAX, |said| said.at);
        let mut size = path.said(self.axis.props()[0]);
        size.retain(|said| said.at < until);
        let open = size
            .iter()
            .find(|said| !is_fixed(self.program, &said.attr.value.expr));
        match open {
            Some(open) if open.at == 0 => {
                Some(self.depends(open.attr.value.expr.span, Change::Value))
            }
            None if is_filled || always(&size) => None,
            _ => Some(self.depends(outermost, Change::Add)),
        }
    }

    fn depends(&self, at: Span, kind: Change) -> Why {
        let word = self.axis.word();
        Why {
            at,
            message: format!("the {word} depends on what is inside here"),
            through: None,
            kind,
        }
    }

    /// If the size decides which root view is shown, they must all say the same about it.
    fn differs(&self, paths: &[Path<'p>]) -> Option<Span> {
        let choice = paths.iter().find_map(|path| {
            let mut choices = path.choices.iter();
            choices.find(|choice| self.needs(path, choice.at, choice.code).is_some())
        })?;
        let mut all = paths.iter().map(|p| p.written(&self.axis.all_props()));
        let first = all.next()?;
        all.any(|written| written != first).then_some(choice.span)
    }
}

/// The components that use one of their sizes, and where each does so first.
pub(super) type Asking = BTreeMap<(CompId, Axis), Span>;

/// The calls that say something about a size.
#[derive(Default)]
struct Calls<'p> {
    /// The ways through them that lead to a component that uses its own.
    ways: Vec<Path<'p>>,
    /// Which of them lead to each component.
    to: Map<CompId, Vec<usize>>,
    /// All components that such a call says it for.
    sized: Set<(CompId, Axis)>,
}

impl Checker<'_> {
    pub(super) fn sizes(&mut self) {
        let mut asking = Asking::new();
        for of in self.comps.indices() {
            let info = &self.comps[of];
            // A drawing or layout has no views that could decide its size.
            if info.is_broken || self.program.comps[of].blocks.is_empty() {
                continue;
            }
            for axis in [Axis::X, Axis::Y] {
                let mut sizes = info.sizes.iter();
                let used = sizes.find(|(name, _)| name.as_str().ends_with(axis.word()));
                asking.extend(used.map(|(_, at)| ((of, axis), *at)));
            }
        }
        if asking.is_empty() {
            return;
        }
        let calls = self.sized_calls(&asking);
        let mut found = Vec::new();
        for (&(of, axis), &at) in &asking {
            self.size_of(of, axis, at, &calls, &mut found);
        }
        self.without_size(&asking, &calls.sized, &mut found);
        for diagnostic in found {
            self.report(diagnostic);
        }
    }

    fn sized_calls(&self, asking: &Asking) -> Calls<'_> {
        let program = &self.program;
        let mut calls = Calls::default();
        let is_asking = |comp: &CompId| {
            let mut axes = [Axis::X, Axis::Y].into_iter();
            axes.any(|axis| asking.contains_key(&(*comp, axis)))
        };
        for (user, comp) in program.comps.iter_enumerated() {
            let blocks: Vec<BlockId> = comp.blocks.indices().collect();
            for usage in parts(comp, &blocks).comps {
                let rules = usage.outer_rules.iter().flat_map(|rule| &rule.attrs);
                let said: Vec<_> = usage.outer.iter().chain(rules).map(|a| a.prop).collect();
                let is_said = |axis: &Axis| axis.all_props().iter().any(|p| said.contains(p));
                let axes: Vec<Axis> = [Axis::X, Axis::Y].into_iter().filter(is_said).collect();
                if axes.is_empty() && !said.contains(&PropId::Aspect) {
                    continue;
                }
                for way in paths_of_call(program, user, usage) {
                    let sized = |comp| axes.iter().map(move |axis| (comp, *axis));
                    calls.sized.extend(way.called().flat_map(sized));
                    let led: Vec<CompId> = way.called().filter(is_asking).collect();
                    if led.is_empty() {
                        continue;
                    }
                    for comp in led {
                        calls.to.entry(comp).or_default().push(calls.ways.len());
                    }
                    calls.ways.push(way);
                }
            }
        }
        calls
    }

    fn size_of(
        &self,
        of: CompId,
        axis: Axis,
        at: Span,
        calls: &Calls<'_>,
        found: &mut Vec<Diagnostic>,
    ) {
        let (name, word) = (self.comps[of].name, axis.word());
        let paths = paths(&self.program, of);
        let sizes = Sizes::new(&self.program, axis, &paths);
        if let Some(why) = paths.iter().find_map(|path| sizes.why(path)) {
            let first = self.comps[of].copy_of;
            if !first.is_some_and(|first| self.is_reported(first, axis, &why, found)) {
                found.push(self.cyclic(of, axis, at, &why));
            }
            return;
        }
        if let Some(choice) = sizes.differs(&paths) {
            found.push(
                Diagnostic::error(
                    "layout.cyclic",
                    at,
                    format!("this decides which view `{name}` shows, and they don't all have the same {word}"),
                )
                .label(self.name_at(choice), "the choice is made here")
                .note(format!("give all of them the same `{word}`, or put the `if` into a `Column`")),
            );
            return;
        }
        // Calls can give it another size.
        let mut wrong: Vec<Why> = Vec::new();
        for way in calls.to.get(&of).into_iter().flatten() {
            let call = &calls.ways[*way];
            let [least, most] = axis.limits();
            let props = [axis.props()[0], PropId::Fill, least, most];
            let is_said = |prop: PropId| call.said(prop).iter().any(|said| said.at == 0);
            if let Some(why) = sizes.open(call).filter(|_| props.into_iter().any(is_said))
                && !wrong.iter().any(|other| other.at == why.at)
            {
                wrong.push(why);
            }
        }
        for why in wrong {
            let diagnostic = Diagnostic::error(
                "layout.cyclic",
                why.at,
                format!("the {word} of `{name}` can't depend on what it shows"),
            )
            .label(at, format!("it uses `self.{word}` here"));
            found.push(self.with_size(diagnostic, axis, &why));
        }
    }

    /// Whether a copy of a component has a mistake that the component itself or another copy has too.
    fn is_reported(&self, first: CompId, axis: Axis, why: &Why, found: &[Diagnostic]) -> bool {
        let mut own = self.comps[first].sizes.iter();
        let own = own.find(|(name, _)| name.as_str().ends_with(axis.word()));
        let own = own.map(|(_, span)| *span);
        let place = self.place_of(why);
        found
            .iter()
            .any(|d| own == Some(d.span) || d.labels.iter().any(|label| label.span == place))
    }

    fn place_of(&self, why: &Why) -> Span {
        match why.kind {
            Change::Add => self.name_at(why.at),
            _ => why.at,
        }
    }

    fn cyclic(&self, of: CompId, axis: Axis, at: Span, why: &Why) -> Diagnostic {
        let word = axis.word();
        let name = self.comps[of].name;
        let place = self.place_of(why);
        let whose = match self.comps[of].copy_of {
            Some(_) => ", which a template needs,",
            None => "",
        };
        let mut diagnostic = Diagnostic::error(
            "layout.cyclic",
            at,
            format!("`self.{word}`{whose} is only known if the {word} of `{name}` doesn't depend on what it shows"),
        )
        .label(place, why.message.clone());
        if let Some(through) = why.through {
            diagnostic = diagnostic.label(through, format!("the {word} comes from it here"));
        }
        self.with_size(diagnostic, axis, why)
    }

    /// The name at the start of a call.
    pub(super) fn name_at(&self, call: Span) -> Span {
        let text = self.text(call);
        let len = text.find(|c: char| !c.is_alphanumeric() && c != '_' && c != '.');
        let len = len.unwrap_or(text.len());
        Span::new(call.file, call.start, call.start + len as u32)
    }

    fn with_size(&self, diagnostic: Diagnostic, axis: Axis, why: &Why) -> Diagnostic {
        let word = axis.word();
        let title = format!("let the parent decide the {word}");
        match why.kind {
            Change::Value => {
                let at = whole_value(&self.project.sources, why.at);
                diagnostic.fix(FixStatus::Likely, title, at, ".fill")
            }
            Change::Add => {
                let edit = self.one_more_argument(why.at, &format!("{word}: .fill"));
                diagnostic.fix_edits(FixStatus::Likely, title, vec![edit])
            }
            Change::None => diagnostic,
        }
    }

    /// Adds an argument to a call.
    pub(super) fn one_more_argument(&self, call: Span, new: &str) -> Edit {
        let name = self.name_at(call);
        let rest = &self.text(call)[name.len() as usize..];
        let (at, text) = match rest.strip_prefix('(') {
            Some(inside) => {
                let at = Span::new(name.file, name.end + 1, name.end + 1);
                match inside.trim_start().starts_with(')') {
                    true => (at, new.to_owned()),
                    false => {
                        // The first argument may be one without a name, which must stay the first.
                        let at = self.last_argument(call, name.end + 1);
                        (at, format!(", {new}"))
                    }
                }
            }
            None => (name.at_end(), format!("({new})")),
        };
        Edit { span: at, text }
    }

    /// The end of the last argument in the parentheses that start before `from`.
    fn last_argument(&self, call: Span, from: u32) -> Span {
        let text = &self.project.sources.file(call.file).text;
        let inside = &text[from as usize..call.end as usize];
        let mut depth = 0;
        let mut last = 0;
        let mut quoted = false;
        for (i, c) in inside.char_indices() {
            match c {
                '"' if !inside[..i].ends_with('\\') => quoted = !quoted,
                _ if quoted => {}
                '(' | '[' | '{' => depth += 1,
                ')' if depth == 0 => break,
                ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
            if !c.is_whitespace() && c != ',' {
                last = i + c.len_utf8();
            }
        }
        let at = from + last as u32;
        Span::new(call.file, at, at)
    }
}
