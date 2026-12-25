//! Accessibility on Linux: the elements of the windows for screen readers and other assistive programs, over AT-SPI.
//!
//! Nothing here runs until the desktop says that such a program is there. Then the program is asked for the tree of each window. This adapter exists
//! because the one of AccessKit brings a D-Bus library, an async runtime and a second thread, which together are larger than everything else in a
//! small program.

mod calls;
mod changes;
mod role;
mod text;
mod text_calls;

use std::collections::VecDeque;
use std::str::FromStr;

use accesskit::{NodeId, TreeId, TreeUpdate, Uuid};
use accesskit_consumer::{NodeRef, Tree, common_filter_with_root_exception as filter};

use super::Item;
use super::bus::{Bus, Kind, Writer};
use crate::event::Event;
use crate::options::{Options, WindowId};
use changes::Changes;

const REGISTRY: &str = "org.a11y.atspi.Registry";
/// The program as an element, and the start of the names of all others.
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const PREFIX: &str = "/org/a11y/atspi/accessible/";
const CACHE: &str = "/org/a11y/atspi/cache";
/// What the registry calls no element at all.
const NULL: &str = "/org/a11y/atspi/null";

/// A window as assistive programs see it.
struct Window {
    id: WindowId,
    /// None until the program has given the first one.
    tree: Option<Tree>,
    /// How many of our pixels are one of those that the desktop counts in, and how much of the window is above our content, in the desktop's.
    units: (f32, f32),
}

/// What is known about a window even when nobody listens.
struct Known {
    id: WindowId,
    /// Where its content is on the screen, in pixels, if anybody knows.
    position: (i32, i32),
}

/// The connection while an assistive program is there.
struct Link {
    bus: Bus,
    /// The call that registers us.
    embed: u32,
    /// The element that we are in: the desktop.
    parent: (String, String),
    /// A number the registry gives us.
    number: i32,
}

pub(super) struct Access {
    name: String,
    link: Option<Link>,
    windows: Vec<Window>,
    known: Vec<Known>,
    focused: Option<WindowId>,
}

impl Access {
    pub(super) fn new(options: &Options) -> Self {
        let name = if options.name.is_empty() {
            &options.id
        } else {
            &options.name
        };
        Self {
            name: name.clone(),
            link: None,
            windows: Vec::new(),
            known: Vec::new(),
            focused: None,
        }
    }

    /// Assistive programs came, with the address of their bus, or went.
    pub(super) fn switch(&mut self, address: Option<String>) {
        self.windows.clear();
        self.link = address.and_then(|address| {
            let mut bus = Bus::connect(&address)?;
            let name = bus.name.clone();
            let embed = bus.call(
                REGISTRY,
                ROOT,
                "org.a11y.atspi.Socket",
                "Embed",
                "(so)",
                |w| {
                    write_reference(w, &name, ROOT);
                },
            );
            Some(Link {
                bus,
                embed,
                parent: (REGISTRY.into(), NULL.into()),
                number: 0,
            })
        });
    }

    pub(super) fn descriptor(&self) -> i32 {
        self.link.as_ref().map_or(-1, |l| l.bus.descriptor())
    }

    pub(super) fn wants_to_write(&self) -> bool {
        self.link.as_ref().is_some_and(|l| l.bus.wants_to_write())
    }

    pub(super) fn has_waiting(&self) -> bool {
        self.link.as_ref().is_some_and(|l| l.bus.has_waiting())
    }

    /// Whether somebody reads this window.
    pub(super) fn is_active(&self, window: WindowId) -> bool {
        self.windows
            .iter()
            .any(|w| w.id == window && w.tree.is_some())
    }

    /// Whether there is an assistive program at all.
    pub(super) fn is_on(&self) -> bool {
        self.link.is_some()
    }

    /// Follows which windows there are, and asks for the trees of new ones.
    pub(super) fn sync(
        &mut self,
        open: &[WindowId],
        units: &[(f32, f32)],
        queue: &mut VecDeque<Item>,
    ) {
        let Some(link) = &mut self.link else { return };
        while let Some(i) = self.windows.iter().position(|w| !open.contains(&w.id)) {
            let window = self.windows.remove(i);
            if let Some(tree) = window.tree {
                let root = tree.state().root();
                let path = path(window.id, &root);
                let name = root.label().unwrap_or_default();
                changes::window_event(&mut link.bus, &path, "Destroy", &name);
                changes::children_changed(&mut link.bus, ROOT, None, &path);
            }
        }
        self.known.retain(|k| open.contains(&k.id));
        for (&id, &units) in open.iter().zip(units) {
            if let Some(window) = self.windows.iter_mut().find(|w| w.id == id) {
                window.units = units;
            } else {
                self.windows.push(Window {
                    id,
                    tree: None,
                    units,
                });
                queue.push_back(Item::Tree(id));
            }
        }
    }

