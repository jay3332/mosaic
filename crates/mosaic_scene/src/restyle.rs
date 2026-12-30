//! Computes the values of nodes whose styles, slots, state or surroundings changed.

use std::rc::Rc;

use mosaic_abi::{Extent, Interaction, NodeKind, PropId, Sticky, Tristate};
use mosaic_layout::{Edges, LayoutStyle, Limit};

use crate::layer::Limits;
use crate::look::{Inherited, Look, case, is_other_limit, set_layout, yes};
use crate::node::{Content, Flags, NIL, Node, bit, dirty};
use crate::picture::{Shows, pictures_of};
use crate::sheet::{Group, Holding, Rule, Stack};
use crate::space::Step;
use crate::{Facts, Fill, Motion, Motions, Scene, Value, access, edit, motion};

/// How often rules that change what they depend on are looked at again.
const MOST_ROUNDS: usize = 4;

/// What the conditions of one node's rules look at.
struct NodeFacts<'a> {
    state: u16,
    dark: bool,
    reduced_motion: bool,
    can_hover: bool,
    self_width: f32,
    window_width: f32,
    slots: &'a [Value],
}

impl Facts for NodeFacts<'_> {
    fn interaction(&self, what: Interaction) -> bool {
        self.state & bit(what) != 0
    }
    fn dark(&self) -> bool {
        self.dark
    }
    fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }
    fn can_hover(&self) -> bool {
        self.can_hover
    }
    fn self_width(&self) -> f32 {
        self.self_width
    }
    fn window_width(&self) -> f32 {
        self.window_width
    }
    fn slot(&self, index: u8) -> bool {
        self.slots.get(usize::from(index)).is_some_and(yes)
    }
}

impl NodeFacts<'_> {
    fn hold(&self, rule: &Rule) -> bool {
        rule.cond.holds(&NodeFacts {
            slots: self.slots.get(usize::from(rule.base)..).unwrap_or(&[]),
            ..*self
        })
    }
}

impl Scene {
    /// Notes that some values of a node have to be computed again. `what` are bits of [`dirty`].
    pub(crate) fn dirty(&mut self, ix: u32, what: u8) {
        let node = &mut self.nodes[ix];
        node.dirty |= what;
        // Values depend on what is around a node, so nothing is computed before it is in the tree.
        if node.has(Flags::ATTACHED) && !node.has(Flags::STYLE_QUEUED) {
            node.set(Flags::STYLE_QUEUED);
            self.restyle.push(ix);
        }
    }

    /// Computes everything that was noted with [`dirty`](Self::dirty).
    pub(crate) fn update_styles(&mut self) {
        let mut at = 0;
        // Children are added to the end while their parents are computed.
        while let Some(&ix) = self.restyle.get(at) {
            at += 1;
            let node = &mut self.nodes[ix];
            if !node.has(Flags::STYLE_QUEUED.and(Flags::ATTACHED)) {
                continue;
            }
            node.clear(Flags::STYLE_QUEUED);
            let what = std::mem::take(&mut node.dirty);
            self.update_style(ix, what);
        }
        self.restyle.clear();
    }

    fn facts<'a>(&'a self, node: &'a Node, ix: u32, stack: &Stack) -> NodeFacts<'a> {
        NodeFacts {
            state: node.state,
            dark: self.themes[usize::from(node.theme)].dark,
            reduced_motion: self.reduced_motion,
            can_hover: self.can_hover,
            self_width: if stack.asks.self_width {
                self.component_width(ix)
            } else {
                0.0
            },
            window_width: self.window.size.width,
            slots: node.slots(),
        }
    }

    /// The rules that hold for a node, by its bits.
    pub(crate) fn holding(&self, node: &Node, ix: u32, stack: &Stack) -> Holding {
        stack.all_holding(node.rules, |rule| self.facts(node, ix, stack).hold(rule))
    }

    /// Width of the nearest node outward whose size the program watches, or of the window.
    pub(crate) fn component_width(&self, ix: u32) -> f32 {
        let mut at = ix;
        loop {
            let node = &self.nodes[at];
            if node.has(Flags::WATCHED) {
                return node.rect().width;
            }
            if node.parent == NIL {
                return self.window.size.width;
            }
            at = node.parent;
        }
    }

