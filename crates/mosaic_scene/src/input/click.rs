//! What the end of a press does: clicks, links and closing layers.

use mosaic_abi::{Address, EventId, PropId};

use super::Moment;
use super::press::Press;
use crate::{Ask, Button, EventData, Host, Modifiers, NodeId, PointerKind, Scene, Value};

impl Scene {
    /// A press has ended that nobody has claimed.
    pub(super) fn tap(&mut self, press: &Press, host: &mut dyn Host) {
        if press.stopped {
            return;
        }
        if press.kind == PointerKind::Touch {
            if !press.focused && !self.input.focus.asked {
                self.focus_innermost(&press.path);
            }
            self.tap_text(press);
            self.deliver(host);
        }
        let end = self.path_at(press.now.position);
        for layer in self.layers_to_close(press, &end) {
            self.tell(layer, EventId::Dismiss, host);
        }
        self.deliver(host);
        let both: Vec<NodeId> = press
            .path
            .chain()
            .iter()
            .copied()
            .filter(|id| end.chain().contains(id))
            .collect();
        let control = both.iter().find_map(|&id| {
            let ix = self.there(id)?;
            (self.can_click(ix) || self.picked_by(ix, true).is_some()).then_some(ix)
        });
        if let Some(ix) = control
            && !self.is_path_off(&press.path)
        {
            let pointer = (press.kind, press.id);
            let data = self.pointer_for(ix, pointer, press.button, &press.now, press.clicks);
            let picked = self.picked_by(ix, true);
            // One in a menu is somewhere else than what it picks up.
            let start = picked.filter(|&from| self.layer_of(from) == self.layer_of(ix));
            let start = start.map(|_| press.start);
            let picked = picked.map(|from| self.nodes.id(from));
            if self.can_click(ix) {
                let data = self.heard(ix, data, end.met);
                self.click(ix, &data, host);
            }
            if let Some(from) = picked {
                self.want_kept(from, start, None);
            }
        }
        if press.clicks % 2 != 0 || self.is_path_off(&press.path) {
            return;
        }
        self.deliver(host);
        let first = both.iter().find_map(|&id| {
            let ix = self.there(id)?;
            self.nodes[ix].listens(EventId::DoubleClick).then_some(ix)
        });
        if let Some(ix) = first {
            let pointer = (press.kind, press.id);
            let data = self.pointer_for(ix, pointer, press.button, &press.now, press.clicks);
            let id = self.nodes.id(ix);
            let data = self.heard(ix, data, end.met);
            self.tell_with(id, EventId::DoubleClick, &data, host);
        }
    }

    /// Runs the handler of a control, and then follows its link.
    fn click(&mut self, ix: u32, data: &EventData, host: &mut dyn Host) {
        let id = self.nodes.id(ix);
        self.tell_with(id, EventId::Click, data, host);
        if let Some(ix) = self.there(id)
            && let Some(to) = self.address(ix)
        {
            self.asks.push(Ask::Open(to.into()));
        }
    }

    /// Whether a view is a link that is followed.
    pub(super) fn leads_somewhere(&self, ix: u32) -> bool {
        self.address(ix).is_some()
    }

    /// Where a view leads, if it is a link and leads anywhere.
    fn address(&self, ix: u32) -> Option<String> {
        let Value::Str(to) = self.value(ix, PropId::Href) else {
            return None;
        };
        let (Address::Inside(to) | Address::Outside(to)) = Address::read(&to)?;
        Some(to.to_owned())
    }

    /// A click by a key or by assistive technology.
    pub(super) fn click_without_pointer(
        &mut self,
        ix: u32,
        kind: PointerKind,
        modifiers: Modifiers,
        host: &mut dyn Host,
    ) {
        let data = self.pointer_at_middle(ix, kind, Button::Primary, modifiers);
        self.click(ix, &data, host);
    }

    /// What a view hears of something that happens to it without a pointer.
    pub(super) fn pointer_at_middle(
        &self,
        ix: u32,
        kind: PointerKind,
        button: Button,
        modifiers: Modifiers,
    ) -> EventData {
        let on_thing = match self.nodes[ix].is_boxless() {
            true => self.press_point(ix),
            false => None,
        };
        let now = Moment {
            position: on_thing.map_or_else(|| self.middle_of(ix), |(point, _)| point),
            modifiers,
            ..Moment::default()
        };
        if self.nodes[ix].is_boxless() {
            let data = self.pointer_for(ix, (kind, 0), button, &now, 1);
            return self.heard(ix, data, on_thing.map(|(_, met)| met));
        }
        let mut data = self.pointer_for(ix, (kind, 0), button, &now, 1);
        // Also if it is turned.
        let size = data.view_size;
        data.position = crate::Point::new(size.width / 2.0, size.height / 2.0);
        EventData::Pointer(data)
    }

    /// The layers that hear that a press was outside of them.
    pub(super) fn layers_to_close(&self, press: &Press, end: &super::hit::Path) -> Vec<NodeId> {
        let mut told = Vec::new();
        for &layer in &press.layers {
            let Some(ix) = self.there(layer) else {
                continue;
            };
            let Some(node) = self.nodes[ix].layer() else {
                continue;
            };
            let (modal, beside) = (node.modal, !node.modal && node.is_beside_parent());
            let parent = self.nodes.parent(ix).map(|parent| self.nodes.id(parent));
            let anchor = parent.filter(|_| beside);
            let inside = [&press.path, end].into_iter().any(|path| {
                path.is_in_layer(layer) || anchor.is_some_and(|anchor| path.is_in(anchor))
            });
            if inside || (modal && !told.is_empty()) {
                break;
            }
            if self.nodes[ix].listens(EventId::Dismiss) && !self.is_inert(ix) {
                told.push(layer);
            }
            if modal {
                break;
            }
        }
        told
    }

    /// Gives the focus to what was pressed, unless the program has moved it.
    pub(super) fn focus_pressed(&mut self, at: usize) {
        let press = &mut self.input.presses[at];
        if std::mem::replace(&mut press.focused, true) || self.input.focus.asked {
            return;
        }
        let path = std::mem::take(&mut press.path);
        self.focus_innermost(&path);
        self.input.presses[at].path = path;
    }

    fn focus_innermost(&mut self, path: &super::hit::Path) {
        if self.is_carrying() {
            // Another focus would end that.
            return;
        }
        if self.keeps_writing(path.chain()) || self.is_at_caret(path.chain()) {
            return;
        }
        let views = path.chain().iter();
        let found = views
            .filter_map(|&id| self.there(id))
            .find(|&ix| self.can_focus(ix));
        self.give_focus(found, false);
        if found.is_none()
            && let Some(ix) = path.chain().first().and_then(|&id| self.there(id))
        {
            self.tab_goes_on_at(ix);
        }
    }
}
