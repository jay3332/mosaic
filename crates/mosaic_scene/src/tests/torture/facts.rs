//! What has to be true of a scene after every frame, and the same views in a new scene.

use mosaic_abi::{Interaction, NodeKind, PropId, Sticky};

use super::made::{self, Made};
use super::program::Program;
use crate::geometry::When;
use crate::node::{Content, Flags, LIFTED, bit};
use crate::{Checks, ImageRef, NodeId, Scene};

macro_rules! check {
    ($that:expr, $($what:tt)*) => {
        if !$that {
            return Err(format!($($what)*));
        }
    };
}

/// All nodes that can be reached from one.
fn reachable(scene: &Scene, from: u32) -> Vec<u32> {
    let mut all = vec![from];
    let mut at = 0;
    while at < all.len() {
        all.extend_from_slice(scene.nodes.children(all[at]));
        at += 1;
    }
    all
}

/// What is true of the tree and the lists of nodes with something special at any time.
pub(super) fn of_tree(scene: &Scene, program: &Program) -> Result<(), String> {
    let nodes = &scene.nodes;
    let count = nodes.slots();
    let mut seen = vec![false; count];
    let inside = reachable(scene, scene.root);
    for &ix in &inside {
        check!(!seen[ix as usize], "{ix} is in two places");
        seen[ix as usize] = true;
        check!(nodes[ix].has(Flags::ALIVE), "{ix} is in the tree but gone");
        check!(nodes[ix].has(Flags::ATTACHED), "{ix} isn't attached");
    }
    for &node in &program.loose {
        let Some(ix) = nodes.find(node) else {
            return Err(format!("{node:?} is lost"));
        };
        for ix in reachable(scene, ix) {
            check!(!seen[ix as usize], "{ix} is in two places");
            seen[ix as usize] = true;
            check!(!nodes[ix].has(Flags::ATTACHED), "{ix} is attached");
        }
    }
    for ix in nodes.alive() {
        check!(seen[ix as usize], "{ix} is in no tree");
        for &child in nodes.children(ix) {
            check!(
                nodes.parent(child) == Some(ix),
                "{child} has another parent"
            );
        }
        let id = nodes.id(ix);
        let leaves = nodes.find(id).is_none();
        let known = ix == scene.root || program.made.contains_key(&id);
        check!(
            known != leaves,
            "{id:?} is known: {known}, leaves: {leaves}"
        );
    }
    for node in program.made.keys() {
        check!(scene.is_alive(*node), "{node:?} is gone");
    }

    let list = |name: &str, list: &[u32], is: &dyn Fn(u32) -> bool| {
        let mut there: Vec<u32> = list.to_vec();
        there.retain(|&ix| nodes[ix].has(Flags::ATTACHED) && is(ix));
        let mut wanted: Vec<u32> = inside.iter().copied().filter(|&ix| is(ix)).collect();
        there.sort_unstable();
        wanted.sort_unstable();
        check!(there == wanted, "{name} are {there:?} and not {wanted:?}");
        Ok(())
    };
    list("layers", &scene.layers, &|ix| {
        nodes[ix].kind == NodeKind::Layer
    })?;
    list("scrolls", &scene.scrolls, &|ix| {
        nodes[ix].kind == NodeKind::Scroll
    })?;
    list("lazies", &scene.lazies, &|ix| nodes[ix].lazy().is_some())?;
    list("stickies", &scene.stickies, &|ix| {
        nodes[ix].has(Flags::STICKY)
    })?;
    list("backdrops", &scene.backdrops, &|ix| {
        nodes[ix].has(Flags::BACKDROP)
    })?;
    let layers: Vec<u32> = scene.layers_in_order().collect();
    for (at, &ix) in layers.iter().enumerate() {
        let around = nodes.parent(ix).and_then(|parent| scene.layer_of(parent));
        if let Some(around) = around {
            check!(layers[..at].contains(&around), "{ix} is below {around}");
        }
    }
    let sorted = layers.is_sorted_by_key(|&ix| scene.z_of_layer(ix));
    check!(
        sorted || !scene.is_settled(),
        "layers aren't in the order of `z`"
    );
    Ok(())
}

