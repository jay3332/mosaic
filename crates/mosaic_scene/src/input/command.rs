//! Keys that nothing else has used: which command of the program one belongs to.
//!
//! A view with commands listens to [`EventId::Shortcut`], and answers whether one of them has the key. The nearest to the focus is asked first.

use mosaic_abi::{EventId, PropId, Role};

use crate::look::yes;
use crate::sheet::Group;
use crate::{EventData, Host, Key, NamedKey, NodeId, Scene, Str, System, Value, edit};

/// Whether a key writes something in a text field.
pub(super) fn is_typed(key: &Key, system: System) -> bool {
    let mods = key.modifiers;
    // Option chooses other characters. Alt types nothing on other systems, and AltGr isn't Alt.
    let is_held = mods.alt && system != System::Apple;
    matches!(key.named, NamedKey::Character | NamedKey::Space)
        && !(is_held || key.command || mods.control || mods.meta)
}

impl Scene {
    /// Remembers a view that has begun to listen to [`EventId::Shortcut`].
    pub(crate) fn note_commands(&mut self, node: NodeId) {
        let all = &mut self.input.commands;
        if all.len() == all.capacity() {
            // Now and then, those that are gone make room.
            all.retain(|&id| self.nodes.find(id).is_some());
        }
        all.push(node);
    }

    /// Offers a key to the commands, those nearest to the focus first. True if one of them has it, also if it can't be done now.
    pub(super) fn offer_to_commands(&mut self, key: &Key, host: &mut dyn Host) -> bool {
        self.offer_to(Self::views_with_commands, key, host)
    }

    /// Whether a key that nothing in this window has used is for the menus of the program's first window: this one has no menus itself, and nobody
    /// types with the key here.
    pub fn leaves_to_menus(&self, key: &Key) -> bool {
        let is_typed = self.is_typing() && is_typed(key, self.system);
        let mut views = self.input.commands.iter();
        !is_typed && !views.any(|&id| self.is_menu_bar(id))
    }

    /// Offers a key from another window to the commands of the menu bars here, and to nothing else.
    pub fn key_for_menus(&mut self, key: &Key, host: &mut dyn Host) -> bool {
        let is_done = self.offer_to(Self::menu_bars, key, host);
        self.follow_input(host);
        is_done
    }

    fn is_menu_bar(&self, view: NodeId) -> bool {
        let ix = self.there(view);
        ix.is_some_and(|ix| self.has_role(ix, Role::MenuBar))
    }

    fn menu_bars(&self) -> Vec<NodeId> {
        let mut views = self.views_with_commands();
        views.retain(|&id| self.is_menu_bar(id));
        views
    }

    fn offer_to(
        &mut self,
        views: fn(&Self) -> Vec<NodeId>,
        key: &Key,
        host: &mut dyn Host,
    ) -> bool {
        if self.input.commands.is_empty() {
            return false;
        }
        let mut asked = views(self);
        let data = EventData::Key(key.clone());
        let field = self.text_input().filter(|&ix| self.commits(ix));
        if let Some(field) = field.map(|ix| self.nodes.id(ix)) {
            let mut each = asked.iter().copied();
            let found = each.find(|&id| self.tell_with(id, EventId::HasShortcut, &data, host));
            let (Some(owner), Some(ix)) = (found.and_then(|id| self.there(id)), self.there(field))
            else {
                return false;
            };
            // One that was asked can have moved the focus. Then the field has heard of it. Or it moved the field, and others are around that now.
            self.check_focus();
            if self.focused_ix() == Some(ix) {
                self.commit(ix, owner);
            }
            self.deliver(host);
            self.check_focus();
            self.deliver(host);
            // That can have changed what is there and what can be done. Without the field, nothing says any longer which ones are near.
            match self.focused() == Some(field) {
                true => asked = views(self),
                false => {
                    let modal = self.front_modal();
                    let is_open = |id: &NodeId| {
                        let there = self.there(*id);
                        there.is_some_and(|ix| self.are_there_for_keys(ix, modal))
                    };
                    asked.retain(is_open);
                }
            }
        }
        let is_done = asked
            .into_iter()
            .any(|id| self.tell_with(id, EventId::Shortcut, &data, host));
        // The key belonged to a command when it was pressed. It does nothing else, even if none has it any more.
        is_done || field.is_some()
    }

