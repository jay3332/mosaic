//! `exit` once more, right before views are taken away while what is around them stays: how a view goes depends on what is so then, also on what
//! the handler has just changed that takes it away.

use mosaic_abi::PropId;
use mosaic_base::Idx;
use mosaic_ir::CompId;
use mosaic_ir::style::{Source as From, StyleValue, Styles};

use super::frame::Writer;
use super::plan::{ChoicePiece, LayerPiece, Piece, Plan, UsePiece, Yield, yield_of};
use super::site::Site;
use super::text::Text;
use crate::analysis::can_stop;
use crate::maps::HashSet;

/// Which views have an `exit` that code computes.
#[derive(Default)]
pub(crate) struct Leaves {
    /// The slots of each style that are used for it.
    slots: Vec<Vec<u8>>,
    /// Components with such views, in their own code or in what they use and show.
    comps: HashSet<CompId>,
    /// There are some.
    any: bool,
}

impl Leaves {
    /// Looks at all components of the program.
    pub fn of(styles: &Styles, plans: &[Option<Plan>]) -> Self {
        let slots: Vec<Vec<u8>> = (styles.list().iter())
            .map(|style| {
                let of_rules = style.rules.iter().flat_map(|rule| &rule.values);
                (style.base.iter().chain(of_rules))
                    .filter_map(|(prop, value)| match value {
                        StyleValue::Slot(slot) if *prop == PropId::Exit => Some(*slot),
                        _ => None,
                    })
                    .collect()
            })
            .collect();
        let mut leaves = Self {
            any: slots.iter().any(|slots| !slots.is_empty()),
            slots,
            comps: HashSet::default(),
        };
        // One component can be in the other, and the other way round.
        let mut goes_on = leaves.any;
        while goes_on {
            goes_on = false;
            for plan in plans.iter().flatten() {
                if !leaves.comps.contains(&plan.id)
                    && plan
                        .frames
                        .iter()
                        .any(|frame| leaves.has(plan, &frame.views))
                {
                    leaves.comps.insert(plan.id);
                    goes_on = true;
                }
            }
        }
        leaves
    }

    fn layer(&self, layer: &LayerPiece) -> bool {
        !self.slots[layer.made.style.index()].is_empty()
    }