/// What is true after a frame.
pub(super) fn of_frame(scene: &Scene, program: &Program) -> Result<(), String> {
    of_tree(scene, program)?;
    let nodes = &scene.nodes;
    check!(scene.old.is_empty(), "something old is left");
    check!(scene.repaint.is_empty(), "something isn't painted");
    let settled = scene.is_settled();
    for ix in nodes.alive() {
        let node = &nodes[ix];
        if !node.has(Flags::ATTACHED) {
            continue;
        }
        let queued = Flags::STYLE_QUEUED.and(Flags::LAYOUT_QUEUED);
        check!(!settled || !node.any(queued), "{ix} still waits");
        let painted = Flags::PAINT_QUEUED
            .and(Flags::OLD)
            .and(Flags::REPAINT)
            .and(Flags::MOVED)
            .and(Flags::FRESH);
        check!(!node.any(painted), "{ix} isn't painted: {:x}", node.flags.0);
        let r = node.rect();
        let numbers = [r.x, r.y, r.width, r.height];
        check!(numbers.iter().all(|v| v.is_finite()), "box of {ix}: {r:?}");
        check!(r.width >= 0.0 && r.height >= 0.0, "box of {ix}: {r:?}");
        if settled {
            let sticky = node.layout.sticky != Sticky::Off;
            check!(node.has(Flags::STICKY) == sticky, "{ix} sticks: {sticky}");
        }
        if let Some(scroll) = node.scroll() {
            let clamped = scroll.clamped(scroll.offset, node.is_rtl());
            check!(clamped == scroll.offset, "{ix} is scrolled to {scroll:?}");
        }
    }
    of_input(scene, program)
}

fn of_input(scene: &Scene, program: &Program) -> Result<(), String> {
    let mine = bit(Interaction::Hovered)
        | bit(Interaction::Pressed)
        | bit(Interaction::Focused)
        | bit(Interaction::FocusVisible)
        | bit(Interaction::Carried)
        | bit(Interaction::Targeted)
        | LIFTED;
    for ix in scene.nodes.alive() {
        let node = &scene.nodes[ix];
        let wanted = match scene.there(scene.nodes.id(ix)) {
            Some(_) => scene.expected_state(ix),
            None => 0,
        };
        let found = node.state & mine;
        // What was taken out and put back while pictures were asked for has it again in the next frame.
        check!(
            found == wanted || found == 0 && !scene.is_settled(),
            "state of {:?} is {found:b} and not {wanted:b}",
            scene.nodes.id(ix)
        );
    }
    if let Some(node) = scene.focused() {
        check!(scene.is_alive(node), "{node:?} is gone and has the focus");
        check!(program.is_in_window(scene, node), "{node:?} has the focus");
        check!(
            !scene.is(node, Interaction::Disabled),
            "{node:?} is disabled and has the focus"
        );
    }
    Ok(())
}

/// What is true when nothing moves anymore.
pub(super) fn of_rest(scene: &mut Scene, program: &Program) -> Result<(), String> {
    of_frame(scene, program)?;
    check!(scene.is_settled(), "isn't settled");
    let kept = scene.kept_motions();
    check!(kept.is_empty(), "kept for motions: {kept:?}");
    check!(scene.is_at_rest(), "something moves");
    for ix in scene.nodes.alive() {
        let node = &scene.nodes[ix];
        check!(!node.has(Flags::LEAVING), "{ix} doesn't go");
        let waits = node.has(Flags::HAS_LEAVING) && node.has(Flags::ATTACHED);
        check!(!waits, "{ix} waits for a child");
    }
    if !program.any {
        let mut hovered = scene.fresh_hover().unwrap_or_default();
        hovered.retain(|node| {
            let made = program.made.get(node);
            made.is_some_and(|made| made.events.contains(&mosaic_abi::EventId::Hover))
        });
        hovered.sort();
        let believes = program.believes(false);
        let known = hovered.iter().all(|node| believes.contains(node));
        check!(
            known && believes.len() == hovered.len(),
            "{hovered:?} are hovered, and the program knows of {believes:?}"
        );
    }
    let focused: Vec<NodeId> = program.believes(true);
    for &node in &focused {
        // What is around a view that is gone hears `blur` only when the focus goes elsewhere.
        let waits = scene.waits_for_blur(node);
        check!(
            waits || scene.is(node, Interaction::Focused),
            "{node:?} believes to have the focus"
        );
    }
    // These look at everything, and nothing may break on it.
    let _ = scene.problems(Checks::default());
    let _ = scene.dump(scene.root());
    Ok(())
}

