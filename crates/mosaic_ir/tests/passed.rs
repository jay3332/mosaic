//! Rules about `self.width` in views that are given to other components: a scene takes the width of the nearest node outward that is watched, so the
//! condition has to become a slot wherever that is another one. A container query finds the nearest root node of a component by its name, which can be
//! that of another instance.

mod common;

use std::collections::HashMap;

use common::{ROOT, column, generate::Rng};
use mosaic_abi::{NodeKind, PropId};
use mosaic_base::Span;
use mosaic_ir::{
    builder::*,
    style::{Layer, Source, Styles},
    *,
};

type T = TypeTable;

/// `when self.width < 900px { set pad_top = 4px }`
fn narrow() -> Vec<Rule> {
    vec![Rule {
        cond: StyleCond::SelfWidth(None, Some(900.0)),
        attrs: vec![Attr::constant(PropId::PadTop, px(4.0))],
    }]
}

fn node_with(rules: Vec<Rule>, children: Vec<View>) -> View {
    View::Node(Box::new(Node {
        rules,
        ..column(children)
    }))
}

fn slot(value: Expr) -> View {
    View::Slot {
        value: Code::constant(value),
        span: Span::default(),
    }
}

fn is_told(layer: &Layer<'_>) -> bool {
    (layer.slots.iter()).any(|slot| matches!(slot.source, Source::SelfWidth(_)))
}

/// Whether each node with a rule gets a slot for it, by the component and the block that it is in, in the order of the program.
fn told_in(program: &Program, mut styles: Styles) -> Vec<bool> {
    let mut found = Vec::new();
    each_with_rules(program, &mut |of| {
        found.push(of.is_told(program, &mut styles))
    });
    found
}

/// The same for a scene.
fn told(program: &mut Program) -> Vec<bool> {
    text::record(program);
    told_in(program, Styles::new(program))
}

/// The same for queries.
fn told_to_queries(program: &mut Program) -> Vec<bool> {
    text::record(program);
    told_in(program, Styles::for_queries(program))
}

#[derive(Clone, Copy)]
enum Of<'p> {
    Node(&'p Node),
    Call(&'p CompUse),
}

impl Of<'_> {
    fn address(self) -> usize {
        match self {
            Self::Node(node) => std::ptr::from_ref(node).addr(),
            Self::Call(usage) => std::ptr::from_ref(usage).addr(),
        }
    }

    fn is_told(self, program: &Program, styles: &mut Styles) -> bool {
        match self {
            Self::Node(node) => is_told(&styles.node(program, node).unwrap()),
            Self::Call(usage) => is_told(&styles.outer(program, usage).unwrap().unwrap()),
        }
    }
}

fn each_with_rules<'p>(program: &'p Program, f: &mut dyn FnMut(Of<'p>)) {
    fn views<'p>(list: &'p [View], f: &mut dyn FnMut(Of<'p>)) {
        for view in list {
            match view {
                View::Node(node) => {
                    if !node.rules.is_empty() {
                        f(Of::Node(node));
                    }
                    views(&node.children, f);
                }
                View::Comp(usage) if !usage.outer_rules.is_empty() => f(Of::Call(usage)),
                _ => {}
            }
        }
    }
    for block in program.comps.iter().flat_map(|comp| comp.blocks.iter()) {
        views(&block.views, f);
    }
}

/// A component `Frame` that shows what it is given in a node, and a component `Page`. Its root view is a node with a `Frame` in it that is given a block.
struct Pages {
    b: Builder,
    frame: CompId,
    children: CellId,
    page: CompId,
    given: BlockId,
}

fn pages(frame_is_sized: bool) -> Pages {
    let mut b = Builder::new();
    let frame = b.component("Frame");
    let children = b.prop(frame, "children", T::VIEW, None);
    let shown = slot(cell(children, T::VIEW));
    b.view(frame, ROOT, node_with(vec![], vec![shown]));
    if frame_is_sized {
        b.cell(frame, "width", T::PX, CellKind::SelfWidth);
    }
    let page = b.component("Page");
    let given = b.block(page, ROOT);
    Pages {
        b,
        frame,
        children,
        page,
        given,
    }
}