    /// Whether anything in these views has an `exit` to compute.
    fn has(&self, plan: &Plan, views: &[Piece]) -> bool {
        self.any
            && views.iter().any(|piece| match piece {
                Piece::Node(node) => self.layer(&node.layer) || self.has(plan, &node.children),
                Piece::Comp(usage) => {
                    usage.outer.as_ref().is_some_and(|outer| self.layer(outer))
                        || self.comps.contains(&usage.usage.comp)
                }
                Piece::Choice(choice) => choice.branches.iter().any(|b| self.has(plan, &b.views)),
                Piece::For(each) => self.has(plan, &plan.frames[each.frame].views),
                // It can show any view of the program.
                Piece::Slot(_) => true,
                Piece::Provide(provide) => self.has(plan, &provide.views),
            })
    }
}

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    /// `leave` of the frame.
    pub(super) fn leave(&mut self) -> Text<'v, 'c, 'p> {
        let mut t = Text::new(self.views);
        self.leave_list(&mut t, &self.frame().views);
        t
    }

    /// Whether a choice has a function for it.
    pub(super) fn can_leave(&self, choice: &ChoicePiece<'p>) -> bool {
        let leaves = &self.views.leaves;
        choice
            .branches
            .iter()
            .any(|branch| leaves.has(self.plan, &branch.views))
    }

    /// The function that does it for the branch that is there.
    pub(super) fn leave_choice(&mut self, choice: &'v ChoicePiece<'p>) {
        if !self.can_leave(choice) {
            return;
        }
        let (var, ty) = (self.frame().var(), &self.frame().name);
        let mut t = Text::new(self.views);
        let mut word = "if";
        for (i, branch) in choice.branches.iter().enumerate() {
            let text = t.aside(1, |t| self.leave_list(t, &branch.views));
            if !text.is_empty() {
                t.braces(
                    &format!("{word} ({var}->{} == {})", choice.name, i + 1),
                    &text,
                );
                word = "else if";
            }
        }
        let name = self.named(&format!("{}_leave", choice.name));
        self.function(&format!("void {name}({ty} *{var})"), t, &[]);
    }

    /// The same for some views, in the order of the source.
    fn leave_list(&mut self, t: &mut Text<'v, 'c, 'p>, views: &'v [Piece<'p>]) {
        let leaves = &self.views.leaves;
        let var = self.frame().var();
        for piece in views {
            if !leaves.has(self.plan, std::slice::from_ref(piece)) {
                continue;
            }
            match piece {
                Piece::Node(node) => {
                    let around = self.spot;
                    self.spot = node.layer.spot.or(around);
                    let at = self.node_text(node);
                    self.exits(t, &node.layer, &at, "0");
                    self.leave_list(t, &node.children);
                    self.spot = around;
                }
                Piece::Comp(usage) => self.leave_use(t, usage),
                Piece::Choice(choice) => {
                    t.line(&format!(
                        "{}({var});",
                        self.named(&format!("{}_leave", choice.name))
                    ));
                }
                Piece::For(each) => {
                    let list = if each.lazy { ".each" } else { "" };
                    t.line(&format!("mos_each_leave(&{var}->{}{list});", each.name));
                }
                Piece::Slot(slot) => {
                    t.line(&format!("mos_frame_leave({var}->{}.shown);", slot.name));
                }
                Piece::Provide(provide) => self.leave_list(t, &provide.views),
            }
        }
    }

    /// The use of a component, which can say something about its root view.
    fn leave_use(&mut self, t: &mut Text<'v, 'c, 'p>, usage: &'v UsePiece<'p>) {
        let (views, comp) = (self.views, usage.usage.comp);
        let var = self.frame().var();
        let field = format!("{var}->{}", usage.name);
        if views.leaves.comps.contains(&comp) {
            t.line(&format!("mos_frame_leave(&{field}->inst.frame);"));
        }
        let Some(outer) = usage
            .outer
            .as_ref()
            .filter(|outer| views.leaves.layer(outer))
        else {
            return;
        };
        let around = self.spot;
        self.spot = outer.spot.or(around);
        let root = format!("{field}->inst.frame.root");
        if yield_of(views.cx, comp, &mut Vec::new()) == Yield::One {
            self.exits(t, outer, &root, &views.layers_of(comp).to_string());
        } else {
            let number = format!("{var}->{}_layer", usage.name);
            let text = t.aside(1, |t| self.exits(t, outer, &root, &number));
            t.braces(&format!("if ({root})"), &text);
        }
        self.spot = around;
    }

    /// Sets the `exit` of one layer, whether anything has changed or not.
    fn exits(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        layer: &LayerPiece<'p>,
        place: &str,
        number: &str,
    ) {
        let views = self.views;
        // The fields of `let` have the values of the last update, so they are computed for it.
        let site = Site {
            is_show: false,
            ..self.site()
        };
        let of_exit = &views.leaves.slots[layer.made.style.index()];
        for slot in layer
            .made
            .slots
            .iter()
            .filter(|slot| of_exit.contains(&slot.index))
        {
            if let From::Code { code, expr } = slot.source {
                // What was true while the view was there may no longer be. If the code stops, the value from before counts.
                let can_stop = can_stop(views.cx, self.plan.id, expr);
                if can_stop {
                    t.line("MOS_ATTEMPT_BEGIN");
                }
                t.mark(expr.span);
                t.code(&site, code, &mut |f| {
                    views.set_slot(f, place, number, slot, expr)
                });
                if can_stop {
                    t.line("MOS_ATTEMPT_END");
                }
            }
        }
    }
}
