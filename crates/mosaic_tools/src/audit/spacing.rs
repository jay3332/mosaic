//! More space between lines, letters, words and paragraphs, as 1.4.12 has it.

use std::rc::Rc;

use mosaic_abi::{Extent, NodeKind, PropId};
use mosaic_scene::{Font, NodeId, Scene, Size, StyleDef, StyleId, StyleValue, Value};

use super::views::inside;
use crate::stage::Stage;

/// Times the size of the letters.
const LINE: f32 = 1.5;
const LETTER: f32 = 0.12;
const WORD: f32 = 0.16;
const PARAGRAPH: f32 = 2.0;

/// What the program shows because of the new sizes gets the space too, but not without end.
const ROUNDS: usize = 3;

/// The texts of a window that have more space, each with the style that gives it to them.
type Widened = Vec<(NodeId, StyleId)>;

/// Gives all texts of all windows at least that much space. Only texts change, and no size that the program takes from a font, just as if a
/// person had done it. The answer is for [`tighten`].
pub(super) fn widen(stage: &mut Stage) -> Vec<Widened> {
    let mut done: Vec<Widened> = stage.windows().iter().map(|_| Vec::new()).collect();
    for _ in 0..ROUNDS {
        let mut has_new = false;
        for (window, done) in stage.windows().into_iter().zip(&mut done) {
            stage.session().use_window(window);
            has_new |= widen_window(stage, done);
        }
        if !has_new {
            break;
        }
        look_again(stage);
    }
    done
}

/// Takes that space away again. False if something else has changed the texts since then.
pub(super) fn tighten(stage: &mut Stage, widened: &[Widened]) -> bool {
    let mut is_done = true;
    for (window, texts) in stage.windows().into_iter().zip(widened) {
        stage.session().use_window(window);
        let scene = stage.session().scene();
        for (node, style) in texts {
            // One that is gone has taken its style along.
            is_done &= scene.kind(*node).is_none() || scene.remove_layer(*node, *style);
        }
    }
    look_again(stage);
    is_done
}

/// Input is what makes a window look again.
fn look_again(stage: &mut Stage) {
    let size = stage.session().scene().window_size();
    stage.session().resize(size);
    stage.refit();
}

/// False if there was no text without the space.
fn widen_window(stage: &mut Stage, done: &mut Widened) -> bool {
    let scene = stage.session().scene();
    let has_font = |node: &NodeId| {
        matches!(
            scene.kind(*node),
            Some(NodeKind::Text | NodeKind::Span | NodeKind::TextInput)
        )
    };
    let all = inside(scene, scene.root(), &[]).into_iter();
    let new: Vec<(NodeId, Rc<Font>)> = all
        .filter(|node| has_font(node) && !done.iter().any(|(known, _)| known == node))
        .filter_map(|node| match scene.prop(node, PropId::Font) {
            Value::Font(font) => Some((node, font)),
            _ => None,
        })
        .collect();
    let mut styles: Vec<(Rc<Font>, StyleId)> = Vec::new();
    let paragraphs: Vec<NodeId> = new
        .iter()
        .filter(|(node, font)| is_paragraph(scene, *node, font))
        .map(|(node, _)| *node)
        .collect();
    for (node, font) in &new {
        let known = styles.iter().find(|(other, _)| other == font);
        let style = known.map(|(_, style)| *style).unwrap_or_else(|| {
            let wide = Font {
                line: font.line.max(font.size * LINE),
                tracking: font.tracking.max(font.size * LETTER),
                words: font.size * WORD,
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
        done.push((*node, style));
        if paragraphs.contains(node) {
            let pad = match scene.prop(*node, PropId::PadBottom) {
                Value::F32(pad) => pad,
                _ => 0.0,
            };
            // A text has no space outside of its box.
            let space = StyleValue::Const(Value::F32(pad + font.size * PARAGRAPH));
            let below = scene.define_style(StyleDef {
                base: vec![(PropId::PadBottom, space)],
                rules: Vec::new(),
            });
            scene.add_layer(*node, below);
            done.push((*node, below));
        }
    }
    !new.is_empty()
}

/// Whether a text has several lines, as high as they are, and something comes after it in a column. Labels are no paragraphs.
fn is_paragraph(scene: &Scene, node: NodeId, font: &Font) -> bool {
    let is_high = |(_, size): (_, Size)| size.height > font.line * 1.5;
    let height = scene.prop(node, PropId::Height);
    let is_free = matches!(height, Value::Extent(Extent::Auto | Extent::Hug));
    let is_followed = scene.parent(node).is_some_and(|outer| {
        scene.kind(outer) == Some(NodeKind::Column) && scene.children(outer).last() != Some(node)
    });
    scene.kind(node) == Some(NodeKind::Text)
        && is_free
        && is_followed
        && scene.rect(node).is_some_and(is_high)
}
