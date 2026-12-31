//! Themes: tables with the values of tokens. The window has one, and parts of it can have others.
//!
//! `Node::theme` says which one a node uses. That is what its own theme makes of that of its parent, or else that of its parent.

use std::collections::HashMap;

use mosaic_abi::PropId;

use crate::look::Inherited;
use crate::node::{Flags, NIL, dirty};
use crate::sheet::{Asks, Group};
use crate::{NodeId, Scene, Value};

/// Names a theme of a [`Scene`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ThemeId(u16);

/// The values of all tokens.
#[derive(Debug, Default)]
pub(crate) struct Theme {
    pub tokens: Vec<Value>,
    pub dark: bool,
}

/// Themes that lie on each other: what the second one makes of the first one, where that isn't the second one itself.
pub(crate) type Laid = HashMap<(u16, u16), u16>;

impl ThemeId {
    /// That of the window.
    pub const WINDOW: Self = Self(0);
}

impl Scene {
    /// Says what themes make of others: `[around, theme, gives]` for a part with `theme` inside of one with `around`. For all others, a part has just its
    /// own theme. Set it again when the window has another theme, if that is one of those around.
    pub fn set_laid(&mut self, laid: impl IntoIterator<Item = [ThemeId; 3]>) {
        let laid = laid.into_iter();
        let laid: Laid = laid
            .map(|[around, theme, gives]| ((around.0, theme.0), gives.0))
            .collect();
        if laid == self.laid {
            return;
        }
        self.laid = laid;
        for ix in self.nodes.alive().collect::<Vec<_>>() {
            if self.nodes[ix].has_theme() {
                self.dirty(ix, dirty::ALL);
            }
        }
    }

    /// Sets the values of all tokens for the window, and whether they are those of a dark theme.
    pub fn set_theme(&mut self, tokens: Vec<Value>, dark: bool) {
        self.replace_theme(0, tokens, dark);
    }

    /// Sets the values of all tokens of a theme that [`define_theme`](Self::define_theme) has made.
    pub fn change_theme(&mut self, theme: ThemeId, tokens: Vec<Value>, dark: bool) {
        // One that there was no room for is that of the window.
        if theme.0 == 0 || usize::from(theme.0) >= self.themes.len() {
            return;
        }
        self.replace_theme(usize::from(theme.0), tokens, dark);
        // What starts again there takes the styles of the window's root, but the values of this theme.
        for ix in self.nodes.alive().collect::<Vec<_>>() {
            let node = &self.nodes[ix];
            if node.has_theme() && node.theme == theme.0 {
                self.dirty(ix, dirty::INHERITED);
            }
        }
    }

    fn replace_theme(&mut self, at: usize, tokens: Vec<Value>, dark: bool) {
        let old = std::mem::replace(&mut self.themes[at], Theme { tokens, dark });
        let new = &self.themes[at].tokens;
        let changed = |n: u32| old.tokens.get(n as usize) != new.get(n as usize);
        let groups = self.sheets.tokens_changed(changed);
        let turned = old.dark != dark;
        if turned && at == 0 && self.backdrop.is_some_and(|color| color & 0xff != 0xff) {
            self.damage.all();
        }
        self.dirty_stacks(|stack, asks| {
            groups[stack] | if turned && asks.dark { dirty::RULES } else { 0 }
        });
    }

    /// Makes a theme for parts of the window known, for [`use_theme`](Self::use_theme). Themes live as long as the
    /// scene. There can be 255; further ones are that of the window.
    pub fn define_theme(&mut self, tokens: Vec<Value>, dark: bool) -> ThemeId {
        let Ok(id) = u16::try_from(self.themes.len()) else {
            return ThemeId(0);
        };
        self.themes.push(Theme { tokens, dark });
        ThemeId(id)
    }

    /// Gives a node and everything inside it another theme than what is around it, or the same again.
    ///
    /// `color`, `font` and `focus_ring` start again there with the window's values, which are those of
    /// [`root`](Self::root), taken from this theme.
    pub fn use_theme(&mut self, node: NodeId, theme: Option<ThemeId>) {
        if let Some(ix) = self.nodes.find(node) {
            let theme = theme.map(|t| t.0);
            if self.nodes[ix].own.as_ref().and_then(|own| own.theme) != theme {
                self.nodes[ix].own().theme = theme;
                // Styles look at what is around the node first, so this finds out.
                self.dirty(ix, dirty::ALL);
            }
        }
    }

    /// The same for the call of a component whose root the node is. What the node has itself lies on that. If components are the roots of others, `call`
    /// is larger for those further outside.
    pub fn use_theme_around(&mut self, node: NodeId, call: u32, theme: Option<ThemeId>) {
        let Some(ix) = self.nodes.find(node) else {
            return;
        };
        let known = self.nodes[ix].own.iter().flat_map(|own| &own.themes_around);
        let known = known.copied().find(|(at, _)| *at == call);
        let new = theme.map(|theme| (call, theme.0));
        if known != new {
            let around = &mut self.nodes[ix].own().themes_around;
            around.retain(|(at, _)| *at != call);
            let at = around.partition_point(|(at, _)| *at > call);
            new.into_iter().for_each(|new| around.insert(at, new));
            self.dirty(ix, dirty::ALL);
        }
    }

    /// Notes what has to be computed again for every node, by its styles.
    pub(crate) fn dirty_stacks(&mut self, what: impl Fn(usize, &Asks) -> u8) {
        let stacks: Vec<u8> = self
            .sheets
            .stacks
            .iter()
            .enumerate()
            .map(|(n, stack)| what(n, &stack.asks))
            .collect();
        if stacks.iter().all(|&groups| groups == 0) {
            return;
        }
        let nodes: Vec<u32> = self.nodes.alive().collect();
        // More than a few changes are cheaper to paint at once than to compare with what was there.
        let mut count = 0;
        for ix in nodes {
            let node = &self.nodes[ix];
            let groups = stacks[node.stack as usize];
            // One that is leaving looks as it did, whether the program or the theme has its values.
            if groups != 0 && !node.has(Flags::LEAVING) {
                self.dirty(ix, groups);
                count += 1;
            }
        }
        if count > 500 {
            self.damage.all();
        }
    }

    /// Finds out which theme a node uses. True if it is another one than before: then all values are different.
    pub(crate) fn update_theme(&mut self, ix: u32) -> bool {
        let node = &self.nodes[ix];
        let around = match node.parent {
            NIL => 0,
            parent => self.nodes[parent].theme,
        };
        let on = |around, own| self.laid.get(&(around, own)).copied().unwrap_or(own);
        let theme = node.own_themes().fold(around, on);
        std::mem::replace(&mut self.nodes[ix].theme, theme) != theme
    }

    /// What a node with a theme of its own inherits: the window's values in that theme.
    pub(crate) fn start_again(&mut self, theme: u16, around: &Inherited) -> Inherited {
        let mut made = Inherited {
            align: around.align,
            rtl: around.rtl,
            ..Inherited::default()
        };
        let mut values = Vec::new();
        self.each_value_in(self.root, theme, Group::Inherited, |prop, value| {
            values.push((prop, value.clone()));
        });
        let first = Inherited::default();
        for (prop, value) in &values {
            if !matches!(prop, PropId::TextAlign | PropId::Direction) {
                made.set(*prop, value, &first, &mut self.fonts.borrow_mut());
            }
        }
        made.focus_ring = made.ring_inside;
        made
    }
}