impl Pages {
    fn frame_with(&self, value: Expr) -> CompUse {
        instance(self.frame, vec![(self.children, value)])
    }
}

fn block_of(id: BlockId) -> Expr {
    make(ExprKind::ViewBlock(id), T::VIEW)
}

#[test]
fn a_view_in_a_component_that_watches_its_width() {
    for is_sized in [false, true] {
        let mut p = pages(is_sized);
        let usage = p.frame_with(block_of(p.given));
        p.b.view(p.page, p.given, node_with(narrow(), vec![]));
        let beside = node_with(narrow(), vec![]);
        let inside = View::Comp(Box::new(usage));
        p.b.view(p.page, ROOT, node_with(narrow(), vec![inside, beside]));
        // The root view, what is beside the frame, and what is in it.
        assert_eq!(told(&mut p.b.program), [false, false, is_sized]);
        assert_eq!(told_to_queries(&mut p.b.program), [false; 3]);
    }
}

#[test]
fn the_root_view_of_the_caller_is_that_of_the_called() {
    let mut p = pages(true);
    let usage = p.frame_with(block_of(p.given));
    p.b.view(p.page, p.given, node_with(narrow(), vec![]));
    p.b.view(p.page, ROOT, View::Comp(Box::new(usage)));
    // One node has both, so it doesn't matter who watches it.
    assert_eq!(told(&mut p.b.program), [false]);
}

#[test]
fn a_view_that_is_passed_on() {
    let mut p = pages(true);
    // `Outer` has no width of its own, and gives its children to a frame.
    let outer = p.b.component("Outer");
    let children = p.b.prop(outer, "children", T::VIEW, None);
    let usage = p.frame_with(cell(children, T::VIEW));
    let inside = View::Comp(Box::new(usage));
    p.b.view(outer, ROOT, node_with(vec![], vec![inside]));
    let usage = instance(outer, vec![(children, block_of(p.given))]);
    p.b.view(p.page, p.given, node_with(narrow(), vec![]));
    p.b.view(p.page, ROOT, View::Comp(Box::new(usage)));
    assert_eq!(told(&mut p.b.program), [true]);
}

#[test]
fn a_view_that_a_function_passes_on() {
    let mut p = pages(true);
    let (frame, children, given) = (p.frame, p.children, p.given);
    let wrap = p.b.func("wrap", &[("inside", T::VIEW)], T::VIEW, |f| {
        let usage = instance(frame, vec![(children, f.param(0))]);
        make(ExprKind::MakeView(Box::new(usage)), T::VIEW)
    });
    p.b.view(p.page, given, node_with(narrow(), vec![]));
    let call = make(ExprKind::Call(wrap, vec![], vec![block_of(given)]), T::VIEW);
    p.b.view(p.page, ROOT, node_with(vec![], vec![slot(call)]));
    assert_eq!(told(&mut p.b.program), [true]);
    // Nobody can give a view to a `Page`.
    assert_eq!(told_to_queries(&mut p.b.program), [false]);
}

#[test]
fn a_node_whose_layout_or_gesture_reads_the_width() {
    let mut p = pages(false);
    let grid = p.b.component("Grid");
    p.b.cell(grid, "width", T::PX, CellKind::SelfWidth);
    let inside = Node {
        rules: narrow(),
        ..column(vec![node_with(narrow(), vec![])])
    };
    let with_layout = Node {
        kind: NodeKind::Custom,
        comp: Some(Box::new(instance(grid, vec![]))),
        ..inside.clone()
    };
    let with_gesture = Node {
        gestures: vec![instance(grid, vec![])],
        ..inside.clone()
    };
    let children = [inside, with_layout, with_gesture].map(|node| View::Node(Box::new(node)));
    p.b.view(p.page, ROOT, node_with(narrow(), children.to_vec()));
    assert_eq!(
        told(&mut p.b.program),
        [false, false, false, true, true, true, true]
    );
}