/// The same views in a new scene, and which is which. `None` if that can't look the same, because what is there has a
/// history.
pub(super) fn again(
    scene: &mut Scene,
    program: &Program,
    fonts: mosaic_text::FontDb,
) -> Option<(Scene, Vec<(NodeId, NodeId)>)> {
    if scene.pictures.some_stay() {
        return None;
    }
    let mut new = Scene::new(fonts);
    new.set_still(true);
    for (_, tokens, dark) in &program.themes {
        new.define_theme(tokens.clone(), *dark);
    }
    new.set_theme(program.tokens.clone(), program.dark);
    new.set_rtl(scene.rtl);
    new.set_reduced_motion(scene.reduced_motion);
    new.set_system(scene.system);
    new.backdrop = scene.backdrop;
    let own = new.define_style(made::window_style());
    new.add_layer(new.root(), own);
    let window = scene.window;
    new.resize(window.size, window.scale, window.insets);
    for (&image, picture) in &program.images {
        new.set_image(ImageRef(image), Some(picture.clone()));
    }

    let mut same = vec![(scene.root(), new.root())];
    let mut layers = Vec::new();
    let mut at = 0;
    while at < same.len() {
        let (old, parent) = same[at];
        at += 1;
        for child in scene.children(old).collect::<Vec<_>>() {
            let made: &Made = &program.made[&child];
            if made.items.is_some() {
                return None;
            }
            let node = made::put(&mut new, made, &program.styles, &program.themes);
            same.push((child, node));
            if made.kind == Some(NodeKind::Layer) {
                if matches!(scene.prop(child, PropId::Anchor), crate::Value::Enum(n)
                    if n == mosaic_abi::Anchor::Pointer as u8)
                {
                    return None;
                }
                layers.push((child, node));
            } else {
                new.insert(parent, node, None);
            }
        }
    }
    let find = |node: NodeId| same.iter().find(|(old, _)| *old == node).expect("made").1;
    let order: Vec<NodeId> = scene
        .layers_in_order()
        .map(|ix| scene.nodes.id(ix))
        .collect();
    for old in order {
        let parent = scene.parent(old).expect("a parent");
        let after = scene.children(parent).skip_while(|&n| n != old).skip(1);
        let there: Vec<NodeId> = new.children(find(parent)).collect();
        let before = after.map(find).find(|node| there.contains(node));
        new.insert(find(parent), find(old), before);
    }
    Some((new, same))
}

/// Gives the fields of a new scene the carets of the old one, and its scrolls the same places.
pub(super) fn copy_places(scene: &Scene, new: &mut Scene, same: &[(NodeId, NodeId)]) {
    for &(old, node) in same {
        let (Some(from), Some(to)) = (scene.nodes.find(old), new.nodes.find(node)) else {
            continue;
        };
        if let (Content::Input(from), Content::Input(input)) =
            (&scene.nodes[from].content, &mut new.nodes[to].content)
        {
            input.editor = None;
            if let Some(from) = &from.editor {
                let editor = input.editor.get_or_insert_default();
                editor.selection = from.selection;
                editor.offset = from.offset;
            }
            new.mark_paint(to, Flags::REPAINT);
        }
        if let Some((offset, _, _)) = scene.scroll_state(old) {
            new.scroll_to(node, offset);
        }
    }
}

