//! Random trees in Chromium, against `mosaic_layout`.

use mosaic_abi::{Anchor, NodeKind, PropId, Sticky};
use mosaic_js::css::{Options, Static, page};
use mosaic_layout::Size;

use super::trees::{Arena, Choices, Rng, random_tree};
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
    if seed % 2 == 1 {
        add_sticky(&mut arena, &mut Rng(!seed));
    }
    if seed % 8 == 7 && arena.nodes[0].kind == Some(NodeKind::Column) {
        let root = &mut arena.nodes[0];
        root.kind = Some(NodeKind::Layer);
        root.style.align_self = None;
        root.style.gap = Rng(seed).pick(&[0.0, 8.0, 24.0]);
    }
    arena
}

/// The document around pages: text is made of boxes, and each tree has a window of its own, for which the script sets the size.
pub const HEAD: &str = "<!doctype html><meta charset=utf-8><style>\n";
pub const WINDOWS: &str = "
body{margin:0;font-size:0;line-height:0;word-spacing:4px;letter-spacing:0}
.window{position:absolute;left:0;top:0}
.window i{display:inline-block}
.window [data-v=Layer]{position:absolute;inset-inline-start:60px;inset-block-start:30px}
input{height:20px;font-size:0}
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
        let arenas: Vec<(u64, Arena)> = seeds.map(|seed| (seed, tree(seed))).collect();
        let mut rngs: Vec<Rng> = arenas.iter().map(|(seed, _)| Rng(seed ^ 0x5eed)).collect();
        let mut roots: Vec<Static> = Vec::new();
        let mut gaps: Vec<Size> = Vec::new();
        for ((_, arena), rng) in arenas.iter().zip(&mut rngs) {
            let mut root = style::tree(arena, 0);
            let mut around = Size::default();
            if root.kind == NodeKind::Layer {
                let gap = arena.nodes[0].style.gap;
                let (anchor, x, y) = rng.pick(&[
                    (Anchor::Window, 2.0, 2.0),
                    (Anchor::WindowTop, 0.0, 1.0),
                    (Anchor::WindowEnd, 1.0, 0.0),
                    (Anchor::WindowTopEnd, 1.0, 1.0),
                    (Anchor::Below, 0.0, 0.0),
                ]);
                around = Size::new(gap * x, gap * y);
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
            all.push(format!("{{\"seed\":{seed},\"windows\":{windows}}}"));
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
