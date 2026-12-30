//! Runs a component with the values of an example: `mosaic_layout` computes the boxes, and the statement is evaluated on them.
//!
//! The code runs through the same [`Machine`] as everywhere, but every value is a constant, so it computes what the program computes. Fonts
//! are an input like any other: an example says how wide each string is.

mod explain;
mod tree;

use std::rc::Rc;

use mosaic_abi::Interaction;
use mosaic_ir::{Code, CompId, Program};
use mosaic_layout::Size;
use mosaic_solver::{Formula, Rational, Term};

use crate::answer::{Part, ViewBox};
use crate::boxes::{Geometry, Metric, NodeId};
use crate::exec::{Ask, IssueKind, Leaf, Leaves, Machine, Origin};
use crate::math::{Cx, is_false, is_true};
use crate::scene::Names;
use crate::scope::Scope;
use crate::spec::MoreFacts;
use crate::text::GivenWidths;
use tree::{Arena, exact};

/// How often the layout may change a condition that depends on it.
const MOST_ROUNDS: usize = 12;

/// Everything that goes into a run.
#[derive(Clone, Debug, Default)]
pub struct Example {
    /// Values by path. What isn't here is as small as possible.
    pub leaves: Leaves,
    /// Width and height of the window, in px.
    pub window: [Rational; 2],
    /// Width and height given to the component, in px.
    pub given: [Rational; 2],
    /// How wide strings are, by string, font, and how lines are left out: without wrapping, and the widest part that doesn't wrap.
    pub widths: GivenWidths,
}

/// A component in an example, with its boxes.
pub struct Replay<'p> {
    /// Knows every value.
    pub machine: Machine<'p>,
    /// The instance.
    pub scope: Scope,
    /// The input. Its sizes are those that the layout gave.
    pub example: Example,
    /// The boxes, parents first.
    pub boxes: Vec<ViewBox>,
}

impl<'p> Replay<'p> {
    /// Shows a component in an example. The error says why that can't be done, or why there is no such run. `names` are those of the program.
    pub fn new(
        program: &'p Program,
        comp: CompId,
        example: Example,
        more: Option<Rc<dyn MoreFacts>>,
        names: &Rc<Names>,
    ) -> Result<Self, String> {
        let machine = || Machine::new(program, Geometry::new(Cx::new()));
        Self::on(&machine, comp, example, more, names)
    }

    /// The same on machines that know already what is the same in all runs of the program.
    pub(crate) fn on(
        machine: &dyn Fn() -> Machine<'p>,
        comp: CompId,
        mut example: Example,
        more: Option<Rc<dyn MoreFacts>>,
        names: &Rc<Names>,
    ) -> Result<Self, String> {
        for _ in 0..MOST_ROUNDS {
            let mut m = machine();
            m.origin = Origin::Example(Rc::new(example.leaves.clone()));
            m.more_facts.clone_from(&more);
            m.texts.given = Some(Rc::new(example.widths.clone()));
            m.scene.names = names.clone();
            m.names_answers = true;
            let [width, height] = example.window.clone().map(Term::from);
            m.g.window = (width, height);
            let [width, height] = example.given.clone().map(Term::from);
            (m.g.given_width, m.g.given_height) = (width, height);
            let scope = m.show(comp);
            if let Some(issue) = m.scene.outside.iter().find(|i| !is_false(&i.when)) {
                let (IssueKind::Outside(what) | IssueKind::Stop(what)) = &issue.kind;
                return Err(format!("the model doesn't follow {what}"));
            }
            let boxes = place(&mut m, &example)?;
            if !settle(&m, &mut example.leaves)? {
                continue;
            }
            if m.g.cx.is_impossible {
                return Err("the program can't have these values".into());
            }
            let replay = Self {
                machine: m,
                scope,
                example,
                boxes,
            };
            replay.check_person()?;
            return Ok(replay);
        }
        Err("conditions about its own width don't come to rest".into())
    }

    /// Whether a statement of the `spec` holds. A statement whose code stops doesn't. `given` is for conditions on inputs.
    pub fn holds(
        &mut self,
        statement: &Code,
        slack: &Rational,
        given: bool,
    ) -> Result<bool, String> {
        let scope = self.scope.clone();
        let m = &mut self.machine;
        m.reset_steps();
        let (holds, issues) = m.isolated(|m| {
            if given {
                m.judge_given(slack, |m| m.code(statement, Some(&scope)))
            } else {
                m.judge(slack, |m| m.code(statement, Some(&scope))).0
            }
        });
        for issue in issues {
            if is_false(&issue.when) {
                continue;
            }
            match issue.kind {
                IssueKind::Stop(_) if is_true(&issue.when) => return Ok(false),
                IssueKind::Stop(what) | IssueKind::Outside(what) => {
                    return Err(format!("the model doesn't follow {what}"));
                }
            }
        }
        if m.g.cx.is_impossible {
            return Err("the program can't have these values".into());
        }
        match holds {
            Formula::Const(holds) => Ok(holds),
            _ => Err("a part of the statement isn't known in the example".into()),
        }
    }

