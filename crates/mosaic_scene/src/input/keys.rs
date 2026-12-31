//! Keys: first for the handlers around what has the focus, and then for what keys usually do. What types text is for the field with the focus, and
//! not for the views around it. A view that has used a key hears when it is let go.

use mosaic_abi::{EventId, PropId};

use super::command::is_typed;
use crate::look::yes;
use crate::node::Flags;
use crate::{
    Ask, Button, DropItem, EventData, Host, Key, Modifiers, NamedKey, NodeId, PointerKind, Scene,
    edit,
};

/// A key that is down.
pub(super) struct Held {
    /// The view that has used it.
    node: NodeId,
    /// As it was then.
    key: Key,
}

/// Whether it is the same key of the keyboard. What it types depends on others that may have been let go before it.
fn is_same(a: &Key, b: &Key) -> bool {
    a.named == b.named && a.base == b.base
}

pub(super) fn is_arrow(named: NamedKey) -> bool {
    matches!(
        named,
        NamedKey::Up | NamedKey::Down | NamedKey::Left | NamedKey::Right
    )
}

impl Scene {
    /// The layer in front that Escape closes, and that gets keys if nothing has the focus: a modal one, or one with a
    /// handler for `dismiss`, so never a tooltip.
    pub(super) fn front_layer(&self) -> Option<u32> {
        self.layers_in_order().rev().find(|&ix| {
            let node = &self.nodes[ix];
            let modal = node.layer().is_some_and(|layer| layer.modal);
            self.is_shown_layer(ix) && (modal || node.listens(EventId::Dismiss))
        })
    }

    /// Where a key goes first.
    pub(super) fn key_start(&self) -> u32 {
        self.focused_ix()
            .or_else(|| self.front_layer())
            .unwrap_or_else(|| self.outermost())
    }

    /// The view that a program shows in the window. The root is around it, and has nothing to do with the program.
    fn outermost(&self) -> u32 {
        let views = self.nodes.children(self.root).iter();
        let mut views = views.filter(|&&ix| {
            let node = &self.nodes[ix];
            !node.is_layer() && !node.has(Flags::LEAVING)
        });
        match (views.next(), views.next()) {
            (Some(&only), None) => only,
            _ => self.root,
        }
    }

    /// True if a handler or something in the scene has used it.
    pub(super) fn key(&mut self, key: &Key, host: &mut dyn Host) -> bool {
        self.input.by_press = false;
        if self.is_kept() {
            self.key_for_kept(key, host);
            return true;
        }
        if key.named == NamedKey::Escape && self.is_carrying() {
            self.let_carried_go(false);
            return true;
        }
        // It is in front of everything, so the next Escape is for the rest.
        if key.named == NamedKey::Escape && self.close_hints() {
            return true;
        }
        if self.offer_key(key, host) {
            return true;
        }
        // Handlers may have changed what has the focus.
        self.deliver(host);
        self.check_focus();
        self.deliver(host);

        let mods = key.modifiers;
        let plain = !(mods.control || mods.alt || mods.meta);
        let text_input = self.text_input();
        if plain
            && matches!(key.named, NamedKey::Up | NamedKey::Down)
            && text_input.is_some()
            && self.focus_in_group(key.named, mods.shift)
        {
            return true;
        }
        // Somebody with a gamepad types nothing and couldn't leave a field, so an arrow leads away from it, and scrolls only if nothing is there.
        let leads_away = self.input.for_pad && is_arrow(key.named);
        if !leads_away && edit::key(self, text_input, key, host) {
            return true;
        }
        if text_input.is_none() && edit::pastes(key, self.system) && self.hears_paste() {
            self.asks.push(Ask::Paste { items: true });
            return true;
        }
        if text_input.is_some() && is_typed(key, self.system) {
            return false;
        }
        if self.pick_up_by_key(key) {
            return true;
        }
        let is_for_menu =
            key.named == NamedKey::Menu || key.named == NamedKey::F10 && mods.shift && plain;
        if is_for_menu && self.open_menu(mods, host) || plain && self.plain_key(key, host) {
            return true;
        }
        self.offer_to_commands(key, host)
            || self.key_of_bar(key, host)
            || plain && self.go_in(key.named)
            || plain && !leads_away && self.scroll_by_key(key)
    }

    /// Whether a key writes a text into what has the focus.
    fn writes(&self, key: &Key) -> bool {
        let field = self.text_input().filter(|_| is_typed(key, self.system));
        field.is_some_and(|ix| edit::is_writable(self, ix))
    }

