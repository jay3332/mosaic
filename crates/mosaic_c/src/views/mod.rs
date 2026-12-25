//! Components, and everything that is made of them: the part of the generator that knows of views.
//!
//! [`plan`] decides what each component consists of, [`frame`] and its neighbours write the C functions of its frames, and this module answers
//! what code needs to know of instances, as the [`Host`] of the code generator.

mod app;
mod build;
mod calls;
mod cells;
mod choice;
mod codes;
mod exports;
mod facts;
mod frame;
mod gesture;
mod held;
mod inst;
mod lists;
mod loads;
mod made;
mod nodes;
mod pieces;
mod pixel;
mod plan;
mod reach;
mod reads;
mod remove;
mod site;
mod structs;
mod style;
mod testing;
mod text;
mod themed;

use std::sync::{Mutex, OnceLock};

use mosaic_base::{Idx, IndexVec};
use mosaic_ir::style::{StyleId, Styles};
use mosaic_ir::{CellId, CompId, ContextId, Expr, ExprKind, FuncBody, FuncId, ServiceId, TyId};

use crate::code::Fun;
use crate::code::value::{Fx, Val};
use crate::context::Cx;
use crate::file::Pieces;
use crate::host::{Host, Instance};
use crate::items::{Item, Needs};
use crate::names::{self, Names};
use crate::types::layout::Repr;

pub use app::Roots;
pub(crate) use exports::Border;
use frame::Written;
use plan::{LinkTo, Plan};
use site::Site;
use style::Sheet;

/// Everything about the components of a program. See the [module](self).
pub struct Views<'c, 'p> {
    cx: &'c Cx<'p>,
    roots: Roots,
    plans: Vec<Option<Plan<'p>>>,
    written: Vec<OnceLock<Vec<Written>>>,
    styles: Styles,
    /// For each, the number of the component that uses it if it is one, and if the program looks for the ids in it.
    style_givers: IndexVec<StyleId, u32>,
    /// `focus.to` is called somewhere.
    finds: bool,
    sheet: Sheet,
    style_names: IndexVec<StyleId, String>,
    /// The struct of each context, and the start of the names of its functions.
    context_names: IndexVec<ContextId, String>,
    /// The same for services with several implementations. Others have the name of the component.
    service_names: IndexVec<ServiceId, String>,
    /// The names of the cells and functions of each service in its table.
    members: IndexVec<ServiceId, (Vec<String>, Vec<String>)>,
    /// The components that implement each service and are used.
    implementations: IndexVec<ServiceId, Vec<CompId>>,
    /// What views provide, with the number that they ask for.
    provided: Vec<LinkTo>,
    /// The function that gives the view of a route.
    route_name: String,
    names: Mutex<Names>,
}

