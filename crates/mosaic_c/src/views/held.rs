//! What a frame owns: the values that end with it, and those that can lead back to it.

use mosaic_ir::{CellId, CellKind, TyId};

use super::flag_of;
use super::frame::Writer;
use super::inst::provides;
use super::lists::{KEY, kept_key};
use super::plan::{FrameKind, How, LinkTo, Provides};
use super::text::Text;

/// A value in a frame.
struct Held {
    ty: TyId,
    place: String,
    /// Says whether it is there, for one that can be missing.
    flag: Option<String>,
}

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    /// The values that the frame owns, in the order in which they end.
    fn held(&self) -> Vec<Held> {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        let frame = self.frame();
        let var = frame.var();
        let mut all = Vec::new();
        if self.is_instance() {
            for load in &plan.loads {
                all.extend(load.inputs.iter().enumerate().map(|(i, input)| Held {
                    ty: plan.comp.cells[*input].ty,
                    place: format!("self->{}_for_{i}", load.name),
                    flag: Some(format!("self->has_{}_for_{i}", load.name)),
                }));
            }
            for (watch, name) in plan.comp.watches.iter().zip(&plan.watches) {
                all.push(Held {
                    ty: watch.value.expr.ty,
                    place: format!("self->{name}"),
                    flag: super::plan::waits(cx, plan.id, &watch.value)
                        .then(|| format!("self->has_{name}")),
                });
            }
        }
        provides(&frame.views, &mut |piece| {
            if let Provides::Context(context, _) = piece.what {
                all.push(Held {
                    ty: cx.program.contexts[context].ty,
                    place: format!("{var}->{}.value", piece.name),
                    flag: Some(format!("{var}->{}.has", piece.name)),
                });
            }
        });
        if let Some(key) = kept_key(cx.program, plan, self.at) {
            all.push(Held {
                ty: key.expr.ty,
                place: format!("{var}->{KEY}"),
                flag: None,
            });
        }
        let cells: Vec<CellId> = self.own_cells().collect();
        for cell in cells.into_iter().rev() {
            let of = &plan.comp.cells[cell];
            if matches!(of.kind, CellKind::SelfWidth | CellKind::SelfHeight)
                || plan.cells[cell].how == How::Fresh
            {
                continue;
            }
            all.push(Held {
                ty: of.ty,
                place: format!("{var}->{}", plan.cells[cell].field),
                flag: (views.can_be_missing(plan, cell))
                    .then(|| format!("{var}->{}", flag_of(plan, cell))),
            });
        }
        all
    }

    /// Ends everything that the frame has.
    pub(super) fn drop_cells(&mut self) -> Text<'v, 'c, 'p> {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        let mut t = Text::new(views);
        let frame = self.frame();
        let var = frame.var();
        for spot in plan.spots.iter().filter(|spot| spot.frame == self.at) {
            let field = &spot.field;
            t.line(&format!(
                "mos_around_leave(&{var}->{field}, &{var}->link_{field});"
            ));
        }
        for Held { ty, place, flag } in self.held() {
            let drop = match flag {
                Some(flag) => views.drop_new(&mut t.needs, ty, &place, &flag),
                None => cx.drop(&mut t.needs, ty, &place),
            };
            if let Some(drop) = drop {
                t.line(&format!("{drop};"));
            }
        }
        if self.is_instance() {
            for (to, field) in plan.links.iter().rev() {
                t.line(&format!(
                    "if (self->link_{field}.to) mos_follow_end(&self->link_{field});"
                ));
                t.line(&match to {
                    LinkTo::Around => format!("mos_around_drop(self->{field});"),
                    LinkTo::Context(context) => {
                        format!("{}_leave(self->{field});", views.context_names[*context])
                    }
                    LinkTo::Service(_) => format!("mos_frame_drop(&self->{field}->inst.frame);"),
                });
            }
        }
        if frame.kind == FrameKind::Shown {
            t.line(&format!("mos_shown_drop(&{var}->shown);"));
        }
        t
    }

    /// Shows the core everything that the frame has and that can lead back to it. See [`crate::circles`].
    pub(super) fn see_cells(&mut self) -> Text<'v, 'c, 'p> {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        let mut t = Text::new(views);
        if !cx.circles.has_comp(plan.id) {
            return t;
        }
        let frame = self.frame();
        for Held { ty, place, flag } in self.held() {
            if let Some(see) = cx.see(&mut t.needs, ty, &place) {
                // Null and nothing look the same for what is a pointer.
                let test = (flag.filter(|_| views.needs_flag(ty)))
                    .map_or(String::new(), |flag| format!("if ({flag}) "));
                t.line(&format!("{test}{see};"));
            }
        }
        if self.is_instance() {
            for (to, field) in &plan.links {
                let kept = match to {
                    LinkTo::Service(service)
                        if (cx.services.implementations(cx.program, *service).iter())
                            .any(|comp| cx.circles.has_comp(*comp)) =>
                    {
                        format!("&self->{field}->inst.frame")
                    }
                    // Null outside of everything that provides it.
                    LinkTo::Context(context) if cx.circles.has_context(*context) => {
                        format!("self->{field}->owner")
                    }
                    _ => continue,
                };
                t.line(&format!("mos_see(v, {kept}, mos_frame_visit);"));
            }
        }
        if frame.kind == FrameKind::Shown {
            t.line(&format!("mos_see_view(v, {}->shown.view);", frame.var()));
        }
        t
    }
}
