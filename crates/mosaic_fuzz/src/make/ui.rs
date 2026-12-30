//! Programs with an interface: components, services, contexts, tasks, and a script of what somebody
//! does with them.

use super::{Case, Gen, Local, Watch, prediction};
use crate::ast::*;
use crate::eval::Eval;
use crate::program::{LOAD, LOADING, READY};
use crate::ui::*;
use crate::value::Value;

/// Keys that no control uses.
const KEYS: &[&str] = &["f2", "f3", "f4", "f8"];
/// What is typed.
const TEXTS: &[&str] = &["", "a", "hi", "x1", "one two", "é", "12", "\"", "ä🙂"];

impl Gen {
    pub(super) fn views(&mut self, count: usize, depth: u32) -> Vec<View> {
        let mut all = Vec::new();
        for _ in 0..count {
            all.push(self.view(depth));
        }
        if self.chance(35)
            && let Some(slot) = self.around.as_ref().and_then(|a| a.slots.first().copied())
        {
            all.push(View::Slot(slot));
        }
        all
    }

    fn view_block(&mut self, depth: u32) -> Vec<View> {
        self.scoped(|g| {
            let count = g.rng.below(2) + 1;
            g.views(count, depth)
        })
    }

    /// Something for people to read.
    fn label(&mut self) -> Expr {
        if self.chance(45) {
            const WORDS: &[&str] = &[
                "Add", "Save", "Next", "Open", "Remove", "Up", "Down", "More", "Go",
            ];
            return Expr::text(self.rng.pick::<&str>(WORDS));
        }
        let word = *self.rng.pick(&["at", "is", "now", "with", "of"]);
        let ty =
            self.matching_type(|g, t| g.is_describable(t) && !matches!(t, Type::Str | Type::Char));
        let value = self.alone_of(&ty, 1);
        Expr::new(
            Kind::Interpolation(vec![Piece::Text(format!("{word} ")), Piece::Value(value)]),
            Type::Str,
        )
    }

    fn view(&mut self, depth: u32) -> View {
        let has = self.has;
        let n = |b: bool, w: u32| u32::from(b) * w;
        let is_open = depth > 0;
        let components = self.components.clone();
        let way = self.rng.weighted([
            14,
            14,
            n(has.bindings, 5),
            n(has.bindings, 5),
            n(is_open, 4),
            n(!components.is_empty(), 14),
            n(is_open, 7),
            n(is_open, 9),
            3,
            n(
                is_open && (!self.contexts.is_empty() || !self.implementations.is_empty()),
                6,
            ),
            n(self.around.as_ref().is_some_and(|a| !a.loads.is_empty()), 8),
            2,
        ]);
        match way {
            1 => {
                let label = self.label();
                let mut args = Vec::new();
                if self.chance(12) {
                    args.push((Some("disabled"), NodeArg::Value(self.expr(&Type::Bool, 1))));
                }
                let body = self.reaction(3, true);
                let handler = Handler {
                    event: EventName::Library("click"),
                    params: Vec::new(),
                    key: None,
                    body,
                };
                let children = Some(vec![View::Text(label)]);
                View::Node(Node {
                    name: "Button",
                    args,
                    handlers: vec![handler],
                    children,
                })
            }
            2 => self.toggle(),
            3 => self.text_field(),
            4 => {
                let mut name = *self.rng.pick(&["Column", "Row", "Column", "Box", "Card"]);
                let args = self.look_args(matches!(name, "Column" | "Row"));
                let mut children = self.view_block(depth - 1);
                if name == "Row" && !is_narrow(&children) {
                    // What sticks out of a row can't be clicked.
                    name = "Flow";
                }
                if name == "Box" {
                    // Its children lie on top of each other, so that some can't be clicked.
                    children = vec![View::Node(Node {
                        name: "Column",
                        args: Vec::new(),
                        handlers: Vec::new(),
                        children: Some(children),
                    })];
                }
                View::Node(Node {
                    name,
                    args,
                    handlers: Vec::new(),
                    children: Some(children),
                })
            }
            5 => {
                let part = *self.rng.pick(&components);
                self.use_of(part, depth)
            }
            6 => self.branches(depth),
            7 => self.items_view(depth),
            8 => {
                let ty = self.near_type(1);
                let ty = if Self::is_state_type(&ty) { ty } else { INT };
                let value = self.alone_of(&ty, 2);
                let id = self.name();
                self.bind(id, ty, false);
                View::Let(Pat::Name(id), value)
            }
            9 => self.provide(depth),
            10 => self.load_view(),
            11 => {
                let text = self.label();
                // From 1 to 3 would leave out a level, which is a warning.
                let level = Expr::int(self.rng.range(1, 2));
                let args = vec![
                    (None, NodeArg::Value(text)),
                    (Some("level"), NodeArg::Value(level)),
                ];
                View::Node(Node {
                    name: "Heading",
                    args,
                    handlers: Vec::new(),
                    children: None,
                })
            }
            _ => View::Text(self.interpolation(2)),
        }
    }