    /// Whether a handler for keys on this view is one on the field with the focus: on itself, or on the component that it is the field of.
    fn is_of_field(&self, ix: u32) -> bool {
        self.focused_ix() == Some(ix) || yes(&self.value_now(ix, PropId::FieldKeys))
    }

    /// Offers a key to handlers from the inside out until one uses it. One that is typed only goes to those on the field.
    fn offer_key(&mut self, key: &Key, host: &mut dyn Host) -> bool {
        let from = self.key_start();
        if self.is_off(from) {
            return false;
        }
        let is_written = self.writes(key);
        let chain: Vec<_> = self
            .chain(from)
            .filter(|&ix| self.nodes[ix].listens(EventId::Key))
            .filter(|&ix| !is_written || self.is_of_field(ix))
            .map(|ix| self.nodes.id(ix))
            .collect();
        if chain.is_empty() {
            return false;
        }
        let data = EventData::Key(key.clone());
        let held = key.modifiers;
        let plain = !(held.control || held.alt || held.meta);
        let mut inner = self.group_in_cell().filter(|_| plain);
        for id in chain {
            let is_in = |scene: &Self, group: u32| {
                let found = scene.there(id);
                found.is_some_and(|ix| ix == group || scene.contains(group, ix))
            };
            if let Some(group) = inner.filter(|&group| !is_in(self, group)) {
                inner = None;
                self.deliver(host);
                self.check_focus();
                if self.group_in_cell() == Some(group)
                    && self.focus_in(group, key.named, held.shift)
                {
                    return true;
                }
            }
            let claims = self.claimed_presses();
            if self.tell_with(id, EventId::Key, &data, host) {
                self.hold_key(id, key);
                return true;
            }
            if self.claimed_presses() > claims {
                // A gesture that claims a press lets nothing go further out.
                return false;
            }
        }
        false
    }

    /// The view that gets what is pasted: the first one with a handler, from the focus outward.
    fn paste_target(&self) -> Option<u32> {
        let from = self.key_start();
        if self.is_off(from) {
            return None;
        }
        self.chain(from)
            .find(|&ix| self.nodes[ix].listens(EventId::Paste))
    }

    /// Whether something wants what is pasted besides a text field.
    pub(crate) fn hears_paste(&self) -> bool {
        self.paste_target().is_some()
    }

    /// Files first, then text, then pictures. The views around a field don't hear of a text that goes into it, which may be a password.
    pub(super) fn paste(&mut self, mut items: Vec<DropItem>, host: &mut dyn Host) -> bool {
        let is_file = |item: &DropItem| matches!(item, DropItem::File(_));
        let is_text = |item: &DropItem| matches!(item, DropItem::Text(_));
        if items.iter().any(is_file) {
            items.retain(is_file);
        } else if items.iter().any(is_text) {
            items.retain(is_text);
            if let Some(ix) = self.text_input() {
                let texts = items.iter().filter_map(|item| match item {
                    DropItem::Text(text) => Some(text.as_str()),
                    _ => None,
                });
                let text: String = texts.collect();
                edit::insert(self, ix, &text.as_str().into(), host);
                return true;
            }
            // A window gives this when there was nothing.
            items.retain(|item| !matches!(item, DropItem::Text(text) if text.is_empty()));
        }
        let Some(ix) = self.paste_target().filter(|_| !items.is_empty()) else {
            return false;
        };
        let id = self.nodes.id(ix);
        self.tell_with(id, EventId::Paste, &EventData::Drop(items), host);
        true
    }

    // Keys that are held.

    /// Whether a view waits for [`Input::KeyUp`](crate::Input::KeyUp).
    pub fn holds_keys(&self) -> bool {
        !self.input.held.is_empty()
    }

    /// Remembers that a view has used a key, if it listens to `key_up`. One that repeats is remembered already.
    fn hold_key(&mut self, node: NodeId, key: &Key) {
        let listens = |ix: u32| self.nodes[ix].listens(EventId::KeyUp);
        let mut held = self.input.held.iter();
        if self.there(node).is_some_and(listens)
            && !held.any(|held| held.node == node && is_same(&held.key, key))
        {
            let key = Key {
                repeated: false,
                ..key.clone()
            };
            self.input.held.push(Held { node, key });
        }
    }

    /// True if a view hears of it.
    pub(super) fn key_up(&mut self, key: &Key) -> bool {
        self.end_held(&|held| is_same(&held.key, key))
    }

    /// The window doesn't have the keyboard any longer.
    pub(super) fn let_go_all(&mut self) {
        self.end_held(&|_| true);
    }