/// Compares everything but pixels.
pub(super) fn compare(scene: &Scene, new: &Scene, same: &[(NodeId, NodeId)]) -> Result<(), String> {
    for &(old, node) in same {
        let (there, here) = (scene.rect(old), new.rect(node));
        check!(
            there == here,
            "box of {old:?} is {there:?} and not {here:?}"
        );
    }
    let (there, here) = (scene.dump(scene.root()), new.dump(new.root()));
    // Rules about its size say something else of a closed layer that was open before.
    let seen = |line: &str| match line.split_once(" closed") {
        Some((layer, _)) => layer.to_owned(),
        None => line.to_owned(),
    };
    if !there.lines().map(seen).eq(here.lines().map(seen)) {
        let mut lines = there.lines().zip(here.lines());
        let (there, here) = lines.find(|(a, b)| seen(a) != seen(b)).unwrap_or_default();
        return Err(format!("dump:\n{there}\nfrom scratch:\n{here}"));
    }
    let find = |node: NodeId| {
        let pair = same.iter().find(|(old, _)| *old == node);
        pair.map_or(node, |(_, new)| *new)
    };
    let (there, here) = (scene.access_tree(), new.access_tree());
    for item in &there.items {
        let mut item = item.clone();
        item.node = find(item.node);
        item.children
            .iter_mut()
            .for_each(|node| *node = find(*node));
        for node in [
            &mut item.parent,
            &mut item.labelled_by,
            &mut item.described_by,
            &mut item.controls,
            &mut item.active,
        ] {
            *node = node.map(find);
        }
        let new = here.get(item.node);
        check!(
            new == Some(&item),
            "access: {}",
            first_difference(&format!("{:?}", Some(&item)), &format!("{new:?}"))
        );
    }
    check!(
        there.items.len() == here.items.len(),
        "{} items and not {}",
        there.items.len(),
        here.items.len()
    );
    Ok(())
}

/// The first view that isn't on the same pixels in both scenes, to explain why the pictures differ.
pub(super) fn moved(scene: &Scene, new: &Scene, same: &[(NodeId, NodeId)]) -> String {
    let place = |scene: &Scene, node: NodeId| {
        let ix = scene.nodes.find(node)?;
        let window = scene.window.pixels();
        let found = scene.geometry().locate(ix, When::Now, window);
        let scroll = scene.scroll_state(node);
        let node = &scene.nodes[ix];
        let stuck = node.own.as_ref().map(|own| own.stuck);
        let look = (node.look.offset, node.look.scale);
        Some(format!("{found:?} {scroll:?} {stuck:?} {look:?}"))
    };
    for &(old, node) in same {
        let (there, here) = (place(scene, old), place(new, node));
        if there != here {
            return format!("{old:?} is at {there:?}\nand not {here:?}");
        }
    }
    String::from("all views are in the same places")
}

/// Two texts from a little before where they start to differ.
pub(super) fn first_difference(a: &str, b: &str) -> String {
    let at = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count();
    let near = |text: &str| {
        let text = String::from_utf8_lossy(&text.as_bytes()[at.saturating_sub(60)..]).into_owned();
        text.chars().take(200).collect::<String>()
    };
    format!("{}\nand not\n{}", near(a), near(b))
}

/// Whether there are boxes so large that not all of their pixels can be told apart. Then it matters for the edges of
/// what is turned which part of it is painted, and for sizes in which order numbers are added.
pub(super) fn is_enormous(scene: &Scene) -> bool {
    scene.nodes.alive().any(|ix| {
        let node = &scene.nodes[ix];
        let (r, scale) = (node.rect(), node.look.scale.abs());
        [
            r.x,
            r.y,
            r.width,
            r.height,
            r.width * scale,
            r.height * scale,
        ]
        .iter()
        .any(|v| v.abs() > 1e6)
    })
}
