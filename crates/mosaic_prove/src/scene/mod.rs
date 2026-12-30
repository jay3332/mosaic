//! The view of a component as a tree of nodes with conditions.
//!
//! Every `if`, `match` and rule is there with all its ways, each under its condition, so there is one tree and one set of constraints for all
//! inputs. A `for` over a list whose length isn't known becomes *some items*, one item, *some items* (see [`Machine::repeat`]).

mod lists;
mod names;
mod style;
mod text;

use std::rc::Rc;

use mosaic_abi::{EventId, Interaction, NodeKind, PropId, ValueKind};
use mosaic_base::Span;
use mosaic_ir::{
    Attr, BlockId, Code, CompId, CompKind, CompUse, FuncId, Handler, HandlerEvent, Node, Rule,
    StyleCond, View,
};
use mosaic_solver::{Formula, Term};

use crate::boxes::{Content, NodeId, Style};
use crate::exec::{Issue, IssueKind, Machine, Origin};
use crate::math::{is_false, is_true};
use crate::scope::{Instance, Scope, Surroundings};
use crate::text::Text;
use crate::value::{Fragment, List, Value};
pub use names::Names;
pub use style::Settings;
use style::is_said_by_another;
pub use text::Inherited;
pub(crate) use text::MORE_LINES;

/// Components inside of components before the rest is only a box of any size.
const DEEPEST: usize = 12;

/// What is known about nodes besides their boxes. Indexed by [`NodeId`].
#[derive(Default)]
pub struct Scene {
    /// The nodes.
    pub nodes: Vec<Seen>,
    /// How many items stand for themselves in a list whose length isn't known.
    pub singled_out: usize,
    /// Where the program has a value that the model doesn't, in code that decides what is on the screen.
    pub outside: Vec<Issue>,
    /// Sizes of components that code asked for while their nodes weren't there.
    pub(crate) sizes: Vec<(Rc<Instance>, bool, Term)>,
    /// Names of places in the program.
    pub names: Rc<Names>,
    /// Every instance, those around others first. Gestures are instances too.
    pub instances: Vec<Shown>,
    /// Parts of the view that aren't looked into, although they may listen to events or have something to do by themselves.
    pub hidden: Vec<Issue>,
    /// Conditions under which code of the view would stop the program. They aren't met if there is something on the screen.
    pub stops: Vec<Formula>,
    /// What is passed to the component stays where it is put and is as high as it wants: nothing of it scrolls or fills the height.
    pub(crate) passed_is_plain: bool,
    /// Names of what was passed, if that is so.
    pub(crate) passed: Vec<Rc<str>>,
    /// The view is made to see whether it stops, so that it does isn't ruled out.
    pub(crate) may_stop: bool,
    /// The same, once they are known.
    pub(crate) sized: Vec<(Rc<Instance>, bool, Term)>,
    /// The size of an instance may depend on itself. If there is an input for which no size fits, anything would be proved about it.
    pub(crate) has_circle: bool,
    /// Sizes of instances, and what they are made from.
    size_links: Vec<(mosaic_solver::Var, Term)>,
    is_complete: bool,
    /// Instances around the one that is being made.
    inside: Vec<CompId>,
}

/// The call of a component, the scope around it and the locals there.
pub type Made = (Rc<CompUse>, Option<Scope>, Rc<[Option<Value>]>);

/// An instance of a component in the view.
#[derive(Clone, Debug)]
pub struct Shown {
    /// The instance.
    pub scope: Scope,
    /// When it is there.
    pub there: Formula,
    /// How it was made. `None` for the component that is looked at.
    pub made: Option<Made>,
    /// How many nodes there were before it.
    pub nodes_before: usize,
}

