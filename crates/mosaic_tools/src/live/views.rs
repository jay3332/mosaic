//! The views on a window, each with what its names say and where the program makes it.

use std::collections::{HashMap, HashSet};

use mosaic_abi::NodeKind;
use mosaic_base::Span;
use mosaic_interp::tools::{HIDDEN, Session};
use mosaic_live::{Item, Look, Place, Scrolled, Spot, View};
use mosaic_scene::{self as scene, Called, Line, NodeId, Str};

use super::Origin;
use super::secrets::SECRET;

/// Everything on a window, as the scene writes it.
pub(super) struct Views<'a> {
    origin: Origin<'a>,
    lines: Vec<Line>,
}

impl<'a> Views<'a> {
    pub fn of(session: &mut Session, origin: Origin<'a>) -> Self {
        // Its name is above the tree already.
        let shown = session.component().filter(|_| origin.looked_at.is_some());
        let program = session.program().clone();
        let lines = session.lines(&mut |comps| {
            let comps = comps.iter().filter(|comp| Some(**comp) != shown);
            let comps = comps
                .map(|comp| &program.comps[*comp])
                .filter(|comp| !is_made(comp.name.as_str()));
            let comps: Vec<_> = comps.collect();
            // Those of the program, and which one of the library the innermost of them has around everything.
            let first = comps
                .iter()
                .rposition(|comp| origin.is_own(comp.span))
                .map_or(0, |last| last + 1);
            let names = comps
                .iter()
                .enumerate()
                .filter(|(at, comp)| origin.is_own(comp.span) || *at == first);
            let names =
                names.map(|(_, comp)| comp.name.as_str().split('<').next().unwrap_or_default());
            let names: Vec<_> = names.collect();
            (!names.is_empty()).then(|| Called {
                name: Str::new(&names.join(" ")),
                closed: false,
            })
        });
        Self { origin, lines }
    }

    /// As many as somebody wants to know about, in the order of the window, and how many there are besides them. Those that are `needed` are
    /// there in any case, and all that is around one is there with it.
    pub fn most_important(
        mut self,
        session: &mut Session,
        look: &Look,
        needed: impl Iterator<Item = NodeId>,
    ) -> (Vec<View>, u32) {
        if let Some(inside) = look.inside {
            let mut lines = self.lines.iter();
            let at = lines.position(|line| line.node.to_u64() == inside);
            let at = at.unwrap_or(self.lines.len());
            self.lines.drain(..at);
            let depth = self.lines.first().map_or(0, |line| line.depth);
            let count = self.lines.iter().skip(1);
            let count = count.take_while(|line| line.depth > depth).count() + 1;
            self.lines.truncate(count);
            self.lines.iter_mut().for_each(|line| line.depth -= depth);
        }
        let all = self.lines.len();
        if all > look.most as usize {
            let needed = needed.collect();
            self.keep(look.most as usize, session, &needed);
        }
        let left_out = (all - self.lines.len()) as u32;
        (self.views(session, look.named), left_out)
    }

    /// Leaves out all but so many: those that can be seen stay, and then those that are nearest to them.
    fn keep(&mut self, most: usize, session: &mut Session, needed: &HashSet<NodeId>) {
        let window = session.scene().window_size();
        // How far each is from the window, and that of what is around it if it has no place of its own.
        let mut far = Vec::with_capacity(self.lines.len());
        let mut around: Vec<usize> = Vec::new();
        let mut parents = Vec::with_capacity(self.lines.len());
        for (at, line) in self.lines.iter().enumerate() {
            around.truncate(line.depth);
            let parent = around.last().copied();
            around.push(at);
            parents.push(parent);
            let off = |from: f32, size: f32, room: f32| (from - room).max(-(from + size)).max(0.0);
            far.push(match line.place {
                _ if needed.contains(&line.node) => -1.0,
                scene::Place::At(at, size) => {
                    off(at.x, size.width, window.width) + off(at.y, size.height, window.height)
                }
                _ => parent.map_or(0.0, |parent| far[parent]),
            });
        }
        let mut order: Vec<usize> = (0..far.len()).collect();
        // Those with the same distance stay in their order.
        order.sort_by(|a, b| far[*a].total_cmp(&far[*b]));
        let mut stays = vec![false; far.len()];
        let mut count = 0;
        for at in order {
            let new: Vec<usize> = std::iter::successors(Some(at), |at| parents[*at])
                .take_while(|at| !stays[*at])
                .collect();
            if count + new.len() > most && far[at] >= 0.0 {
                break;
            }
            count += new.len();
            new.into_iter().for_each(|at| stays[at] = true);
        }
        let mut stays = stays.into_iter();
        self.lines.retain(|_| stays.next().unwrap_or_default());
    }

    /// `named` is whether each also has what names find.
    fn views(self, session: &mut Session, named: bool) -> Vec<View> {
        let items = match named {
            true => session.items(),
            false => Vec::new(),
        };
        let items = items.into_iter();
        let mut items: HashMap<NodeId, Item> = items
            .map(|item| {
                let about = Item {
                    role: item.role,
                    label: item.label,
                    is_disabled: item.disabled,
                };
                (item.node, about)
            })
            .collect();
        // Many views come from the same place.
        let mut places: HashMap<Span, Place> = HashMap::new();
        let origin = self.origin;
        let views = self.lines.into_iter().map(|line| {
            let span = session.source_of(line.node);
            let place = span.map(|span| {
                let place = places.entry(span).or_insert_with(|| origin.place(span));
                place.clone()
            });
            let mut states = line.states;
            let is_secret = session.is_secret(line.node);
            if is_secret {
                states.push(SECRET);
            }
            View {
                number: line.node.to_u64(),
                depth: line.depth as u32,
                kind: session.scene().kind(line.node).unwrap_or(NodeKind::Box),
                name: line.name.to_string(),
                is_own: span.is_none_or(|span| origin.is_own(span)),
                place,
                role: line.role,
                id: line.id.to_string(),
                label: line.label,
                label_is_inside: line.label_is_inside,
                text: line.text,
                value: match is_secret && !line.value.is_empty() {
                    true => HIDDEN.to_owned(),
                    false => line.value,
                },
                placeholder: line.placeholder,
                hint: line.hint,
                spot: match line.place {
                    scene::Place::At(at, size) => Spot::At([at.x, at.y, size.width, size.height]),
                    scene::Place::Inline => Spot::Inline,
                    scene::Place::Away => Spot::Away,
                    scene::Place::Closed => Spot::Closed,
                    scene::Place::None => Spot::None,
                    scene::Place::Space => Spot::Space,
                },
                pad: line.pad,
                gap: line.gap,
                states,
                opacity: line.opacity,
                scroll: line.scroll.map(|scroll| Scrolled {
                    at: [scroll.at.x, scroll.at.y],
                    most: [scroll.most.x, scroll.most.y],
                }),
                items: line.items,
                events: line.events,
                item: items.remove(&line.node),
            }
        });
        views.collect()
    }
}

/// Whether a component only stands for the content of a window or a route, which the checker calls `App.Main`, or for the current route.
fn is_made(name: &str) -> bool {
    name == "Router" || name.contains('.')
}