    /// Calls `f` for the values of a group that apply to a node, the strongest last.
    pub(crate) fn each_value(&self, ix: u32, group: Group, mut f: impl FnMut(PropId, &Value)) {
        let node = &self.nodes[ix];
        let stack = self.sheets.stack(node.stack);
        if stack.groups & 1 << group as u8 == 0 {
            return;
        }
        let tokens = &self.themes[usize::from(node.theme)].tokens;
        for e in stack.applying(group, &self.holding(node, ix, stack)) {
            f(e.prop, e.source.read(node.slots(), tokens));
        }
    }

    /// The same as if the node had another theme.
    pub(crate) fn each_value_in(
        &self,
        ix: u32,
        theme: u8,
        group: Group,
        mut f: impl FnMut(PropId, &Value),
    ) {
        let node = &self.nodes[ix];
        let stack = self.sheets.stack(node.stack);
        let theme = &self.themes[usize::from(theme)];
        let facts = NodeFacts {
            dark: theme.dark,
            ..self.facts(node, ix, stack)
        };
        let rules = stack.holding(|rule| facts.hold(rule));
        let holding = stack.all_holding(rules, |rule| facts.hold(rule));
        for e in stack.applying(group, &holding) {
            f(e.prop, e.source.read(node.slots(), &theme.tokens));
        }
    }

    /// The value of a property of a node by its style, or its default. For inherited properties, what it uses itself.
    pub(crate) fn value(&self, ix: u32, prop: PropId) -> Value {
        let node = &self.nodes[ix];
        match prop {
            PropId::Color => return Value::Color(node.inherited.color),
            PropId::FocusRing => return Value::Color(node.inherited.focus_ring),
            PropId::Font => return Value::Font(node.inherited.font.clone()),
            PropId::TextAlign => return Value::Enum(node.inherited.align as u8),
            _ => {}
        }
        let stack = self.sheets.stack(node.stack);
        let holding = self.holding(node, ix, stack);
        let found = stack
            .applying(Group::of(prop), &holding)
            .rfind(|e| e.prop == prop)
            .map(|e| {
                let theme = &self.themes[usize::from(node.theme)];
                e.source.read(node.slots(), &theme.tokens)
            });
        match found {
            Some(value) if !matches!(value, Value::Unset) => value.clone(),
            _ => Value::default_of(prop),
        }
    }

    /// The same with what was set since styles were computed, which can make other rules hold.
    pub(crate) fn value_now(&self, ix: u32, prop: PropId) -> Value {
        let node = &self.nodes[ix];
        if node.dirty & dirty::RULES == 0 {
            return self.value(ix, prop);
        }
        let mut found = Value::Unset;
        self.each_value_in(ix, node.theme, Group::of(prop), |other, value| {
            if other == prop {
                found = value.clone();
            }
        });
        match found {
            Value::Unset => Value::default_of(prop),
            found => found,
        }
    }

    fn update_style(&mut self, ix: u32, mut what: u8) {
        if self.update_theme(ix) {
            what = dirty::ALL;
            // They look at this node first.
            self.dirty_children(ix, dirty::RULES);
        }
        let mut state = self.nodes[ix].state;
        // One that is leaving looks as it did. Nothing about its state is true anymore.
        let rounds = match self.nodes[ix].has(Flags::LEAVING) {
            true => 0,
            false => MOST_ROUNDS,
        };
        for _ in 0..rounds {
            if what & dirty::MEANING != 0 {
                what &= !dirty::MEANING;
                state = self.update_meaning(ix);
            }
            let node = &self.nodes[ix];
            let stack = self.sheets.stack(node.stack);
            let asked = (state ^ node.state) & stack.asks.state != 0;
            self.nodes[ix].state = state;
            if what & dirty::RULES == 0 && !asked {
                break;
            }
            what &= !dirty::RULES;
            let node = &self.nodes[ix];
            let stack = self.sheets.stack(node.stack);
            if stack.rules.is_empty() {
                break;
            }
            let facts = self.facts(node, ix, stack);
            let rules = stack.holding(|rule| facts.hold(rule));
            what |= stack.between(node.rules, rules);
            self.nodes[ix].rules = rules;
        }
        if what & dirty::LAYOUT != 0 {
            self.update_layout_style(ix);
        }
        if what & dirty::LOOK != 0 {
            self.update_look(ix);
            if self.nodes[ix].is_thing() {
                // How large it is, is a part of its place.
                what |= dirty::CONTENT;
            }
        }
        if what & dirty::INHERITED != 0 {
            self.update_inherited(ix);
        }
        if what & dirty::CONTENT != 0 {
            self.update_content(ix);
        }
    }