    /// A cell that code changes and that the run asked for, if these values don't say what it is.
    pub(crate) fn missing_cell(&self, leaves: &Leaves) -> Option<String> {
        let m = &self.machine;
        let names = m.changing.iter().map(|(home, id)| {
            let instance = home.instance();
            instance.name(m.program.comps[instance.comp].cells[*id].name.as_str())
        });
        let is_known = |name: &str| {
            leaves.keys().any(|path| {
                let rest = path.strip_prefix(name);
                rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[', '?']))
            })
        };
        names.into_iter().find(|name| !is_known(name))
    }

    /// The parts of a statement that make it wrong.
    pub fn explain(&mut self, statement: &Code, slack: &Rational) -> Vec<Part> {
        let scope = self.scope.clone();
        let m = &mut self.machine;
        m.reset_steps();
        let mut parts = Vec::new();
        let ((), issues) = m.isolated(|m| {
            m.judge(slack, |m| {
                parts = m.explain(statement, &scope);
                crate::value::Value::truth(false)
            });
        });
        for issue in issues {
            if let (true, IssueKind::Stop(why)) = (is_true(&issue.when), issue.kind) {
                parts.push(Part {
                    span: issue.span,
                    fact: crate::answer::Fact::Stops(why),
                });
                break;
            }
        }
        parts
    }

    /// Every value that the program asked for so far, and what kind it has to be. A run with other values may ask for others.
    pub fn asked(&self) -> &[(String, Ask)] {
        &self.machine.asked
    }

    /// Every string whose width layout asked for, with its font and how lines are left out: the keys of [`Example::widths`].
    pub fn measured(&self) -> Vec<(String, String, String)> {
        let texts = self.machine.texts.widths_asked();
        texts
            .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
            .collect()
    }

    /// Whether one person with one pointer can do what the example says they do.
    fn check_person(&self) -> Result<(), String> {
        let m = &self.machine;
        let does = |what: Interaction, id: usize| {
            let all = &m.scene.nodes[id].interactions;
            all.iter()
                .find(|(w, _)| *w == what)
                .map(|(_, f)| is_true(f))
        };
        let around = |id: usize| {
            std::iter::successors(m.g.nodes[id].parent, |p| m.g.node(*p).parent)
                .map(|p| p.0 as usize)
        };
        for what in [
            Interaction::Hovered,
            Interaction::Pressed,
            Interaction::Focused,
            Interaction::FocusVisible,
        ] {
            let all: Vec<_> = (0..m.scene.nodes.len())
                .filter(|id| {
                    does(what, *id) == Some(true) && is_true(&m.g.there(NodeId(*id as u32)))
                })
                .collect();
            for id in &all {
                if around(*id).any(|p| does(what, p) == Some(false)) {
                    return Err(format!("a view is {what:?} and what is around it isn't"));
                }
                let pointer = matches!(what, Interaction::Hovered | Interaction::Pressed);
                if pointer && self.is_empty(*id) {
                    return Err("nobody can point at a view without a size".into());
                }
                let seen = &m.scene.nodes[*id];
                if what != Interaction::Hovered && !is_false(&seen.disabled) {
                    return Err("a disabled view isn't pressed and has no focus".into());
                }
                if !is_false(&seen.inert) {
                    return Err("nobody can do anything with an inert view".into());
                }
                let nested = |other: &usize| {
                    other == id
                        || around(*other).any(|p| p == *id)
                        || around(*id).any(|p| p == *other)
                };
                if !all.iter().all(nested) {
                    return Err(format!("two views are {what:?} at once"));
                }
            }
        }
        Ok(())
    }

    fn is_empty(&self, id: usize) -> bool {
        let found = self.boxes.iter();
        let path = &self.machine.scene.nodes[id].path;
        let mut found = found.filter(|b| b.path == *path);
        found.any(|b| b.width <= 0.0 || b.height <= 0.0)
    }
}

/// Lays the tree out and tells the machine where everything is.
fn place(m: &mut Machine<'_>, example: &Example) -> Result<Vec<ViewBox>, String> {
    let size =
        |[width, height]: &[Rational; 2]| Size::new(width.to_f64() as f32, height.to_f64() as f32);
    let mut arena = Arena::new(m)?;
    let placed = arena.place(size(&example.given), size(&example.window))?;
    let mut boxes = Vec::new();
    let mut indices = std::collections::HashMap::new();
    for (id, at) in placed {
        for (metric, value) in [
            (Metric::Left, at.rect.x),
            (Metric::Top, at.rect.y),
            (Metric::Width, at.rect.width),
            (Metric::Height, at.rect.height),
            (Metric::Natural, at.natural_width),
            (Metric::NaturalHeight, at.natural_height),
        ] {
            if !value.is_finite() {
                return Err("a size isn't finite".into());
            }
            m.g.know(id, metric, exact(value));
        }
        if at.is_hidden {
            m.g.shown_in_run.insert(id, false);
        } else {
            m.g.shown_in_run.insert(id, true);
        }
        indices.insert(id, boxes.len());
        let node = m.g.node(id);
        let seen = &m.scene.nodes[id.0 as usize];
        let text = seen.text.as_ref().and_then(|t| t.as_const());
        boxes.push(ViewBox {
            path: seen.path.clone(),
            kind: node.kind,
            span: seen.span,
            parent: node.parent.and_then(|p| indices.get(&p).copied()),
            left: at.rect.x.into(),
            top: at.rect.y.into(),
            width: at.rect.width.into(),
            height: at.rect.height.into(),
            natural_width: at.natural_width.into(),
            text: text.map(String::from),
        });
    }
    Ok(boxes)
}

/// Compares the sizes that conditions assumed with those that came out, and corrects them. True if they were right.
fn settle(m: &Machine<'_>, leaves: &mut Leaves) -> Result<bool, String> {
    let mut right = true;
    for (instance, sideways, assumed) in &m.scene.sizes {
        let roots = instance.roots.borrow();
        let mut there = roots.iter().filter(|r| is_true(&m.g.there(**r)));
        let Some(root) = there.next() else { continue };
        let metric = if *sideways {
            Metric::Width
        } else {
            Metric::Height
        };
        let size = m.g.known(*root, metric).ok_or("a size isn't known")?;
        if size != *assumed {
            let size = size.as_constant().cloned().unwrap_or_default();
            leaves.insert(instance.size_name(*sideways), Leaf::Number(size));
            right = false;
        }
    }
    Ok(right)
}