    /// A view that keys don't get to any longer lets go of those that it has used: the focus is somewhere else, or something is `disabled`.
    pub(super) fn check_keys(&mut self) {
        if self.input.held.is_empty() {
            return;
        }
        let from = self.key_start();
        let reached: Vec<NodeId> = match self.is_off(from) {
            true => Vec::new(),
            false => self.chain(from).map(|ix| self.nodes.id(ix)).collect(),
        };
        self.end_held(&|held| !reached.contains(&held.node));
    }

    /// Raises `key_up` for some of the keys that are held. A view that was removed isn't told.
    fn end_held(&mut self, is_over: &dyn Fn(&Held) -> bool) -> bool {
        let mut is_heard = false;
        for held in std::mem::take(&mut self.input.held) {
            if !is_over(&held) {
                self.input.held.push(held);
            } else if let Some(ix) = self.there(held.node) {
                self.raise(ix, EventId::KeyUp, EventData::Key(held.key));
                is_heard = true;
            }
        }
        is_heard
    }

    /// What a key does without Control, Alt and Meta if no handler has used it. Commands and scrolling come after it.
    fn plain_key(&mut self, key: &Key, host: &mut dyn Host) -> bool {
        let focused = self.focused_ix();
        let is_grip = |ix: u32| self.picked_by(ix, true).is_some();
        let presses = |ix: u32| match key.named {
            NamedKey::Enter | NamedKey::Space if is_grip(ix) => true,
            NamedKey::Enter => self.can_click(ix),
            // A link is only followed by Enter, as in browsers. Space scrolls there.
            NamedKey::Space => {
                self.can_click(ix)
                    && self.nodes[ix].listens(EventId::Click)
                    && !self.leads_somewhere(ix)
            }
            _ => false,
        };
        if let Some(ix) = focused.filter(|&ix| presses(ix)) {
            if !key.repeated {
                self.press_without_pointer(ix, PointerKind::Keyboard, key.modifiers, host);
            }
            return true;
        }
        match key.named {
            NamedKey::Escape => {
                return self.leave_title() || self.go_out() || self.dismiss_front(host);
            }
            NamedKey::Tab => {
                let moved = self.focus_by_tab(key.modifiers.shift);
                if let Some(ix) = self.text_input().filter(|_| moved) {
                    edit::select_all(self, ix);
                }
                return moved;
            }
            _ => {}
        }
        if self.focus_in_group(key.named, key.modifiers.shift) {
            return true;
        }
        // More is where the line goes on.
        let rtl = focused.is_some_and(|ix| self.nodes[ix].is_rtl());
        let step = match key.named {
            NamedKey::Up => Some(EventId::Increment),
            NamedKey::Down => Some(EventId::Decrement),
            NamedKey::Right if !rtl => Some(EventId::Increment),
            NamedKey::Left if rtl => Some(EventId::Increment),
            NamedKey::Right | NamedKey::Left => Some(EventId::Decrement),
            _ => None,
        };
        if let Some((event, ix)) = step.zip(focused)
            && self.nodes[ix].listens(event)
        {
            let id = self.nodes.id(ix);
            self.tell(id, event, host);
            return true;
        }
        false
    }

    /// Escape: the layer in front that is modal or can be dismissed.
    fn dismiss_front(&mut self, host: &mut dyn Host) -> bool {
        let Some(ix) = self.front_layer() else {
            return false;
        };
        // A modal layer without a handler stays, one that is `inert` does too, and so do those behind it.
        if !self.is_inert(ix) {
            let id = self.nodes.id(ix);
            self.tell(id, EventId::Dismiss, host);
        }
        true
    }

    /// The menu key: a menu for the view with the focus.
    fn open_menu(&mut self, modifiers: Modifiers, host: &mut dyn Host) -> bool {
        let from = self.key_start();
        if self.is_off(from) {
            return false;
        }
        let listens = |&ix: &u32| self.nodes[ix].listens(EventId::ContextMenu);
        let Some(ix) = self.chain(from).find(listens) else {
            return false;
        };
        // It opens at what has the focus, also if something around that has the handler.
        let mut data =
            self.pointer_at_middle(from, PointerKind::Keyboard, Button::Secondary, modifiers);
        if let EventData::Pointer(pointer) = &mut data
            && ix != from
        {
            pointer.position = self.position_in(ix, pointer.window_position);
            pointer.view_size = self.size_of(ix);
        }
        self.input.pointer = self.middle_of(from);
        let id = self.nodes.id(ix);
        self.tell_with(id, EventId::ContextMenu, &data, host);
        true
    }
}
