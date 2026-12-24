//! Answers the questions of assistive programs.

use std::collections::VecDeque;

use accesskit::{Action, ActionData, ActionRequest, Point, Rect};
use accesskit_consumer::NodeRef;

use super::role::{Role, state, states};
use super::text::{self, Unit};
use super::{Access, CACHE, ROOT, filter, interfaces, name, path, write_reference};
use crate::event::Event;
use crate::options::WindowId;
use crate::platform::Item;
use crate::platform::bus::{Message, Reader, Writer};

const COMMON: &str = "org.a11y.atspi.";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const UNKNOWN_OBJECT: &str = "org.freedesktop.DBus.Error.UnknownObject";
const UNKNOWN_METHOD: &str = "org.freedesktop.DBus.Error.UnknownMethod";

/// The type of an answer and its content. None when there is no such thing.
type Answer = Option<&'static str>;

/// What the numbers for places are relative to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Screen,
    Window,
    Parent,
}

impl Origin {
    fn read(body: &mut Reader<'_>) -> Option<Self> {
        Some(match body.u32()? {
            1 => Self::Window,
            2 => Self::Parent,
            _ => Self::Screen,
        })
    }
}

impl Access {
    pub(super) fn answer(&mut self, call: &Message, queue: &mut VecDeque<Item>) {
        let mut w = Writer::default();
        let mut requests = Vec::new();
        let found = call.path == ROOT || call.path == CACHE || self.find(&call.path).is_some();
        let answer = self.look_up(call, &mut w, &mut requests);
        queue.extend(requests);
        let Some(link) = &mut self.link else { return };
        if call.path == ROOT && call.member == "Set" {
            let mut body = call.body();
            if let (Some(_), Some("Id"), Some("i"), Some(id)) = (body.string(), body.string(), body.signature(), body.i32()) {
                link.number = id;
            }
        }
        match answer {
            Some(signature) => link.bus.reply(call, signature, |out| *out = w),
            None if found => {
                let text = format!("{}.{} is not offered here", call.interface, call.member);
                link.bus.refuse(call, UNKNOWN_METHOD, &text);
            }
            None => link.bus.refuse(call, UNKNOWN_OBJECT, "the element is gone"),
        }
    }

    fn look_up(&self, call: &Message, w: &mut Writer, requests: &mut Vec<Item>) -> Answer {
        match (call.interface.as_str(), call.member.as_str()) {
            ("org.freedesktop.DBus.Peer", "Ping") => return Some(""),
            ("org.freedesktop.DBus.Introspectable", "Introspect") => {
                w.string("<node/>");
                return Some("s");
            }
            _ => {}
        }
        let mut body = call.body();
        if call.path == CACHE {
            return self.cache(call, w);
        }
        let node = if call.path == ROOT { None } else { Some(self.find(&call.path)?) };
        if call.interface == PROPERTIES {
            let interface = body.string()?.strip_prefix(COMMON)?;
            return match call.member.as_str() {
                "Get" => {
                    let property = body.string()?;
                    match &node {
                        Some((window, node)) => self.property(*window, node, interface, property, w),
                        None => self.program_property(interface, property, w),
                    }?;
                    Some("v")
                }
                "GetAll" => {
                    w.array(8, |w| self.all_properties(node.as_ref(), interface, w));
                    Some("a{sv}")
                }
                "Set" => match (&node, interface, body.string()?, body.signature()?) {
                    (Some((window, node)), "Value", "CurrentValue", "d") => {
                        let value = ActionData::NumericValue(body.f64()?);
                        requests.push(request(*window, node, Action::SetValue, Some(value)));
                        Some("")
                    }
                    (None, "Application", "Id", _) => Some(""),
                    _ => None,
                },
                _ => None,
            };
        }
        let interface = call.interface.strip_prefix(COMMON).unwrap_or_default();
        let Some((window, node)) = node else {
            return self.program_call(interface, &call.member, &mut body, w);
        };
        let offered = interfaces(&node).any(|i| i == interface) || interface.is_empty();
        if !offered {
            return None;
        }
        let c = Element {
            access: self,
            window,
            node: &node,
        };
        c.accessible(&call.member, &mut body, w)
            .or_else(|| c.component(&call.member, &mut body, w, requests))
            .or_else(|| c.action(&call.member, &mut body, w, requests))
            .or_else(|| c.selection(&call.member, &mut body, w, requests))
            .or_else(|| c.text(&call.member, &mut body, w, requests))
            .or_else(|| c.editable_text(&call.member, &mut body, w, requests))
    }

