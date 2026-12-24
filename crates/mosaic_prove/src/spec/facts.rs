//! Facts about single views.

use mosaic_abi::{Axis, NodeKind, PropId};
use mosaic_ir::{Ty, TyId};
use mosaic_solver::{Formula, Term};

use super::nodes::Which;
use crate::boxes::NodeId;
use crate::exec::Machine;
use crate::math::is_false;
use crate::scene::Foreign;
use crate::value::Value;

impl Machine<'_> {
    /// A fact by name. `None` if views don't have it.
    pub(super) fn node_fact(&mut self, id: NodeId, name: &str, ty: TyId) -> Option<Value> {
        let g = &mut self.g;
        Some(match name {
            "left" => Value::Num(g.left(id)),
            "top" => Value::Num(g.top(id)),
            "right" => Value::Num(g.left(id) + g.width(id)),
            "bottom" => Value::Num(g.top(id) + g.height(id)),
            "width" => Value::Num(g.width(id)),
            "height" => Value::Num(g.height(id)),
            "natural_width" | "natural_height"
                if self.scene.nodes[id.0 as usize].foreign != Foreign::No =>
            {
                self.any("the natural size of something unknown", ty)
            }
            "natural_width" => Value::Num(g.natural_width(id)),
            "natural_height" => Value::Num(g.natural_height(id)),
            "index" => Value::Num(self.index_of(id)),
            "parent" => Value::Node(g.node(id).parent.unwrap_or(id)),
            "children" => {
                let nodes = self.children_of(id);
                self.node_list(nodes)
            }
            "descendants" => self.list_of(id, Which::All),
            "texts" => self.list_of(id, Which::Texts),
            "images" => self.list_of(id, Which::Images),
            "controls" => self.list_of(id, Which::Controls),
            "overflow" => {
                let settings = self.scene.nodes[id.0 as usize].settings.clone();
                let kind = self.g.node(id).kind;
                let overflow = self.overflow_of(kind, &settings);
                Value::Cases(std::rc::Rc::new(
                    overflow
                        .iter()
                        .map(|(when, overflow)| crate::value::Case {
                            when: when.clone(),
                            tag: *overflow as u32,
                            parts: Vec::new(),
                        })
                        .collect(),
                ))
            }
            "role" => {
                let role = self.role_of(id);
                if matches!(self.base(ty), Ty::Optional(_)) {
                    role
                } else {
                    let (some, parts) = self.case_of(&role, 1);
                    let role = parts.into_iter().next().unwrap_or(Value::Void);
                    self.join(&some, role, Value::case(0, Vec::new()))
                }
            }
            "label" => Value::Str(self.label_of(id)),
            "visible" => Value::Bool(self.is_visible(id)),
            "contrast" => Value::Num(self.contrast_of(id)),
            "reachable_by_keyboard" => Value::Bool(self.is_reachable(id)),
            _ => return None,
        })
    }

    fn list_of(&mut self, id: NodeId, which: Which) -> Value {
        let nodes = self.descendants_of(id, which);
        self.node_list(nodes)
    }

    /// A fact about a view and something else.
    pub(super) fn node_relation(
        &mut self,
        id: NodeId,
        name: &str,
        other: &Value,
    ) -> Option<Formula> {
        Some(match (name, other) {
            ("overlaps", Value::Node(other)) => self.overlap(id, *other),
            ("inside", Value::Node(other)) => self.is_inside(id, *other),
            ("handles", Value::Str(event)) => {
                let event = event.as_const()?;
                let seen = &self.scene.nodes[id.0 as usize];
                if seen.foreign != Foreign::No {
                    let what = "what a view from outside handles";
                    self.outside_if(Formula::TRUE, what);
                    return Some(Formula::FALSE);
                }
                let listens = seen.handlers.iter().any(|h| h.0.name() == event);
                Formula::from(listens) & !&seen.disabled
            }
            _ => return None,
        })
    }

    /// `a <= b` for edges, where the assertion gets the benefit of a tiny difference.
    fn edge_le(&mut self, a: &Term, b: &Term) -> Formula {
        let (a, b) = (Value::Num(a.clone()), Value::Num(b.clone()));
        let px = self
            .program
            .types
            .iter()
            .find(|(_, ty)| **ty == Ty::Dim(mosaic_ir::Dim::Px))
            .map(|(id, _)| id);
        let le = mosaic_ir::BinaryOp::Le;
        if let Some(px) = px
            && let Some(holds) = self.judged_comparison(le, px, &a, &b)
        {
            return holds;
        }
        let (a, b) = (self.num(&a), self.num(&b));
        self.g.cx.le(&a, &b)
    }

    /// Start and end, or top and bottom, of a box.
    pub(super) fn span(&mut self, id: NodeId, sideways: bool) -> (Term, Term) {
        if sideways {
            let from = self.g.left(id);
            let to = &from + self.g.width(id);
            (from, to)
        } else {
            let from = self.g.top(id);
            let to = &from + self.g.height(id);
            (from, to)
        }
    }

    /// The boxes share an area greater than 0.
    fn overlap(&mut self, a: NodeId, b: NodeId) -> Formula {
        let mut apart = Vec::new();
        for sideways in [true, false] {
            let (a, b) = (self.span(a, sideways), self.span(b, sideways));
            // Saying that they are apart is the other side of saying that they overlap.
            let side = self.side().map(|side| !side);
            self.on_side(side, |m| {
                apart.push(m.edge_le(&a.1, &b.0));
                apart.push(m.edge_le(&b.1, &a.0));
                apart.push(m.g.cx.le(&a.1, &a.0));
                apart.push(m.g.cx.le(&b.1, &b.0));
            });
        }
        !Formula::or(apart)
    }

    /// Each edge is within the content box of `around`, or on its edge.
    fn is_inside(&mut self, id: NodeId, around: NodeId) -> Formula {
        let mut all = Vec::new();
        let is_layer = self.g.node(id).kind == NodeKind::Layer;
        for sideways in [true, false] {
            let own = self.span(id, sideways);
            let (from, to, free) = if is_layer {
                let window = if sideways {
                    self.g.window.0.clone()
                } else {
                    self.g.window.1.clone()
                };
                (Term::zero(), window, Formula::FALSE)
            } else {
                let (from, to) = self.span(around, sideways);
                let style = self.g.style(around);
                let (before, both) = if sideways {
                    (style.lead_x(), style.inset_x())
                } else {
                    (style.lead_y(), style.inset_y())
                };
                let free = if self.g.node(around).kind == NodeKind::Scroll {
                    style.axis.is(|axis| match axis {
                        Axis::Both => true,
                        Axis::Horizontal => sideways,
                        Axis::Vertical => !sideways,
                    })
                } else {
                    Formula::FALSE
                };
                let to = to - (both - &before);
                (from + before, to, free)
            };
            let within = self.edge_le(&from, &own.0) & self.edge_le(&own.1, &to);
            all.push(free | within);
        }
        Formula::and(all)
    }

    /// It is painted: its box isn't empty, nothing around it hides or clips it completely, and it isn't transparent.
    fn is_visible(&mut self, id: NodeId) -> Formula {
        let mut all = Vec::new();
        let (mut from_x, mut to_x) = self.span(id, true);
        let (mut from_y, mut to_y) = self.span(id, false);
        let mut at = Some(id);
        while let Some(node) = at {
            let settings = self.scene.nodes[node.0 as usize].settings.clone();
            for prop in [PropId::Opacity, PropId::Scale] {
                let value = self.number_of(&settings, prop, 1.into());
                all.push(self.g.cx.lt(&Term::zero(), &value));
            }
            let kind = self.g.node(node).kind;
            let clips = if kind == NodeKind::Scroll {
                Formula::TRUE
            } else {
                self.flag(&settings, PropId::Clip)
            };
            if node != id && !is_false(&clips) {
                let (x, y) = (self.span(node, true), self.span(node, false));
                for (own, theirs, greater) in [
                    (&mut from_x, x.0, true),
                    (&mut to_x, x.1, false),
                    (&mut from_y, y.0, true),
                    (&mut to_y, y.1, false),
                ] {
                    let limited = if greater {
                        self.g.cx.max([own.clone(), theirs])
                    } else {
                        self.g.cx.min([own.clone(), theirs])
                    };
                    *own = self.g.cx.ite(&clips, limited, own.clone());
                }
                let round = [
                    PropId::RadiusTopStart,
                    PropId::RadiusTopEnd,
                    PropId::RadiusBottomStart,
                    PropId::RadiusBottomEnd,
                ]
                .iter()
                .any(|p| settings.get(*p).is_some());
                if round {
                    let why = self.g.cx.note("what round corners cut off");
                    let shows = self.g.cx.loose_truth(why);
                    all.push(!&clips | shows);
                }
            }
            if kind == NodeKind::Layer {
                // What is around a layer doesn't clip it.
                break;
            }
            at = self.g.node(node).parent;
        }
        all.push(self.g.cx.lt(&from_x, &to_x));
        all.push(self.g.cx.lt(&from_y, &to_y));
        Formula::and(all)
    }
}
