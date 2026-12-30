//! Whether a window says something.

use std::borrow::Cow;

use mosaic_abi::PropId;
use mosaic_scene::{NodeId, Scene};

use super::text::text;
use super::tree::{Item, items, string};
use crate::runtime::{HIDDEN, is_secret};

/// What came of looking for a text.
pub(crate) struct Said {
    pub is_there: bool,
    /// The view that says it. Nothing if only several say it together, such as `3` and `cards`.
    pub view: Option<NodeId>,
    /// How many items were looked at.
    pub looked_at: usize,
}

/// Looks for a text in all that people can see or hear. `tell` is what others may hear of what a view says.
pub(crate) fn says(scene: &Scene, wanted: &str, tell: &dyn Fn(&str) -> Cow<'_, str>) -> Said {
    let items = items(scene);
    let has_it = |text: &str| !text.is_empty() && tell(text).contains(wanted);
    let says = |item: &&Item| {
        let is_secret = is_secret(scene, item.node);
        has_it(&item.label)
            || !is_secret && has_it(&item.value)
            || item.value.is_empty() && has_it(&string(scene, item.node, PropId::Placeholder))
    };
    // What is around it has the texts of all that is inside, so the last one is the view itself.
    let first = items.iter().position(|item| says(&item));
    let view = first.map(|first| {
        let depth = items[first].depth;
        let inside = items[first + 1..].iter();
        let inside = inside.take_while(|item| item.depth > depth);
        inside.filter(says).last().unwrap_or(&items[first])
    });
    // What a field hides isn't told either, and there are as many dots as letters.
    let dots = items.iter().filter(|item| is_secret(scene, item.node));
    let dots = dots.map(|item| item.value.as_str());
    let all = dots
        .filter(|dots| !dots.is_empty())
        .fold(tell(&text(scene, None)).into_owned(), |all, dots| {
            all.replace(dots, HIDDEN)
        });
    Said {
        is_there: view.is_some() || all.contains(wanted),
        view: view.map(|item| item.node),
        looked_at: items.len(),
    }
}