    fn views_with_commands(&self) -> Vec<NodeId> {
        let asked = self.commands_in_order().into_iter();
        asked.map(|(_, ix)| self.nodes.id(ix)).collect()
    }

    /// Whether a field or something around it has a handler for `blur`, which can store what was typed.
    fn commits(&self, field: u32) -> bool {
        let mut chain = self.chain(field);
        chain.any(|ix| self.nodes[ix].listens(EventId::Blur))
    }

    /// Before a command runs, a field takes over what was typed, as if the focus had gone to the view with the command and had come back. It
    /// stays where it is. What is around that view too hears nothing, because the focus wouldn't have left it.
    fn commit(&mut self, field: u32, owner: u32) {
        edit::settle(self, field);
        let left = self.chain(field);
        let left: Vec<u32> = left
            .filter(|&ix| ix == owner || !self.contains(ix, owner))
            .collect();
        for event in [EventId::Blur, EventId::Focus] {
            for &ix in &left {
                self.raise(ix, event, EventData::None);
            }
        }
    }

    /// Tells [`Scene::problems`] which command each of some views has, by any numbers. Two views can have the same one.
    pub fn know_commands(&mut self, commands: Vec<(NodeId, usize)>) {
        self.input.known_commands = commands;
    }

    pub(crate) fn command_of(&self, ix: u32) -> Option<usize> {
        let mut known = self.input.known_commands.iter();
        let id = self.nodes.id(ix);
        known.find(|(node, _)| *node == id).map(|&(_, which)| which)
    }

    /// Views with a `command` for the same keys, of which only the place in the tree says which one counts now: that one, and another.
    pub(crate) fn rivals(&self) -> Vec<(u32, u32)> {
        let views = self.commands_in_order().into_iter();
        let views: Vec<(usize, u32, Str)> = views
            .filter_map(|(distance, ix)| Some((distance, ix, self.keys_of_command(ix)?)))
            .filter(|(_, _, keys)| !keys.is_empty())
            .collect();
        let mut found = Vec::new();
        for (n, (distance, ix, keys)) in views.iter().enumerate() {
            let mut before = views[..n].iter();
            let first = before.find(|(at, _, same)| at == distance && same == keys);
            found.extend(first.map(|(_, first, _)| (*first, *ix)));
        }
        found
    }

    /// The views whose commands are heard now, in the order in which they are asked: first those inside of the view with the focus, then those
    /// inside of the one around it, and so on. Inside of one, in the order of the tree. With each comes how many steps out that is.
    fn commands_in_order(&self) -> Vec<(usize, u32)> {
        let modal = self.front_modal();
        let focused = self.focused_ix();
        let views = self.input.commands.iter();
        let heard: Vec<u32> = views
            .filter_map(|&id| self.there(id))
            .filter(|&ix| self.are_heard(ix, focused, modal))
            .collect();
        if heard.is_empty() {
            return Vec::new();
        }
        let chain: Vec<u32> = self.around(self.key_start()).collect();
        let distance = |ix: u32| {
            let at = |outer: u32| chain.iter().position(|&at| at == outer);
            self.around(ix).find_map(at).unwrap_or(chain.len())
        };
        let mut heard: Vec<(usize, u32)> = match heard[..] {
            [only] => vec![(0, only)],
            _ => self
                .in_tree_order(self.root, &heard)
                .into_iter()
                .map(|ix| (distance(ix), ix))
                .collect(),
        };
        heard.sort_by_key(|&(distance, _)| distance);
        heard
    }