    /// Finds out what changes the state of a node, and returns that.
    fn update_meaning(&mut self, ix: u32) -> u16 {
        let (mut disabled, mut selected, mut checked, mut animated) = (false, false, false, false);
        let (mut autofocus, mut goes, mut inert) = (false, false, false);
        self.each_value(ix, Group::Meaning, |prop, value| match prop {
            PropId::Disabled => disabled = yes(value),
            PropId::Selected => selected = yes(value),
            PropId::Checked => {
                checked = case(value, Tristate::from_u8, Tristate::Unset) == Tristate::On;
            }
            PropId::Animate => {
                animated = match value {
                    Value::Motion(motion) => **motion != Motion::Instant,
                    Value::Motions(motions) => **motions != Motions::default(),
                    _ => false,
                };
            }
            PropId::Autofocus => autofocus = yes(value),
            PropId::Inert => inert = yes(value),
            PropId::Enter | PropId::Exit | PropId::Shared => goes |= *value != Value::Unset,
            _ => {}
        });
        let node = &mut self.nodes[ix];
        let new = !node.has(Flags::MET);
        node.set(Flags::MET);
        if autofocus && new {
            crate::input::wants_focus(self, ix);
        }
        let node = &mut self.nodes[ix];
        node.put(Flags::OWN_DISABLED, disabled);
        node.put(Flags::ANIMATED, animated);
        if inert != node.is_inert() {
            node.own().inert = inert;
            // Other things may be under the pointer now.
            self.mark_paint(ix, Flags::REPAINT);
        }
        let node = &mut self.nodes[ix];
        if goes != node.has(Flags::GOES) {
            motion::goes(self, ix, goes);
        }
        let node = &self.nodes[ix];
        let parent = node.parent;
        let around = node.kind != NodeKind::Layer
            && parent != NIL
            && self.nodes[parent].is(Interaction::Disabled);
        let node = &self.nodes[ix];
        let mut state = node.state;
        for (what, on) in [
            (Interaction::Disabled, disabled || around),
            (Interaction::Selected, selected),
            (Interaction::Checked, checked),
        ] {
            state = if on {
                state | bit(what)
            } else {
                state & !bit(what)
            };
        }
        if (state ^ node.state) & bit(Interaction::Disabled) != 0 {
            self.dirty_children(ix, dirty::MEANING);
        }
        crate::access::changed(self, ix);
        if self.in_cells() && matches!(self.nodes[ix].kind, NodeKind::Text | NodeKind::Span) {
            // Terminals open links themselves, so where one leads is a part of what is painted.
            self.repaint_with_text(ix);
        }
        state
    }

    fn dirty_children(&mut self, ix: u32, what: u8) {
        for at in 0..self.nodes.children(ix).len() {
            let child = self.nodes.children(ix)[at];
            self.dirty(child, what);
        }
    }

    /// Calls `set` for every property of a group that a node has, with the value that it shows now.
    pub(crate) fn build(
        &mut self,
        ix: u32,
        group: Group,
        mut set: impl FnMut(&mut Self, PropId, &Value),
    ) {
        if !self.nodes[ix].has(Flags::ANIMATED) && !motion::is_moving(self, ix) {
            let mut values = std::mem::take(&mut self.values);
            self.each_value(ix, group, |prop, value| values.push((prop, value.clone())));
            for (prop, value) in &values {
                set(self, *prop, value);
            }
            values.clear();
            self.values = values;
            return;
        }
        // Everything that rules may set can move, also back to its default. Each property has one value to go to.
        let mut values = std::mem::take(&mut self.values);
        let stack = self.sheets.stack(self.nodes[ix].stack);
        for e in stack.entries(group) {
            if !values.iter().any(|(prop, _)| *prop == e.prop) {
                values.push((e.prop, Value::Unset));
            }
        }
        self.each_value(ix, group, |prop, value| {
            if let Some((_, slot)) = values.iter_mut().find(|(p, _)| *p == prop) {
                *slot = value.clone();
            }
        });
        for (prop, target) in &values {
            let value = if prop.animatable() {
                motion::shown(self, ix, *prop, target)
            } else {
                target.clone()
            };
            set(self, *prop, &value);
        }
        values.clear();
        self.values = values;
    }

