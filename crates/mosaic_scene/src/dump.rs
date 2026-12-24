//! The scene as text, for tools and tests.
//!
//! So far this is one line per node with its kind, box and text.

use std::fmt::Write;

use crate::node::{Content, Flags};
use crate::{NodeId, Scene};

impl Scene {
    /// Everything inside a node, one line for each, indented. Boxes are `width x height at x, y` in px of the window.
    pub fn dump(&self, node: NodeId) -> String {
        let mut out = String::new();
        let mut work: Vec<(u32, usize)> = Vec::new();
        work.extend(self.nodes.find(node).map(|ix| (ix, 0)));
        while let Some((ix, depth)) = work.pop() {
            let node = &self.nodes[ix];
            let _ = write!(out, "{:1$}{2}", "", depth * 2, node.kind.name());
            if node.has(Flags::ATTACHED)
                && let Some((at, size)) = self.rect(self.nodes.id(ix))
            {
                let (w, h) = (size.width, size.height);
                let _ = write!(out, " {w}x{h} at {}, {}", at.x, at.y);
            }
            let text = match &node.content {
                Content::Text(text) => &text.text,
                Content::Span(span) => &span.text,
                Content::Input(input) => &input.value,
                _ => "",
            };
            if !text.is_empty() {
                let _ = write!(out, " {text:?}");
            }
            out.push('\n');
            work.extend(
                node.children
                    .as_slice()
                    .iter()
                    .rev()
                    .map(|&c| (c, depth + 1)),
            );
        }
        out
    }
}
