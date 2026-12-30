//! Random trees in Chromium, against `mosaic_layout`.

use mosaic_abi::{Anchor, Extent, NodeKind, PropId, Sticky};
use mosaic_js::css::{Options, Static, page};
use mosaic_layout::{LayoutStyle, Limit, Size};

use super::trees::{Arena, Choices, Rng, add_parts, random_tree};
use super::{browser, expected, style};

/// Makes some views inside scrolls stick, but none inside another one that does.
fn add_sticky(arena: &mut Arena, rng: &mut Rng) {
    // Whether a view is in a scroll, and whether it sticks or something around it does.
    let mut known: Vec<(bool, bool)> = Vec::new();
    for id in 0..arena.nodes.len() {
        let parent = arena.nodes[id].parent.map(|p| p as usize);
        let inside =
            parent.is_some_and(|p| known[p].0 || arena.nodes[p].kind == Some(NodeKind::Scroll));
        let mut sticks = parent.is_some_and(|p| known[p].1);
        if inside && !sticks && rng.chance(30) {
            let edges = [
                Sticky::Top,
                Sticky::Top,
                Sticky::Bottom,
                Sticky::Start,
                Sticky::End,
            ];
            arena.nodes[id].style.sticky = rng.pick(&edges);
            sticks = true;
        }
        known.push((inside, sticks));
    }
}

/// A tree whose root is sometimes a layer.
fn tree(seed: u64) -> Arena {
    let choices = Choices {
        depth: 6,
        nodes: 60,
        programs: false,
        layers: false,
        grids: seed % 3 == 1,
    };
    let mut arena = random_tree(seed, choices);
    if seed % 5 == 4 {
        add_parts(&mut arena, seed);
    }
    if seed % 2 == 1 {
        add_sticky(&mut arena, &mut Rng(!seed));
    }
    if seed % 8 == 7 && arena.nodes[0].kind == Some(NodeKind::Column) {
        let root = &mut arena.nodes[0];
        root.kind = Some(NodeKind::Layer);
        root.style.align_self = None;
        root.style.gap = Rng(seed).pick(&[0.0, 8.0, 24.0]);
    }
    for id in 0..arena.nodes.len() {
        leave_out(&mut arena, id);
    }
    let shares: Vec<bool> = (0..arena.nodes.len())
        .map(|id| shares_height(&arena, id))
        .collect();
    for (node, shares) in arena.nodes.iter_mut().zip(shares) {
        // Without children it would stand on the inner edge of its padding, and it has nothing to cut.
        let is_empty = node.children.is_empty() && node.kind != Some(NodeKind::Text);
        node.style.clip &= !is_empty && !shares;
        // Lines that end where the text says so, because its letters have no width here.
        if node.one_line.is_some() {
            node.words.widths = vec![1e5; node.words.widths.len().max(1)];
            (node.words.height, node.words.ascent) = (LINE, LINE / 2.0);
            node.one_line = Some(LINE);
        }
    }
    arena
}

/// Takes limits out that CSS can't say in this place. "Where a browser differs" in `docs/design/css-mapping.md` has what comes of them instead.
fn leave_out(arena: &mut Arena, id: usize) {
    let is_own = |extent: Extent| matches!(extent, Extent::Auto | Extent::Hug);
    let depends = height_depends(arena, id);
    let is_squeezed = arena.nodes[id].parent.is_some_and(|parent| {
        let kind = arena.nodes[parent as usize].kind;
        matches!(kind, Some(NodeKind::Row | NodeKind::Flow)) && can_be_squeezed(arena, parent)
    });
    let node = &mut arena.nodes[id];
    let is_image = node.kind == Some(NodeKind::Image);
    let style = &mut node.style;
    let heights = |style: &mut LayoutStyle, is_out: &dyn Fn(Limit) -> bool| {
        for limit in [&mut style.min_height, &mut style.max_height] {
            if is_out(*limit) {
                *limit = Limit::NONE;
            }
        }
    };
    // CSS takes a limit in percent through the ratio, and the width is another one then.
    if (is_image || style.aspect > 0.0) && !matches!(style.width, Extent::Px(_)) {
        heights(style, &|limit| limit.as_part().is_some());
    }
    // A browser asks such a view in a row for its natural width, and forgets how narrow it can be.
    if is_squeezed
        && !matches!(style.width, Extent::Auto | Extent::Hug | Extent::Fill(_))
        && style.min_width.is_hug()
    {
        style.min_width = Limit::NONE;
    }
    // The height of the content would depend on itself.
    if depends {
        heights(style, &Limit::is_hug);
    }
    // The width says how high the picture is, but a browser takes the width from the height first.
    let has_width = style.min_width.is_set() || style.max_width.is_set();
    if is_image && has_width && is_own(style.width) && matches!(style.height, Extent::Px(_)) {
        heights(style, &Limit::is_hug);
    }
    if node.kind != Some(NodeKind::Box) || node.children.len() < 2 {
        return;
    }
    // What fills a box has no say in how large it is, except in CSS with such limits.
    for child in node.children.clone() {
        let style = &mut arena.nodes[child as usize].style;
        let fills = |extent| style.fill > 0.0 || matches!(extent, Extent::Auto | Extent::Fill(_));
        let is_more = |limit: Limit| limit.as_part().is_some_and(|part| part > 1.0);
        let (fills_x, fills_y) = (fills(style.width), fills(style.height));
        for (fills, least, most) in [
            (fills_x, &mut style.min_width, &mut style.max_width),
            (fills_y, &mut style.min_height, &mut style.max_height),
        ] {
            if fills && most.is_hug() {
                *most = Limit::NONE;
            }
            if fills && is_more(*least) {
                *least = Limit::NONE;
            }
        }
    }
}

