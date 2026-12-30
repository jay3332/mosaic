//! The `arrange` of a `layout`.
//!
//! It is ordinary code that gets a list of children and limits. Asking a child about its size asks the [`Geometry`], and where it is placed is
//! written down with the condition for it ([`Placed`]). If it isn't known whether some children are there, it runs once for each possibility.
//!
//! In an example, the same code runs on the sizes that `mosaic_layout` gives, see [`Layout::answer`].

use std::collections::HashMap;
use std::rc::Rc;

use mosaic_ir::stacks::Stacks;
use mosaic_ir::visit::read::{self, Visitor};
use mosaic_ir::{
    BlockId, CompId, CompKind, CompUse, Expr, ExprKind, FuncBody, FuncId, LocalId, Program,
};
use mosaic_solver::{Formula, Rational, Term};

use super::{Environment, IssueKind, Limits, Machine, Rounded, WorkedOut};
use crate::boxes::{Answer, Answers, Arrange, Arranged, Geometry, Measured, NodeId, Spot, Within};
use crate::math::{Cx, Range, is_false, is_true};
use crate::scene::At;
use crate::scope::{Instance, Scope};
use crate::value::{List, Value};

/// The most children of which it isn't known whether they are there. Each doubles the number of runs.
const MOST_UNSURE: usize = 3;

/// How many expressions one run may take.
const STEPS: u64 = 20_000;

/// How deep in a property values are looked at.
const DEEPEST: u32 = 4;

/// A call of `place`.
struct Placed {
    when: Formula,
    id: NodeId,
    at: [Term; 2],
    size: [Term; 2],
    gives_height: Formula,
}

/// What an `arrange` that runs knows and does.
#[derive(Default)]
pub(super) struct Arranging {
    /// Whether the heights of children matter.
    heights: bool,
    measured: Vec<Measured>,
    placed: Vec<Placed>,
    /// Something got the children that isn't followed.
    is_lost: bool,
    /// In an example: the sizes that are known, with natural widths, and the first that was missing.
    given: Option<(Vec<Rational>, Answers)>,
    missing: Option<(usize, Option<Rational>)>,
}

/// A `layout` in the view, with what its code needs.
pub(crate) struct Layout<'p> {
    program: &'p Program,
    stacks: Rc<Stacks>,
    worked_out: Rc<WorkedOut>,
    environment: Environment,
    computed: HashMap<Term, Rounded>,
    has_cells: bool,
    shown: Option<CompId>,
    theme: super::InForce,
    scope: Scope,
    /// When a property has a value that isn't known at all.
    wrong: Formula,
    func: FuncId,
    uses_height: bool,
}

impl<'p> Machine<'p> {
    /// Says what runs for a node with a `layout`, if its properties can be followed.
    pub(crate) fn follow_layout(
        &mut self,
        id: NodeId,
        usage: &CompUse,
        scope: &Scope,
        at: &At,
    ) -> Option<()> {
        let program = self.program;
        let comp = &program.comps[usage.comp];
        let CompKind::Layout(func) = comp.kind else {
            return None;
        };
        let instance = Instance::new(usage.comp, "", at.surroundings());
        let inner = Scope::root(Rc::new(instance), BlockId(0));
        let theme = at.surroundings().theme.clone();
        self.reset_steps();
        let (is_fine, issues) = self.isolated(|m| {
            m.under(at.there(), |m| {
                m.with_theme(theme.clone(), |m| {
                    for (cell, code) in &usage.props {
                        let value = m.code(code, Some(scope));
                        inner.set(*cell, value);
                    }
                    for prop in &comp.props {
                        if inner.get(prop.cell).is_none() {
                            let value = m.code(prop.default.as_ref()?, Some(&inner));
                            inner.set(prop.cell, value);
                        }
                    }
                    let values = comp.props.iter().map(|prop| inner.get(prop.cell));
                    let values: Option<Vec<_>> = values.collect();
                    values?
                        .iter()
                        .all(|value| m.is_plain(value, 0))
                        .then_some(())
                })
            })
        });
        is_fine?;
        let (stops, outside): (Vec<_>, Vec<_>) = issues
            .into_iter()
            .partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
        let mut wrong = Formula::or(outside.iter().map(|issue| issue.when.clone()));
        let stops = Formula::or(stops.into_iter().map(|issue| issue.when));
        if self.scene.may_stop {
            wrong = wrong | stops;
        } else {
            let fact = self.doesnt_stop(&stops, &outside);
            if matches!(fact, Formula::Const(true)) {
                wrong = wrong | stops;
            }
            self.g.cx.fact(fact);
        }
        if is_true(&wrong) {
            return None;
        }
        // The themes are the same for all.
        self.themes();
        let layout = Layout {
            program,
            stacks: self.stacks.clone(),
            worked_out: self.worked_out.clone(),
            environment: self.environment.clone(),
            computed: self.computed.clone(),
            has_cells: self.has_cells,
            shown: self.shown,
            theme,
            scope: inner,
            wrong,
            func,
            uses_height: looks_at_height(program, func),
        };
        self.g.arranges(id, Rc::new(layout));
        Some(())
    }