impl<'c, 'p> Views<'c, 'p> {
    /// Looks at the components that `roots` need.
    pub fn new(cx: &'c Cx<'p>, roots: Roots) -> Self {
        let program = cx.program;
        let reached = reach::reach(cx, &roots);
        let mut names = cx.names.clone();
        for name in [
            "themes",
            "constants",
            "files",
            "windows",
            "app",
            "main",
            "tests",
            "all_tests",
        ] {
            names.reserve(name);
        }
        let mut styles = Styles::new(program);
        let facts = facts::facts(cx, roots.exports.as_ref());
        let mut comp_names: Vec<Option<String>> = vec![None; program.comps.len()];
        for (id, comp) in program.comps.iter_enumerated() {
            if reached.contains(&id) {
                let name = names::plain(comp.name.as_str());
                comp_names[id.index()] = Some(names.unique(name));
            }
        }
        let plans: Vec<Option<Plan<'p>>> = (comp_names.into_iter().enumerate())
            .map(|(i, name)| {
                let id = CompId::new(i);
                Some(build::plan(cx, &mut styles, &mut names, id, name?, &facts))
            })
            .collect();
        let sheet = {
            let mut extra = app::tokens(program);
            extra.extend(codes::chosen_tokens(program, &reached));
            Sheet::new(program, &styles, &extra)
        };
        let mut style_names: IndexVec<StyleId, String> =
            (0..styles.list().len()).map(|_| String::new()).collect();
        let finds = program.funcs.iter().any(|func| {
            matches!(&func.body, FuncBody::Intrinsic(name) if mosaic_ir::intrinsics::normalized(name.as_str()) == "focus.to")
        });
        let mut givers: IndexVec<StyleId, Option<u32>> = style_names.iter().map(|_| None).collect();
        for plan in plans.iter().flatten() {
            for frame in &plan.frames {
                codes::each_style(&frame.views, &mut |layer| {
                    let name = &mut style_names[layer.made.style];
                    if name.is_empty() {
                        name.clone_from(&layer.name);
                    }
                    let (giver, own) = (&mut givers[layer.made.style], plan.id.0 + 1);
                    // Components with the same look share it.
                    *giver = Some(giver.map_or(own, |of| if of == own { of } else { 0 }));
                });
            }
        }
        for (i, name) in style_names.iter_mut().enumerate() {
            if name.is_empty() {
                *name = names.unique(format!("style_{i}"));
            }
        }
        let style_givers = (givers.iter().copied())
            .map(|giver| giver.filter(|_| finds).unwrap_or(0))
            .collect();
        let context_names = (program.contexts.iter())
            .map(|c| names.unique(names::plain(c.name.as_str())))
            .collect();
        let service_names = (program.services.iter())
            .map(|s| names.unique(names::plain(s.name.as_str())))
            .collect();
        let members = (program.services.iter())
            .map(|service| {
                let cells = service.cells.iter().map(|(name, _)| name.as_str());
                let methods = (service.methods.iter()).map(|m| {
                    program.funcs[*m]
                        .name
                        .as_str()
                        .rsplit('.')
                        .next()
                        .unwrap_or("")
                });
                let mut all = crate::types::layout::members(cells.chain(methods));
                let methods = all.split_off(service.cells.len());
                (all, methods)
            })
            .collect();
        let implementations = (0..program.services.len())
            .map(|s| {
                let mut all = cx.services.implementations(program, ServiceId::new(s));
                all.retain(|comp| reached.contains(comp));
                all
            })
            .collect();
        let mut provided = Vec::new();
        for plan in plans.iter().flatten() {
            for frame in &plan.frames {
                codes::each_provide(&frame.views, &mut |piece| {
                    let to = match piece.what {
                        plan::Provides::Context(id, _) => LinkTo::Context(id),
                        plan::Provides::Service(id, _) => LinkTo::Service(id),
                    };
                    if !provided.contains(&to) {
                        provided.push(to);
                    }
                });
            }
        }
        provided.sort();
        let route_name = names.unique("show_route".into());
        Self {
            cx,
            roots,
            written: plans.iter().map(|_| OnceLock::new()).collect(),
            plans,
            styles,
            style_givers,
            finds,
            sheet,
            style_names,
            context_names,
            service_names,
            members,
            implementations,
            provided,
            route_name,
            names: Mutex::new(names),
        }
    }