/// Whether a view can be asked for its natural width and then get less than that.
fn can_be_squeezed(arena: &Arena, id: u32) -> bool {
    let node = &arena.nodes[id as usize];
    let style = &node.style;
    match style.width {
        Extent::Px(_) if style.fill == 0.0 => false,
        Extent::Ratio(_) => true,
        _ if style.max_width.is_set() => true,
        _ => node
            .parent
            .is_some_and(|parent| can_be_squeezed(arena, parent)),
    }
}

/// Whether the height of something in a view is a part of the height of the view.
fn height_depends(arena: &Arena, id: usize) -> bool {
    let node = &arena.nodes[id];
    let is_column = node.kind == Some(NodeKind::Column);
    let mut shares = Vec::new();
    for child in &node.children {
        let style = &arena.nodes[*child as usize].style;
        let has_part = [style.min_height, style.max_height]
            .iter()
            .any(|limit| limit.as_part().is_some());
        if has_part || matches!(style.height, Extent::Ratio(_)) {
            return true;
        }
        match style.height {
            _ if style.fill > 0.0 => shares.push(style.fill),
            Extent::Fill(weight) => shares.push(weight),
            _ => {}
        }
        let is_given = matches!(style.height, Extent::Px(_)) && style.fill == 0.0;
        if !is_given && height_depends(arena, *child as usize) {
            return true;
        }
    }
    is_column && (shares.len() > 1 || shares.iter().any(|weight| *weight < 1.0))
}

/// The views as they are in the document.
fn in_order(arena: &Arena, id: u32) -> Vec<u32> {
    let children = arena.nodes[id as usize].children.iter();
    let inside = children.flat_map(|&child| in_order(arena, child));
    std::iter::once(id).chain(inside).collect()
}

/// How high a line of a field is.
const LINE: f32 = 20.0;

/// Whether the height of something in a view can follow from the height of the view in a way that takes the view one element where it cuts. Then views
/// further out count the least width of its content.
fn shares_height(arena: &Arena, id: usize) -> bool {
    let (mut parts, mut shares) = (0, Vec::new());
    let mut stack = arena.nodes[id].children.clone();
    while let Some(id) = stack.pop() {
        let node = &arena.nodes[id as usize];
        let limits = [node.style.min_height, node.style.max_height];
        let is_part = matches!(node.style.height, Extent::Ratio(_));
        parts += usize::from(is_part || limits.iter().any(|limit| limit.as_part().is_some()));
        if let Extent::Fill(weight) = node.style.height {
            shares.push(weight);
        }
        shares.extend(Some(node.style.fill).filter(|weight| *weight > 0.0));
        stack.extend(&node.children);
    }
    parts > 0 || shares.len() > 1 || shares.iter().any(|weight| *weight < 1.0)
}