#[test]
fn a_call_in_a_view_that_is_given() {
    let mut p = pages(true);
    let plain = p.b.component("Plain");
    p.b.view(plain, ROOT, node_with(vec![], vec![]));
    let call = View::Comp(Box::new(CompUse {
        outer_rules: narrow(),
        ..instance(plain, vec![])
    }));
    p.b.view(p.page, p.given, call.clone());
    let usage = p.frame_with(block_of(p.given));
    let inside = View::Comp(Box::new(usage));
    p.b.view(p.page, ROOT, node_with(vec![], vec![call, inside]));
    assert_eq!(told(&mut p.b.program), [false, true]);
}

/// `Page` gives a view to a second `Page`, which shows it. The one in the first root node is as before.
#[test]
fn a_view_that_is_given_to_the_same_component() {
    let mut p = pages(false);
    let children = p.b.prop(p.page, "children", T::VIEW, None);
    p.b.view(p.page, p.given, node_with(narrow(), vec![]));
    let second = instance(p.page, vec![(children, block_of(p.given))]);
    let shown = vec![
        node_with(narrow(), vec![]),
        slot(cell(children, T::VIEW)),
        View::Comp(Box::new(second)),
    ];
    p.b.view(p.page, ROOT, node_with(vec![], shown));
    assert_eq!(told_to_queries(&mut p.b.program), [false, true]);
}

/// The same with another component in between: `Page` doesn't use itself then.
#[test]
fn a_view_that_somebody_else_gives_to_the_same_component() {
    let mut p = pages(false);
    let ty = p.b.func_ty(&[T::VIEW], T::VIEW);
    let wrap = p.b.prop(p.page, "wrap", ty, None);
    p.b.view(p.page, p.given, node_with(narrow(), vec![]));
    let call = ExprKind::CallValue(Box::new(cell(wrap, ty)), vec![block_of(p.given)]);
    let wrapped = make(call, T::VIEW);
    let shown = vec![node_with(narrow(), vec![]), slot(wrapped)];
    p.b.view(p.page, ROOT, node_with(vec![], shown));
    assert_eq!(told_to_queries(&mut p.b.program), [false, true]);
}

// Random programs

/// An instance while a program is shown.
struct Instance {
    comp: CompId,
    /// What it was given, and whose block that is.
    given: Option<(BlockId, usize)>,
    /// Its root node.
    root: usize,
    /// How many of its kind it is in, which made each other.
    depth: usize,
}

struct ShownNode {
    around: Option<usize>,
    is_watched: bool,
    /// The components whose root node it is.
    roots: Vec<CompId>,
}

/// Shows a program as a scene does, and compares who watches the nearest node.
struct Shown<'p> {
    program: &'p Program,
    instances: Vec<Instance>,
    nodes: Vec<ShownNode>,
    asks: Vec<(usize, usize, Asked)>,
}

enum Asked {
    Node(usize),
    /// The root node of this instance.
    Root(usize),
}

impl<'p> Shown<'p> {
    /// Components that use others many times are left out.
    fn is_large(&self) -> bool {
        self.nodes.len() + self.instances.len() > 5000
    }

    fn is_sized(&self, comp: CompId) -> bool {
        self.program.comps[comp].uses_size.unwrap().any()
    }

    /// Adds a node, which is the root node of these instances. `layout` is what places its children.
    fn push(&mut self, layout: Option<CompId>, around: Option<usize>, of: &[usize]) -> usize {
        let id = self.nodes.len();
        let roots: Vec<CompId> = of.iter().map(|at| self.instances[*at].comp).collect();
        let mut watchers = roots.iter().copied().chain(layout);
        self.nodes.push(ShownNode {
            around,
            is_watched: watchers.any(|comp| self.is_sized(comp)),
            roots,
        });
        for at in of {
            self.instances[*at].root = id;
        }
        id
    }

