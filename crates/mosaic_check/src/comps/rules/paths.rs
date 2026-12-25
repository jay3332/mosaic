//! The root views that a component can show, also through other components, with everything on the way that has a say in how large they are.

use mosaic_abi::PropId;
use mosaic_base::Span;
use mosaic_ir::{
    Attr, BlockId, CellId, CellKind, Code, CompId, CompUse, ContextId, ExprKind, Node, Program,
    Rule, StyleCond, Ty, View, print,
};

use super::sizes::Axis;
use super::walk::{Steps, blocks_of};
use crate::hash::Set;

/// What is said about a root view in one place: by its own arguments, or by those of a call that shows it.
#[derive(Clone, Copy)]
pub(super) struct Layer<'p> {
    pub attrs: &'p [Attr],
    pub rules: &'p [Rule],
    /// The call, if it is one.
    usage: Option<&'p CompUse>,
    pub span: Span,
}

/// A condition or a subject that decides whether a block is shown.
#[derive(Clone, Copy)]
pub(super) struct Choice<'p> {
    /// The place in [`Path::comps`] of the component that it is written in.
    pub at: usize,
    block: BlockId,
    pub code: &'p Code,
    /// The whole `if` or `match`.
    pub span: Span,
}

/// The way to one root view.
#[derive(Clone)]
pub(super) struct Path<'p> {
    program: &'p Program,
    /// The components on the way. Each of `layers` is written in the one with the same number.
    pub comps: Vec<CompId>,
    /// The calls, the outermost first, and then the view itself.
    pub layers: Vec<Layer<'p>>,
    pub choices: Vec<Choice<'p>>,
    /// The contexts that get a value on the way, each with the place of the component that gives it.
    provided: Vec<(usize, ContextId, &'p Code)>,
}

/// One value for a property of a root view.
#[derive(Clone, Copy)]
pub(super) struct Said<'p> {
    /// The place of the layer that says it.
    pub at: usize,
    /// It only counts while this holds.
    pub cond: Option<&'p StyleCond>,
    pub attr: &'p Attr,
}

/// The ways to all root views of a component.
pub(super) fn paths(program: &Program, of: CompId) -> Vec<Path<'_>> {
    let mut walk = Walk::new(program, of);
    walk.block(BlockId(0));
    walk.found
}

/// The same for a call in the component `of`.
pub(super) fn paths_of_call<'p>(
    program: &'p Program,
    of: CompId,
    usage: &'p CompUse,
) -> Vec<Path<'p>> {
    let mut walk = Walk::new(program, of);
    walk.call(usage);
    walk.found
}

/// A view as if it was the only one of the component `of`.
pub(super) fn path_of_node<'p>(program: &'p Program, of: CompId, node: &'p Node) -> Path<'p> {
    let mut path = Walk::new(program, of).path;
    path.node(node);
    path
}

struct Walk<'p> {
    path: Path<'p>,
    found: Vec<Path<'p>>,
    steps: Steps,
}

impl<'p> Walk<'p> {
    fn new(program: &'p Program, of: CompId) -> Self {
        Self {
            path: Path {
                program,
                comps: vec![of],
                layers: Vec::new(),
                choices: Vec::new(),
                provided: Vec::new(),
            },
            found: Vec::new(),
            steps: Steps::new(),
        }
    }

    fn block(&mut self, id: BlockId) {
        let program = self.path.program;
        let of = self.path.comps[self.path.comps.len() - 1];
        let views = program.comps[of].blocks.get(id).map(|block| &block.views);
        for view in views.into_iter().flatten() {
            if !self.steps.next() {
                return;
            }
            self.view(view);
        }
    }

    fn view(&mut self, view: &'p View) {
        match view {
            View::Node(node) => {
                let mut path = self.path.clone();
                path.node(node);
                self.found.push(path);
            }
            // One that shows itself again adds nothing new.
            View::Comp(usage) if !self.path.comps.contains(&usage.comp) => self.call(usage),
            View::If { cond, span, .. } => {
                blocks_of(view, &mut |block, _| self.chosen(block, &[cond], *span));
            }
            View::Match { value, arms, span } => {
                for arm in arms {
                    let mut by = vec![value];
                    by.extend(&arm.guard);
                    self.chosen(arm.body, &by, *span);
                }
            }
            View::ProvideContext {
                context,
                value,
                body,
            } => {
                let at = self.path.layers.len();
                self.path.provided.push((at, *context, value));
                self.block(*body);
                self.path.provided.pop();
            }
            View::ProvideService { body, .. } => self.block(*body),
            View::For { .. } | View::Slot { .. } | View::Comp(_) => {}
        }
    }