    /// Whether a value consists of numbers and conditions, so that another machine can use it. Texts are known to one of them.
    fn is_plain(&mut self, value: &Value, depth: u32) -> bool {
        if depth > DEEPEST {
            return false;
        }
        match self.settle(value) {
            Value::Void | Value::Bool(_) | Value::Num(_) => true,
            Value::Cases(cases) => cases
                .iter()
                .all(|case| case.parts.iter().all(|part| self.is_plain(part, depth + 1))),
            Value::Parts(parts) | Value::List(List::Known(parts)) => {
                parts.iter().all(|part| self.is_plain(part, depth + 1))
            }
            _ => false,
        }
    }

    /// Something that isn't followed gets functions or values that may have children of a `layout`.
    pub(super) fn loses_children(&mut self) {
        if let Some(arranging) = &mut self.arranging {
            arranging.is_lost = true;
        }
    }

    /// The functions of a child of a `layout`.
    pub(super) fn on_child(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let name = name.strip_prefix("child.")?;
        self.arranging.as_ref()?;
        let child = self.settle(args.first()?);
        Some(self.ask_child(&child, name, args))
    }

    fn ask_child(&mut self, child: &Value, name: &str, args: &[Value]) -> Value {
        if is_false(&self.path) {
            return Value::Void;
        }
        match child {
            Value::Node(id) => self.ask_one(*id, name, args),
            Value::Either(both) => {
                let then = self.under(&both.when, |m| {
                    let child = m.settle(&both.then);
                    m.ask_child(&child, name, args)
                });
                let otherwise = self.under(&!&both.when, |m| {
                    let child = m.settle(&both.otherwise);
                    m.ask_child(&child, name, args)
                });
                self.join(&both.when, then, otherwise)
            }
            _ => {
                self.loses_children();
                Value::Void
            }
        }
    }

    fn ask_one(&mut self, id: NodeId, name: &str, args: &[Value]) -> Value {
        match name {
            "natural_width" => Value::Num(self.natural_of(id)),
            "measure" => {
                let width = args.get(1).cloned();
                let size = self.size_at(id, width.as_ref());
                Value::parts(size.map(Value::Num).into())
            }
            "place" => {
                let at = [1, 2].map(|i| self.num(args.get(i).unwrap_or(&Value::Void)));
                let [width, own] = self.size_at(id, args.get(3));
                let (gives_height, height) = self.length_or(args.get(4), own);
                let height = if is_false(&gives_height) || self.is_example() {
                    height
                } else {
                    let least = self.g.cx.positive(height.clone());
                    let limited = self.g.limit_height(id, least);
                    self.g.cx.ite(&gives_height, limited, height)
                };
                let when = self.path.clone();
                let arranging = self.arranging.as_mut().expect("it runs");
                arranging.placed.push(Placed {
                    when,
                    id,
                    at,
                    size: [width, height],
                    gives_height,
                });
                Value::Void
            }
            "width" | "height" => {
                let spot = self.spot_of(id);
                if self.is_example() && !is_false(&spot.gives_height) {
                    // Only the layout knows its limits.
                    self.loses_children();
                }
                let size = if name == "width" {
                    spot.width
                } else {
                    spot.height
                };
                // It has no size before it is placed.
                let was_placed = self.path.clone().implies(spot.shown.clone());
                Value::Num(match self.g.cx.surely(&was_placed) {
                    true => size,
                    false => self.g.cx.only_if(&spot.shown, size),
                })
            }
            _ => {
                self.loses_children();
                Value::Void
            }
        }
    }