    /// Whether a node's values can be the ones other nodes with the same styles have.
    fn shares(&self, ix: u32) -> bool {
        !self.nodes[ix].has(Flags::ANIMATED) && !motion::is_moving(self, ix)
    }

    fn update_layout_style(&mut self, ix: u32) {
        let style = if self.shares(ix) {
            let node = &self.nodes[ix];
            let tokens = &self.themes[usize::from(node.theme)].tokens;
            let slots = node.slots();
            let stack = self.sheets.stack(node.stack);
            let holding = self.holding(node, ix, stack);
            let stack = self.sheets.stack_mut(node.stack);
            stack.shared_layout(node.theme, node.rules, |stack| {
                let mut style = LayoutStyle::default();
                let mut others = Vec::new();
                for e in stack.applying(Group::Layout, &holding) {
                    let value = e.source.read(slots, tokens);
                    if is_other_limit(e.prop) {
                        others.push((e.prop, value));
                    } else {
                        set_layout(&mut style, e.prop, value);
                    }
                }
                for (prop, value) in others {
                    set_layout(&mut style, prop, value);
                }
                style
            })
        } else {
            let mut style = LayoutStyle::default();
            let mut others = Vec::new();
            self.build(ix, Group::Layout, |_, prop, value| {
                if is_other_limit(prop) {
                    others.push((prop, value.clone()));
                } else {
                    set_layout(&mut style, prop, value);
                }
            });
            for (prop, value) in &others {
                set_layout(&mut style, *prop, value);
            }
            Rc::new(style)
        };
        let style = self.fit_cells(ix, style);
        let node = &mut self.nodes[ix];
        let kind = node.kind;
        let before = node.base_layout();
        if Rc::ptr_eq(before, &style) || same_layout(before, &style) {
            return;
        }
        // Something in it can be seen now that couldn't be before, or the other way around, and may have a layer attached.
        let cuts = before.clip != style.clip;
        if cuts {
            self.remember(ix);
        }
        let node = &mut self.nodes[ix];
        let before = node.base_layout();
        if before.sticky != style.sticky {
            let sticks = style.sticky != Sticky::Off;
            node.put(Flags::STICKY, sticks);
            self.list(ix);
        }
        let node = &mut self.nodes[ix];
        if let Some(own) = &mut node.own
            && own.base.is_some()
        {
            own.base = Some(style);
        } else {
            node.layout = style;
        }
        self.adjust_layout(ix);
        self.mark_layout(ix, true);
        if matches!(kind, NodeKind::Text | NodeKind::TextInput) {
            // Its letters can be somewhere else in a box that stays the same.
            access::changed(self, ix);
        } else if cuts || self.nodes[ix].clips() {
            // Less can be seen of what is inside if a border is wider.
            access::moved(self);
        }
        // Borders are part of it, but only painted.
        self.mark_paint(ix, if cuts { Flags::MOVED } else { Flags::REPAINT });
        self.layers_stale |= cuts && !self.layers.is_empty();
    }