    /// Learns from an event of a window.
    pub(super) fn notice(&mut self, window: WindowId, event: &Event, scale: f32) {
        match event {
            Event::Focus(on) => {
                if *on {
                    self.focused = Some(window);
                } else if self.focused == Some(window) {
                    self.focused = None;
                }
                if let Some(link) = &mut self.link
                    && let Some(tree) = self
                        .windows
                        .iter_mut()
                        .find(|w| w.id == window)
                        .and_then(|w| w.tree.as_mut())
                {
                    let mut changes = Changes::new(&mut link.bus, window);
                    tree.update_host_focus_state_and_process_changes(*on, &mut changes);
                    changes.finish();
                }
            }
            Event::Moved(to) => {
                let position = ((to.x * scale) as i32, (to.y * scale) as i32);
                match self.known.iter_mut().find(|k| k.id == window) {
                    Some(known) => known.position = position,
                    None => self.known.push(Known {
                        id: window,
                        position,
                    }),
                }
            }
            _ => {}
        }
    }

    /// Takes over what changed in a window, or its whole tree the first time.
    pub(super) fn update(&mut self, id: WindowId, update: TreeUpdate) {
        let Some(link) = &mut self.link else { return };
        let focused = self.focused == Some(id);
        let Some(window) = self.windows.iter_mut().find(|w| w.id == id) else {
            return;
        };
        if let Some(tree) = &mut window.tree {
            let mut changes = Changes::new(&mut link.bus, id);
            tree.update_and_process_changes(update, &mut changes);
            changes.finish();
            return;
        }
        if update.tree.is_none() || update.tree_id != TreeId::ROOT {
            // Only a change, and there is nothing that it could change.
            return;
        }
        let tree = window.tree.insert(Tree::new(update, focused));
        let root = tree.state().root();
        let path = path(id, &root);
        let name = root.label().unwrap_or_default();
        changes::children_changed(&mut link.bus, ROOT, Some(0), &path);
        changes::window_event(&mut link.bus, &path, "Create", &name);
        if focused {
            let focus = tree.state().focus();
            Changes::new(&mut link.bus, id).focused(&root, focus.as_ref());
        }
    }

    /// Answers what has arrived.
    pub(super) fn pump(&mut self, queue: &mut VecDeque<Item>) {
        let Some(link) = &mut self.link else { return };
        let open = link.bus.exchange();
        while let Some(link) = &mut self.link
            && let Some(message) = link.bus.next()
        {
            match message.kind {
                Some(Kind::Call) => self.answer(&message, queue),
                Some(Kind::Return) if message.reply_to == link.embed => {
                    let mut body = message.body();
                    if body.more()
                        && let (Some(name), Some(path)) = (body.string(), body.string())
                    {
                        link.parent = (name.into(), path.into());
                    }
                }
                _ => {}
            }
        }
        if !open {
            self.switch(None);
        }
    }

    fn units(&self, window: WindowId) -> (f64, f64) {
        let window = self.windows.iter().find(|w| w.id == window);
        window.map_or((1.0, 0.0), |w| (w.units.0.into(), w.units.1.into()))
    }

    fn position(&self, window: WindowId) -> (i32, i32) {
        let known = self.known.iter().find(|k| k.id == window);
        known.map_or((0, 0), |k| k.position)
    }

    /// The element with this name.
    fn find(&self, path: &str) -> Option<(WindowId, NodeRef<'_>)> {
        let (window, node) = path
            .strip_prefix(PREFIX)?
            .strip_prefix('w')?
            .split_once('/')?;
        let id = WindowId(window.parse().ok()?);
        let tree = self.windows.iter().find(|w| w.id == id)?.tree.as_ref()?;
        let (node, tree_id) = match node.split_once('_') {
            Some((node, tree)) => (node, TreeId(Uuid::from_str(tree).ok()?)),
            None => (node, TreeId::ROOT),
        };
        let node = tree
            .state()
            .node_by_tree_local_id(NodeId(node.parse().ok()?), tree_id)?;
        Some((id, node))
    }
}

/// The name of an element.
fn path(window: WindowId, node: &NodeRef<'_>) -> String {
    let (id, tree) = node.locate();
    if tree == TreeId::ROOT {
        format!("{PREFIX}w{}/{}", window.0, id.0)
    } else {
        format!("{PREFIX}w{}/{}_{}", window.0, id.0, tree.0.simple())
    }
}

/// A name on the bus and the name of an element there.
fn write_reference(w: &mut Writer, bus: &str, path: &str) {
    w.align(8);
    w.string(bus);
    w.string(path);
}

/// What an element is called.
fn name(node: &NodeRef<'_>) -> String {
    let name = if node.label_comes_from_value() {
        node.value()
    } else {
        node.label()
    };
    name.unwrap_or_default()
}

/// The interfaces of an element, without the start of their names that all have in common.
fn interfaces(node: &NodeRef<'_>) -> impl Iterator<Item = &'static str> + use<> {
    let text = node.supports_text_ranges();
    [
        (true, "Accessible"),
        (node.is_clickable(&filter), "Action"),
        (node.raw_bounds().is_some() || node.is_root(), "Component"),
        (text && node.is_text_input(), "EditableText"),
        (node.is_container_with_selectable_children(), "Selection"),
        (text, "Text"),
        (node.numeric_value().is_some(), "Value"),
    ]
    .into_iter()
    .filter_map(|(has, name)| has.then_some(name))
}
