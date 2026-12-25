//! `self.width` and `self.height`, which can only be used where the size doesn't depend on what the component shows.

use std::cell::OnceCell;

use mosaic_abi::PropId;
use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{
    Attr, BlockId, CellId, CellKind, Code, CompId, CompUse, Component, Const, Expr, ExprKind,
    Program, Rule, StyleCond, Ty, View, print,
};

use super::labels::roots;
use super::walk::{Steps, blocks_of, parts};
use crate::checker::Checker;
use crate::hash::{Map, Set};

/// The direction of a size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Axis {
    X,
    Y,
}

impl Axis {
    /// The size, its lower limit and its upper limit.
    fn props(self) -> [PropId; 3] {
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
}

/// What is said about a root view, by its own arguments or by those of a call around it.
#[derive(Clone, Copy)]
pub(super) struct Layer<'p> {
    pub comp: &'p Component,
    pub attrs: &'p [Attr],
    pub rules: &'p [Rule],
    /// The call.
    pub span: Span,
}

/// Why a size depends on the content.
struct Why {
    /// What to change.
    at: Span,
    message: String,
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

/// Whether a value of the type `Extent` is one that the parent alone decides.
fn is_fixed(program: &Program, e: &Expr) -> bool {
    match &e.kind {
        // `auto`, `hug`, `weight`, `length`, `part`
        ExprKind::Variant(case, _) => {
            let name = match program.types.get(e.ty) {
                Ty::Enum(id, _) => program.enums[*id].cases[*case as usize].name,
                _ => Symbol::EMPTY,
            };
            matches!(name.as_str(), "weight" | "length" | "part")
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

/// `fill: true`, or a share.
pub(super) fn fills(code: &Code) -> bool {
    match code.expr.kind {
        ExprKind::Const(Const::Float(share)) => share > 0.0,
        ExprKind::Const(Const::Int(share)) => share > 0,
        ExprKind::Const(Const::Bool(fill)) => fill,
        _ => false,
    }
}

/// Whether a code depends on the size of its component.
pub(super) fn needs_size(comp: &Component, code: &Code, axis: Axis) -> bool {
    code.deps.iter().any(|cell| {
        let kind = &comp.cells[CellId(cell as u32)].kind;
        match axis {
            Axis::X => matches!(kind, CellKind::SelfWidth),
            Axis::Y => matches!(kind, CellKind::SelfHeight),
        }
    })
}

pub(super) fn cond_needs_size(comp: &Component, cond: &StyleCond, axis: Axis) -> bool {
    match cond {
        StyleCond::SelfWidth(..) => axis == Axis::X,
        StyleCond::Code(code) => needs_size(comp, code, axis),
        StyleCond::Not(cond) => cond_needs_size(comp, cond, axis),
        StyleCond::All(all) | StyleCond::Any(all) => {
            all.iter().any(|c| cond_needs_size(comp, c, axis))
        }
        _ => false,
    }
}

/// Finds out whether the size of a component depends on its content.
struct Sizes<'p> {
    program: &'p Program,
    axis: Axis,
    /// The component that uses its size.
    of: CompId,
    /// It uses its size in the other direction too.
    both: bool,
    steps: Steps,
}

impl<'p> Sizes<'p> {
    /// Looks at each root view of a component. `outer` are the calls around, the outermost first.
    fn roots(&self, id: CompId, outer: &mut Vec<Layer<'p>>, depth: usize) -> Option<Why> {
        let comp = &self.program.comps[id];
        let mut all = roots(comp).into_iter();
        all.find_map(|view| self.root(comp, view, outer, depth))
    }

    fn root(
        &self,
        comp: &'p Component,
        view: &'p View,
        outer: &mut Vec<Layer<'p>>,
        depth: usize,
    ) -> Option<Why> {
        match view {
            View::Node(node) => {
                outer.push(Layer {
                    comp,
                    attrs: &node.attrs,
                    rules: &node.rules,
                    span: node.span,
                });
                let found = self.layers(outer);
                outer.pop();
                found
            }
            View::Comp(usage) if depth < self.program.comps.len() && self.steps.next() => {
                outer.push(call_layer(comp, usage));
                let found = self.roots(usage.comp, outer, depth + 1);
                outer.pop();
                found
            }
            _ => None,
        }
    }

    /// Whether these sources give a root view a size of its own.
    fn layers(&self, layers: &[Layer<'p>]) -> Option<Why> {
        let program = self.program;
        let user = &program.comps[self.of];
        let [size, min, max] = self.axis.props();
        // Nothing that decides the size may need it.
        for layer in layers.iter().filter(|l| std::ptr::eq(l.comp, user)) {
            for prop in [size, min, max, PropId::Fill] {
                let mut values: Vec<&Attr> =
                    layer.attrs.iter().filter(|a| a.prop == prop).collect();
                for rule in layer.rules {
                    let of_rule = rule.attrs.iter().filter(|a| a.prop == prop);
                    let before = values.len();
                    values.extend(of_rule);
                    if values.len() > before && self.circular_cond(user, &rule.cond) {
                        return Some(self.needs_itself(values[before]));
                    }
                }
                if let Some(attr) = values.iter().find(|a| self.circular(user, &a.value)) {
                    return Some(self.needs_itself(attr));
                }
            }
        }
        // A limit that asks the content.
        let limits = self.axis.limits();
        for layer in layers {
            let of_rules = layer.rules.iter().flat_map(|rule| &rule.attrs);
            let mut all = layer.attrs.iter().chain(of_rules);
            let asks = |a: &&Attr| limits.contains(&a.prop) && !is_fixed(program, &a.value.expr);
            if let Some(attr) = all.find(asks) {
                return Some(self.depends(attr.value.expr.span, Change::None));
            }
        }
        // The outermost call wins over what the views inside of it say.
        let outermost = layers.first()?.span;
        let unknown = |at: usize, attr: &Attr| match at {
            0 => self.depends(attr.value.expr.span, Change::Value),
            _ => self.depends(outermost, Change::Add),
        };
        for (at, layer) in layers.iter().enumerate() {
            for rule in layer.rules {
                for attr in rule.attrs.iter().filter(|a| a.prop == size) {
                    if !is_fixed(program, &attr.value.expr) {
                        return Some(unknown(at, attr));
                    }
                }
            }
            if layer
                .attrs
                .iter()
                .any(|a| a.prop == PropId::Fill && fills(&a.value))
            {
                return None;
            }
            if let Some(attr) = layer.attrs.iter().find(|a| a.prop == size) {
                return (!is_fixed(program, &attr.value.expr)).then(|| unknown(at, attr));
            }
        }
        Some(self.depends(outermost, Change::Add))
    }

    /// Whether a value that decides the size needs it, directly or through the size in the other direction.
    fn circular(&self, comp: &Component, code: &Code) -> bool {
        needs_size(comp, code, self.axis)
            || self.both && needs_size(comp, code, self.axis.other()) && self.other_needs(comp)
    }

    fn circular_cond(&self, comp: &Component, cond: &StyleCond) -> bool {
        cond_needs_size(comp, cond, self.axis)
            || self.both && cond_needs_size(comp, cond, self.axis.other()) && self.other_needs(comp)
    }

    /// Whether the size in the other direction depends on this one.
    fn other_needs(&self, comp: &Component) -> bool {
        let props = self.axis.other().props();
        roots(comp).into_iter().any(|view| {
            let (attrs, rules) = match view {
                View::Node(node) => (&node.attrs, &node.rules),
                View::Comp(usage) => (&usage.outer, &usage.outer_rules),
                _ => return false,
            };
            let of = |a: &&Attr| props.contains(&a.prop);
            attrs
                .iter()
                .filter(of)
                .any(|a| needs_size(comp, &a.value, self.axis))
                || rules.iter().any(|rule| {
                    let mut own = rule.attrs.iter().filter(of).peekable();
                    own.peek().is_some()
                        && (cond_needs_size(comp, &rule.cond, self.axis)
                            || own.any(|a| needs_size(comp, &a.value, self.axis)))
                })
        })
    }

    fn needs_itself(&self, attr: &Attr) -> Why {
        let word = self.axis.word();
        Why {
            at: attr.value.expr.span,
            message: format!("this decides the {word}, and needs `self.{word}` itself"),
            kind: Change::None,
        }
    }

    fn depends(&self, at: Span, kind: Change) -> Why {
        let word = self.axis.word();
        Why {
            at,
            message: format!("the {word} depends on what is inside here"),
            kind,
        }
    }

    /// If the size decides which root view is shown, they must all have the same.
    fn same_everywhere(&self) -> Option<Span> {
        let comp = &self.program.comps[self.of];
        let mut open = vec![BlockId(0)];
        let mut choice = None;
        while let Some(block) = open.pop() {
            for view in &comp.blocks[block].views {
                let (code, span) = match view {
                    View::If { cond, span, .. } => (Some(cond), *span),
                    View::Match { value, span, .. } => (Some(value), *span),
                    _ => (None, Span::default()),
                };
                if code.is_some_and(|code| needs_size(comp, code, self.axis)) {
                    choice = Some(span);
                }
                blocks_of(view, &mut |block, _| open.push(block));
            }
        }
        let choice = choice?;
        let mut props = self.axis.props().to_vec();
        props.push(PropId::Fill);
        props.extend(self.axis.limits());
        let written = |view: &View| {
            let (attrs, rules) = match view {
                View::Node(node) => (&node.attrs, &node.rules),
                View::Comp(usage) => (&usage.outer, &usage.outer_rules),
                _ => return String::new(),
            };
            let mut all = String::new();
            for attr in attrs.iter().filter(|a| props.contains(&a.prop)) {
                let value = print::expr(
                    self.program,
                    Some(self.of),
                    &attr.value.locals,
                    &attr.value.expr,
                );
                all.push_str(&format!("{:?} {value}\n", attr.prop));
            }
            for rule in rules {
                for attr in rule.attrs.iter().filter(|a| props.contains(&a.prop)) {
                    let value = print::expr(
                        self.program,
                        Some(self.of),
                        &attr.value.locals,
                        &attr.value.expr,
                    );
                    all.push_str(&format!(
                        "{:?} {value}\n",
                        (attr.prop, attr.value.expr.span)
                    ));
                }
            }
            all
        };
        let all = roots(comp);
        let mut texts = all.into_iter().map(written);
        let first = texts.next()?;
        texts.any(|t| t != first).then_some(choice)
    }
}

pub(super) fn call_layer<'p>(comp: &'p Component, usage: &'p CompUse) -> Layer<'p> {
    Layer {
        comp,
        attrs: &usage.outer,
        rules: &usage.outer_rules,
        span: usage.span,
    }
}

/// Whether a component can show another one as its root.
pub(super) fn leads_to(program: &Program, from: CompId, to: CompId) -> bool {
    let mut seen = Set::default();
    let mut open = vec![from];
    while let Some(id) = open.pop() {
        if id == to {
            return true;
        }
        if seen.insert(id) {
            let shown = roots(&program.comps[id]).into_iter();
            open.extend(shown.filter_map(|view| match view {
                View::Comp(usage) => Some(usage.comp),
                _ => None,
            }));
        }
    }
    false
}

fn says_size(usage: &CompUse, axis: Axis) -> bool {
    let rules = usage.outer_rules.iter().flat_map(|r| &r.attrs);
    let mut said = usage.outer.iter().chain(rules);
    said.any(|a| a.prop == axis.props()[0])
}

/// The calls that say how large the called component is, in one direction.
struct Sized<'p> {
    /// By the component that they show, with their number in the order in which they are written.
    calls: Map<CompId, Vec<(usize, &'p Component, &'p CompUse)>>,
    /// The components that can show each one as their root.
    around: Map<CompId, Vec<CompId>>,
}

impl<'p> Sized<'p> {
    fn new(program: &'p Program, axis: Axis) -> Self {
        let mut calls: Map<CompId, Vec<_>> = Map::default();
        let mut around: Map<CompId, Vec<_>> = Map::default();
        let mut count = 0;
        for (id, comp) in program.comps.iter_enumerated() {
            let blocks: Vec<BlockId> = comp.blocks.indices().collect();
            let used = parts(comp, &blocks).comps.into_iter();
            for usage in used.filter(|usage| says_size(usage, axis)) {
                calls
                    .entry(usage.comp)
                    .or_default()
                    .push((count, comp, usage));
                count += 1;
            }
            for view in roots(comp) {
                if let View::Comp(usage) = view {
                    around.entry(usage.comp).or_default().push(id);
                }
            }
        }
        Self { calls, around }
    }

    /// Those of components that can show this one as their root, in the order in which they are written.
    fn of(&self, comp: CompId) -> Vec<(&'p Component, &'p CompUse)> {
        let mut seen: Set<CompId> = [comp].into_iter().collect();
        let mut open = vec![comp];
        let mut found = Vec::new();
        while let Some(comp) = open.pop() {
            found.extend(self.calls.get(&comp).into_iter().flatten().copied());
            let around = self.around.get(&comp).into_iter().flatten().copied();
            open.extend(around.filter(|comp| seen.insert(*comp)));
        }
        found.sort_unstable_by_key(|(number, ..)| *number);
        let calls = found.into_iter();
        calls.map(|(_, comp, usage)| (comp, usage)).collect()
    }
}

/// What is wrong with the size of a component that uses it.
enum Wrong {
    /// It depends on what the component shows.
    Own(Why),
    /// It decides here which root view is shown, and they don't all have the same.
    Choice(Span),
    /// Calls let it depend on what the component shows.
    Calls(Vec<Why>),
}

impl Checker<'_> {
    pub(super) fn sizes(&mut self) {
        for (of, axis, at, wrong) in self.wrong_sizes() {
            self.report_size(of, axis, at, wrong);
        }
    }

    /// The components that use a size that they can't know, with where they do.
    fn wrong_sizes(&self) -> Vec<(CompId, Axis, Span, Wrong)> {
        let sized = [OnceCell::new(), OnceCell::new()];
        let mut found = Vec::new();
        for of in (0..self.comps.len()).map(|i| CompId(i as u32)) {
            // A drawing or layout has no views that could decide its size.
            let has_views = !self.program.comps[of].blocks.is_empty();
            if self.comps[of].is_broken || self.comps[of].sizes.is_empty() || !has_views {
                continue;
            }
            for axis in [Axis::X, Axis::Y] {
                if let Some((at, wrong)) = self.size_of(of, axis, &sized[axis as usize]) {
                    found.push((of, axis, at, wrong));
                }
            }
        }
        found
    }

    /// Where a component uses its size, and what is wrong with that. `sized` are found when the first one asks for them.
    fn size_of<'p>(
        &'p self,
        of: CompId,
        axis: Axis,
        sized: &OnceCell<Sized<'p>>,
    ) -> Option<(Span, Wrong)> {
        let used = |axis: Axis| {
            let mut sizes = self.comps[of].sizes.iter();
            sizes
                .find(|(name, _)| name.as_str().ends_with(axis.word()))
                .map(|(_, span)| *span)
        };
        let at = used(axis)?;
        let program = &self.program;
        let sizes = Sizes {
            program,
            axis,
            of,
            both: used(axis.other()).is_some(),
            steps: Steps::new(),
        };
        if let Some(why) = sizes.roots(of, &mut Vec::new(), 0) {
            return Some((at, Wrong::Own(why)));
        }
        if let Some(choice) = sizes.same_everywhere() {
            return Some((at, Wrong::Choice(choice)));
        }
        // Calls can give it another size.
        let calls = sized.get_or_init(|| Sized::new(program, axis)).of(of);
        let wrong = calls.into_iter().filter_map(|(comp, usage)| {
            let mut outer = vec![call_layer(comp, usage)];
            sizes.roots(usage.comp, &mut outer, 0)
        });
        let wrong: Vec<Why> = wrong.collect();
        (!wrong.is_empty()).then_some((at, Wrong::Calls(wrong)))
    }

    fn report_size(&mut self, of: CompId, axis: Axis, at: Span, wrong: Wrong) {
        let word = axis.word();
        let name = self.comps[of].name;
        match wrong {
            Wrong::Own(why) => {
                if let Some(first) = self.comps[of].copy_of
                    && self.is_reported(first, axis, &why)
                {
                    return;
                }
                let diagnostic = self.cyclic(of, axis, at, &why);
                self.report(diagnostic);
            }
            Wrong::Choice(choice) => {
                let span = Span::new(choice.file, choice.start, choice.start + 2);
                self.report(
                    Diagnostic::error(
                        "layout.cyclic",
                        at,
                        format!("this decides which view `{name}` shows, and they don't all have the same {word}"),
                    )
                    .label(span, "the choice is made here")
                    .note(format!("give all of them the same `{word}`, or put the `if` into a `Column`")),
                );
            }
            Wrong::Calls(all) => {
                for why in all {
                    let diagnostic = Diagnostic::error(
                        "layout.cyclic",
                        why.at,
                        format!("the {word} of `{name}` can't depend on what it shows"),
                    )
                    .label(at, format!("it uses `self.{word}` here"));
                    let diagnostic = self.with_size(diagnostic, axis, &why);
                    self.report(diagnostic);
                }
            }
        }
    }

    /// Whether a copy of a component has a mistake that the component itself or another copy has too.
    fn is_reported(&self, first: CompId, axis: Axis, why: &Why) -> bool {
        let mut own = self.comps[first].sizes.iter();
        let own = own.find(|(name, _)| name.as_str().ends_with(axis.word()));
        let own = own.map(|(_, span)| *span);
        let place = self.place_of(why);
        self.diagnostics.iter().any(|d| {
            d.code == "layout.cyclic"
                && (own == Some(d.span) || d.labels.iter().any(|label| label.span == place))
        })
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
        let diagnostic = Diagnostic::error(
            "layout.cyclic",
            at,
            format!("`self.{word}`{whose} is only known if the {word} of `{name}` doesn't depend on what it shows"),
        )
        .label(place, why.message.clone());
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
            Change::Value => diagnostic.fix(FixStatus::Likely, title, why.at, ".fill"),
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