    fn own_name(&self) -> &str {
        self.link.as_ref().map_or("", |l| &l.bus.name)
    }

    fn reference(&self, w: &mut Writer, path: &str) {
        write_reference(w, self.own_name(), path);
    }

    /// The windows that assistive programs know of.
    fn roots(&self) -> impl Iterator<Item = (WindowId, NodeRef<'_>)> {
        let known = |w: &'_ super::Window| w.tree.is_some();
        self.windows
            .iter()
            .filter(move |w| known(w))
            .filter_map(|w| w.tree.as_ref().map(|t| (w.id, t.state().root())))
    }

    fn parent(&self, window: WindowId, node: &NodeRef<'_>, w: &mut Writer) {
        match node.filtered_parent(&filter) {
            Some(parent) => self.reference(w, &path(window, &parent)),
            None => self.reference(w, ROOT),
        }
    }

    fn all_properties(&self, node: Option<&(WindowId, NodeRef<'_>)>, interface: &str, w: &mut Writer) {
        let names: &[&str] = match interface {
            "Accessible" => &["Name", "Description", "Parent", "ChildCount", "Locale", "AccessibleId", "HelpText"],
            "Application" => &["ToolkitName", "Version", "ToolkitVersion", "AtspiVersion", "Id"],
            "Action" => &["NActions"],
            "Text" => &["CharacterCount", "CaretOffset"],
            "Selection" => &["NSelectedChildren"],
            "Value" => &["MinimumValue", "MaximumValue", "MinimumIncrement", "CurrentValue", "Text"],
            _ => &[],
        };
        for property in names {
            // Only what exists: an entry can't be taken back.
            let mut test = Writer::default();
            let has = match node {
                Some((window, node)) => self.property(*window, node, interface, property, &mut test),
                None => self.program_property(interface, property, &mut test),
            };
            if has.is_some() {
                w.align(8);
                w.string(property);
                match node {
                    Some((window, node)) => self.property(*window, node, interface, property, w),
                    None => self.program_property(interface, property, w),
                };
            }
        }
    }

    /// Writes a property of the program, with its type.
    fn program_property(&self, interface: &str, property: &str, w: &mut Writer) -> Option<()> {
        let link = self.link.as_ref()?;
        let text = match (interface, property) {
            ("Accessible", "Name") => &self.name,
            ("Accessible", "Description" | "Locale" | "HelpText" | "AccessibleId") => "",
            ("Accessible", "Parent") => {
                w.signature("(so)");
                write_reference(w, &link.parent.0, &link.parent.1);
                return Some(());
            }
            ("Accessible", "ChildCount") => {
                w.signature("i");
                w.i32(self.roots().count() as i32);
                return Some(());
            }
            ("Application", "ToolkitName") => "Mosaic",
            ("Application", "Version" | "ToolkitVersion") => env!("CARGO_PKG_VERSION"),
            ("Application", "AtspiVersion") => "2.1",
            ("Application", "Id") => {
                w.signature("i");
                w.i32(link.number);
                return Some(());
            }
            _ => return None,
        };
        w.signature("s");
        w.string(text);
        Some(())
    }

    /// Writes a property of an element, with its type.
    fn property(
        &self,
        window: WindowId,
        node: &NodeRef<'_>,
        interface: &str,
        property: &str,
        w: &mut Writer,
    ) -> Option<()> {
        if !interfaces(node).any(|i| i == interface) {
            return None;
        }
        let mut int = |value: i32| {
            w.signature("i");
            w.i32(value);
            Some(())
        };
        match (interface, property) {
            ("Accessible", "ChildCount") => return int(node.filtered_children(filter).count() as i32),
            ("Action", "NActions") => return int(1),
            ("Text", "CharacterCount") => return int(node.document_end().to_global_usv_index() as i32),
            ("Text", "CaretOffset") => {
                return int(node.text_selection_focus().map_or(-1, |p| p.to_global_usv_index() as i32));
            }
            ("Selection", "NSelectedChildren") => return int(selected(node).count() as i32),
            ("Accessible", "Parent") => {
                w.signature("(so)");
                self.parent(window, node, w);
                return Some(());
            }
            _ => {}
        }
        if interface == "Value" && property != "Text" {
            let value = match property {
                "MinimumValue" => node.min_numeric_value().unwrap_or(f64::MIN),
                "MaximumValue" => node.max_numeric_value().unwrap_or(f64::MAX),
                "MinimumIncrement" => node.numeric_value_step().unwrap_or(0.0),
                "CurrentValue" => node.numeric_value()?,
                _ => return None,
            };
            w.signature("d");
            w.f64(value);
            return Some(());
        }
        let text = match (interface, property) {
            ("Accessible", "Name") => name(node),
            ("Accessible", "Description") => node.description().unwrap_or_default(),
            ("Accessible", "Locale") => node.data().language().unwrap_or_default().into(),
            ("Accessible", "AccessibleId") => node.author_id().unwrap_or_default().into(),
            ("Accessible", "HelpText") => node.data().tooltip().unwrap_or_default().into(),
            ("Value", "Text") => node.value().unwrap_or_default(),
            _ => return None,
        };
        w.signature("s");
        w.string(&text);
        Some(())
    }

    /// Methods of the program as an element.
    fn program_call(&self, interface: &str, member: &str, body: &mut Reader<'_>, w: &mut Writer) -> Answer {
        Some(match member {
            "GetChildAtIndex" => {
                let i = usize::try_from(body.i32()?).ok()?;
                let (window, root) = self.roots().nth(i)?;
                self.reference(w, &path(window, &root));
                "(so)"
            }
            "GetChildren" => {
                w.array(8, |w| self.roots().for_each(|(window, root)| self.reference(w, &path(window, &root))));
                "a(so)"
            }
            "GetIndexInParent" => {
                w.i32(-1);
                "i"
            }
            "GetRelationSet" => {
                w.array(8, |_| {});
                "a(ua(so))"
            }
            "GetRole" => {
                w.u32(Role::Application as u32);
                "u"
            }
            "GetRoleName" | "GetLocalizedRoleName" => {
                w.string(Role::Application.name());
                "s"
            }
            "GetState" => {
                write_states(w, 1 << state::ENABLED | 1 << state::SENSITIVE | 1 << state::SHOWING | 1 << state::VISIBLE);
                "au"
            }
            "GetAttributes" => {
                w.array(8, |_| {});
                "a{ss}"
            }
            "GetApplication" => {
                self.reference(w, ROOT);
                "(so)"
            }
            "GetInterfaces" => {
                w.array(4, |w| {
                    w.string("org.a11y.atspi.Accessible");
                    w.string("org.a11y.atspi.Application");
                });
                "as"
            }
            "GetLocale" if interface == "Application" => {
                w.string("");
                "s"
            }
            _ => return None,
        })
    }

    /// Everything at once, so that programs needn't ask for each element.
    fn cache(&self, call: &Message, w: &mut Writer) -> Answer {
        if call.member != "GetItems" {
            return None;
        }
        w.array(8, |w| {
            for (i, (window, root)) in self.roots().enumerate() {
                let mut waiting = vec![(root, i as i32)];
                while let Some((node, index)) = waiting.pop() {
                    self.cache_item(window, &node, index, w);
                    let children = node.filtered_children(filter);
                    waiting.extend(children.enumerate().map(|(i, child)| (child, i as i32)));
                }
            }
        });
        Some("a((so)(so)(so)iiassusau)")
    }

    fn cache_item(&self, window: WindowId, node: &NodeRef<'_>, index: i32, w: &mut Writer) {
        w.align(8);
        self.reference(w, &path(window, node));
        self.reference(w, ROOT);
        self.parent(window, node, w);
        w.i32(index);
        w.i32(node.filtered_children(filter).count() as i32);
        write_interfaces(w, node);
        w.string(&name(node));
        w.u32(Role::of(node) as u32);
        w.string(&node.description().unwrap_or_default());
        write_states(w, states(node, self.focused == Some(window)));
    }
}

fn write_states(w: &mut Writer, states: u64) {
    w.array(4, |w| {
        w.u32(states as u32);
        w.u32((states >> 32) as u32);
    });
}

fn write_interfaces(w: &mut Writer, node: &NodeRef<'_>) {
    w.array(4, |w| {
        for interface in interfaces(node) {
            w.string(&format!("{COMMON}{interface}"));
        }
    });
}

fn selected<'a>(node: &NodeRef<'a>) -> impl Iterator<Item = NodeRef<'a>> {
    node.items(filter).filter(|i| i.is_selected() == Some(true))
}

