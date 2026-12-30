//! More space between lines and letters, as 1.4.12 has it. Space between words and paragraphs needs something that the scene doesn't have.

use std::rc::Rc;

use mosaic_abi::{NodeKind, PropId};
use mosaic_scene::{Font, NodeId, StyleDef, StyleId, StyleValue, Value};

use super::views::inside;
use crate::stage::Stage;

/// Times the size of the letters.
const LINE: f32 = 1.5;
const LETTER: f32 = 0.12;

/// What the program shows because of the new sizes gets the space too, but not without end.
const ROUNDS: usize = 3;

/// Gives all texts of all windows at least that much space. Only texts change, and no size that the program takes from a font, just as if a
/// person had done it.
pub(super) fn widen(stage: &mut Stage) {
    let mut done: Vec<Vec<NodeId>> = stage.windows().iter().map(|_| Vec::new()).collect();
    for _ in 0..ROUNDS {
        let mut has_new = false;
        for (window, done) in stage.windows().into_iter().zip(&mut done) {
            stage.session().use_window(window);
            has_new |= widen_window(stage, done);
        }
        if !has_new {
            break;
        }
        // Input is what makes a window look again.
        let size = stage.session().scene().window_size();
        stage.session().resize(size);
        stage.refit();
    }
}

/// False if there was no text without the space.
fn widen_window(stage: &mut Stage, done: &mut Vec<NodeId>) -> bool {
    let scene = stage.session().scene();
    let has_font = |node: &NodeId| {
        matches!(
            scene.kind(*node),
            Some(NodeKind::Text | NodeKind::Span | NodeKind::TextInput)
        )
    };
    let all = inside(scene, scene.root(), &[]).into_iter();
    let new: Vec<(NodeId, Rc<Font>)> = all
        .filter(|node| has_font(node) && !done.contains(node))
        .filter_map(|node| match scene.prop(node, PropId::Font) {
            Value::Font(font) => Some((node, font)),
            _ => None,
        })
        .collect();
    let mut styles: Vec<(Rc<Font>, StyleId)> = Vec::new();
    for (node, font) in &new {
        done.push(*node);
        let known = styles.iter().find(|(other, _)| other == font);
        let style = known.map(|(_, style)| *style).unwrap_or_else(|| {
            let wide = Font {
                line: font.line.max(font.size * LINE),
                tracking: font.tracking.max(font.size * LETTER),
                ..(**font).clone()
            };
            let value = StyleValue::Const(Value::Font(Rc::new(wide)));
            let style = scene.define_style(StyleDef {
                base: vec![(PropId::Font, value)],
                rules: Vec::new(),
            });
            styles.push((font.clone(), style));
            style
        });
        scene.add_layer(*node, style);
    }
    !new.is_empty()
}
