//! Keys that lead to a bar of menus and back, as on Windows and Linux: F10, Alt alone, and Alt with the letter of a menu.
//!
//! A bar is a view with [`Role::MenuBar`]. Its titles are the views with [`Role::MenuItem`] in it that aren't in a layer: those are in its menus.

use mosaic_abi::{PropId, Role, Tristate};

use super::order::Place;
use crate::{
    Host, Key, Modifiers, NamedKey, NodeId, PointerKind, Scene, Str, System, Value, access,
};

#[derive(Default)]
pub(super) struct MenuBar {
    /// Alt went down, and nothing has happened since.
    alt_alone: bool,
    /// The bar that a key has led to. If nothing had the focus before, also where Tab would have gone on. It is forgotten when the focus leaves
    /// the bar.
    from: Option<(NodeId, Option<Option<Place>>)>,
}

impl Scene {
    /// Whether these keys are for menus. Apple's systems have none, and in a page they belong to the browser.
    fn has_menu_keys(&self) -> bool {
        self.system != System::Apple && !cfg!(target_family = "wasm")
    }

    pub(super) fn has_role(&self, ix: u32, role: Role) -> bool {
        matches!(self.value(ix, PropId::Role), Value::Enum(is) if is == role as u8)
    }

    /// The bar around a view.
    fn bar_around(&self, ix: u32) -> Option<u32> {
        self.around(ix).find(|&at| self.has_role(at, Role::MenuBar))
    }

    /// The bar with the focus, also if one of its menus has it.
    fn bar_with_focus(&self) -> Option<u32> {
        self.bar_around(self.focused_ix()?)
    }

    /// The first bar that keys can reach, with its titles.
    fn first_bar(&self) -> Option<(u32, Vec<u32>)> {
        let modal = self.front_modal();
        let mut work = vec![self.root];
        while let Some(ix) = work.pop() {
            if !self.lets_focus_in(ix) {
                continue;
            }
            if self.has_role(ix, Role::MenuBar) && self.is_in_front(ix, modal) {
                let titles = self.titles_of(ix);
                if !titles.is_empty() {
                    return Some((ix, titles));
                }
            }
            work.extend(self.nodes.children(ix).iter().rev());
        }
        None
    }

    /// The titles of a bar that can have the focus, in their order.
    fn titles_of(&self, bar: u32) -> Vec<u32> {
        let mut titles = Vec::new();
        let mut work = vec![bar];
        while let Some(ix) = work.pop() {
            if self.nodes[ix].is_layer() {
                continue;
            }
            if self.has_role(ix, Role::MenuItem) && self.can_focus(ix) {
                titles.push(ix);
            }
            work.extend(self.nodes.children(ix).iter().rev());
        }
        titles
    }

    /// Whether the menu of a title is open.
    fn is_menu_open(&self, title: u32) -> bool {
        matches!(self.value_now(title, PropId::Expanded), Value::Enum(is) if is == Tristate::On as u8)
    }

    /// The keys of a title, for assistive technology. Nothing for views that aren't one.
    pub(crate) fn keys_of_title(&self, ix: u32) -> Str {
        if !self.has_menu_keys() || !self.has_role(ix, Role::MenuItem) {
            return Str::default();
        }
        let layer = self.layer_of(ix);
        let bar = self.bar_around(ix);
        match bar.filter(|&bar| self.layer_of(bar) == layer) {
            Some(_) => self.letter_of(ix).map_or(Str::default(), |letter| {
                format!("Alt+{}", letter.to_uppercase()).into()
            }),
            None => Str::default(),
        }
    }

    /// The small letter that a title begins with.
    fn letter_of(&self, title: u32) -> Option<String> {
        let name = access::name_of(self, title);
        let letter = name.chars().find(|c| c.is_alphanumeric())?;
        Some(letter.to_lowercase().collect())
    }

    /// F10, and Alt with a letter, if nothing in the program has used them.
    pub(super) fn key_of_bar(&mut self, key: &Key, host: &mut dyn Host) -> bool {
        let held = key.modifiers;
        if !self.has_menu_keys() || key.repeated || held.control || held.meta || held.shift {
            return false;
        }
        match key.named {
            NamedKey::F10 if !held.alt => self.switch_bar(host),
            NamedKey::Character if held.alt => self.open_by_letter(key, host),
            _ => false,
        }
    }