    /// The plan of a component that is used.
    fn plan_of(&self, comp: CompId) -> Option<&Plan<'p>> {
        self.plans[comp.index()].as_ref()
    }

    /// The only component that implements a service.
    fn only(&self, service: ServiceId) -> Option<&Plan<'p>> {
        match self.implementations[service].as_slice() {
            [one] => self.plan_of(*one),
            _ => None,
        }
    }

    /// A new global name.
    fn global(&self, name: String) -> String {
        (self.names.lock())
            .unwrap_or_else(|e| e.into_inner())
            .unique(name)
    }

    /// The number with which views ask for what others provide. `None` when no view provides it.
    fn number(&self, to: LinkTo) -> Option<usize> {
        self.provided.iter().position(|of| *of == to)
    }

    /// The text of all frames of a component.
    fn written(&self, plan: &Plan<'p>) -> &[Written] {
        self.written[plan.id.index()].get_or_init(|| {
            // Only the plans that belong to these views are written.
            let plan = self.plan_of(plan.id);
            plan.map_or(Vec::new(), |plan| {
                (0..plan.frames.len())
                    .map(|at| frame::Writer::new(self, plan, at).write())
                    .collect()
            })
        })
    }

    /// The number of the layer that the use of a component adds to its root view.
    fn layers_of(&self, comp: CompId) -> u32 {
        use mosaic_ir::View;
        let of = &self.cx.program.comps[comp];
        let mut block = mosaic_ir::BlockId::new(0);
        loop {
            match of.blocks[block].views.first() {
                Some(View::Comp(usage)) => {
                    let has_outer = !usage.outer.is_empty()
                        || !usage.outer_rules.is_empty()
                        || !usage.outer_handlers.is_empty()
                        || !usage.outer_gestures.is_empty();
                    return self.layers_of(usage.comp) + u32::from(has_outer);
                }
                Some(View::ProvideContext { body, .. } | View::ProvideService { body, .. }) => {
                    block = *body;
                }
                _ => return 1,
            }
        }
    }

    // Values that aren't there yet ---------------------------------------------------------------------------------------

    /// Whether a value whose bytes are all zero can't be dropped, so that a flag has to say whether it is there.
    fn needs_flag(&self, ty: TyId) -> bool {
        let layout = self.cx.layouts.get(ty);
        layout.counted
            && !layout.is_pointer()
            && !matches!(layout.repr, Repr::View | Repr::OptView | Repr::Opt(_))
    }

    /// Stores an owned value in a place that maybe has none yet: then all of it is zero, and so is `flag`.
    fn set_new(&self, needs: &mut Needs, ty: TyId, place: &str, flag: &str, value: &str) -> String {
        let cx = self.cx;
        let layout = cx.layouts.get(ty);
        if !layout.counted || matches!(layout.repr, Repr::OptPointer(_) | Repr::OptBox(_)) {
            return cx.set(needs, ty, place, value);
        }
        if self.needs_flag(ty) {
            let set = cx.set(needs, ty, place, value);
            return format!("if ({flag}) {set}; else {place} = {value}, {flag} = true");
        }
        if layout.is_pointer() {
            needs.add(Item::Some(cx.layouts.base(ty)));
            let name = cx.ty(needs, ty);
            return format!("{name}_set_some(&{place}, {value})");
        }
        cx.set(needs, ty, place, value)
    }

    /// Drops what is in such a place.
    fn drop_new(&self, needs: &mut Needs, ty: TyId, place: &str, flag: &str) -> Option<String> {
        let cx = self.cx;
        let layout = cx.layouts.get(ty);
        let drop = cx.drop(needs, ty, place)?;
        if self.needs_flag(ty) {
            return Some(format!("if ({flag}) {drop}"));
        }
        if layout.is_pointer() && !matches!(layout.repr, Repr::OptPointer(_) | Repr::OptBox(_)) {
            needs.add(Item::Some(cx.layouts.base(ty)));
            return Some(format!("{}_drop_some({place})", cx.ty(needs, ty)));
        }
        Some(drop)
    }

    /// A value whose bytes are all zero, for places that are filled later.
    fn zero(&self, needs: &mut Needs, ty: TyId) -> String {
        let layout = self.cx.layouts.get(ty);
        if layout.is_pointer() {
            "NULL".into()
        } else if layout.is_aggregate() || matches!(layout.repr, Repr::View | Repr::OptView) {
            format!("({}){{0}}", self.cx.ty(needs, ty))
        } else {
            "0".into()
        }
    }
}

