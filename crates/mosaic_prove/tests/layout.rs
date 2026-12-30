//! The boxes that `mosaic_layout` computes must be allowed by the constraints that the prover makes for the same tree.

#[path = "../../mosaic_layout/tests/common/mod.rs"]
mod arena;

use std::collections::HashMap;
use std::rc::Rc;

use arena::{Arena, Choices, Words, add_parts, random_tree_by_size};
use mosaic_abi::{Extent, NodeKind};
use mosaic_layout::{LayoutStyle, Limit, Size, Tree};
use mosaic_prove::boxes::{
    self, Cases, Content, Ext, Geometry, Lines, NodeId, Sides, Style, TextBox,
};
use mosaic_prove::math::Cx;
use mosaic_solver::{Formula, Outcome, Rational, Term};

fn number(v: f32) -> Term {
    Rational::from_f64(f64::from(v)).unwrap().into()
}

fn width_limit(limit: mosaic_layout::Limit) -> boxes::Limit {
    let mut all = boxes::Limit::always(number(limit.as_part().unwrap_or(0.0)));
    if limit.is_hug() {
        all.hug = Formula::TRUE;
    } else if limit.as_part().is_some() {
        all.part = Formula::TRUE;
    } else {
        return self::limit(limit.length());
    }
    all
}

fn limit(v: f32) -> boxes::Limit {
    if v.is_nan() {
        boxes::Limit::unset()
    } else {
        boxes::Limit::always(number(v))
    }
}

fn extent(e: Extent) -> Ext {
    match e {
        Extent::Auto => Ext::Auto,
        Extent::Hug => Ext::Hug,
        Extent::Fill(w) => Ext::Fill(number(w)),
        Extent::Px(v) => Ext::Px(number(v)),
        Extent::Ratio(p) => Ext::Part(number(p)),
    }
}

fn style(s: &LayoutStyle) -> Style {
    let sides = |e: mosaic_layout::Edges| Sides {
        top: number(e.top),
        end: number(e.end),
        bottom: number(e.bottom),
        start: number(e.start),
    };
    Style {
        width: Cases::one(extent(s.width)),
        height: Cases::one(extent(s.height)),
        min_width: width_limit(s.min_width),
        max_width: width_limit(s.max_width),
        min_height: limit(s.min_height.length()),
        max_height: limit(s.max_height.length()),
        fill: number(s.fill),
        aspect: number(s.aspect),
        pad: sides(s.pad),
        border: sides(s.border),
        gap: number(s.gap),
        line_gap: limit(s.line_gap),
        columns: Cases::one(match &s.columns {
            mosaic_layout::Tracks::Count(n) => boxes::Tracks::Count(*n),
            mosaic_layout::Tracks::Fit { least, most, fills } => boxes::Tracks::Fit {
                least: number(*least),
                most: Some(*most),
                fills: *fills,
            },
            mosaic_layout::Tracks::List(list) => {
                boxes::Tracks::List(list.iter().map(|e| Cases::one(extent(*e))).collect())
            }
        }),
        rows: Cases::one(s.rows.as_ref().map_or(Vec::new(), |rows| {
            rows.iter().map(|e| Cases::one(extent(*e))).collect()
        })),
        column_span: Cases::one(s.column_span),
        row_span: Cases::one(s.row_span),
        align: Cases::one(s.align),
        align_self: Cases::one(s.align_self),
        justify: Cases::one(s.justify),
        axis: Cases::one(s.axis),
        clip: s.clip.into(),
        beside: s.beside.into(),
        ..Style::default()
    }
}

/// A model of a tree, and the numbers that make it that tree.
struct Model {
    geometry: Geometry<'static>,
    nodes: HashMap<u32, NodeId>,
    /// Unknowns with the values that they have in the tree.
    given: Vec<(Term, f32)>,
}