    fn chosen(&mut self, block: BlockId, by: &[&'p Code], span: Span) {
        let at = self.path.layers.len();
        let before = self.path.choices.len();
        self.path.choices.extend(by.iter().map(|&code| Choice {
            at,
            block,
            code,
            span,
        }));
        self.block(block);
        self.path.choices.truncate(before);
    }

    fn call(&mut self, usage: &'p CompUse) {
        self.path.layers.push(Layer {
            attrs: &usage.outer,
            rules: &usage.outer_rules,
            usage: Some(usage),
            span: usage.span,
        });
        self.path.comps.push(usage.comp);
        self.block(BlockId(0));
        self.path.comps.pop();
        self.path.layers.pop();
    }
}

impl<'p> Path<'p> {
    fn node(&mut self, node: &'p Node) {
        self.layers.push(Layer {
            attrs: &node.attrs,
            rules: &node.rules,
            usage: None,
            span: node.span,
        });
    }

    /// The components that are called on the way.
    pub fn called(&self) -> impl Iterator<Item = CompId> + '_ {
        self.comps[1..].iter().copied()
    }

    /// Whether a component is one of them.
    pub fn calls(&self, comp: CompId) -> bool {
        self.called().any(|called| called == comp)
    }

    /// What is said about a property of the view: the strongest first, up to the value that always holds.
    pub fn said(&self, prop: PropId) -> Vec<Said<'p>> {
        let mut found = Vec::new();
        for (at, layer) in self.layers.iter().enumerate() {
            for rule in layer.rules.iter().rev() {
                let cond = Some(&rule.cond);
                let own = rule.attrs.iter().filter(|a| a.prop == prop);
                found.extend(own.map(|attr| Said { at, cond, attr }));
            }
            if let Some(attr) = layer.attrs.iter().find(|a| a.prop == prop) {
                let cond = None;
                found.push(Said { at, cond, attr });
                // `none` leaves it to what is below.
                let value = &attr.value.expr;
                let is_open = matches!(self.program.types.get(value.ty), Ty::Optional(_));
                if !is_open || matches!(value.kind, ExprKind::Some(_)) {
                    break;
                }
            }
        }
        if let Some(number) = number_of(prop) {
            // Something stronger may be a length, which takes the place of it.
            let numbers = self.said(number);
            let place = |said: &Said<'p>| said.attr.value.expr.span;
            found.retain(|said| numbers.iter().any(|number| place(number) == place(said)));
        }
        found
    }

    /// The code that a cell gets its value from: an argument of the call, what is provided around it, or what a pattern looks into. `at` is
    /// the place of the component that the cell belongs to, and the result has that of the one that the code is written in.
    fn source(&self, at: usize, cell: CellId) -> Option<(usize, &'p Code)> {
        let comp = &self.program.comps[self.comps[at]];
        match &comp.cells[cell].kind {
            CellKind::Prop => {
                let before = at.checked_sub(1)?;
                let mut given = self.layers[before].usage?.props.iter();
                if let Some((_, code)) = given.find(|(prop, _)| *prop == cell) {
                    return Some((before, code));
                }
                let prop = comp.props.iter().find(|prop| prop.cell == cell)?;
                Some((at, prop.default.as_ref()?))
            }
            CellKind::Context(of) => {
                let mut all = self.provided.iter().rev();
                all.find(|(outside, context, _)| *outside < at && context == of)
                    .map(|(at, _, code)| (*at, *code))
            }
            CellKind::Bound => {
                let block = comp.cells[cell].block;
                let mut all = self.choices.iter();
                all.find(|c| c.at == at && Some(c.block) == block)
                    .map(|c| (at, c.code))
            }
            _ => None,
        }
    }

    /// Where a size of the first component is used in some code, or in what that gets its values from.
    pub fn needs(&self, at: usize, code: &Code, axis: Axis) -> Option<Span> {
        let mut open = vec![(at, code)];
        let mut seen = Set::default();
        while let Some((at, code)) = open.pop() {
            let comp = &self.program.comps[self.comps[at]];
            for cell in code.deps.iter().map(|cell| CellId(cell as u32)) {
                if at == 0 && axis.is_of(&comp.cells[cell].kind) {
                    return Some(code.expr.span);
                }
                if seen.insert((at, cell)) {
                    open.extend(self.source(at, cell));
                }
            }
        }
        None
    }

    /// What is said about some properties, as it is written, with everything that the values come from.
    pub fn written(&self, props: &[PropId]) -> String {
        let mut out = String::new();
        for prop in props {
            for said in self.said(*prop) {
                out.push_str(&format!("{prop:?} "));
                if let Some(cond) = said.cond {
                    self.write_cond(said.at, cond, &mut out);
                }
                self.write(said.at, &said.attr.value, &mut out);
            }
        }
        out
    }

    fn write_cond(&self, at: usize, cond: &StyleCond, out: &mut String) {
        match cond {
            StyleCond::Code(code) => self.write(at, code, out),
            StyleCond::Not(cond) => {
                out.push_str("not ");
                self.write_cond(at, cond, out);
            }
            StyleCond::All(all) => {
                out.push_str(&format!("all {} ", all.len()));
                all.iter().for_each(|cond| self.write_cond(at, cond, out));
            }
            StyleCond::Any(all) => {
                out.push_str(&format!("any {} ", all.len()));
                all.iter().for_each(|cond| self.write_cond(at, cond, out));
            }
            // These hold no place in the text of the program.
            _ => out.push_str(&format!("{cond:?} ")),
        }
    }

    fn write(&self, at: usize, code: &Code, out: &mut String) {
        let mut open = vec![(at, code)];
        let mut seen = Set::default();
        while let Some((at, code)) = open.pop() {
            let id = self.comps[at];
            let print = |code: &Code| print::expr(self.program, Some(id), &code.locals, &code.expr);
            out.push_str(&print(code));
            out.push('\n');
            // The component itself has the same values for all of its views.
            if at == 0 {
                continue;
            }
            for cell in code.deps.iter().map(|cell| CellId(cell as u32)) {
                if !seen.insert((at, cell)) {
                    continue;
                }
                if let Some(source) = self.source(at, cell) {
                    open.push(source);
                    continue;
                }
                match &self.program.comps[id].cells[cell].kind {
                    CellKind::Computed(code) | CellKind::Let(code) => out.push_str(&print(code)),
                    CellKind::Context(_)
                    | CellKind::Environment(_)
                    | CellKind::SelfWidth
                    | CellKind::SelfHeight => {}
                    // Every instance has its own value.
                    _ => out.push_str(&format!("{:?}", self.layers[at - 1].span)),
                }
            }
        }
    }
}