impl Host for Views<'_, '_> {
    fn expr<'q>(&self, fun: &mut Fun<'_, 'q>, e: &'q Expr) -> Option<Val> {
        // Code that belongs to no component uses the services of the whole program.
        match &e.kind {
            ExprKind::ServiceCell(service, n) => {
                let pointer = self.whole(&mut fun.needs, *service)?;
                Some(self.service_cell(&mut fun.needs, *service, *n, e.ty, &pointer))
            }
            ExprKind::CallService(service, method, args) => {
                let pointer = self.whole(&mut fun.needs, *service)?;
                let (text, fx) = self.service_call(fun, *service, *method, args, None, &pointer)?;
                Some(fun.called(text, e.ty, fx))
            }
            ExprKind::MakeView(usage) => self.make_view(fun, usage),
            ExprKind::MakeService(comp, props) => self.make_service(None, fun, *comp, props),
            ExprKind::Field(of, field) => self.service_field(fun, of, *field, e),
            ExprKind::Render(render) => self.render(fun, render, e),
            _ => None,
        }
    }

    fn for_function(&self, func: FuncId) -> Option<Box<dyn Host + '_>> {
        if self.cx.services.is_themed(func) {
            return Some(Box::new(themed::Themed(self)));
        }
        if self.cx.services.is_placed(func) {
            return Some(Box::new(themed::Placed(self)));
        }
        let (comp, block) = self.cx.program.funcs[func].owner?;
        let plan = self.plan_of(comp)?;
        let frame = plan.frame_with(block);
        Some(Box::new(Site::new(self, plan, frame)))
    }

    fn instance_of(&self, needs: &mut Needs, func: FuncId) -> Option<Instance> {
        if self.cx.services.is_themed(func) {
            return Some(Instance {
                ty: "const mos_around".into(),
                name: "around".into(),
                frame: String::new(),
                is_block: false,
            });
        }
        if self.cx.services.is_placed(func) {
            return Some(Instance {
                ty: "mos_inst".into(),
                name: "user".into(),
                frame: "frame".into(),
                is_block: false,
            });
        }
        let (comp, block) = self.cx.program.funcs[func].owner?;
        let plan = self.plan_of(comp)?;
        needs.add(Item::InstName(comp));
        let frame = plan.frame_with(block);
        let of = &plan.frames[frame];
        Some(Instance {
            ty: of.name.clone(),
            name: of.var().to_owned(),
            frame: of.header().to_owned(),
            is_block: frame != 0,
        })
    }

    fn task_owner(&self, _: &mut Fun<'_, '_>, call: &Expr) -> Option<String> {
        if let ExprKind::CallService(service, ..) = &call.kind {
            let mut needs = Needs::default();
            let pointer = self.whole(&mut needs, *service)?;
            return Some(format!("&{pointer}->inst"));
        }
        None
    }

    fn start_service<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        service: ServiceId,
        method: u32,
        args: &'q [Expr],
        out: Option<&str>,
    ) -> Option<(String, Fx)> {
        let pointer = self.whole(&mut fun.needs, service)?;
        self.service_call(
            fun,
            service,
            method,
            args,
            Some(out.unwrap_or("")),
            &pointer,
        )
    }

    fn intrinsic<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        name: &str,
        args: &'q [Expr],
        e: &'q Expr,
    ) -> Option<Val> {
        Views::intrinsic(self, None, fun, name, args, e)
    }

    fn is_whole(&self) -> bool {
        true
    }

    fn define(&self, out: &mut Pieces, item: Item) {
        let cx = self.cx;
        match item {
            Item::InstName(comp) => self.define_names(out, comp),
            Item::Inst(comp) => {
                if let Some(plan) = self.plan_of(comp) {
                    out.problems.extend(plan.problems.iter().cloned());
                }
                self.define_structs(out, comp);
            }
            Item::Frame(comp, frame) => {
                let Some(plan) = self.plan_of(comp) else {
                    return;
                };
                let Some(written) = self.written(plan).get(frame as usize) else {
                    return;
                };
                out.need_all(cx, &written.needs);
                out.problems.extend(written.problems.iter().cloned());
                out.push_function(&written.text);
            }
            Item::Computed(comp, cell) => self.define_computed(out, comp, cell),
            Item::Setter(comp, cell) => self.define_setter(out, comp, cell),
            Item::Shown(comp, frame) => self.define_shown_name(out, comp, frame),
            Item::Lazy(comp, frame) => self.define_lazy(out, comp, frame),
            Item::Made(comp) => self.define_made(out, comp),
            Item::Level(comp) => self.define_level(out, comp),
            Item::StandIn(comp) => {
                out.need(cx, Item::Tokens);
                if let Some(plan) = self.plan_of(comp) {
                    let text = self.define_stand_in(plan);
                    out.push(&text);
                }
            }
            Item::Service(service) => self.define_use(out, service),
            Item::Calls(service) => self.define_calls(out, service),
            Item::Table(comp) => self.define_table(out, comp),
            Item::Context(context) => self.define_context(out, context),
            Item::Style(style) => {
                let name = &self.style_names[style];
                let giver = self.style_givers[style];
                let text = self
                    .sheet
                    .define_style(name, &self.styles.list()[style], giver);
                out.need(cx, Item::Tokens);
                out.push(&text);
            }
            Item::Token(token) => self.define_token(out, token),
            Item::App => self.define_app(out),
            Item::Routes => self.define_routes(out),
            Item::Tokens => out.push(&self.sheet.token_enum()),
            _ => {}
        }
    }

    fn declare(&self, out: &mut Pieces, item: Item) {
        let mut needs = Needs::default();
        let text = match item {
            Item::Frame(comp, 0) => (self.plan_of(comp))
                .map(|plan| format!("static {};\n", self.new_head(&mut needs, plan))),
            Item::Computed(comp, cell) => self
                .plan_of(comp)
                .map(|plan| format!("static {};\n", self.computed_head(&mut needs, plan, cell))),
            Item::Setter(comp, cell) => self
                .plan_of(comp)
                .map(|plan| format!("static {};\n", self.setter_head(&mut needs, plan, cell))),
            Item::Service(service) => {
                Some(format!("static {};\n", self.use_head(&mut needs, service)))
            }
            Item::Made(comp) => (self.plan_of(comp))
                .map(|plan| format!("static {};\n", self.made_head(&mut needs, plan))),
            _ => None,
        };
        out.need_all(self.cx, &needs);
        if let Some(text) = text {
            out.push(&text);
        }
    }
}

/// The type and name of a parameter or field: `T name`, or `T *name`.
fn declared(c_type: &str, name: &str) -> String {
    if c_type.ends_with(['*', ' ']) {
        format!("{c_type}{name}")
    } else {
        format!("{c_type} {name}")
    }
}

/// The name of the field that says whether a cell has a value.
fn flag_of(plan: &Plan, cell: CellId) -> String {
    format!("has_{}", plan.cells[cell].field)
}