/// With `symbolic`, texts and the window have unknown sizes in the model.
fn model(tree: &Arena, window: Size, symbolic: bool) -> Model {
    let mut geometry = Geometry::new(Cx::new());
    geometry.limits_layers = false;
    let mut given = vec![
        (geometry.given_width.clone(), window.width),
        (geometry.given_height.clone(), window.height),
        (geometry.window.0.clone(), window.width),
        (geometry.window.1.clone(), window.height),
    ];
    if !symbolic {
        geometry.given_width = number(window.width);
        geometry.given_height = number(window.height);
        geometry.window = (number(window.width), number(window.height));
        given.clear();
    }
    let mut nodes = HashMap::new();
    let mut stack = vec![(0u32, None)];
    while let Some((id, parent)) = stack.pop() {
        let node = &tree.nodes[id as usize];
        let kind = node.kind.unwrap();
        let mut value = |g: &mut Geometry, v: f32| {
            if symbolic {
                let term = g.cx.real("text", mosaic_prove::math::Range::from(0));
                given.push((term.clone(), v));
                term
            } else {
                number(v)
            }
        };
        let content = match kind {
            NodeKind::Text => {
                let words: &Words = &node.words;
                let widths = words.widths();
                let natural = value(&mut geometry, widths.natural);
                let least = if words.cut {
                    Term::zero()
                } else {
                    let least = value(&mut geometry, widths.least);
                    geometry.cx.fact(least.le(&natural));
                    least
                };
                let lines = if words.cut {
                    Lines::One
                } else {
                    Lines::Wrap {
                        most: None,
                        hard: 1.into(),
                    }
                };
                Content::Text(Rc::new(TextBox::new(
                    natural,
                    least,
                    number(words.height),
                    number(words.ascent),
                    lines,
                )))
            }
            NodeKind::TextInput => {
                let words = &node.words;
                // As many lines as it has at the width that it got.
                let (pad, border) = (&node.style.pad, &node.style.border);
                let around = pad.start + pad.end + border.start + border.end;
                let width = (tree.rect(id).width - around).max(0.0);
                let count = tree.content_lines(id, width).height / words.height;
                let lines = match node.one_line {
                    Some(_) => Lines::Fixed(number(count)),
                    None => Lines::One,
                };
                let shown = TextBox::new(
                    Term::zero(),
                    Term::zero(),
                    number(words.height),
                    number(words.ascent),
                    lines,
                );
                Content::Field(Rc::new(shown), node.one_line.is_some().into())
            }
            NodeKind::Image => Content::Image {
                loaded: Formula::from(node.picture.width > 0.0 && node.picture.height > 0.0),
                width: number(node.picture.width),
                height: number(node.picture.height),
            },
            NodeKind::Icon => Content::Icon(number(node.picture.width)),
            NodeKind::SceneView => Content::Scene,
            _ => Content::Nothing,
        };
        let style = Style {
            rtl: node.rtl.map(|rtl| [Formula::TRUE, rtl.into()]),
            ..style(&node.style)
        };
        let new = geometry.add(parent, kind, style, content, Formula::TRUE);
        let made = &mut geometry.nodes[new.0 as usize];
        (made.uses_width, made.uses_height) = (node.uses_width, node.uses_height);
        nodes.insert(id, new);
        if !matches!(content_of(kind), Leaf::Yes) {
            stack.extend(node.children.iter().rev().map(|c| (*c, Some(new))));
        }
    }
    Model {
        geometry,
        nodes,
        given,
    }
}

enum Leaf {
    Yes,
    No,
}

fn content_of(kind: NodeKind) -> Leaf {
    match kind {
        NodeKind::Text
        | NodeKind::TextInput
        | NodeKind::Image
        | NodeKind::Icon
        | NodeKind::Canvas
        | NodeKind::SceneView => Leaf::Yes,
        _ => Leaf::No,
    }
}