    /// Brings a node's layout style up to date with what the scene itself adds: room for items of a lazy container
    /// that don't exist, sizes relative to the anchor of a layer, and the edges of the window that the system covers.
    pub(crate) fn adjust_layout(&mut self, ix: u32) {
        let node = &self.nodes[ix];
        let pads = node.lazy().map_or((0.0, 0.0), |lazy| lazy.pads);
        let layer = node
            .layer()
            .map(|layer| (layer.limits, layer.is_in_window()));
        let base = node.base_layout().clone();
        let [top, right, bottom, left] = self.window.insets;
        let covered = (ix == self.root && self.window.insets != [0.0; 4]).then_some(Edges {
            top,
            end: if self.rtl { left } else { right },
            bottom,
            start: if self.rtl { right } else { left },
        });
        let room = node
            .is_pin()
            .then(|| (node.kind, crate::space::room_of_pin(node)));
        if pads == (0.0, 0.0) && layer.is_none() && covered.is_none() && room.is_none() {
            if self.nodes[ix]
                .own
                .as_ref()
                .is_some_and(|own| own.base.is_some())
            {
                self.nodes[ix].own().base = None;
                self.nodes[ix].layout = base;
                self.mark_layout(ix, true);
            }
            return;
        }
        let mut style = adjusted(&base, pads, layer);
        if let Some((kind, room)) = room {
            (style.max_width, style.max_height) = (room.width.into(), room.height.into());
            if kind == mosaic_abi::NodeKind::Backdrop {
                style.width = Extent::Px(room.width);
                style.height = Extent::Px(room.height);
            }
        }
        if let Some(covered) = covered {
            style.pad.top += covered.top;
            style.pad.end += covered.end;
            style.pad.bottom += covered.bottom;
            style.pad.start += covered.start;
        }
        let node = &mut self.nodes[ix];
        node.own().base = Some(base);
        if !same_layout(&node.layout, &style) {
            node.layout = Rc::new(style);
            self.mark_layout(ix, true);
        }
    }

    fn update_look(&mut self, ix: u32) {
        let look = if self.shares(ix) {
            let node = &self.nodes[ix];
            let tokens = &self.themes[usize::from(node.theme)].tokens;
            let slots = node.slots();
            let stack = self.sheets.stack(node.stack);
            let holding = self.holding(node, ix, stack);
            let stack = self.sheets.stack_mut(node.stack);
            stack.shared_look(node.theme, node.rules, |stack| {
                let mut look = Look::default();
                for e in stack.applying(Group::Look, &holding) {
                    look.set(e.prop, e.source.read(slots, tokens));
                }
                look
            })
        } else {
            let mut look = Look::default();
            self.build(ix, Group::Look, |_, prop, value| look.set(prop, value));
            Rc::new(look)
        };
        let node = &self.nodes[ix];
        if Rc::ptr_eq(&node.look, &look) || node.look == look {
            return;
        }
        // What is cut is cut at the corners, too.
        let moves = node.look.moves(&look) || node.clips() && node.look.radii != look.radii;
        self.remember(ix);
        for fill in [&look.background, &look.scrim] {
            if let Fill::Paint(paint) = fill {
                self.want_pictures(&paint.clone());
            }
        }
        let was = self.nodes[ix].look.clone();
        for (place, old, new) in [
            (Shows::Background, &was.background, &look.background),
            (Shows::Scrim, &was.scrim, &look.scrim),
        ] {
            if matches!(old, Fill::Paint(_)) && old != new {
                let (old, new) = (pictures_of(old), pictures_of(new));
                self.pictures.replace(ix, place, &old, &new);
            }
        }
        if look.z != 0
            && let Some(parent) = self.nodes.parent(ix)
        {
            self.nodes[parent].set(Flags::HAS_Z);
        }
        let node = &mut self.nodes[ix];
        let changes_order = node.is_layer() && node.look.z != look.z;
        node.look = look;
        if changes_order {
            self.order_layers();
        }
        self.find_backdrop(ix);
        self.mark_paint(ix, if moves { Flags::MOVED } else { Flags::REPAINT });
        if self.nodes[ix].kind == NodeKind::Span {
            // The text paints what is behind its letters.
            self.repaint_with_text(ix);
        }
        // Something in it may have a layer attached.
        self.layers_stale |= moves && !self.layers.is_empty();
    }

    /// Finds out again whether a node looks at what is behind it.
    pub(crate) fn find_backdrop(&mut self, ix: u32) {
        let node = &mut self.nodes[ix];
        let looks = node.look.backdrop_blur > 0.0 || node.is_effect();
        if looks != node.has(Flags::BACKDROP) {
            node.put(Flags::BACKDROP, looks);
            self.list(ix);
        }
    }

