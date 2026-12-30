//! Updates for AccessKit, which speaks to assistive technology on every system, and what it wants from views.

use accesskit::{
    Action, ActionData, ActionRequest, Affine, HasPopup, Live as KitLive, Node, NodeId as KitId,
    Rect as KitRect, Role as KitRole, TextDirection, TextPosition, TextSelection, Toggled, TreeId,
    TreeInfo, TreeUpdate,
};
use mosaic_abi::{InputKind, Live, NodeKind, PropId, Role, Tristate};

use super::{AccessActions, AccessNode, AccessRun, AccessText, AccessUpdate, uikit};
use crate::{AssistAction, Input, NodeId, Rect, Scene, Value};

/// Numbers of runs of text have this bit. Those of nodes don't: they would have to be used two billion times.
const RUN: u64 = 1 << 63;

/// The numbers of what is only read out: when there is time, and at once. No run has them.
const VOICES: [KitId; 2] = [KitId(u64::MAX - 1), KitId(u64::MAX)];

fn id(node: NodeId) -> KitId {
    KitId(node.to_u64())
}

/// The number of a run in the text of a node.
fn run_id(node: NodeId, run: usize) -> KitId {
    KitId(RUN | (run as u64 & 0x7fff_ffff) << 32 | u64::from(node.index()))
}

pub(super) fn rect(r: &Rect) -> KitRect {
    let (x, y) = (f64::from(r.origin.x), f64::from(r.origin.y));
    KitRect::new(
        x,
        y,
        x + f64::from(r.size.width),
        y + f64::from(r.size.height),
    )
}

fn role(item: &AccessNode) -> KitRole {
    match item.role {
        Role::None => KitRole::Window,
        Role::Button => KitRole::Button,
        Role::Link => KitRole::Link,
        Role::Heading => KitRole::Heading,
        Role::Text => KitRole::Label,
        Role::Image => KitRole::Image,
        Role::TextField | Role::SearchField => match item.field {
            Some(field) if field.secure => KitRole::PasswordInput,
            Some(field) if field.multiline => KitRole::MultilineTextInput,
            _ if item.role == Role::SearchField => KitRole::SearchInput,
            Some(field) => match field.kind {
                InputKind::Email => KitRole::EmailInput,
                InputKind::Url => KitRole::UrlInput,
                InputKind::Phone => KitRole::PhoneNumberInput,
                InputKind::Number | InputKind::Decimal => KitRole::NumberInput,
                _ => KitRole::TextInput,
            },
            None => KitRole::TextInput,
        },
        Role::Checkbox => KitRole::CheckBox,
        Role::Switch => KitRole::Switch,
        Role::Radio => KitRole::RadioButton,
        Role::RadioGroup => KitRole::RadioGroup,
        Role::Slider => KitRole::Slider,
        Role::Stepper => KitRole::SpinButton,
        Role::Progress => KitRole::ProgressIndicator,
        Role::ComboBox if item.field.is_some() => KitRole::EditableComboBox,
        Role::ComboBox => KitRole::ComboBox,
        Role::ListBox => KitRole::ListBox,
        Role::Option => KitRole::ListBoxOption,
        Role::List => KitRole::List,
        Role::ListItem => KitRole::ListItem,
        Role::Tree => KitRole::Tree,
        Role::TreeItem => KitRole::TreeItem,
        Role::Table => KitRole::Table,
        Role::TableRow => KitRole::Row,
        Role::Cell => KitRole::Cell,
        Role::ColumnHeader => KitRole::ColumnHeader,
        Role::TabList => KitRole::TabList,
        Role::Tab => KitRole::Tab,
        Role::TabPanel => KitRole::TabPanel,
        Role::Menu => KitRole::Menu,
        Role::MenuBar => KitRole::MenuBar,
        Role::MenuItem if item.checked != Tristate::Unset => KitRole::MenuItemCheckBox,
        Role::MenuItem => KitRole::MenuItem,
        Role::Dialog => KitRole::Dialog,
        Role::AlertDialog => KitRole::AlertDialog,
        Role::Alert => KitRole::Alert,
        Role::Status => KitRole::Status,
        Role::Tooltip => KitRole::Tooltip,
        Role::Group => KitRole::Group,
        Role::Toolbar => KitRole::Toolbar,
        Role::Form => KitRole::Form,
        Role::Separator => KitRole::Splitter,
        Role::Main => KitRole::Main,
        Role::Navigation => KitRole::Navigation,
        Role::Banner => KitRole::Banner,
        Role::Footer => KitRole::ContentInfo,
        Role::Aside => KitRole::Complementary,
        Role::Article => KitRole::Article,
        Role::Region => KitRole::Region,
        Role::Search => KitRole::Search,
    }
}