    /// Arguments that have no influence on what is printed.
    pub(super) fn look_args(&mut self, has_gap: bool) -> Vec<(Option<&'static str>, NodeArg)> {
        const LOOKS: &[(&str, &str)] = &[
            ("background", "color.surface"),
            ("gap", "space.md"),
            ("pad", "space.sm"),
            ("radius", "radius.md"),
            ("animate", "motion.quick"),
            ("enter", "Transition(opacity: 0%, motion: motion.quick)"),
            ("exit", "Transition(opacity: 0%, motion: motion.quick)"),
            ("border", "color.line"),
            ("shadow", "shadow.sm"),
            ("opacity", "90%"),
            ("max_width", "400px"),
        ];
        if !self.has.looks {
            return Vec::new();
        }
        let mut all: Vec<_> = LOOKS
            .iter()
            .filter(|(name, _)| has_gap || *name != "gap")
            .copied()
            .collect();
        self.rng.shuffle(&mut all);
        let count = self.rng.below(3);
        all.truncate(count);
        all.into_iter()
            .map(|(name, text)| (Some(name), NodeArg::Raw(text.into())))
            .collect()
    }

    /// A state that can be bound, of a type.
    fn bindable(&mut self, ty: &Type) -> Option<Place> {
        let all: Vec<Local> = self
            .locals()
            .filter(|l| l.is_member && l.is_var)
            .cloned()
            .collect();
        let mut found = Vec::new();
        for local in all {
            let root = Root::State(local.id);
            if local.ty == *ty {
                found.push(Place {
                    root,
                    path: Vec::new(),
                    ty: ty.clone(),
                });
            } else if let Type::Named(def, args) = &local.ty
                && let Shape::Struct(fields) = &self.p.types[*def].shape
            {
                let given: Vec<_> = self.p.types[*def]
                    .params
                    .iter()
                    .copied()
                    .zip(args.iter().cloned())
                    .collect();
                for (i, field) in fields.iter().enumerate() {
                    if self.p.filled(&field.ty, &given) == *ty {
                        found.push(Place {
                            root,
                            path: vec![Step::Field(*def, i)],
                            ty: ty.clone(),
                        });
                    }
                }
            }
        }
        if found.is_empty() {
            None
        } else {
            Some(self.rng.pick(&found).clone())
        }
    }

    fn toggle(&mut self) -> View {
        let name = *self.rng.pick(&["Checkbox", "Switch"]);
        let label = self.label();
        self.control(name, label, "value", Type::Bool)
    }

    fn text_field(&mut self) -> View {
        let label = self.label();
        self.control("TextField", label, "value", Type::Str)
    }