    /// Notes the pictures of a fill, so that the host is asked for them.
    fn want_pictures(&mut self, paint: &crate::Paint) {
        match paint {
            crate::Paint::Picture(image) => self.pictures.want(*image),
            crate::Paint::Layers(all) => all.iter().for_each(|p| self.want_pictures(p)),
            _ => {}
        }
    }

    fn update_inherited(&mut self, ix: u32) {
        let node = &self.nodes[ix];
        let from = match node.parent {
            NIL => Rc::new(Inherited {
                rtl: self.rtl,
                ..Inherited::default()
            }),
            parent => self.nodes[parent].inherited.inside(),
        };
        let from = match node.own_theme() {
            Some(theme) if ix != self.root => Rc::new(self.start_again(theme, &from)),
            _ => from,
        };
        if ix == self.root && self.themes.len() > 1 {
            // Others start with the values of this one.
            for other in self.nodes.alive().collect::<Vec<_>>() {
                if self.nodes[other].own_theme().is_some() {
                    self.dirty(other, dirty::INHERITED);
                }
            }
        }
        let node = &self.nodes[ix];
        let stack = self.sheets.stack(node.stack);
        let new = if stack.groups & dirty::INHERITED == 0 {
            from
        } else if self.shares(ix) {
            let key = stack.inherited_key(node.theme, node.rules);
            if let (Some(key), Some((parent, rules, result))) = (key, &stack.inherited)
                && *rules == key
                && Rc::ptr_eq(parent, &from)
            {
                result.clone()
            } else {
                let made = Rc::new(self.make_inherited(ix, &from));
                if let Some(key) = key {
                    let stack = self.sheets.stack_mut(self.nodes[ix].stack);
                    stack.inherited = Some((from, key, made.clone()));
                }
                made
            }
        } else {
            Rc::new(self.make_inherited(ix, &from))
        };
        let node = &mut self.nodes[ix];
        if Rc::ptr_eq(&node.inherited, &new) {
            return;
        }
        let old = std::mem::replace(&mut node.inherited, new);
        let new = &node.inherited;
        if !old.differs(new) {
            // Children still share the old one. That would cost memory, but nothing else.
            return self.dirty_children(ix, dirty::INHERITED);
        }
        // What is selected has the color of the ring, if it has none of its own.
        let shows_ring = match &node.content {
            Content::Text(text) => text.selected.0 < text.selected.1,
            content => matches!(content, Content::Input(_)),
        } || node.is(Interaction::FocusVisible);
        let (reshapes, ring, color) = (
            old.reshapes(new),
            old.focus_ring != new.focus_ring && shows_ring,
            old.color != new.color,
        );
        let resizes = old.text.line != new.text.line;
        let turns = old.rtl != new.rtl;
        match node.kind {
            NodeKind::Text | NodeKind::Span | NodeKind::TextInput => {
                if reshapes {
                    self.stale_text(ix);
                } else if color {
                    self.repaint_with_text(ix);
                }
            }
            NodeKind::Icon => {
                // Without a size it is as high as a line.
                if resizes {
                    self.mark_layout(ix, false);
                }
                if resizes || color {
                    self.mark_paint(ix, Flags::REPAINT);
                }
            }
            _ => {}
        }
        if ring {
            self.mark_paint(ix, Flags::REPAINT);
        }
        if turns {
            self.turn_round(ix);
        }
        self.dirty_children(ix, dirty::INHERITED);
    }

    /// Start is at the other side of a node than before.
    fn turn_round(&mut self, ix: u32) {
        let node = &mut self.nodes[ix];
        if let Some(scroll) = node.scroll_mut() {
            scroll.offset.x = -scroll.offset.x;
        }
        if let Content::Canvas(drawing) = &mut node.content {
            drawing.outdate();
            self.mark_redraw(ix);
        }
        // Some icons are shown the other way round.
        if self.nodes[ix].kind == NodeKind::Icon {
            self.dirty(ix, dirty::CONTENT);
        }
        self.mark_layout(ix, true);
        if !self.nodes[ix].has(Flags::FRESH) {
            // Where it was painted can't be told from how it is now.
            self.damage.all();
            self.recount();
            crate::access::moved(self);
        }
    }