    /// An example is laid out by the engine, and there are no boxes here.
    fn is_example(&self) -> bool {
        self.arranging.as_ref().is_some_and(|a| a.given.is_some())
    }

    /// An optional length that is given, or else another one, with whether it is given.
    fn length_or(&mut self, given: Option<&Value>, other: Term) -> (Formula, Term) {
        let Some(given) = given else {
            return (Formula::FALSE, other);
        };
        let (is_given, parts) = self.case_of(given, 1);
        let Some(length) = parts.first() else {
            return (Formula::FALSE, other);
        };
        let length = self.num(length);
        let length = self.g.cx.ite(&is_given, length, other);
        (is_given, length)
    }

    fn natural_of(&mut self, id: NodeId) -> Term {
        let width = match self.arranging.as_ref().and_then(|a| a.given.as_ref()) {
            Some((naturals, _)) => naturals[id.0 as usize].clone().into(),
            None => self.g.contribution(id, true),
        };
        self.is_from_layout(&width);
        width
    }

    /// The layout has rounded this size.
    fn is_from_layout(&mut self, size: &Term) {
        if size.as_constant().is_none() {
            self.computed.insert(size.clone(), Rounded::InLayout);
        }
    }

    /// The width that a child has if the program asks for this one, and its height then.
    fn size_at(&mut self, id: NodeId, width: Option<&Value>) -> [Term; 2] {
        let natural = self.natural_of(id);
        let (is_given, width) = self.length_or(width, natural);
        let arranging = self.arranging.as_mut().expect("it runs");
        if let Some((_, answers)) = &arranging.given {
            let place = id.0 as usize;
            let width = width.as_constant().filter(|_| !is_false(&is_given));
            let key = (place, width.cloned());
            if let Some(size) = answers.get(&key) {
                return size.clone().map(Term::from);
            }
            arranging.missing.get_or_insert(key);
            // What it does from here on doesn't count.
            self.path = Formula::FALSE;
            return [Term::zero(), Term::zero()];
        }
        let width = self.g.cx.positive(width);
        let width = self.g.limit_width(id, width, Within::Unlimited);
        self.is_from_layout(&width);
        let arranging = self.arranging.as_ref().expect("it runs");
        let mut known = arranging.measured.iter();
        if let Some(known) = known.find(|m| m.id == id && m.width == width) {
            return [width, known.height.clone()];
        }
        let heights = arranging.heights;
        let measured = if heights {
            self.g.height_at(id, &width)
        } else {
            let why = self
                .g
                .cx
                .note("the height of a child of a `layout` that looks for its width");
            let height = self.g.cx.loose_real(why, Range::from(0));
            Measured::of_height(id, &width, height)
        };
        // What the layout of the child needs isn't work of this code.
        self.facts = self.g.cx.solver.facts().len();
        let height = measured.height.clone();
        self.is_from_layout(&height);
        let arranging = self.arranging.as_mut().expect("it runs");
        arranging.measured.push(measured);
        [width, height]
    }