/// What specs can ask about a node besides its box.
#[derive(Debug)]
pub struct Seen {
    /// Where it is written.
    pub span: Span,
    /// The instance it belongs to. `None` for something that whoever uses the component passes in.
    pub scope: Option<Scope>,
    /// Values of its properties.
    pub settings: Settings,
    /// What the nodes inside inherit, and what its own text looks like.
    pub inherited: Rc<Inherited>,
    /// It or something around it is disabled.
    pub disabled: Formula,
    /// It or something around it is `inert`.
    pub inert: Formula,
    /// The events that it listens to, with what runs.
    pub handlers: Vec<(EventId, FuncId, Option<Scope>)>,
    /// Its gestures.
    pub gestures: Vec<Scope>,
    /// What a person does with it, where that decides something.
    pub interactions: Vec<(Interaction, Formula)>,
    /// Its name in paths: `Card#1/Row#2[3]`.
    pub path: Rc<str>,
    /// Whether anything is known about it but its box.
    pub foreign: Foreign,
    /// What a `Text` shows.
    pub text: Option<Text>,
}

impl Seen {
    /// When nobody can use it: it is disabled or `inert`, or something around it is.
    pub fn is_off(&self) -> Formula {
        &self.disabled | &self.inert
    }
}

/// Views of which only the box is known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Foreign {
    /// An ordinary view.
    No,
    /// Given by whoever uses the component, who is responsible for it. Or made by the platform.
    Passed,
    /// A part of the component that isn't looked into.
    NotFollowed,
}

/// Where views go.
#[derive(Clone)]
pub(crate) struct At {
    parent: Option<NodeId>,
    /// When they are there, if the parent is.
    when: Formula,
    /// When they are on the screen.
    there: Formula,
    inherited: Rc<Inherited>,
    around: Rc<Surroundings>,
    disabled: Formula,
    inert: Formula,
    /// What paths of the instance start with.
    prefix: Rc<str>,
    /// The items of the loops around: `[3]`.
    loops: Rc<str>,
    /// The instances whose root view this is.
    root_of: Rc<[Rc<Instance>]>,
}

/// What a call of a component adds to its root view.
#[derive(Clone)]
struct Layer<'a> {
    attrs: &'a [Attr],
    rules: &'a [Rule],
    handlers: &'a [Handler],
    gestures: &'a [CompUse],
    scope: Option<Scope>,
    locals: &'a [Option<Value>],
}

impl At {
    /// When they are on the screen.
    pub(crate) fn there(&self) -> &Formula {
        &self.there
    }

    /// What is provided there.
    pub(crate) fn surroundings(&self) -> Rc<Surroundings> {
        self.around.clone()
    }

    /// The same place under one more condition.
    fn only(&self, when: &Formula) -> Self {
        Self {
            when: self.when.clone() & when,
            there: self.there.clone() & when,
            ..self.clone()
        }
    }
}