/// What an assistive program wants the program to do.
fn request(window: WindowId, node: &NodeRef<'_>, action: Action, data: Option<ActionData>) -> Item {
    let (target_node, target_tree) = node.locate();
    let request = ActionRequest {
        action,
        target_tree,
        target_node,
        data,
    };
    Item::Event(window, Event::Accessibility(Box::new(request)))
}

/// An element and the call for it.
struct Element<'a> {
    access: &'a Access,
    window: WindowId,
    node: &'a NodeRef<'a>,
}

impl Element<'_> {
    fn path_of(&self, node: &NodeRef<'_>) -> String {
        path(self.window, node)
    }

    /// Where the numbers for places start, in pixels of the window.
    fn origin(&self, origin: Origin) -> Point {
        match origin {
            Origin::Window => Point::ZERO,
            Origin::Screen => {
                let (x, y) = self.access.position(self.window);
                Point::new(-f64::from(x), -f64::from(y))
            }
            Origin::Parent => {
                let parent = self.node.filtered_parent(&filter).and_then(|p| p.bounding_box());
                parent.map_or(Point::ZERO, |b| b.origin())
            }
        }
    }

    fn write_area(&self, w: &mut Writer, area: Option<Rect>, origin: Origin) {
        let area = area.unwrap_or_default();
        let from = self.origin(origin);
        for v in [area.x0 - from.x, area.y0 - from.y, area.width(), area.height()] {
            w.i32(v.round() as i32);
        }
    }

    fn accessible(&self, member: &str, body: &mut Reader<'_>, w: &mut Writer) -> Answer {
        let node = self.node;
        Some(match member {
            "GetChildAtIndex" => {
                let i = usize::try_from(body.i32()?).ok()?;
                match node.filtered_children(filter).nth(i) {
                    Some(child) => self.access.reference(w, &self.path_of(&child)),
                    None => write_reference(w, "", super::NULL),
                }
                "(so)"
            }
            "GetChildren" => {
                w.array(8, |w| {
                    node.filtered_children(filter)
                        .for_each(|child| self.access.reference(w, &self.path_of(&child)));
                });
                "a(so)"
            }
            "GetIndexInParent" => {
                let index = if node.is_root() {
                    self.access.roots().position(|r| r.0 == self.window).unwrap_or(0)
                } else {
                    node.preceding_filtered_siblings(&filter).count()
                };
                w.i32(index as i32);
                "i"
            }
            "GetRelationSet" => {
                const LABELLED_BY: u32 = 2;
                const CONTROLLER_FOR: u32 = 5;
                w.array(8, |w| {
                    let mut relation = |kind: u32, nodes: Vec<NodeRef<'_>>| {
                        if !nodes.is_empty() {
                            w.align(8);
                            w.u32(kind);
                            w.array(8, |w| nodes.iter().for_each(|n| self.access.reference(w, &self.path_of(n))));
                        }
                    };
                    relation(LABELLED_BY, node.labelled_by().collect());
                    relation(CONTROLLER_FOR, node.controls().collect());
                });
                "a(ua(so))"
            }
            "GetRole" => {
                w.u32(Role::of(node) as u32);
                "u"
            }
            "GetRoleName" | "GetLocalizedRoleName" => {
                w.string(node.role_description().unwrap_or_else(|| Role::of(node).name()));
                "s"
            }
            "GetState" => {
                write_states(w, states(node, self.access.focused == Some(self.window)));
                "au"
            }
            "GetAttributes" => {
                let attributes = [
                    ("placeholder-text", node.placeholder().map(str::to_owned)),
                    ("posinset", node.position_in_set().map(|p| (p + 1).to_string())),
                    ("setsize", node.size_of_set_from_container(&filter).map(|s| s.to_string())),
                    ("level", node.level().map(|l| l.to_string())),
                    ("id", node.html_id().map(str::to_owned)),
                ];
                w.array(8, |w| {
                    for (name, value) in attributes {
                        if let Some(value) = value {
                            w.align(8);
                            w.string(name);
                            w.string(&value);
                        }
                    }
                });
                "a{ss}"
            }
            "GetApplication" => {
                self.access.reference(w, ROOT);
                "(so)"
            }
            "GetInterfaces" => {
                write_interfaces(w, node);
                "as"
            }
            _ => return None,
        })
    }

    fn component(&self, member: &str, body: &mut Reader<'_>, w: &mut Writer, requests: &mut Vec<Item>) -> Answer {
        let node = self.node;
        let area = node.bounding_box();
        Some(match member {
            "Contains" => {
                let (x, y) = (body.i32()?, body.i32()?);
                let from = self.origin(Origin::read(body)?);
                let at = Point::new(f64::from(x) + from.x, f64::from(y) + from.y);
                w.bool(area.is_some_and(|a| a.contains(at)));
                "b"
            }
            "GetAccessibleAtPoint" => {
                let (x, y) = (body.i32()?, body.i32()?);
                let from = self.origin(Origin::read(body)?);
                let at = Point::new(f64::from(x) + from.x, f64::from(y) + from.y);
                let at = node.transform().inverse() * at;
                match node.node_at_point(at, &filter) {
                    Some(found) => self.access.reference(w, &self.path_of(&found)),
                    None => write_reference(w, "", super::NULL),
                }
                "(so)"
            }
            "GetExtents" => {
                let origin = Origin::read(body)?;
                w.align(8);
                self.write_area(w, area, origin);
                "(iiii)"
            }
            "GetPosition" => {
                let from = self.origin(Origin::read(body)?);
                let at = area.unwrap_or_default().origin();
                w.i32((at.x - from.x).round() as i32);
                w.i32((at.y - from.y).round() as i32);
                "ii"
            }
            "GetSize" => {
                let area = area.unwrap_or_default();
                w.i32(area.width().round() as i32);
                w.i32(area.height().round() as i32);
                "ii"
            }
            "GetLayer" => {
                const WIDGET: u32 = 3;
                const WINDOW: u32 = 7;
                w.u32(if node.is_root() { WINDOW } else { WIDGET });
                "u"
            }
            "GetAlpha" => {
                w.f64(1.0);
                "d"
            }
            "GrabFocus" => {
                requests.push(request(self.window, node, Action::Focus, None));
                w.bool(true);
                "b"
            }
            "ScrollTo" => {
                requests.push(request(self.window, node, Action::ScrollIntoView, None));
                w.bool(true);
                "b"
            }
            "ScrollToPoint" => {
                let from = self.origin(Origin::read(body)?);
                let to = Point::new(f64::from(body.i32()?) + from.x, f64::from(body.i32()?) + from.y);
                let data = ActionData::ScrollToPoint(to);
                requests.push(request(self.window, node, Action::ScrollToPoint, Some(data)));
                w.bool(true);
                "b"
            }
            _ => return None,
        })
    }

    fn action(&self, member: &str, body: &mut Reader<'_>, w: &mut Writer, requests: &mut Vec<Item>) -> Answer {
        let first = |body: &mut Reader<'_>| Some(body.i32()? == 0);
        Some(match member {
            "GetName" | "GetLocalizedName" => {
                w.string(if first(body)? { "click" } else { "" });
                "s"
            }
            "GetDescription" => {
                w.string("");
                "s"
            }
            "GetKeyBinding" => {
                w.string(self.node.data().keyboard_shortcut().unwrap_or_default());
                "s"
            }
            "GetActions" => {
                w.array(8, |w| {
                    w.align(8);
                    w.string("click");
                    w.string("");
                    w.string(self.node.data().keyboard_shortcut().unwrap_or_default());
                });
                "a(sss)"
            }
            "DoAction" => {
                let known = first(body)?;
                if known {
                    requests.push(request(self.window, self.node, Action::Click, None));
                }
                w.bool(known);
                "b"
            }
            _ => return None,
        })
    }

    fn selection(&self, member: &str, body: &mut Reader<'_>, w: &mut Writer, requests: &mut Vec<Item>) -> Answer {
        let node = self.node;
        let number = |body: &mut Reader<'_>| usize::try_from(body.i32()?).ok();
        let item = |i: usize| node.items(filter).nth(i);
        // Whether an item is there and will have the wanted state.
        let mut click = |item: Option<NodeRef<'_>>, wanted: bool| {
            let Some(item) = item else { return false };
            if item.is_selected() == Some(wanted) {
                return true;
            }
            let possible = item.is_selectable() && item.is_clickable(&filter);
            if possible {
                requests.push(request(self.window, &item, Action::Click, None));
            }
            possible
        };
        match member {
            "GetSelectedChild" => {
                match selected(node).nth(number(body)?) {
                    Some(child) => self.access.reference(w, &self.path_of(&child)),
                    None => write_reference(w, "", super::NULL),
                }
                return Some("(so)");
            }
            "IsChildSelected" => w.bool(item(number(body)?).is_some_and(|i| i.is_selected() == Some(true))),
            "SelectChild" => w.bool(click(item(number(body)?), true)),
            "DeselectChild" => w.bool(click(item(number(body)?), false)),
            "DeselectSelectedChild" => w.bool(click(selected(node).nth(number(body)?), false)),
            "SelectAll" => {
                let all = node.is_multiselectable();
                if all {
                    for i in node.items(filter) {
                        click(Some(i), true);
                    }
                }
                w.bool(all);
            }
            "ClearSelection" => {
                for i in selected(node) {
                    click(Some(i), false);
                }
                w.bool(true);
            }
            _ => return None,
        }
        Some("b")
    }

    fn text(&self, member: &str, body: &mut Reader<'_>, w: &mut Writer, requests: &mut Vec<Item>) -> Answer {
        let node = self.node;
        if !node.supports_text_ranges() {
            return None;
        }
        let mut select = |range: accesskit_consumer::TextRange<'_>| {
            let data = ActionData::SetTextSelection(range.to_text_selection());
            requests.push(request(self.window, node, Action::SetTextSelection, Some(data)));
        };
        let selection = || node.text_selection().filter(|s| !s.is_degenerate());
        Some(match member {
            "GetText" => {
                let range = text::range(node, body.i32()?, body.i32()?);
                w.string(&range.map(|r| r.text()).unwrap_or_default());
                "s"
            }
            "SetCaretOffset" => {
                let at = text::position(node, body.i32()?);
                w.bool(at.is_some());
                if let Some(at) = at {
                    select(at.to_degenerate_range());
                }
                "b"
            }
            "GetStringAtOffset" | "GetTextAtOffset" | "GetTextBeforeOffset" | "GetTextAfterOffset" => {
                let at = text::position(node, body.i32()?);
                let number = body.u32()?;
                let range = if member == "GetStringAtOffset" {
                    at.map(|at| text::around(at, Unit::from_granularity(number)))
                } else {
                    let unit = Unit::from_boundary(number);
                    match member {
                        "GetTextAtOffset" => at.map(|at| text::around(at, unit)),
                        _ => at.and_then(|at| text::neighbor(at, unit, member == "GetTextAfterOffset")),
                    }
                };
                let (start, end) = range.as_ref().map_or((-1, -1), text::offsets);
                w.string(&range.map(|r| r.text()).unwrap_or_default());
                w.i32(start);
                w.i32(end);
                "sii"
            }
            "GetCharacterAtOffset" => {
                let at = body.i32()?;
                let range = text::range(node, at, at.checked_add(1)?);
                let character = range.and_then(|r| r.text().chars().next());
                w.i32(character.map_or(0, |c| c as i32));
                "i"
            }
            "GetAttributeValue" => {
                w.string("");
                "s"
            }
            "GetAttributes" | "GetAttributeRun" => {
                w.array(8, |_| {});
                w.i32(0);
                w.i32(node.document_end().to_global_usv_index() as i32);
                "a{ss}ii"
            }
            "GetDefaultAttributes" | "GetDefaultAttributeSet" => {
                w.array(8, |_| {});
                "a{ss}"
            }
            "GetCharacterExtents" => {
                let at = body.i32()?;
                let range = text::range(node, at, at.checked_add(1)?);
                self.write_area(w, range.and_then(|r| text::bounds(&r)), Origin::read(body)?);
                "iiii"
            }
            "GetRangeExtents" => {
                let range = text::range(node, body.i32()?, body.i32()?);
                self.write_area(w, range.and_then(|r| text::bounds(&r)), Origin::read(body)?);
                "iiii"
            }
            "GetOffsetAtPoint" => {
                let (x, y) = (body.i32()?, body.i32()?);
                let from = self.origin(Origin::read(body)?);
                let at = Point::new(f64::from(x) + from.x, f64::from(y) + from.y);
                let at = node.transform().inverse() * at;
                w.i32(node.text_position_at_point(at).to_global_usv_index() as i32);
                "i"
            }
            "GetNSelections" => {
                w.i32(i32::from(selection().is_some()));
                "i"
            }
            "GetSelection" => {
                let first = body.i32()? == 0;
                let (start, end) = selection().filter(|_| first).as_ref().map_or((0, 0), text::offsets);
                w.i32(start);
                w.i32(end);
                "ii"
            }
            "AddSelection" | "SetSelection" => {
                let possible = if member == "SetSelection" {
                    body.i32()? == 0
                } else {
                    // There can be only one.
                    selection().is_none()
                };
                let range = text::range(node, body.i32()?, body.i32()?).filter(|_| possible);
                w.bool(range.is_some());
                if let Some(range) = range {
                    select(range);
                }
                "b"
            }
            "RemoveSelection" => {
                let caret = node.text_selection_focus().filter(|_| selection().is_some());
                w.bool(caret.is_some());
                if let Some(caret) = caret {
                    select(caret.to_degenerate_range());
                }
                "b"
            }
            "ScrollSubstringTo" => {
                requests.push(request(self.window, node, Action::ScrollIntoView, None));
                w.bool(true);
                "b"
            }
            _ => return None,
        })
    }

    fn editable_text(&self, member: &str, body: &mut Reader<'_>, w: &mut Writer, requests: &mut Vec<Item>) -> Answer {
        let node = self.node;
        if !node.supports_text_ranges() || !node.is_text_input() {
            return None;
        }
        // Text can be replaced where the selection is, so that is moved first.
        let mut replace = |start: i32, end: i32, new: &str| {
            let range = text::range(node, start, end).filter(|_| !node.is_read_only_or_disabled());
            if let Some(range) = &range {
                let selection = ActionData::SetTextSelection(range.to_text_selection());
                let text = ActionData::Value(new.into());
                requests.push(request(self.window, node, Action::SetTextSelection, Some(selection)));
                requests.push(request(self.window, node, Action::ReplaceSelectedText, Some(text)));
            }
            range.is_some()
        };
        match member {
            "SetTextContents" => {
                let possible = !node.is_read_only_or_disabled();
                if possible {
                    let text = ActionData::Value(body.string()?.into());
                    requests.push(request(self.window, node, Action::SetValue, Some(text)));
                }
                w.bool(possible);
            }
            "InsertText" => {
                let (at, text, _) = (body.i32()?, body.string()?, body.i32()?);
                w.bool(replace(at, at, text));
            }
            "DeleteText" => {
                let (start, end) = (body.i32()?, body.i32()?);
                w.bool(replace(start, end, ""));
            }
            _ => return None,
        }
        Some("b")
    }
}