    /// Where a child is after all that ran so far.
    fn spot_of(&mut self, id: NodeId) -> Spot {
        let arranging = self.arranging.as_mut().expect("it runs");
        let placed = std::mem::take(&mut arranging.placed);
        let mut spot = Spot::hidden();
        let mut is_first = true;
        for last in placed.iter().filter(|placed| placed.id == id) {
            let when = &last.when;
            let cx = &mut self.g.cx;
            // Where it isn't placed at all, nobody asks where it is.
            let mut pick = |new: &Term, old: &Term| match is_first {
                true => new.clone(),
                false => cx.ite(when, new.clone(), old.clone()),
            };
            spot = Spot {
                x: pick(&last.at[0], &spot.x),
                y: pick(&last.at[1], &spot.y),
                width: pick(&last.size[0], &spot.width),
                height: pick(&last.size[1], &spot.height),
                gives_height: if is_first {
                    last.gives_height.clone()
                } else {
                    Formula::ite(
                        when.clone(),
                        last.gives_height.clone(),
                        spot.gives_height.clone(),
                    )
                },
                shown: spot.shown | when,
            };
            is_first = false;
        }
        self.arranging.as_mut().expect("it runs").placed = placed;
        spot
    }
}

impl<'p> Layout<'p> {
    /// A machine for the code.
    fn machine(&self, g: Geometry<'p>, arranging: Arranging) -> Machine<'p> {
        let mut m = Machine::with(self.program, self.stacks.clone(), g);
        m.worked_out = self.worked_out.clone();
        m.environment = self.environment.clone();
        m.computed.clone_from(&self.computed);
        m.has_cells = self.has_cells;
        m.shown = self.shown;
        m.limits = Limits {
            steps: STEPS,
            ..Limits::default()
        };
        m.arranging = Some(arranging);
        m.reset_steps();
        m
    }

    /// Runs the code with these children, and returns the size that it gives.
    fn run(&self, m: &mut Machine<'p>, children: Vec<NodeId>, limits: [Term; 2]) -> [Term; 2] {
        let children = children.into_iter().map(Value::Node).collect();
        let limits = Value::parts(limits.map(Value::Num).into());
        let args = vec![Value::list(children), limits];
        let size = m.with_theme(self.theme.clone(), |m| {
            m.call(self.func, args, Some(&self.scope))
        });
        if is_false(&m.path) {
            return [Term::zero(), Term::zero()];
        }
        let px = mosaic_ir::TypeTable::FLOAT;
        [0, 1].map(|index| {
            let side = m.part(&size, index, px);
            m.num(&side)
        })
    }
}

impl<'p> Arrange<'p> for Layout<'p> {
    fn arrange(
        &self,
        g: &mut Geometry<'p>,
        children: &[(NodeId, Formula)],
        limits: [Term; 2],
        heights: bool,
    ) -> Option<Arranged> {
        let is_sure = |(_, when): &&(NodeId, Formula)| matches!(when, Formula::Const(true));
        let unsure: Vec<_> = children.iter().filter(|child| !is_sure(child)).collect();
        if unsure.len() > MOST_UNSURE {
            return None;
        }
        // The machine needs the sizes, and nothing else does while it runs.
        let own = std::mem::replace(g, Geometry::new(Cx::new()));
        let arranging = Arranging {
            heights,
            ..Arranging::default()
        };
        let mut m = self.machine(own, arranging);
        for limit in &limits {
            m.is_from_layout(limit);
        }
        let mut runs: Vec<(Formula, [Term; 2])> = Vec::new();
        let mut wrong = vec![self.wrong.clone()];
        for there in 0..1usize << unsure.len() {
            let is_there = |id: NodeId| {
                let at = unsure.iter().position(|(other, _)| *other == id);
                at.is_none_or(|at| there >> at & 1 == 1)
            };
            let when = Formula::and(unsure.iter().map(|(id, when)| match is_there(*id) {
                true => when.clone(),
                false => !when,
            }));
            if is_false(&when) || m.g.cx.surely(&!&when) {
                continue;
            }
            let all = children.iter().map(|(id, _)| *id);
            let all: Vec<_> = all.filter(|id| is_there(*id)).collect();
            let limits = limits.clone();
            let (size, issues) = m.isolated(|m| m.under(&when, |m| self.run(m, all, limits)));
            wrong.extend(issues.into_iter().map(|issue| match issue.kind {
                IssueKind::Stop(_) | IssueKind::Outside(_) => issue.when,
            }));
            runs.push((when, size));
        }
        let ids: Vec<_> = children.iter().map(|(id, _)| *id).collect();
        let mut spots: HashMap<_, _> = ids.iter().map(|id| (*id, m.spot_of(*id))).collect();
        let arranging = m.arranging.take().expect("given above");
        let is_lost = arranging.is_lost || m.skips_rounds || runs.is_empty();
        *g = m.g;
        if is_lost {
            return None;
        }
        let (_, mut size) = runs.pop().expect("at least one");
        for (when, other) in runs {
            for (all, one) in size.iter_mut().zip(other) {
                *all = g.cx.ite(&when, one, all.clone());
            }
        }
        let mut size = size.map(|side| g.cx.positive(side));
        let wrong = Formula::or(wrong);
        if !is_false(&wrong) && !g.cx.surely(&!&wrong) {
            // Where the code stops or has a value that no number stands for, anything can come out.
            let why = g.cx.note("how a `layout` places its children");
            let any = |g: &mut Geometry<'p>, term: &mut Term, range: Range| {
                let other = g.cx.loose_real(why, range);
                *term = g.cx.ite(&wrong, other, term.clone());
            };
            for side in &mut size {
                any(g, side, Range::from(0));
            }
            for spot in spots.values_mut() {
                any(g, &mut spot.x, Range::ANY);
                any(g, &mut spot.y, Range::ANY);
                any(g, &mut spot.width, Range::from(0));
                any(g, &mut spot.height, Range::from(0));
                let shown = wrong.clone() & g.cx.loose_truth(why);
                spot.shown = shown | !&wrong & &spot.shown;
                let gives = wrong.clone() & g.cx.loose_truth(why);
                spot.gives_height = gives | !&wrong & &spot.gives_height;
            }
        }
        Some(Arranged {
            spots,
            size,
            measured: arranging.measured,
        })
    }

    fn uses_height(&self) -> bool {
        self.uses_height
    }

    fn answer(
        &self,
        naturals: &[Rational],
        limits: &[Rational; 2],
        answers: &Answers,
    ) -> Result<Answer, String> {
        let children = (0..naturals.len() as u32).map(NodeId).collect();
        let arranging = Arranging {
            given: Some((naturals.to_vec(), answers.clone())),
            ..Arranging::default()
        };
        let not_followed = || Err("the code of a `layout` isn't followed".to_owned());
        if !is_false(&self.wrong) {
            return not_followed();
        }
        let mut m = self.machine(Geometry::new(Cx::new()), arranging);
        let size = self.run(&mut m, children, limits.clone().map(Term::from));
        let arranging = m.arranging.take().expect("given above");
        if let Some((child, width)) = arranging.missing {
            return Ok(Answer::Asks(child, width));
        }
        if arranging.is_lost || m.skips_rounds || m.issues.iter().any(|i| !is_false(&i.when)) {
            return not_followed();
        }
        let number = |term: &Term| term.as_constant().cloned();
        let mut placed = Vec::new();
        for one in &arranging.placed {
            let (Some(x), Some(y)) = (number(&one.at[0]), number(&one.at[1])) else {
                return not_followed();
            };
            let height = !is_false(&one.gives_height);
            let size = [
                number(&one.size[0]),
                number(&one.size[1]).filter(|_| height),
            ];
            placed.push((one.id.0 as usize, [x, y], size));
        }
        match size.each_ref().map(number) {
            [Some(width), Some(height)] => Ok(Answer::Done(placed, [width, height])),
            _ => not_followed(),
        }
    }
}

/// Whether an `arrange` uses its limits for anything but their width.
fn looks_at_height(program: &Program, func: FuncId) -> bool {
    struct Uses(LocalId, bool);
    impl Visitor for Uses {
        fn expr(&mut self, e: &Expr) {
            match &e.kind {
                ExprKind::Field(of, 0) if matches!(of.kind, ExprKind::Local(id) if id == self.0) => {
                }
                ExprKind::Local(id) if *id == self.0 => self.1 = true,
                _ => read::walk_expr(self, e),
            }
        }
    }
    let func = &program.funcs[func];
    let FuncBody::Expr(body) = &func.body else {
        return true;
    };
    let mut uses = Uses(LocalId(func.captures + 1), false);
    uses.expr(body);
    uses.1
}
