//! Keys: first for the handlers around what has the focus, and then for what keys usually do.

use mosaic_abi::EventId;

use crate::node::Flags;
use crate::{Button, EventData, Host, Key, Modifiers, NamedKey, PointerKind, Scene, edit};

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
    fn key_start(&self) -> u32 {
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
        if edit::key(self, text_input, key, host) {
            return true;
        }
        if text_input.is_some() && matches!(key.named, NamedKey::Character | NamedKey::Space) {
            // It is typed.
            return false;
        }
        if key.named == NamedKey::Menu || key.named == NamedKey::F10 && mods.shift && plain {
            return self.open_menu(mods, host);
        }
        plain && self.plain_key(key, host)
    }

    /// Offers a key to handlers from the inside out until one uses it.
    fn offer_key(&mut self, key: &Key, host: &mut dyn Host) -> bool {
        let from = self.key_start();
        if self.is_off(from) {
            return false;
        }
        let chain: Vec<_> = self
            .chain(from)
            .filter(|&ix| self.nodes[ix].listens(EventId::Key))
            .map(|ix| self.nodes.id(ix))
            .collect();
        if chain.is_empty() {
            return false;
        }
        let data = EventData::Key(key.clone());
        for id in chain {
            let claims = self.claimed_presses();
            if self.tell_with(id, EventId::Key, &data, host) {
                return true;
            }
            if self.claimed_presses() > claims {
                // A gesture that claims a press lets nothing go further out.
                return false;
            }
        }
        false
    }

    /// What a key does without Control, Alt and Meta if no handler has used it.
    fn plain_key(&mut self, key: &Key, host: &mut dyn Host) -> bool {
        let focused = self.focused_ix();
        let presses = |ix: u32| match key.named {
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
                self.click_without_pointer(ix, PointerKind::Keyboard, key.modifiers, host);
            }
            return true;
        }
        match key.named {
            NamedKey::Escape => return self.dismiss_front(host),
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
        self.scroll_by_key(key)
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