    /// Alt, Shift or another key that is only held with others went down or was let go. Alt alone does what F10 does.
    pub(super) fn held_key(
        &mut self,
        is_alt: bool,
        pressed: bool,
        held: Modifiers,
        host: &mut dyn Host,
    ) -> bool {
        let others = held.control || held.meta || held.shift;
        let was_alone = std::mem::take(&mut self.input.menu_bar.alt_alone);
        if pressed || others || !is_alt {
            self.input.menu_bar.alt_alone = pressed && is_alt && !others;
            return false;
        }
        was_alone && self.has_menu_keys() && self.switch_bar(host)
    }

    /// Something happened while Alt was held, so it was held for that.
    pub(super) fn note_use_of_alt(&mut self) {
        self.input.menu_bar.alt_alone = false;
    }

    /// Goes to the first title, or back if the bar has the focus.
    fn switch_bar(&mut self, host: &mut dyn Host) -> bool {
        self.input.by_press = false;
        if let Some(bar) = self.bar_with_focus() {
            let mut titles = self.titles_of(bar).into_iter();
            let open = titles.find(|&title| self.is_menu_open(title));
            let open = open.map(|title| self.nodes.id(title));
            let has_left = self.leave_bar(bar);
            // A press on the title of an open menu closes it.
            let Some(title) = open.and_then(|id| self.there(id)) else {
                return has_left;
            };
            self.press_without_pointer(title, PointerKind::Keyboard, Modifiers::default(), host);
            return true;
        }
        let Some((bar, titles)) = self.first_bar() else {
            return false;
        };
        self.enter_bar(bar, titles[0]);
        true
    }

    fn enter_bar(&mut self, bar: u32, title: u32) {
        if self.bar_with_focus() != Some(bar) {
            self.input.menu_bar.from = {
                let nothing = self.focused_ix().is_none();
                let place = nothing.then(|| self.input.focus.place.clone());
                Some((self.nodes.id(bar), place))
            };
        }
        self.bring_focus(title);
    }

    /// Opens the menu whose title begins with the letter, or the next one if several do.
    fn open_by_letter(&mut self, key: &Key, host: &mut dyn Host) -> bool {
        let Some((bar, mut titles)) = self.first_bar() else {
            return false;
        };
        let typed = [key.base.to_lowercase(), key.text.to_lowercase()];
        titles.retain(|&title| self.letter_of(title).is_some_and(|l| typed.contains(&l)));
        let mut each = titles.iter();
        let now = each.position(|&title| {
            let has_focus = |ix: u32| ix == title || self.contains(title, ix);
            self.is_menu_open(title) || self.focused_ix().is_some_and(has_focus)
        });
        let Some(&title) = titles.get(now.map_or(0, |at| (at + 1) % titles.len())) else {
            return false;
        };
        if !self.is_menu_open(title) {
            self.enter_bar(bar, title);
            self.press_without_pointer(title, PointerKind::Keyboard, key.modifiers, host);
        }
        true
    }

    /// Escape on a title.
    pub(super) fn leave_title(&mut self) -> bool {
        let Some((ix, bar)) = self.focused_ix().zip(self.bar_with_focus()) else {
            return false;
        };
        let is_title = self.layer_of(ix) == self.layer_of(bar);
        self.has_menu_keys() && is_title && !self.is_menu_open(ix) && self.leave_bar(bar)
    }

    /// Gives the focus back to what had it before the bar. False if that isn't known.
    fn leave_bar(&mut self, bar: u32) -> bool {
        self.focus_back(Some(self.nodes.id(bar)));
        self.bar_with_focus() != Some(bar)
    }

    /// If a key has led to a bar in this view, or this one, when nothing had the focus: where Tab would have gone on.
    pub(super) fn came_from_nothing(&self, around: u32) -> Option<Option<Place>> {
        let (bar, place) = self.input.menu_bar.from.as_ref()?;
        let bar = self.there(*bar)?;
        let is_here = bar == around || self.contains(around, bar);
        place.clone().filter(|_| is_here)
    }

    /// The focus goes somewhere.
    pub(super) fn note_leaving_bar(&mut self, to: Option<u32>) {
        let Some(&(bar, _)) = self.input.menu_bar.from.as_ref() else {
            return;
        };
        let is_in_bar = |to: u32| {
            let bar = self.there(bar);
            bar.is_some_and(|bar| bar == to || self.contains(bar, to))
        };
        if !to.is_some_and(is_in_bar) {
            self.input.menu_bar.from = None;
        }
    }
}