    fn control(&mut self, name: &'static str, label: Expr, prop: &'static str, ty: Type) -> View {
        let mut args = vec![(Some("label"), NodeArg::Value(label))];
        let place = if self.chance(75) {
            self.bindable(&ty)
        } else {
            None
        };
        let mut handlers = Vec::new();
        if let Some(place) = place.filter(|_| self.has.bindings) {
            args.push((Some(prop), NodeArg::Bind(place)));
            if self.chance(30) {
                handlers.push(self.change_handler(ty.clone()));
            }
        } else {
            let value = self.expr(&ty, 1);
            args.push((Some(prop), NodeArg::Value(value)));
            handlers.push(self.change_handler(ty.clone()));
        }
        if name == "TextField" && self.chance(30) {
            args.push((Some("placeholder"), NodeArg::Value(Expr::text("type here"))));
        }
        View::Node(Node {
            name,
            args,
            handlers,
            children: None,
        })
    }

    fn change_handler(&mut self, ty: Type) -> Handler {
        self.scoped(|g| {
            let id = g.name();
            g.bind(id, ty.clone(), false);
            let mut body = Vec::new();
            if let Some(place) = g.bindable(&ty).filter(|_| g.chance(60)) {
                body.push(Stmt::Assign(place, None, Expr::var(id, ty)));
            }
            body.extend(g.reaction(1, false));
            Handler {
                event: EventName::Library("change"),
                params: vec![Some(id)],
                key: None,
                body,
            }
        })
    }

    /// Handlers for keys: any number with a condition. Each is asked if those before it leave the key.
    pub(super) fn key_handlers(&mut self) -> Vec<Handler> {
        let count = self.rng.below(4) + 1;
        let handler = |g: &mut Self| {
            let id = g.name();
            let named = g.chance(85).then(|| *g.rng.pick(KEYS));
            // A condition can be asked for a key that another handler uses in the end.
            let effects = std::mem::replace(&mut g.effects, false);
            let conds = match named.is_none() || g.chance(60) {
                true => g.conds(2),
                false => Vec::new(),
            };
            g.effects = effects;
            Handler {
                event: EventName::Library("key"),
                params: vec![named.map(|_| id)],
                key: Some(OfKey { named, conds }),
                body: g.reaction(2, true),
            }
        };
        (0..count).map(|_| self.scoped(handler)).collect()
    }

    fn use_of(&mut self, part: usize, depth: u32) -> View {
        let of = self.p.parts[part].clone();
        let mut props = Vec::new();
        let mut handlers = Vec::new();
        let mut bound = None;
        for (i, field) in of.props.iter().enumerate() {
            if field.ty == Type::View {
                continue;
            }
            let event = crate::machine::bound_event(&self.p, part, i);
            let place = if event.is_some() && self.chance(70) {
                self.bindable(&field.ty)
            } else {
                None
            };
            if let Some(place) = place {
                bound = event;
                props.push(Prop {
                    prop: i,
                    named: true,
                    value: PropValue::Bind(place),
                });
            } else if field.default.is_none() || self.chance(50) {
                let value = self.expr(&field.ty, 2);
                props.push(Prop {
                    prop: i,
                    // Only the first one that is declared may be without its name.
                    named: i > 0 || self.chance(75),
                    value: PropValue::Value(value),
                });
            }
        }
        for (i, event) in of.events.iter().enumerate() {
            if bound == Some(i) && self.chance(60) || event.is_optional && self.chance(40) {
                continue;
            }
            handlers.push(self.scoped(|g| {
                let params: Vec<Option<Id>> = (event.params.iter())
                    .map(|(_, ty)| {
                        let id = g.name();
                        g.bind(id, ty.clone(), false);
                        Some(id)
                    })
                    .collect();
                let count = if g.chance(80) {
                    params.len()
                } else {
                    g.rng.below(params.len() + 1)
                };
                g.scopes.last_mut().expect("a block").truncate(count);
                let mut body = Block::new();
                if !g.provided.is_empty() && g.chance(60) {
                    let place = g.rng.pick(&g.provided).clone();
                    let value = g.expr(&place.ty, 1);
                    body.push(Stmt::Assign(place, None, value));
                }
                body.extend(g.reaction(2, true));
                Handler {
                    event: EventName::Own(i),
                    params: params[..count].to_vec(),
                    key: None,
                    body,
                }
            }));
        }
        let has_slot = of.props.iter().any(|p| p.ty == Type::View);
        let children =
            (has_slot && self.chance(80)).then(|| self.view_block(depth.saturating_sub(1)));
        View::Use(Use {
            part,
            props,
            handlers,
            extra: Vec::new(),
            children,
        })
    }