fn describe(tree: &Arena, id: u32, depth: usize, out: &mut String) {
    use std::fmt::Write;
    let node = &tree.nodes[id as usize];
    let base = LayoutStyle::default();
    let (style, base) = (format!("{:?}", node.style), format!("{base:?}"));
    let changed: Vec<&str> = style
        .split(", ")
        .filter(|part| !base.contains(part))
        .collect();
    writeln!(
        out,
        "{:depth$}#{id} {:?} {} {:?} natural {} least {} {:?} {:?}",
        "",
        node.kind.unwrap(),
        changed.join(", "),
        tree.rect(id),
        node.cache.natural_width(),
        node.cache.least_width(),
        node.words.widths,
        node.picture,
        depth = depth * 2
    )
    .unwrap();
    for &child in &node.children {
        describe(tree, child, depth + 1, out);
    }
}

/// How far apart two results may be: what 32-bit numbers and the slack of the engine make of the size of a window.
const CLOSE: f64 = 1.0 / 16.0;

fn check(tree: &Arena, window: Size, symbolic: bool, seed: u64) -> Result<(), String> {
    for &root in &tree.roots(0) {
        let _ = root;
    }
    tree.layout(0, window, false);
    let mut model = model(tree, window, symbolic);
    let g = &mut model.geometry;
    let mut facts = Vec::new();
    let close = Rational::from_f64(CLOSE).unwrap();
    for id in tree.shown(0) {
        let Some(&node) = model.nodes.get(&id) else {
            continue;
        };
        let is_layer = tree.nodes[id as usize].kind == Some(NodeKind::Layer);
        let cache = &tree.nodes[id as usize].cache;
        let rect = cache.rect();
        let mut measured = vec![
            ("width", g.width(node), rect.width),
            ("height", g.height(node), rect.height),
            (
                "natural_width",
                g.natural_width(node),
                cache.natural_width(),
            ),
            (
                "natural_height",
                g.natural_height(node),
                cache.natural_height(),
            ),
        ];
        // Where a layer goes is up to the scene.
        if id != 0 && !is_layer {
            // Positions relative to the parent.
            let parent = g.node(node).parent.unwrap();
            let left = g.left(node) - g.left(parent);
            let top = g.top(node) - g.top(parent);
            // They count from where the root begins.
            let from = match tree.nodes[id as usize].parent {
                Some(parent) if tree.is_rtl(0, false) => {
                    tree.rect(parent).width - rect.x - rect.width
                }
                _ => rect.x,
            };
            measured.push(("x", left, from));
            measured.push(("y", top, rect.y));
        }
        for (name, term, value) in measured {
            let value = Rational::from_f64(f64::from(value)).unwrap();
            facts.push((
                id,
                name,
                term.ge(&value - &close) & term.le(&value + &close),
                term,
                value,
            ));
        }
    }
    // Scrolls are where they start.
    let still: Vec<Formula> = g.scroll_offsets().iter().map(|s| s.eq(0)).collect();
    g.cx.solver.push();
    for fact in still {
        g.cx.solver.assert(fact);
    }
    for (term, value) in &model.given {
        g.cx.solver.assert(term.eq(number(*value)));
    }
    let fail = |g: &Geometry, what: String| {
        let mut text = format!("seed {seed}, window {window:?}, symbolic {symbolic}: {what}\n");
        describe(tree, 0, 0, &mut text);
        let _ = g;
        Err(text)
    };
    let all = Formula::and(facts.iter().map(|(.., f, _, _)| f.clone()));
    g.cx.solver.push();
    g.cx.solver.assert(all);
    let outcome = g.cx.solver.check();
    g.cx.solver.pop();
    match outcome {
        Outcome::Sat(_) => Ok(()),
        Outcome::Unknown(reason) => fail(g, format!("not decided: {reason:?}")),
        Outcome::Unsat(_) => {
            // Which one is the first that can't be?
            for (id, name, fact, term, value) in &facts {
                g.cx.solver.assert(fact.clone());
                if !matches!(g.cx.solver.check(), Outcome::Sat(_)) {
                    let shown = g.cx.solver.vars().show_term(term).to_string();
                    return fail(g, format!("{name} of #{id} is {value}, not {shown}"));
                }
            }
            fail(g, "together".into())
        }
    }
}