    /// `roots` are the instances whose root view this is.
    fn show(&mut self, view: &'p View, of: usize, around: Option<usize>, mut roots: Vec<usize>) {
        if self.is_large() {
            return;
        }
        let comp = self.instances[of].comp;
        match view {
            View::Node(node) => {
                let id = self.push(node.comp.as_ref().map(|usage| usage.comp), around, &roots);
                if !node.rules.is_empty() {
                    let of = (Of::Node(node).address(), of, Asked::Node(id));
                    self.asks.push(of);
                }
                for child in &node.children {
                    self.show(child, of, Some(id), vec![]);
                }
            }
            // A component that uses itself has to end somewhere, and shows a node there.
            View::Comp(usage) if usage.comp == comp && self.instances[of].depth == 2 => {
                self.push(None, around, &roots);
            }
            View::Comp(usage) => {
                let id = self.instances.len();
                let depth = match usage.comp == comp {
                    true => self.instances[of].depth + 1,
                    false => 0,
                };
                let given = usage.props.first().map(|(_, value)| match value.expr.kind {
                    ExprKind::ViewBlock(block) => (block, of),
                    // Its own children.
                    _ => self.instances[of].given.expect("children"),
                });
                self.instances.push(Instance {
                    comp: usage.comp,
                    given,
                    root: usize::MAX,
                    depth,
                });
                if !usage.outer_rules.is_empty() {
                    let of = (Of::Call(usage).address(), of, Asked::Root(id));
                    self.asks.push(of);
                }
                roots.push(id);
                let root = &self.program.comps[usage.comp].blocks[ROOT].views[0];
                self.show(root, id, around, roots);
            }
            View::If { then, .. } => {
                let inside = &self.program.comps[comp].blocks[*then].views[0];
                self.show(inside, of, around, roots);
            }
            View::Slot { .. } => {
                let (block, owner) = self.instances[of].given.expect("children");
                let comp = self.instances[owner].comp;
                let inside = &self.program.comps[comp].blocks[block].views[0];
                self.show(inside, owner, around, roots);
            }
            _ => unreachable!(),
        }
    }

    /// For each node and call with a rule, whether the right width is always found: by a scene, or else by a query.
    fn answers(&self, in_scene: bool) -> HashMap<usize, bool> {
        let mut answers = HashMap::new();
        for (address, of, asked) in &self.asks {
            let mut at = match asked {
                Asked::Node(id) => *id,
                Asked::Root(instance) => self.instances[*instance].root,
            };
            let comp = self.instances[*of].comp;
            let is_found = |node: &ShownNode| match in_scene {
                true => node.is_watched,
                false => node.roots.contains(&comp),
            };
            while !is_found(&self.nodes[at]) {
                at = self.nodes[at]
                    .around
                    .expect("the component watches its root");
            }
            *answers.entry(*address).or_insert(true) &= at == self.instances[*of].root;
        }
        answers
    }
}

struct Maker {
    b: Builder,
    rng: Rng,
    /// Each with the cell for children.
    comps: Vec<(CompId, CellId)>,
    grid: CompId,
}

impl Maker {
    fn chance(&mut self, of: usize) -> bool {
        self.rng.below(of) == 0
    }

    fn rules(&mut self) -> Vec<Rule> {
        if self.chance(3) { narrow() } else { vec![] }
    }