    pub(super) fn branches(&mut self, depth: u32) -> View {
        let inner = depth.saturating_sub(1);
        if self.has.matches && self.chance(40) {
            let ty = self.near_type(2);
            let value = self.alone_of(&ty, 1);
            let mut views = Vec::new();
            let arms = self.arms(&value, &ty, 1, &mut |g, _| {
                views.push(g.view_block(inner));
                Block::new()
            });
            let arms = arms
                .into_iter()
                .zip(views)
                .map(|(arm, views)| (arm.pat, arm.guard, views))
                .collect();
            return View::Match(value, arms);
        }
        self.scoped(|g| {
            let conds = g.conds(1);
            let then = g.view_block(inner);
            let names = g.scopes.pop().expect("a block");
            let other = g.chance(50).then(|| g.view_block(inner));
            g.scopes.push(names);
            View::If(conds, then, other)
        })
    }

    /// `key value { … }`, which is what a `for` over a list of one with this key is.
    fn key_view(&mut self, depth: u32) -> View {
        let ty = self.matching_type(|g, t| g.is_equatable(t));
        let key = self.alone_of(&ty, 1);
        let one = Expr::new(
            Kind::List(vec![Expr::lit(Value::Bool(true), Type::Bool)]),
            Type::Bool.list(),
        );
        View::For(Pat::Any, one, Some(key), self.view_block(depth - 1))
    }

    fn items_view(&mut self, depth: u32) -> View {
        if self.chance(25) {
            return self.key_view(depth);
        }
        let item = self.item_type();
        let list = self.alone_of(&item.clone().list(), 1);
        self.scoped(|g| {
            let id = g.name();
            g.bind(id, item.clone(), false);
            // A key can be compared and has nothing that changes when the list does.
            let read = Expr::var(id, item.clone());
            let key = if g.is_equatable(&item) && g.chance(70) {
                read
            } else {
                let ty = g.matching_type(|g, t| g.is_equatable(t));
                let key = g.alone_of(&ty, 1);
                if crate::walk::uses(&key).contains(&id) || !g.is_equatable(&item) {
                    key
                } else {
                    read
                }
            };
            let views = g.view_block(depth - 1);
            View::For(Pat::Name(id), list, Some(key), views)
        })
    }

    fn provide(&mut self, depth: u32) -> View {
        let count = self.contexts.len() + self.implementations.len();
        let which = self.rng.below(count);
        let inner = depth.saturating_sub(1);
        if which < self.contexts.len() {
            let context = self.contexts[which];
            let PartKind::Context(ty, _) = self.p.parts[context].kind.clone() else {
                unreachable!("a context")
            };
            let is_state = |l: &&Local| l.is_member && l.is_var && l.ty == ty;
            let states: Vec<Local> = self.locals().filter(is_state).cloned().collect();
            if !states.is_empty() && self.chance(60) {
                let state = self.rng.pick(&states).clone();
                let value = self.read(&state);
                self.provided.push(Place {
                    root: Root::State(state.id),
                    path: Vec::new(),
                    ty,
                });
                let views = self.view_block(inner);
                self.provided.pop();
                return View::Provide(context, Provided::Value(value), views);
            }
            let value = self.expr(&ty, 2);
            return View::Provide(context, Provided::Value(value), self.view_block(inner));
        }
        let (of, part) = self.implementations[which - self.contexts.len()];
        let props = (self.p.parts[part].props.clone().iter().enumerate())
            .filter(|(_, p)| p.default.is_none())
            .map(|(prop, field)| {
                let value = self.expr(&field.ty, 1);
                Prop {
                    prop,
                    named: true,
                    value: PropValue::Value(value),
                }
            })
            .collect();
        View::Provide(of, Provided::Service(part, props), self.view_block(inner))
    }