/// Whether views with this role say whether they are chosen, also when they aren't.
fn is_chosen(role: Role) -> bool {
    matches!(role, Role::Option | Role::Tab | Role::TreeItem)
}

fn toggled(state: Tristate) -> Option<Toggled> {
    match state {
        Tristate::Unset => None,
        Tristate::Off => Some(Toggled::False),
        Tristate::On => Some(Toggled::True),
        Tristate::Mixed => Some(Toggled::Mixed),
    }
}

/// One item as AccessKit wants it, with the runs of its text.
fn add(scene: &Scene, item: &AccessNode, out: &mut Vec<(KitId, Node)>) {
    let mut node = Node::new(role(item));
    let runs = item.text.as_ref().map_or(0, |text| text.runs.len());
    let runs = (0..runs).map(|run| run_id(item.node, run));
    let mut children: Vec<KitId> = runs.chain(item.children.iter().map(|&c| id(c))).collect();
    if item.parent.is_none() {
        let voices = VOICES.iter().zip(&scene.access.voices);
        children.extend(voices.filter_map(|(id, words)| words.as_ref().map(|_| *id)));
    }
    if !children.is_empty() {
        node.set_children(children);
    }
    node.set_bounds(rect(&item.bounds));
    if !item.label.is_empty() {
        // Plain text has no name, it is what it says.
        match item.role {
            Role::Text => node.set_value(&*item.label),
            _ => node.set_label(&*item.label),
        }
    }
    if item.field.is_some() || !item.value.is_empty() {
        node.set_value(&*item.value);
    }
    if !item.hint.is_empty() {
        node.set_description(&*item.hint);
    }
    if !item.keys.is_empty() {
        node.set_keyboard_shortcut(&*item.keys);
    }
    if !item.placeholder.is_empty() {
        node.set_placeholder(&*item.placeholder);
    }
    if !item.id.is_empty() {
        node.set_author_id(&*item.id);
    }
    if item.level > 0 {
        node.set_level(item.level as usize - 1);
    }
    if let Some(state) = toggled(item.checked) {
        node.set_toggled(state);
    }
    match item.expanded {
        Tristate::Unset => {}
        state => node.set_expanded(state != Tristate::Off),
    }
    if item.role == Role::MenuItem && item.expanded != Tristate::Unset {
        node.set_has_popup(HasPopup::Menu);
    }
    if item.several {
        node.set_multiselectable();
    }
    if item.selected || is_chosen(item.role) {
        node.set_selected(item.selected);
    }
    if item.disabled {
        node.set_disabled();
    }
    if item.modal {
        node.set_modal();
    }
    match item.live {
        Live::Off => {}
        Live::Polite => node.set_live(KitLive::Polite),
        Live::Assertive => node.set_live(KitLive::Assertive),
    }
    if let Some(range) = &item.range {
        node.set_numeric_value(f64::from(range.now));
        if range.min != range.max {
            node.set_min_numeric_value(f64::from(range.min));
            node.set_max_numeric_value(f64::from(range.max));
        }
    }
    if item.field.is_some_and(|field| field.read_only) {
        node.set_read_only();
    }
    if let Some(name) = item.labelled_by {
        node.set_labelled_by([id(name)]);
    }
    if let Some(more) = item.described_by {
        node.set_described_by([id(more)]);
    }
    if let Some(list) = item.controls {
        node.set_controls([id(list)]);
    }
    if let Some(active) = item.active {
        node.set_active_descendant(id(active));
    }
    if let Some(count) = item.count {
        node.set_size_of_set(count as usize);
    }
    let known_count = |parent: NodeId| {
        let tree = scene.access.last.as_ref()?;
        tree.get(parent)?.count
    };
    if let Some((n, _)) = item.position
        && item.parent.and_then(known_count).is_some()
    {
        node.set_position_in_set(n as usize - 1);
    }
    if item.role == Role::Link
        && let Value::Str(to) = scene.prop(item.node, PropId::Href)
        && !to.is_empty()
    {
        node.set_url(&*to);
    }
    if scene.kind(item.node) == Some(NodeKind::Scroll) {
        node.set_clips_children();
    }
    actions(item, &mut node);
    if scene.access.uikit {
        uikit::fit(scene, item, &mut node);
    }
    if item.parent.is_none() {
        // Everything is in px.
        node.set_transform(Affine::scale(f64::from(scene.scale())));
    }
    if let Some(text) = &item.text {
        if let Some((anchor, caret)) = text.selection {
            node.set_text_selection(TextSelection {
                anchor: position(item.node, text, anchor),
                focus: position(item.node, text, caret),
            });
        }
        out.push((id(item.node), node));
        for at in 0..text.runs.len() {
            out.push((run_id(item.node, at), run(item.node, text, at)));
        }
        return;
    }
    out.push((id(item.node), node));
}