/// The document around pages: text is made of boxes, and each tree has a window of its own, for which the script sets the size.
pub const HEAD: &str = "<!doctype html><meta charset=utf-8><style>\n";
pub const WINDOWS: &str = "
body{margin:0;font-size:0;line-height:0;word-spacing:4px;letter-spacing:0}
.window{position:absolute;left:0;top:0}
.window i{display:inline-block}
.window [data-v=Layer]{position:absolute;inset-inline-start:60px;inset-block-start:30px}
input{height:20px;font-size:0}
[data-v=TextInput]{line-height:20px}
textarea{font-size:0;resize:none}
</style>\n";

#[test]
fn boxes_are_where_the_engine_puts_them() {
    if !browser::is_there() {
        return;
    }
    let first = browser::setting("MOSAIC_SEED", 0);
    let count = browser::setting("MOSAIC_TREES", 3000);
    let folder = browser::folder("css_boxes");
    let per_page = 50;
    for start in (first..first + count).step_by(per_page) {
        let seeds = start..(start + per_page as u64).min(first + count);
        let mut arenas: Vec<(u64, Arena)> = seeds.map(|seed| (seed, tree(seed))).collect();
        let mut rngs: Vec<Rng> = arenas.iter().map(|(seed, _)| Rng(seed ^ 0x5eed)).collect();
        let mut roots: Vec<Static> = Vec::new();
        let mut gaps: Vec<Size> = Vec::new();
        for ((_, arena), rng) in arenas.iter_mut().zip(&mut rngs) {
            let mut root = style::tree(arena, 0);
            let mut around = Size::default();
            if root.kind == NodeKind::Layer {
                let gap = arena.nodes[0].style.gap;
                let (anchor, x, y) = rng.pick(&[
                    (Anchor::Window, 2.0, 2.0),
                    (Anchor::WindowTop, 0.0, 1.0),
                    (Anchor::WindowEnd, 1.0, 0.0),
                    (Anchor::WindowTopEnd, 1.0, 1.0),
                    (Anchor::WindowBottomStart, 1.0, 1.0),
                    (Anchor::Below, 0.0, 0.0),
                ]);
                around = Size::new(gap * x, gap * y);
                arena.nodes[0].style.beside = anchor == Anchor::Below;
                let anchor = style::value(&style::variant(anchor as u32, vec![]));
                root.style.base.push((PropId::Anchor, anchor));
            }
            roots.push(root);
            gaps.push(around);
        }
        let options = Options {
            is_readable: start % 100 == 0,
            can_mirror: true,
            ..Options::default()
        };
        let (css, pages) = page(&roots, options);
        let mut html = format!("{HEAD}{css}{WINDOWS}");
        let mut all = Vec::new();
        for (i, (seed, arena)) in arenas.iter().enumerate() {
            let rng = &mut rngs[i];
            let rtl = rng.chance(25);
            let direction = if rtl { " dir=rtl" } else { "" };
            html += &format!(
                "<div class=\"window C\" data-seed={seed}{direction}>{}</div>\n",
                pages[i]
            );
            let sizes: [Size; 3] = std::array::from_fn(|_| {
                Size::new(
                    rng.pick(&[80.0, 150.0, 240.0, 333.0, 480.0, 750.0, 1200.0]),
                    rng.pick(&[60.0, 200.0, 401.0, 800.0]),
                )
            });
            let windows = expected::windows(arena, &sizes, gaps[i], rtl, rng);
            let said: Vec<String> = in_order(arena, 0)
                .iter()
                .map(|id| format!("\"{}\"", style::said(&arena.nodes[*id as usize])))
                .collect();
            let said = said.join(",");
            all.push(format!(
                "{{\"seed\":{seed},\"windows\":{windows},\"said\":[{said}]}}"
            ));
        }
        let all = all.join(",");
        html += &format!("<script type=\"application/json\" id=\"expected\">[{all}]</script>\n");
        std::fs::write(folder.join(format!("trees-{start}.html")), html).expect("a page");
    }
    print!("{}", browser::run(&folder, "boxes.js"));
    let _ = std::fs::remove_dir_all(&folder);
}

/// Values that say the same in another way are the same rule, and nothing depends on the order of hash maps.
#[test]
fn the_same_views_give_the_same_text() {
    let make = || {
        let roots: Vec<Static> = (0..40).map(|seed| style::tree(&tree(seed), 0)).collect();
        page(&roots, Options::default())
    };
    let first = make();
    assert!(first.0.len() > 1000, "{}", first.0);
    assert!((0..3).all(|_| make() == first));
}