impl<'p> Said<'p> {
    /// The value, and what decides when it counts.
    pub fn codes(&self) -> Vec<&'p Code> {
        fn add<'p>(cond: &'p StyleCond, found: &mut Vec<&'p Code>) {
            match cond {
                StyleCond::Code(code) => found.push(code),
                StyleCond::Not(cond) => add(cond, found),
                StyleCond::All(all) | StyleCond::Any(all) => {
                    all.iter().for_each(|cond| add(cond, found));
                }
                _ => {}
            }
        }
        let mut found = vec![&self.attr.value];
        if let Some(cond) = self.cond {
            add(cond, &mut found);
        }
        found
    }

    /// Whether it only counts for some widths of the component that says it.
    pub fn is_for_widths(&self) -> bool {
        fn asks(cond: &StyleCond) -> bool {
            match cond {
                StyleCond::SelfWidth(..) => true,
                StyleCond::Not(cond) => asks(cond),
                StyleCond::All(all) | StyleCond::Any(all) => all.iter().any(asks),
                _ => false,
            }
        }
        self.cond.is_some_and(asks)
    }
}

/// The property that has a limit if it is a length. It says that there is none where the limit is something else.
fn number_of(limit: PropId) -> Option<PropId> {
    Some(match limit {
        PropId::MinWidthSize => PropId::MinWidth,
        PropId::MaxWidthSize => PropId::MaxWidth,
        PropId::MinHeightSize => PropId::MinHeight,
        PropId::MaxHeightSize => PropId::MaxHeight,
        _ => return None,
    })
}