    /// Whether keys get to the commands of a view. If it stands inside of another one that can have the focus, such as a row, they are for
    /// that one, and the focus has to be in it.
    fn are_heard(&self, ix: u32, focused: Option<u32>, modal: Option<usize>) -> bool {
        if !self.are_there_for_keys(ix, modal) {
            return false;
        }
        let owner = self.chain(ix).skip(1).find(|&at| self.wants_keys(at));
        owner.is_none_or(|owner| focused.is_some_and(|ix| self.contains(owner, ix)))
    }

    /// Whether keys get to the commands of a view, wherever the focus is. They don't while something modal is in front of it.
    pub fn hears_keys_at(&self, view: NodeId) -> bool {
        let ix = self.there(view);
        ix.is_some_and(|ix| self.are_there_for_keys(ix, self.front_modal()))
    }

    /// The part of this that isn't about the focus.
    fn are_there_for_keys(&self, ix: u32, modal: Option<usize>) -> bool {
        // A view is disabled while its command is. That one still keeps the key from others.
        let is_off = match yes(&self.value_now(ix, PropId::CommandOff)) {
            true => {
                let around = self.nodes.parent(ix);
                around.is_some_and(|around| self.is_off(around))
            }
            false => self.is_off(ix),
        };
        !is_off && self.is_in_front(ix, modal)
    }

    /// Whether a view has a `command`, which it runs when it is pressed.
    fn has_command(&self, ix: u32) -> bool {
        self.keys_of_command(ix).is_some()
    }

    /// Whether a view has the argument `command`, which is `none` now.
    pub(crate) fn lacks_command(&self, ix: u32) -> bool {
        let mut is_none = false;
        self.each_value(ix, Group::Meaning, |prop, value| {
            if prop == PropId::CommandKeys {
                is_none = *value == Value::Unset;
            }
        });
        is_none
    }

    /// The keys of the `command` of a view, if it has one.
    fn keys_of_command(&self, ix: u32) -> Option<Str> {
        let mut keys = None;
        self.each_value(ix, Group::Meaning, |prop, value| {
            if prop == PropId::CommandKeys {
                keys = match value {
                    Value::Str(keys) => Some(keys.clone()),
                    _ => None,
                };
            }
        });
        keys
    }

    /// A press on a view with a `command` leaves the focus in the field where somebody writes, which takes over what was typed. True if this
    /// was one.
    pub(super) fn keeps_writing(&mut self, pressed: &[NodeId]) -> bool {
        let Some(field) = self.text_input() else {
            return false;
        };
        let mut views = pressed.iter().filter_map(|&id| self.there(id));
        let innermost = views.find(|&ix| self.has_command(ix) || self.can_focus(ix));
        let Some(owner) = innermost.filter(|&ix| self.has_command(ix)) else {
            return false;
        };
        // Now, and not at the click: that can be what makes the command possible.
        self.commit(field, owner);
        true
    }
}

impl Scene {
    /// A press in a layer at the caret leaves the focus in the field, unless another one is pressed. True if this was one.
    pub(super) fn is_at_caret(&mut self, pressed: &[NodeId]) -> bool {
        let mut views = pressed.iter().filter_map(|&id| self.there(id));
        let Some(field) = views.clone().find_map(|ix| self.field_of_layer(ix)) else {
            return false;
        };
        let innermost = views.find(|&ix| self.can_focus(ix));
        if innermost.is_some_and(|ix| self.is_text_input(ix)) {
            return false;
        }
        edit::settle(self, field);
        true
    }
}

/// The keys of a command as the system calls them, out of `Mod+Alt+S`.
pub(crate) fn keys_on(system: System, keys: &str) -> String {
    match system {
        System::Apple => keys.replace("Mod+", "Command+").replace("Alt+", "Option+"),
        System::Windows | System::Other => keys.replace("Mod+", "Ctrl+"),
    }
}