    /// Shows how far an `async computed` is.
    fn load_view(&mut self) -> View {
        let loads = self.around.as_ref().expect("a part").loads.clone();
        let (id, ty) = self.rng.pick(&loads).clone();
        let load = Expr::new(Kind::Member(id), ty.clone());
        let Type::Named(_, args) = &ty else {
            unreachable!("a load")
        };
        let mut arms = Vec::new();
        arms.push((
            Pat::Case(LOAD, LOADING, None),
            None,
            vec![View::Text(Expr::text("loading"))],
        ));
        let mut arm = |g: &mut Self, case: usize, ty: &Type| {
            g.scoped(|g| {
                let id = g.name();
                g.bind(id, ty.clone(), false);
                let value = g.shown(Expr::var(id, ty.clone()));
                let mut views = vec![View::Text(value)];
                if g.chance(30) {
                    views.extend(g.view_block(0));
                }
                arms.push((
                    Pat::Case(LOAD, case, Some(vec![Pat::Name(id)])),
                    None,
                    views,
                ));
            });
        };
        if !matches!(args[1], Type::Text(_)) {
            arm(self, crate::program::FAILED, &args[1]);
        }
        arm(self, READY, &args[0]);
        View::Match(load, arms)
    }

    // The program.

    /// Writes a program with an interface. Nothing if it runs for too long.
    pub(crate) fn interface_program(&mut self) -> Option<Case> {
        let size = self.set.size as usize;
        self.add_trace();
        let count = self.rng.below(size + 1);
        self.add_types(count);
        if self.has.members && self.chance(50) {
            self.add_family();
        }
        for _ in 0..self.rng.below(2) {
            self.add_const();
        }
        for _ in 0..self.rng.below(size + 1) {
            self.add_function();
        }
        if self.has.contexts {
            for _ in 0..self.rng.below(2) + 1 {
                self.add_context();
            }
        }
        if self.has.services {
            for _ in 0..self.rng.below(2) + 1 {
                self.add_service();
            }
        }
        for _ in 0..self.rng.below(size + 2) {
            let name = self.upper_name();
            let part = self.add_component(name, false);
            self.components.push(part);
        }
        let name = self.p.add_name("App");
        let app = self.add_component(name, true);
        if self.has.services && self.chance(40) {
            self.add_going(app);
        }
        let items = &mut self.p.items;
        self.rng.shuffle(items);
        let mut script = self.script(app);
        let mut expected = prediction(&self.p, app, &script);
        expected.as_ref()?;
        if self.has.scenes && self.chance(40) {
            let count = self.rng.below(size + 1) + 1;
            self.show_scenes(app, count, &mut script);
            expected = None;
        }
        Some(Case {
            program: std::mem::take(&mut self.p),
            app,
            main: None,
            script,
            expected,
            watch: Watch::Nothing,
        })
    }

    /// Puts parts without a prediction into the program, and what is done with them into its
    /// script.
    fn show_scenes(&mut self, app: usize, count: usize, script: &mut Vec<Action>) {
        let (items, calls, steps, given) = self.add_scenes(count);
        self.p
            .items
            .extend(items.into_iter().map(|text| Item::Raw(text.into())));
        let views = innermost(&mut self.p.parts[app].root);
        for call in calls {
            let at = self.rng.below(views.len() + 1);
            views.insert(at, View::Raw(call.into()));
        }
        // The steps for a part stay in order, but come between the others.
        let mut at = 0;
        for step in steps {
            at += self.rng.below(script.len() - at + 1).min(3);
            script.insert(at, step);
            at += 1;
        }
        script.splice(0..0, given);
    }