    /// A view in the last component.
    fn view(&mut self, at: BlockId, depth: usize) -> View {
        let (comp, children) = *self.comps.last().unwrap();
        let shown = || cell(children, T::VIEW);
        match self.rng.below(if depth == 0 { 3 } else { 8 }) {
            0 => slot(shown()),
            1 if depth > 0 => {
                let then = self.b.block(comp, at);
                let inside = self.view(then, depth - 1);
                self.b.view(comp, then, inside);
                View::If {
                    cond: Code::constant(boolean(true)),
                    then,
                    or_else: None,
                    span: Span::default(),
                }
            }
            2..=4 if depth > 0 => {
                let (called, prop) = self.comps[self.rng.below(self.comps.len())];
                let given = if self.chance(4) {
                    shown()
                } else {
                    let given = self.b.block(comp, at);
                    let inside = self.view(given, depth - 1);
                    self.b.view(comp, given, inside);
                    block_of(given)
                };
                View::Comp(Box::new(CompUse {
                    outer_rules: self.rules(),
                    ..instance(called, vec![(prop, given)])
                }))
            }
            _ => {
                let count = if depth == 0 { 0 } else { self.rng.below(4) };
                let grid = self
                    .chance(8)
                    .then(|| Box::new(instance(self.grid, vec![])));
                View::Node(Box::new(Node {
                    rules: self.rules(),
                    comp: grid,
                    ..column((0..count).map(|_| self.view(at, depth - 1)).collect())
                }))
            }
        }
    }
}

/// Whatever is given to whom, a node gets a slot if the scene or the query would take another width, and hardly ever without need.
#[test]
fn random_programs_ask_the_right_component() {
    let (mut slots, mut needless, mut quick) = ([0; 2], [0; 2], [0; 2]);
    for seed in 0..4000 {
        let mut b = Builder::new();
        let grid = b.component("Grid");
        b.cell(grid, "width", T::PX, CellKind::SelfWidth);
        let leaf = b.component("Leaf");
        b.view(leaf, ROOT, node_with(vec![], vec![]));
        let mut maker = Maker {
            b,
            rng: Rng::new(seed),
            comps: vec![],
            grid,
        };
        for at in 0..5 {
            let comp = maker.b.component(&format!("C{at}"));
            let children = maker.b.prop(comp, "children", T::VIEW, None);
            maker.comps.push((comp, children));
            let root = maker.view(ROOT, 4);
            maker.b.view(comp, ROOT, root);
            if maker.chance(3) {
                maker.b.cell(comp, "width", T::PX, CellKind::SelfWidth);
            }
        }
        let mut program = maker.b.program;
        text::record(&mut program);
        let program = &program;
        let mut shown = Shown {
            program,
            instances: vec![],
            nodes: vec![],
            asks: vec![],
        };
        // The last one is given the root view of a leaf.
        let (last, _) = *maker.comps.last().unwrap();
        shown.instances.push(Instance {
            comp: last,
            given: Some((ROOT, 1)),
            root: usize::MAX,
            depth: 0,
        });
        shown.instances.push(Instance {
            comp: leaf,
            given: None,
            root: usize::MAX,
            depth: 0,
        });
        shown.show(&program.comps[last].blocks[ROOT].views[0], 0, None, vec![0]);
        if shown.is_large() {
            continue;
        }
        for in_scene in [true, false] {
            let answers = shown.answers(in_scene);
            let kind = usize::from(in_scene);
            let mut styles = match in_scene {
                true => Styles::new(program),
                false => Styles::for_queries(program),
            };
            each_with_rules(program, &mut |of| {
                let Some(right) = answers.get(&of.address()) else {
                    return;
                };
                let is_told = of.is_told(program, &mut styles);
                assert!(is_told || *right, "seed {seed}, in a scene: {in_scene}");
                let is_node = matches!(of, Of::Node(_));
                slots[kind] += usize::from(!right);
                needless[kind] += usize::from(is_told && *right && is_node);
                quick[kind] += usize::from(!is_told);
            });
        }
    }
    eprintln!("queries, scenes: {slots:?} slots, {needless:?} without need, {quick:?} conditions");
    for kind in 0..2 {
        assert!(slots[kind] > 200 && quick[kind] > 500 && needless[kind] * 5 < slots[kind]);
    }
}