    fn make_inherited(&mut self, ix: u32, from: &Rc<Inherited>) -> Inherited {
        let mut made = (**from).clone();
        self.build(ix, Group::Inherited, |scene, prop, value| {
            made.set(prop, value, from, &mut scene.fonts.borrow_mut());
        });
        made
    }

    /// Notes that a text, or the text around a span, has to be laid out again.
    pub(crate) fn stale_text(&mut self, ix: u32) {
        let ix = match self.nodes[ix].kind {
            NodeKind::Span => match self.nodes.parent(ix) {
                Some(parent) => parent,
                None => return,
            },
            _ => ix,
        };
        let node = &mut self.nodes[ix];
        // Others are listed when they are put into the tree.
        if node.has(Flags::ATTACHED) && !node.has(Flags::STALE_TEXT) {
            self.stale_texts.push(ix);
        }
        node.set(Flags::STALE_TEXT);
    }

    /// Has a node painted again. A part of a text is painted with the text.
    pub(crate) fn repaint_with_text(&mut self, ix: u32) {
        let ix = match self.nodes[ix].kind {
            NodeKind::Span => self.nodes.parent(ix).unwrap_or(ix),
            _ => ix,
        };
        self.mark_paint(ix, Flags::REPAINT);
    }

    /// Computes what only nodes of one kind have.
    fn update_content(&mut self, ix: u32) {
        match self.nodes[ix].kind {
            NodeKind::Text => self.update_text(ix),
            NodeKind::Span => self.update_span(ix),
            NodeKind::TextInput => edit::update(self, ix),
            NodeKind::Image => self.update_image(ix),
            NodeKind::Icon => self.update_icon(ix),
            NodeKind::Scroll => self.update_scroll_style(ix),
            NodeKind::Layer => self.update_layer_style(ix),
            NodeKind::Column => self.update_lazy_style(ix),
            _ => {
                self.in_space(Step::Describe(ix));
            }
        }
    }

    fn update_image(&mut self, ix: u32) {
        let mut new = crate::picture::ImageNode::default();
        self.each_value(ix, Group::Content, |prop, value| match (prop, value) {
            (PropId::Source, Value::Image(image)) => new.source = *image,
            (PropId::Source, _) => new.source = crate::ImageRef(0),
            (PropId::Fit, _) => {
                new.fit = case(value, mosaic_abi::Fit::from_u8, mosaic_abi::Fit::Cover);
            }
            _ => {}
        });
        self.pictures.want(new.source);
        let node = &mut self.nodes[ix];
        let old = match &node.content {
            Content::Image(image) if *image == new => return,
            Content::Image(image) => image.source,
            _ => crate::ImageRef(0),
        };
        node.content = Content::Image(new);
        let before = self.pictures.shown_size(ix, old);
        if old != new.source {
            self.pictures
                .replace(ix, Shows::Content, &[old], &[new.source]);
        }
        if before != self.pictures.shown_size(ix, new.source) {
            self.mark_layout(ix, false);
        }
        self.mark_paint(ix, Flags::REPAINT);
    }

    fn update_icon(&mut self, ix: u32) {
        let mut icon = None;
        let mut lines = f32::NAN;
        let mut mirror = true;
        self.each_value(ix, Group::Content, |prop, value| match (prop, value) {
            (PropId::Data, Value::Icon(data)) => icon = Some(data.clone()),
            (PropId::Data, _) => icon = None,
            (PropId::StrokeWidth, Value::F32(v)) => lines = *v,
            (PropId::StrokeWidth, _) => lines = f32::NAN,
            (PropId::Mirror, value) => mirror = *value != Value::Bool(false),
            _ => {}
        });
        let new = icon.map(|icon| {
            let own = icon.stroke.max(0.0);
            // A filled icon has no lines that could be thicker.
            let lines = if lines.is_finite() && own > 0.0 {
                lines.max(0.0)
            } else {
                own
            };
            let mirrored = self.nodes[ix].is_rtl() && mirror && icon.mirrored;
            let (number, path) = self.pictures.icon(&icon, mirrored);
            Box::new(crate::picture::IconNode {
                icon,
                mirrored,
                lines,
                number,
                path,
            })
        });
        let node = &mut self.nodes[ix];
        let old = match &node.content {
            Content::Icon(old) => Some(old),
            _ => None,
        };
        if old == new.as_ref() {
            return;
        }
        // It is as large as a line of text, whatever it shows, but nothing has no size.
        let resized = old.is_some() != new.is_some();
        // One that is mirrored is turned the other way.
        let is_turned = node.is_mirrored() != new.as_ref().is_some_and(|new| new.mirrored);
        if is_turned {
            self.remember(ix);
        }
        let node = &mut self.nodes[ix];
        node.content = new.map_or(Content::None, Content::Icon);
        if resized {
            self.mark_layout(ix, false);
        }
        let what = if is_turned {
            Flags::REPAINT.and(Flags::MOVED)
        } else {
            Flags::REPAINT
        };
        self.mark_paint(ix, what);
    }
}