    /// Finds things to do in what the program shows.
    fn script(&mut self, app: usize) -> Vec<Action> {
        let program = self.p.clone();
        let mut script = vec![Action::Text];
        if self.chance(50) {
            script.push(Action::Spoken);
        }
        let mut eval = Eval::new(&program, 300_000);
        let mut is_known = eval.start_app(app).is_ok();
        for _ in 0..3 + 3 * self.set.size {
            if !is_known {
                break;
            }
            let Some(action) = self.action(&eval) else {
                continue;
            };
            is_known = eval.act(&action).is_ok();
            script.push(action);
            if self.chance(75) {
                script.push(if self.chance(75) {
                    Action::Text
                } else {
                    Action::Spoken
                });
            }
        }
        script
    }

    fn action(&mut self, eval: &Eval<'_>) -> Option<Action> {
        let items = eval.items_shown();
        let has_timers = self.has.tasks;
        let click = |g: &mut Self, role: &'static str| {
            let all: Vec<_> = items.iter().filter(|i| i.role == role).collect();
            if all.is_empty() {
                return None;
            }
            let at = g.rng.below(all.len());
            let same = all.iter().filter(|i| i.label == all[at].label).count();
            let is_plain =
                same == 1 && !all[at].label.is_empty() && all[at].label.trim() == all[at].label;
            Some(if is_plain && g.chance(80) {
                Action::Click(role, all[at].label.clone())
            } else {
                Action::ClickAt(role, at)
            })
        };
        match self.rng.weighted([
            12,
            3,
            3,
            5,
            if has_timers { 8 } else { 0 },
            1,
            if self.has.keys { 7 } else { 0 },
        ]) {
            0 => click(self, "button"),
            1 => click(self, "checkbox"),
            2 => click(self, "switch"),
            3 => {
                let all: Vec<_> = items.iter().filter(|i| i.role == "text_field").collect();
                let one = if all.is_empty() {
                    return None;
                } else {
                    all[self.rng.below(all.len())]
                };
                let is_only = all.iter().filter(|i| i.label == one.label).count() == 1;
                if !is_only || one.label.trim() != one.label || one.label.is_empty() {
                    return None;
                }
                Some(if self.chance(75) {
                    Action::Type(one.label.clone(), (*self.rng.pick(TEXTS)).to_string())
                } else {
                    Action::Value(one.label.clone())
                })
            }
            4 => {
                Some(Action::Advance(*self.rng.pick(&[
                    0.0, 1.0, 5.0, 10.0, 15.0, 20.0, 50.0, 100.0, 1000.0,
                ])))
            }
            6 => Some(Action::Press(self.rng.pick(KEYS))),
            _ => {
                let width = f64::from(self.rng.below(12) as u32 * 100 + 200);
                Some(Action::Resize(width, 700.0))
            }
        }
    }
}

/// The views of the column that everything else is in.
pub(super) fn innermost(views: &mut Vec<View>) -> &mut Vec<View> {
    let goes_on = |view: &View| matches!(view, View::Node(Node { name: "Scroll" | "Column", children: Some(inside), .. }) if !inside.is_empty());
    if !views.first().is_some_and(goes_on) {
        return views;
    }
    match &mut views[0] {
        View::Node(Node {
            children: Some(inside),
            ..
        }) => innermost(inside),
        _ => unreachable!("it was looked at above"),
    }
}

/// Whether so little is in a row that all of it has room in half of a window.
fn is_narrow(views: &[View]) -> bool {
    let is_small = |view: &View| match view {
        View::Text(_) | View::Let(..) => true,
        View::Node(node) => node.children.as_ref().is_none_or(|children| {
            children.is_empty() || node.name == "Button" && is_narrow(children)
        }),
        _ => false,
    };
    views.len() <= 3 && views.iter().all(is_small)
}