/// An element that nobody can go to. Systems read out what it says when that changes.
fn voice(words: &str, live: KitLive) -> Node {
    let mut node = Node::new(KitRole::Label);
    node.set_value(words);
    node.set_live(live);
    node
}

fn actions(item: &AccessNode, node: &mut Node) {
    let all = [
        (AccessActions::PRESS, Action::Click),
        (AccessActions::FOCUS, Action::Focus),
        (AccessActions::INCREMENT, Action::Increment),
        (AccessActions::DECREMENT, Action::Decrement),
        (AccessActions::SET_TEXT, Action::SetValue),
        (AccessActions::SCROLL_INTO_VIEW, Action::ScrollIntoView),
    ];
    for (ours, theirs) in all {
        if item.actions.has(ours) {
            node.add_action(theirs);
        }
    }
    if item.actions.has(AccessActions::PRESS) {
        match item.expanded {
            Tristate::Off => node.add_action(Action::Expand),
            Tristate::On | Tristate::Mixed => node.add_action(Action::Collapse),
            Tristate::Unset => {}
        }
    }
    if item.actions.has(AccessActions::SET_TEXT) {
        node.add_action(Action::ReplaceSelectedText);
    }
    if item.field.is_some() && item.actions.has(AccessActions::FOCUS) {
        node.add_action(Action::SetTextSelection);
    }
}

/// A place in a text by the run it is in.
fn position(node: NodeId, text: &AccessText, at: u32) -> TextPosition {
    let next = text.runs.partition_point(|run| run.range.start <= at);
    let number = next.saturating_sub(1);
    let mut chars = text.runs[number].range.start;
    let run = &text.runs[number];
    let mut letters = 0;
    let mut bytes = 0;
    for &len in run.letters.iter() {
        if chars >= at {
            break;
        }
        let end = bytes + usize::from(len);
        chars += run.text[bytes..end].chars().count() as u32;
        bytes = end;
        letters += 1;
    }
    TextPosition {
        node: run_id(node, number),
        character_index: letters,
    }
}

fn run(input: NodeId, text: &AccessText, at: usize) -> Node {
    let run: &AccessRun = &text.runs[at];
    let mut node = Node::new(KitRole::TextRun);
    node.set_value(&*run.text);
    node.set_character_lengths(&*run.letters);
    node.set_word_starts(&*run.words);
    node.set_text_direction(match run.rtl {
        true => TextDirection::RightToLeft,
        false => TextDirection::LeftToRight,
    });
    if run.places.len() == run.letters.len() {
        node.set_character_positions(run.places.iter().map(|p| p.0).collect::<Vec<_>>());
        node.set_character_widths(run.places.iter().map(|p| p.1).collect::<Vec<_>>());
    }
    let mut place = run.rect;
    place.origin.x += text.at.x;
    place.origin.y += text.at.y;
    node.set_bounds(rect(&place));
    let on_line = |at: Option<usize>| {
        let at = at.filter(|&at| {
            text.runs
                .get(at)
                .is_some_and(|other| other.line == run.line)
        })?;
        Some(run_id(input, at))
    };
    if let Some(before) = on_line(at.checked_sub(1)) {
        node.set_previous_on_line(before);
    }
    if let Some(after) = on_line(Some(at + 1)) {
        node.set_next_on_line(after);
    }
    node
}

impl Scene {
    /// The whole accessibility tree for AccessKit, for when it asks for it the first time. [`accesskit_update`] then
    /// says what changed since.
    ///
    /// [`accesskit_update`]: Self::accesskit_update
    pub fn accesskit_tree(&mut self) -> TreeUpdate {
        // It may take the place of one that is there, such as when the window gets another title. What has to be read out stays.
        let old = std::mem::take(&mut self.access);
        self.access.said = old.said;
        self.access.now = old.now;
        self.access.later = old.later;
        self.access.voices = old.voices;
        self.access.uikit = old.uikit;
        let root = self.root();
        let update = self.access_update().unwrap_or(AccessUpdate {
            changed: Vec::new(),
            removed: Vec::new(),
            focus: root,
            said: None,
            aside: None,
        });
        self.kit(&update, true)
    }

    /// What is different in the accessibility tree since the last time, for AccessKit. Call it after every
    /// [`frame`](Self::frame) while assistive technology is used. Nothing if everything is the same.
    pub fn accesskit_update(&mut self) -> Option<TreeUpdate> {
        let is_first = self.access.last.is_none();
        let scale = self.scale();
        let rescaled = std::mem::replace(&mut self.access.scale, scale) != scale;
        let update = self.access_update();
        if !rescaled || is_first {
            return update.map(|update| self.kit(&update, is_first));
        }
        // Only the outermost item knows the scale.
        let last = self.access.last.as_ref()?;
        let outermost = last.items.first()?.clone();
        let mut update = update.unwrap_or(AccessUpdate {
            changed: Vec::new(),
            removed: Vec::new(),
            focus: last.focus,
            said: None,
            aside: None,
        });
        if update.changed.first().map(|item| item.node) != Some(outermost.node) {
            update.changed.insert(0, outermost);
        }
        Some(self.kit(&update, false))
    }