fn run(seeds: std::ops::Range<u64>, choices: Choices, symbolic: bool) {
    run_trees(seeds, choices, symbolic, false);
}

/// With `parts`, some limits of widths are a part of the space, or as large as the content.
fn run_trees(seeds: std::ops::Range<u64>, choices: Choices, symbolic: bool, parts: bool) {
    let mut failures = Vec::new();
    let count = seeds.end - seeds.start;
    for seed in seeds {
        let mut tree = random_tree_by_size(seed, choices);
        if parts {
            add_parts(&mut tree, seed);
            for style in tree.nodes.iter_mut().map(|node| &mut node.style) {
                // The prover takes such limits of heights for anything.
                style.min_height = Limit::px(style.min_height.length());
                style.max_height = Limit::px(style.max_height.length());
            }
        }
        for (at, node) in tree.nodes.iter_mut().enumerate() {
            let is_even = (seed + at as u64).is_multiple_of(2);
            node.style.beside = node.kind == Some(NodeKind::Layer) && is_even;
            if node.kind == Some(NodeKind::Canvas) && is_even {
                node.kind = Some(NodeKind::SceneView);
            }
            // Every other tree has nodes with a direction of their own.
            let number = (seed / 2 + at as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32;
            if !seed.is_multiple_of(2) && number.is_multiple_of(4) {
                node.rtl = Some(number.is_multiple_of(8));
                tree.turns = true;
            }
        }
        let width = [0.0, 120.0, 320.0, 333.0, 800.0][seed as usize % 5];
        let height = [600.0, 200.0, 50.0][seed as usize % 3];
        if let Err(text) = check(&tree, Size::new(width, height), symbolic, seed) {
            failures.push(text);
        }
    }
    if !failures.is_empty() {
        failures.sort_by_key(String::len);
        let shown = failures.iter().take(4).cloned().collect::<Vec<_>>();
        panic!(
            "{} of {count} trees fail\n{}",
            failures.len(),
            shown.join("\n")
        );
    }
}

fn seeds(default: u64) -> std::ops::Range<u64> {
    let count = std::env::var("MOSAIC_PROVE_SEEDS").ok();
    0..count.and_then(|n| n.parse().ok()).unwrap_or(default)
}

#[test]
fn known_trees_are_contained() {
    let choices = Choices {
        depth: 5,
        nodes: 24,
        programs: true,
        layers: true,
        grids: false,
    };
    run(seeds(1500), choices, false);
}

#[test]
fn trees_with_limits_in_percent_are_contained() {
    let choices = Choices {
        depth: 5,
        nodes: 24,
        programs: true,
        layers: true,
        grids: true,
    };
    run_trees(seeds(1500), choices, false, true);
}

#[test]
fn limits_in_percent_with_unknown_texts_and_window_are_contained() {
    let choices = Choices {
        depth: 4,
        nodes: 12,
        programs: true,
        layers: true,
        grids: false,
    };
    run_trees(seeds(600), choices, true, true);
}

#[test]
fn known_grids_are_contained() {
    let choices = Choices {
        depth: 4,
        nodes: 20,
        programs: true,
        layers: false,
        grids: true,
    };
    run(seeds(1500), choices, false);
}

#[test]
fn grids_with_unknown_texts_and_window_are_contained() {
    let choices = Choices {
        depth: 3,
        nodes: 12,
        programs: true,
        layers: false,
        grids: true,
    };
    run(seeds(600), choices, true);
}

#[test]
fn trees_with_unknown_texts_and_window_are_contained() {
    let choices = Choices {
        depth: 4,
        nodes: 12,
        programs: true,
        layers: true,
        grids: false,
    };
    run(seeds(600), choices, true);
}