impl Machine<'_> {
    /// Makes the tree of a component whose properties, state and surroundings can be anything. Gives its scope.
    pub fn show(&mut self, comp: CompId) -> Scope {
        let instance = Rc::new(Instance::new(comp, "", Rc::default()));
        let scope = Scope::root(instance, BlockId(0));
        self.shown = Some(comp);
        let inherited = Rc::new(self.window_look());
        let at = At {
            parent: None,
            when: Formula::TRUE,
            there: Formula::TRUE,
            inherited,
            around: Rc::default(),
            disabled: Formula::FALSE,
            inert: Formula::FALSE,
            prefix: "".into(),
            loops: "".into(),
            root_of: [scope.instance().clone()].into(),
        };
        self.scene.instances.push(Shown {
            scope: scope.clone(),
            there: Formula::TRUE,
            made: None,
            nodes_before: self.scene.nodes.len(),
        });
        self.scene.inside.push(comp);
        self.implementation(comp, &scope, &at, &[]);
        self.scene.inside.pop();
        self.settle_sizes();
        scope
    }

    /// What is on the screen when a component is.
    fn implementation(&mut self, comp: CompId, scope: &Scope, at: &At, outer: &[Layer<'_>]) {
        match self.program.comps[comp].kind {
            CompKind::View => self.show_block(scope, at, outer),
            ref kind => {
                let what = "a component that doesn't consist of views";
                let listens = |l: &Layer<'_>| !l.handlers.is_empty() || !l.gestures.is_empty();
                let is_plain = matches!(kind, CompKind::Draw(_)) && !outer.iter().any(listens);
                self.not_looked_into(at, what, is_plain);
            }
        }
    }

    /// Evaluates code of a view. If the program had stopped, there would be nothing on the screen.
    fn seen_code(&mut self, code: &Code, scope: Option<&Scope>, at: &At) -> Value {
        self.seen_with(code, scope, &[], at)
    }

    fn seen_with(
        &mut self,
        code: &Code,
        scope: Option<&Scope>,
        locals: &[Option<Value>],
        at: &At,
    ) -> Value {
        self.on_screen(at, |m| m.code_with(code, scope, locals))
    }

    /// Runs code whose value decides what is on the screen.
    fn on_screen<T>(&mut self, at: &At, f: impl FnOnce(&mut Self) -> T) -> T {
        self.reset_steps();
        let theme = at.around.theme.clone();
        let (value, issues) = self.isolated(|m| m.under(&at.there, |m| m.with_theme(theme, f)));
        let (stops, outside): (Vec<_>, Vec<_>) = issues
            .into_iter()
            .partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
        for issue in outside {
            // It may decide what is there.
            self.scene.hidden.push(issue.clone());
            self.scene.outside.push(issue);
        }
        for issue in stops {
            if !self.scene.may_stop {
                let fact = self.doesnt_stop(&issue.when, &[]);
                self.g.cx.fact(fact);
            }
            self.scene.stops.push(issue.when);
        }
        value
    }

    /// That code on the screen, or a condition that is met, doesn't stop. Where something before it wasn't followed, its values can be others
    /// than those of the program, so a stop there says nothing. As a fact it could contradict the others, and then everything would be proved.
    pub(crate) fn doesnt_stop(&self, stops: &Formula, outside: &[Issue]) -> Formula {
        let mut outside = self.scene.outside.iter().chain(outside);
        // Saying where it does say something would be more, but takes the solver long.
        if outside.any(|issue| !is_false(&issue.when)) {
            Formula::TRUE
        } else {
            !stops
        }
    }

    /// Something is on the screen that the model can't follow at all.
    fn not_followed(&mut self, at: &At, what: &str) {
        self.not_looked_into(at, what, false);
    }

    /// The same. `is_plain` if it is known that it doesn't do anything.
    fn not_looked_into(&mut self, at: &At, what: &str, is_plain: bool) {
        let issue = Issue {
            when: at.there.clone(),
            span: self.g.cx.at,
            kind: IssueKind::Outside(what.into()),
        };
        if !is_plain {
            self.scene.hidden.push(issue.clone());
        }
        self.scene.outside.push(issue);
    }

    /// The views of the block of a scope.
    fn show_block(&mut self, scope: &Scope, at: &At, outer: &[Layer<'_>]) {
        let program = self.program;
        let block = &program.comps[scope.instance().comp].blocks[scope.0.block];
        self.views(&block.views, scope, at, outer);
    }

    fn views(&mut self, views: &[View], scope: &Scope, at: &At, outer: &[Layer<'_>]) {
        for view in views {
            self.view(view, scope, at, outer);
        }
    }

    fn view(&mut self, view: &View, scope: &Scope, at: &At, outer: &[Layer<'_>]) {
        if is_false(&at.when) {
            return;
        }
        match view {
            View::Node(node) => {
                self.node(node, scope, at, outer);
            }
            View::Comp(comp) => {
                let name = self.program.comps[comp.comp].name.as_str();
                let name = self.scene.names.of(&**comp, name);
                self.instance(comp, &name, Some(scope), &[], at, outer);
            }
            View::If { .. } | View::Match { .. } => {
                self.branches(view, scope, at, &mut |m, inner, at| {
                    m.show_block(inner, at, outer)
                });
            }
            View::For {
                iter,
                range,
                pattern,
                body,
                span,
                ..
            } => {
                self.g.cx.at = *span;
                let value = self.seen_code(iter, Some(scope), at);
                let items = self.items_of(value, iter.expr.ty, *range);
                self.repeat(&items, at, |m, item, at| {
                    let inner = scope.inside(*body, &at.around.theme);
                    m.on_screen(at, |m| {
                        let mut frame = crate::exec::Frame::default();
                        frame.scope = Some(inner.clone());
                        m.bind(pattern, &item, &mut frame);
                    });
                    m.show_block(&inner, at, &[]);
                });
            }
            View::Slot { value, span } => {
                self.g.cx.at = *span;
                let value = self.seen_code(value, Some(scope), at);
                // A string is a view as it is written here, with its quotes.
                self.g.cx.at = *span;
                self.value_view(&value, at);
            }
            View::ProvideContext {
                context,
                value,
                body,
            } => {
                let value = self.seen_code(value, Some(scope), at);
                let mut around = (*at.around).clone();
                around.contexts.insert(*context, value);
                let at = At {
                    around: Rc::new(around),
                    ..at.clone()
                };
                self.show_block(&scope.inside(*body, &at.around.theme), &at, outer);
            }
            View::ProvideService {
                service,
                value,
                body,
            } => {
                let mut around = (*at.around).clone();
                around.services.insert(*service, value.comp);
                let at = At {
                    around: Rc::new(around),
                    ..at.clone()
                };
                self.show_block(&scope.inside(*body, &at.around.theme), &at, outer);
            }
        }
    }

    /// The blocks of an `if` or `match`, each under its condition.
    fn branches(
        &mut self,
        view: &View,
        scope: &Scope,
        at: &At,
        show: &mut dyn FnMut(&mut Self, &Scope, &At),
    ) {
        match view {
            View::If {
                cond,
                then,
                or_else,
                span,
            } => {
                self.g.cx.at = *span;
                // Names that the condition binds are cells of the block.
                let inner = scope.inside(*then, &at.around.theme);
                let when = self.on_screen(at, |m| {
                    let value = m.code(cond, Some(&inner));
                    m.truth(&value)
                });
                show(self, &inner, &at.only(&when));
                if let Some(or_else) = or_else {
                    show(
                        self,
                        &scope.inside(*or_else, &at.around.theme),
                        &at.only(&!when),
                    );
                }
            }
            View::Match { value, arms, span } => {
                self.g.cx.at = *span;
                let value = self.seen_code(value, Some(scope), at);
                let mut left = at.clone();
                for (i, arm) in arms.iter().enumerate() {
                    let inner = scope.inside(arm.body, &at.around.theme);
                    let mut when = self.on_screen(&left, |m| {
                        let mut frame = crate::exec::Frame::default();
                        frame.scope = Some(inner.clone());
                        m.matches(&arm.pattern, &value, &mut frame)
                    });
                    if let Some(guard) = &arm.guard {
                        let holds = self.on_screen(&left.only(&when), |m| {
                            let value = m.code(guard, Some(&inner));
                            m.truth(&value)
                        });
                        when = when & holds;
                    } else if i + 1 == arms.len() {
                        when = Formula::TRUE;
                    }
                    show(self, &inner, &left.only(&when));
                    if is_true(&when) {
                        break;
                    }
                    left = left.only(&!when);
                }
            }
            _ => {}
        }
    }

    /// A value of type `View`, or a list or optional of them.
    fn value_view(&mut self, value: &Value, at: &At) {
        if is_false(&at.when) {
            return;
        }
        match self.settle(value) {
            Value::View(fragment) => match &*fragment {
                Fragment::Block(block, scope, args) => {
                    let inner = scope.inside(*block, &at.around.theme);
                    let params = &self.program.comps[scope.instance().comp].blocks[*block].params;
                    for (cell, arg) in params.iter().zip(args) {
                        inner.set(*cell, arg.clone());
                    }
                    // A block is shown where it is passed to, but it is written where its component's surroundings are.
                    self.show_block(&inner, at, &[]);
                }
                Fragment::Instance(made) => {
                    let made = made.clone();
                    let (scope, name) = (made.scope.as_ref(), &made.name);
                    self.instance(&made.usage, name, scope, &made.locals, at, &[]);
                }
                Fragment::Text(text) => {
                    let settings = Settings::of_text(text.clone());
                    self.leaf_text(settings, at);
                }
                Fragment::Unknown(path) => self.slot(path, at),
            },
            Value::Cases(cases) => {
                for case in cases.iter() {
                    if let Some(inner) = case.parts.first() {
                        self.value_view(inner, &at.only(&case.when));
                    }
                }
            }
            Value::List(List::Known(items)) => {
                for item in items.iter() {
                    self.value_view(item, at);
                }
            }
            Value::Either(both) => {
                self.value_view(&both.then, &at.only(&both.when));
                self.value_view(&both.otherwise, &at.only(&!&both.when));
            }
            Value::Void => {}
            _ => self.not_followed(at, "a view that isn't known"),
        }
    }

    /// An instance of a component inside of another one.
    fn instance(
        &mut self,
        usage: &CompUse,
        name: &str,
        scope: Option<&Scope>,
        locals: &[Option<Value>],
        at: &At,
        outer: &[Layer<'_>],
    ) {
        if is_false(&at.when) {
            return;
        }
        self.g.cx.at = usage.span;
        let path = format!("{}{name}{}", at.prefix, at.loops);
        let mut layers = vec![Layer {
            attrs: &usage.outer,
            rules: &usage.outer_rules,
            handlers: &usage.outer_handlers,
            gestures: &usage.outer_gestures,
            scope: scope.cloned(),
            locals,
        }];
        layers.extend(outer.iter().cloned());
        let again = self.scene.inside.iter().filter(|c| **c == usage.comp);
        if again.count() > 1 || self.scene.inside.len() >= DEEPEST {
            self.box_of_any_size(at, "a component that is too deep inside", &path, &layers);
            return;
        }
        let themed = self.themed(&usage.outer, scope, locals, at);
        let at = themed.as_ref().unwrap_or(at);
        let inner = self.make_instance(usage, &path, scope, locals, at);
        let at = &At {
            prefix: format!("{path}/").into(),
            loops: "".into(),
            root_of: at
                .root_of
                .iter()
                .chain([inner.instance()])
                .cloned()
                .collect(),
            ..at.clone()
        };
        self.scene.inside.push(usage.comp);
        self.implementation(usage.comp, &inner, at, &layers);
        self.scene.inside.pop();
    }

    /// The place of a view or component with an argument `theme`: the other arguments and everything inside use that theme.
    fn themed(
        &mut self,
        attrs: &[Attr],
        scope: Option<&Scope>,
        locals: &[Option<Value>],
        at: &At,
    ) -> Option<At> {
        let theme = attrs.iter().find(|attr| attr.prop == PropId::Theme)?;
        let value = self.seen_with(&theme.value, scope, locals, at);
        let (theme, none) = self.part_theme(&value, &at.around.theme);
        let mut around = (*at.around).clone();
        around.theme = theme;
        let mut inner = At {
            around: Rc::new(around),
            ..at.clone()
        };
        let look = self.on_screen(&inner, |m| m.window_look());
        let before = &at.inherited;
        inner.inherited = Rc::new(Inherited {
            color: self.join(&none, before.color.clone(), look.color),
            font: self.join(&none, before.font.clone(), look.font),
        });
        Some(inner)
    }

    /// The scope of an instance, with its properties.
    fn make_instance(
        &mut self,
        usage: &CompUse,
        path: &str,
        scope: Option<&Scope>,
        locals: &[Option<Value>],
        at: &At,
    ) -> Scope {
        let comp = &self.program.comps[usage.comp];
        let props: Vec<_> = usage
            .props
            .iter()
            .map(|(cell, code)| (*cell, self.seen_with(code, scope, locals, at)))
            .collect();
        let mut instance = Instance::new(usage.comp, path, at.around.clone());
        instance.handlers = usage
            .handlers
            .iter()
            .map(|handler| (handler.clone(), scope.cloned()))
            .collect();
        let inner = Scope::root(Rc::new(instance), BlockId(0));
        for (cell, value) in props {
            inner.set(cell, value);
        }
        for prop in &comp.props {
            // Defaults that need the instance itself.
            if let (None, Some(default)) = (inner.get(prop.cell), &prop.default) {
                let value = self.seen_code(default, Some(&inner), at);
                inner.set(prop.cell, value);
            }
        }
        self.scene.instances.push(Shown {
            scope: inner.clone(),
            there: at.there.clone(),
            made: Some((Rc::new(usage.clone()), scope.cloned(), locals.into())),
            nodes_before: self.scene.nodes.len(),
        });
        inner
    }

    /// A node of the tree, with what is inside.
    fn node(&mut self, node: &Node, scope: &Scope, at: &At, outer: &[Layer<'_>]) {
        self.g.cx.at = node.span;
        let themed = self.themed(&node.attrs, Some(scope), &[], at);
        let at = themed.as_ref().unwrap_or(at);
        let mut layers = vec![Layer {
            attrs: &node.attrs,
            rules: &node.rules,
            handlers: &node.handlers,
            gestures: &node.gestures,
            scope: Some(scope.clone()),
            locals: &[],
        }];
        if node.is_root {
            layers.extend(outer.iter().cloned());
        }
        let name = self.scene.names.of(node, node.kind.name());
        let path = format!("{}{name}{}", at.prefix, at.loops);
        let around = At {
            // A layer is in front of what is disabled.
            disabled: match node.kind {
                NodeKind::Layer => Formula::FALSE,
                _ => at.disabled.clone(),
            },
            ..at.clone()
        };
        let look = self.look(&layers, &path, &around);
        self.g.cx.at = node.span;
        let handlers = layers.iter().flat_map(|layer| {
            layer
                .handlers
                .iter()
                .filter_map(|handler| match handler.event {
                    HandlerEvent::Scene(event) => Some((event, handler.func, layer.scope.clone())),
                    HandlerEvent::Comp(_) => None,
                })
        });
        let handlers = handlers.collect();
        let mut gestures = Vec::new();
        for layer in &layers {
            for gesture in layer.gestures {
                let name = self.program.comps[gesture.comp].name;
                let path = format!("{path}/{name}{}", gestures.len());
                let scope = layer.scope.as_ref();
                gestures.push(self.make_instance(gesture, &path, scope, layer.locals, at));
            }
        }
        self.g.cx.at = node.span;
        let inherited = Rc::new(self.inherit(&at.inherited, &look.settings));
        let (content, text) = self.content(node, scope, &look.settings, &inherited, &path, at);
        let style = self.on_screen(at, |m| m.layout_style(node.kind, &look.settings));
        let seen = Seen {
            span: node.span,
            scope: Some(scope.clone()),
            settings: look.settings,
            inherited: inherited.clone(),
            disabled: look.disabled.clone(),
            inert: look.inert.clone(),
            handlers,
            gestures,
            interactions: look.interactions,
            path: path.into(),
            foreign: match node.kind {
                NodeKind::Platform => Foreign::Passed,
                _ => Foreign::No,
            },
            text,
        };
        let id = self.add_node(node.kind, style, content, seen, at);
        match node.kind {
            // What is inside are pieces of the text.
            NodeKind::Text => return,
            NodeKind::SceneView => {
                // Things have no boxes, but their components may do something by themselves. This is the only view of a component of
                // the library, and people know the call of that.
                let made = self.scene.instances.last().and_then(|c| c.made.as_ref());
                self.scene.hidden.push(Issue {
                    when: at.there.clone(),
                    span: made.map_or(node.span, |(usage, ..)| usage.span),
                    kind: IssueKind::Outside("things in space".into()),
                });
                return;
            }
            _ => {}
        }
        let inside = At {
            parent: Some(id),
            when: Formula::TRUE,
            there: at.there.clone(),
            inherited,
            around: at.around.clone(),
            disabled: look.disabled,
            inert: look.inert,
            prefix: at.prefix.clone(),
            loops: at.loops.clone(),
            root_of: Rc::default(),
        };
        self.views(&node.children, scope, &inside, &[]);
        if let (NodeKind::Custom, Some(usage)) = (node.kind, &node.comp) {
            self.g.cx.at = node.span;
            self.follow_layout(id, usage, scope, at);
        }
    }

    fn add_node(
        &mut self,
        kind: NodeKind,
        style: Style,
        content: Content,
        seen: Seen,
        at: &At,
    ) -> NodeId {
        let id = self.g.add(at.parent, kind, style, content, at.when.clone());
        debug_assert_eq!(id.0 as usize, self.scene.nodes.len());
        self.scene.nodes.push(seen);
        for instance in at.root_of.iter() {
            instance.roots.borrow_mut().push(id);
            let uses = self.program.comps[instance.comp].uses_size;
            let node = self.g.node_mut(id);
            node.uses_width |= uses.is_some_and(|sides| sides.width);
            node.uses_height |= uses.is_some_and(|sides| sides.height);
        }
        id
    }

    /// A text without properties of its own.
    fn leaf_text(&mut self, settings: Settings, at: &At) {
        let inherited = at.inherited.clone();
        let (content, text) = self.on_screen(at, |m| m.paragraph(&settings, &inherited, None));
        let seen = Seen {
            span: self.g.cx.at,
            scope: None,
            settings,
            inherited,
            disabled: at.disabled.clone(),
            inert: at.inert.clone(),
            handlers: Vec::new(),
            gestures: Vec::new(),
            interactions: Vec::new(),
            path: format!("{}text{}", at.prefix, at.loops).into(),
            foreign: Foreign::No,
            text: Some(text),
        };
        self.add_node(NodeKind::Text, Style::default(), content, seen, at);
    }

    /// The size of an instance is asked for by code. It is known once the tree is complete.
    pub(crate) fn size_later(&mut self, instance: &Rc<Instance>, sideways: bool, size: Term) {
        self.scene.sizes.push((instance.clone(), sideways, size));
        if self.scene.is_complete {
            self.settle_sizes();
        }
    }

    fn settle_sizes(&mut self) {
        self.scene.is_complete = true;
        if matches!(self.origin, Origin::Example(_)) {
            // An example says itself how large they are, and is compared with the layout later.
            return;
        }
        // Asking for a size can't bring up others, since no code runs any more.
        for (instance, sideways, size) in std::mem::take(&mut self.scene.sizes) {
            for root in instance.roots.borrow().iter() {
                let own = if sideways {
                    self.g.width(*root)
                } else {
                    self.g.height(*root)
                };
                let there = self.g.there(*root);
                if let [(var, _)] = size.parts() {
                    let links = &self.scene.size_links;
                    let is_circle = self.g.cx.solver.is_made_from(&own, *var, links);
                    self.scene.has_circle |= is_circle;
                    if is_circle && self.limits.cuts_circles {
                        let why = self.g.cx.note("a size that depends on itself");
                        let any = self.g.cx.loose_real(why, crate::math::Range::from(0));
                        self.g.cx.fact_when(&there, size.eq(any));
                        continue;
                    }
                    self.scene.size_links.push((*var, own.clone()));
                }
                self.g.cx.fact_when(&there, size.eq(own));
            }
            self.scene.sized.push((instance, sideways, size));
        }
    }

    /// The roots of an instance, each with when it is there.
    pub fn roots(&self, scope: &Scope) -> Vec<(Formula, NodeId)> {
        let roots = scope.instance().roots.borrow();
        roots.iter().map(|id| (self.g.there(*id), *id)).collect()
    }

    /// The value of a node's property, with whether it is set.
    pub fn setting(&self, id: NodeId, prop: PropId) -> Option<&style::Setting> {
        self.scene.nodes[id.0 as usize].settings.get(prop)
    }
}

/// What the properties of a node come down to.
struct Look {
    settings: Settings,
    disabled: Formula,
    inert: Formula,
    interactions: Vec<(Interaction, Formula)>,
}

impl Machine<'_> {
    /// Puts the layers of a node on top of each other.
    fn look(&mut self, layers: &[Layer<'_>], path: &str, at: &At) -> Look {
        let mut look = Look {
            settings: Settings::default(),
            disabled: at.disabled.clone(),
            inert: at.inert.clone(),
            interactions: Vec::new(),
        };
        // Rules can ask whether the view is disabled, so that comes first. A rule can't decide it.
        let mut own = Settings::default();
        for layer in layers {
            for attr in layer.attrs {
                if matches!(
                    attr.prop,
                    PropId::Disabled | PropId::Selected | PropId::Checked
                ) {
                    self.set(&mut own, attr, layer, &Formula::TRUE, at);
                }
            }
        }
        let disabled = self.on_screen(at, |m| m.flag(&own, PropId::Disabled));
        look.disabled = look.disabled | disabled;
        for layer in layers {
            for attr in layer.attrs {
                if !is_said_by_another(attr.prop, layer.attrs) {
                    self.set(&mut look.settings, attr, layer, &Formula::TRUE, at);
                }
            }
            for rule in layer.rules {
                let when = self.rule_holds(&rule.cond, layer, &own, &mut look, path, at);
                for attr in &rule.attrs {
                    if !is_said_by_another(attr.prop, &rule.attrs) {
                        self.set(&mut look.settings, attr, layer, &when, at);
                    }
                }
            }
        }
        let inert = self.on_screen(at, |m| m.flag(&look.settings, PropId::Inert));
        look.inert = look.inert | inert;
        look
    }

    fn set(
        &mut self,
        settings: &mut Settings,
        attr: &Attr,
        layer: &Layer<'_>,
        when: &Formula,
        at: &At,
    ) {
        // From where a scene in space is seen changes no box, text or color of a view.
        let matters = attr.prop != PropId::Theme && attr.prop.kind() != ValueKind::Numbers;
        if is_false(when) || !matters {
            return;
        }
        let at = at.only(when);
        let value = self.seen_with(&attr.value, layer.scope.as_ref(), layer.locals, &at);
        self.apply(settings, attr.prop, value, attr.value.expr.ty, when);
    }

    fn rule_holds(
        &mut self,
        cond: &StyleCond,
        layer: &Layer<'_>,
        own: &Settings,
        look: &mut Look,
        path: &str,
        at: &At,
    ) -> Formula {
        let within = |m: &Self, value: &Term, from: &Option<f64>, below: &Option<f64>| {
            let limit = |v: &f64| mosaic_solver::Rational::from_f64(*v).map(Term::from);
            let mut all = Vec::new();
            if let Some(from) = from.as_ref().and_then(limit) {
                all.push(m.g.cx.le(&from, value));
            }
            if let Some(below) = below.as_ref().and_then(limit) {
                all.push(m.g.cx.lt(value, &below));
            }
            Formula::and(all)
        };
        match cond {
            StyleCond::Interaction(Interaction::Disabled) => look.disabled.clone(),
            StyleCond::Interaction(Interaction::Selected) => {
                self.on_screen(at, |m| m.flag(own, PropId::Selected))
            }
            StyleCond::Interaction(Interaction::Checked) => {
                self.on_screen(at, |m| m.flag(own, PropId::Checked))
            }
            StyleCond::Interaction(what) => {
                if let Some((_, known)) = look.interactions.iter().find(|(w, _)| w == what) {
                    return known.clone();
                }
                let holds = self.interaction(*what, path);
                look.interactions.push((*what, holds.clone()));
                holds
            }
            StyleCond::Dark => self.on_screen(at, |m| m.dark_at(None)),
            StyleCond::ReducedMotion | StyleCond::CanHover => {
                let name = match cond {
                    StyleCond::CanHover => "can_hover",
                    _ => "reduced_motion",
                };
                let ty = mosaic_ir::TypeTable::BOOL;
                let value = self.environment_cell(mosaic_base::Symbol::new(name), ty);
                self.truth(&value)
            }
            StyleCond::SelfWidth(from, below) => {
                let Some(scope) = &layer.scope else {
                    return self.loose_condition("a condition about a width");
                };
                let width = self.instance_size(scope.instance(), true);
                within(self, &width, from, below)
            }
            StyleCond::WindowWidth(from, below) => {
                let width = self.g.window.0.clone();
                within(self, &width, from, below)
            }
            StyleCond::Code(code) => {
                let value = self.seen_with(code, layer.scope.as_ref(), layer.locals, at);
                self.truth(&value)
            }
            StyleCond::Not(inner) => !self.rule_holds(inner, layer, own, look, path, at),
            StyleCond::All(all) => {
                let all: Vec<_> = all
                    .iter()
                    .map(|c| self.rule_holds(c, layer, own, look, path, at))
                    .collect();
                Formula::and(all)
            }
            StyleCond::Any(any) => {
                let any: Vec<_> = any
                    .iter()
                    .map(|c| self.rule_holds(c, layer, own, look, path, at))
                    .collect();
                Formula::or(any)
            }
        }
    }

    fn loose_condition(&mut self, what: &str) -> Formula {
        let why = self.g.cx.note(what);
        self.g.cx.loose_truth(why)
    }

    /// Whether a person points at a view, presses it or has the focus on it: anything is possible, and in an example they do nothing
    /// unless it says so.
    fn interaction(&mut self, what: Interaction, path: &str) -> Formula {
        let path = format!("{path}.{}", what.name());
        let value = self.outside_value(&path, mosaic_ir::TypeTable::BOOL);
        self.truth(&value)
    }
}