    fn kit(&mut self, update: &AccessUpdate, is_first: bool) -> TreeUpdate {
        self.access.uikit |= cfg!(target_os = "ios");
        self.access.scale = self.scale();
        let mut nodes = Vec::with_capacity(update.changed.len());
        let (mut is_new, mut has_words) = (false, [false; 2]);
        let lives = [KitLive::Polite, KitLive::Assertive];
        for (at, words) in [&update.aside, &update.said].into_iter().enumerate() {
            let Some(words) = words else { continue };
            let old = &mut self.access.voices[at];
            is_new |= old.is_none();
            // The same text again is a change only if something that nobody hears is different.
            let words = if old.as_ref() == Some(words) {
                format!("{words}\u{a0}").into()
            } else {
                words.clone()
            };
            *old = Some(words);
            has_words[at] = true;
        }
        for (at, words) in self.access.voices.iter().enumerate() {
            if let Some(words) = words.as_ref().filter(|_| has_words[at] || is_first) {
                nodes.push((VOICES[at], voice(words, lives[at])));
            }
        }
        if is_new {
            // They are in the outermost item from now on.
            let outermost = (self.access.last.as_ref()).and_then(|tree| tree.items.first());
            let is_known = (outermost.zip(update.changed.first()))
                .is_some_and(|(outermost, first)| outermost.node == first.node);
            if let Some(item) = outermost.filter(|_| !is_known) {
                add(self, item, &mut nodes);
            }
        }
        for item in &update.changed {
            add(self, item, &mut nodes);
        }
        TreeUpdate {
            nodes,
            tree: is_first.then(|| TreeInfo::new(id(self.root()))),
            tree_id: TreeId::ROOT,
            focus: id(update.focus),
        }
    }

    /// What assistive technology wants through AccessKit, as input for the scene, in this order. Nothing if the view is
    /// gone or that can't be done.
    pub fn accesskit_input(&self, request: &ActionRequest) -> Vec<Input> {
        let bits = request.target_node.0;
        let node = if bits & RUN != 0 {
            self.nodes.id_at(bits as u32)
        } else {
            NodeId::from_u64(bits)
        };
        let Some(node) = node.filter(|&node| self.is_alive(node)) else {
            return Vec::new();
        };
        let assist = |action| Input::Assist {
            node: node.to_u64(),
            action,
        };
        let one = |action| vec![assist(action)];
        match (request.action, &request.data) {
            (Action::Click | Action::Expand | Action::Collapse, _) => one(AssistAction::Press),
            (Action::Focus, _) => one(AssistAction::Focus),
            (Action::Increment, _) => one(AssistAction::Increment),
            (Action::Decrement, _) => one(AssistAction::Decrement),
            (Action::ScrollIntoView, _) => one(AssistAction::ScrollIntoView),
            (Action::SetValue, Some(ActionData::Value(text))) => {
                one(AssistAction::SetText((&**text).into()))
            }
            (Action::SetValue, Some(ActionData::NumericValue(number))) => {
                one(AssistAction::SetText(number.to_string().into()))
            }
            // What is typed goes to the field with the focus.
            (Action::ReplaceSelectedText, Some(ActionData::Value(text))) => {
                vec![assist(AssistAction::Focus), Input::Text((&**text).into())]
            }
            (Action::SetTextSelection, Some(ActionData::SetTextSelection(selection))) => {
                let (from, to) = (&selection.anchor, &selection.focus);
                match (self.chars_before(node, from), self.chars_before(node, to)) {
                    (Some(from), Some(to)) => {
                        vec![assist(AssistAction::Focus), Input::Select(from, to)]
                    }
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    /// A place in a run as a number of characters of the text.
    fn chars_before(&self, node: NodeId, at: &TextPosition) -> Option<u32> {
        let item = self.access.last.as_ref()?.get(node)?;
        if item.field.is_none_or(|field| field.secure) {
            return None;
        }
        let number = (at.node.0 >> 32) as usize & 0x7fff_ffff;
        if at.node != run_id(node, number) {
            return None;
        }
        let run = item.text.as_ref()?.runs.get(number)?;
        let letters = run.letters.get(..at.character_index)?;
        let bytes = letters.iter().map(|&len| usize::from(len)).sum::<usize>();
        let chars = run.text.get(..bytes)?.chars().count() as u32;
        // A line break counts as one here, but can have two characters.
        let end = if at.character_index == run.letters.len() {
            run.range.end
        } else {
            run.range.start + chars
        };
        Some(end)
    }
}