/// A layout style with the room for items of a lazy container that don't exist, and the limits of a layer, with whether it is in the window.
pub(crate) fn adjusted(
    base: &LayoutStyle,
    pads: (f32, f32),
    layer: Option<(Limits, bool)>,
) -> LayoutStyle {
    let mut style = base.clone();
    style.pad.top += pads.0;
    style.pad.bottom += pads.1;
    style.loose = pads.0 + pads.1;
    if let Some((limits, in_window)) = layer {
        style.beside = !in_window;
        let part = |e: Extent, of: f32| match e {
            Extent::Ratio(part) => Extent::Px(part * of),
            other => other,
        };
        let limit = |limit: Limit, of: f32, room: f32| {
            let limit = limit.as_part().map_or(limit, |part| Limit::px(part * of));
            if limit.is_hug() {
                // The window limits a layer anyway.
                limit
            } else {
                // `min` ignores what isn't a number, which stands for no limit.
                Limit::px(room.min(limit.length()))
            }
        };
        let least =
            |limit: Limit, of: f32| limit.as_part().map_or(limit, |part| Limit::px(part * of));
        style.width = part(style.width, limits.anchor.width);
        style.height = part(style.height, limits.anchor.height);
        style.min_width = least(style.min_width, limits.anchor.width);
        style.min_height = least(style.min_height, limits.anchor.height);
        style.max_width = limit(style.max_width, limits.anchor.width, limits.room.width);
        style.max_height = limit(style.max_height, limits.anchor.height, limits.room.height);
    }
    style
}

/// Whether two styles are the same, limits that aren't set (NaN) included.
fn same_layout(a: &LayoutStyle, b: &LayoutStyle) -> bool {
    // Names every field, so that a new one isn't forgotten.
    let LayoutStyle {
        width,
        height,
        min_width,
        max_width,
        min_height,
        max_height,
        fill,
        aspect,
        pad,
        loose,
        border,
        gap,
        line_gap,
        columns,
        rows,
        column_span,
        row_span,
        align,
        align_self,
        justify,
        axis,
        sticky,
        clip,
        beside,
    } = a;
    let same = |a: &f32, b: &f32| a == b || (a.is_nan() && b.is_nan());
    (width, height) == (&b.width, &b.height)
        && (min_width, max_width) == (&b.min_width, &b.max_width)
        && (min_height, max_height) == (&b.min_height, &b.max_height)
        && same(fill, &b.fill)
        && same(aspect, &b.aspect)
        && (pad, border) == (&b.pad, &b.border)
        && same(loose, &b.loose)
        && same(gap, &b.gap)
        && same(line_gap, &b.line_gap)
        && (column_span, row_span) == (&b.column_span, &b.row_span)
        && (align, align_self) == (&b.align, &b.align_self)
        && (justify, axis, sticky) == (&b.justify, &b.axis, &b.sticky)
        && (clip, beside) == (&b.clip, &b.beside)
        && (columns, rows) == (&b.columns, &b.rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_without_limits_are_the_same() {
        let a = LayoutStyle::default();
        assert!(same_layout(&a, &a.clone()));
        let b = LayoutStyle {
            max_width: Limit::px(10.0),
            ..a.clone()
        };
        assert!(!same_layout(&a, &b));
        assert!(same_layout(&b, &b.clone()));
        // Which counts as 0.
        let c = LayoutStyle {
            max_width: Limit::px(-1.0),
            ..a.clone()
        };
        assert!(!same_layout(&a, &c));
    }
}
