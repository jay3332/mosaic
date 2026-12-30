//! What scenes ask of the program: `mosaic_scene::Host`, by calling the functions that the program gave.

use std::cell::Cell;
use std::ffi::c_void;
use std::ops::Range;
use std::ptr;

use mosaic_abi::{EventId, Interaction};
use mosaic_scene::{ArrangeCx, Canvas, EventData, Host, ImageRef, Items, NodeId, Scene, Size};

use crate::abi::{self, List};
use crate::canvas;
use crate::carry;
use crate::core::{give_list, mos_free, mos_mounted, mos_resized, mos_settle, mos_state_changed};
use crate::events::{self, offer};
use crate::nodes::{Asker, DRAWING, Listener, Number};
use crate::runtime::{Main, lent, with};

/// The program as the host of the scene of one window.
#[derive(Clone, Copy)]
pub(crate) struct Program {
    pub window: usize,
}

/// A child of a `layout` as the program sees it, with the size that it got last.
pub(crate) struct Arranging<'a> {
    pub children: &'a mut ArrangeCx<'a>,
    pub sizes: Vec<Size>,
    pub host: Program,
}

/// The `layout` that runs. Layouts can be inside of each other.
pub(crate) static ARRANGING: Main<Cell<*mut c_void>> = Main::new(Cell::new(ptr::null_mut()));

/// The program has done something in a turn that is over now.
pub(crate) fn turn_is_over() {
    with(|rt| rt.tidy());
}

impl Program {
    fn node(self, node: NodeId) -> Option<Number> {
        with(|rt| rt.nodes.number(self.window as u16, node))
    }

    /// Those that ask for the states of a node, and for whom something else holds now than they know.
    fn asking(self, node: NodeId, now: u32, look: &mut dyn FnMut(&mut Asker)) {
        with(|rt| {
            let number = rt.nodes.number(self.window as u16, node)?;
            let more = rt.nodes.get_mut(number)?.more.as_mut()?;
            let askers = more.askers.iter_mut();
            askers
                .filter(|asker| asker.holds != now & asker.wants)
                .for_each(look);
            Some(())
        });
    }

    /// Ends the turn in which the program hears of new sizes, if one runs.
    fn end_sizing() {
        if with(|rt| std::mem::replace(&mut rt.is_sizing, false)) {
            // SAFETY: no other code of the program runs.
            unsafe { mos_settle() };
            Self::count_round();
        }
    }

    /// The program did something after a layout, and may need another one.
    fn count_round() {
        with(|rt| {
            rt.rounds += 1;
            rt.goes_on = true;
            rt.tidy();
        });
    }
}

impl Host for Program {
    fn typing_changed(&mut self, scene: &mut Scene, is_typing: bool) {
        lent(self.window, scene, || {
            Self::end_sizing();
            crate::turns::typing(self.window, is_typing);
        });
    }

    fn state_changed(&mut self, scene: &mut Scene, node: NodeId) {
        let states = [
            Interaction::Hovered,
            Interaction::Pressed,
            Interaction::Focused,
        ];
        let holding = states.into_iter().filter(|what| scene.is(node, *what));
        let now = holding.fold(0, |all, what| all | 1 << what as u32);
        #[cfg(feature = "test-host")]
        let now = crate::test_host::holding(self.node(node)).unwrap_or(now);
        let mut is_news = false;
        self.asking(node, now, &mut |_| is_news = true);
        if !is_news {
            return;
        }
        lent(self.window, scene, || {
            // The turn that ends here can take some of them away.
            Self::end_sizing();
            let mut told = Vec::new();
            self.asking(node, now, &mut |asker| {
                asker.holds = now & asker.wants;
                told.push((asker.cx, asker.holds));
            });
            // SAFETY: the program gave these pointers for this function, and they live as long as the node. No code of the program runs before
            // `mos_settle`, which ends the turn.
            unsafe {
                for (cx, holds) in told {
                    mos_state_changed(cx, holds);
                }
                mos_settle();
            }
            turn_is_over();
        });
    }

    fn event(&mut self, scene: &mut Scene, node: NodeId, event: EventId, data: &EventData) -> bool {
        let Some(node) = self.node(node) else {
            return false;
        };
        lent(self.window, scene, || {
            if event == EventId::Resize {
                with(|rt| rt.is_sizing = true);
                offer(node, event, data);
                return false;
            }
            Self::end_sizing();
            let used = match data {
                EventData::Carried(carried) => {
                    carry::put_down(self.window as u16, node, carried);
                    false
                }
                EventData::Drop(items) if event == EventId::Drop => {
                    carry::take_from_outside(node, items);
                    // A gesture can hear of it too.
                    offer(node, event, data)
                }
                EventData::Edited { selection, .. } => {
                    // So that a handler for `change` can want the caret elsewhere.
                    offer(
                        node,
                        EventId::SelectionChange,
                        &EventData::Range(*selection),
                    );
                    offer(node, event, data)
                }
                _ => offer(node, event, data),
            };
            // SAFETY: the handlers have returned.
            unsafe { mos_settle() };
            turn_is_over();
            used
        })
    }

    /// Nothing on pages, whose motor only hums.
    fn came_loose(&mut self) {
        #[cfg(not(target_family = "wasm"))]
        crate::front::tap(mosaic_abi::Tap::Impact);
    }

    fn may_drop(
        &mut self,
        scene: &mut Scene,
        target: NodeId,
        handler: usize,
        from: Option<NodeId>,
    ) -> bool {
        let carried = from.and_then(|from| self.node(from));
        let Some(target) = self
            .node(target)
            .filter(|_| from.is_none() || carried.is_some())
        else {
            return false;
        };
        lent(self.window, scene, || {
            carry::would_take(target, handler, carried)
        })
    }

    fn drop_items(&mut self, scene: &mut Scene, target: NodeId, handler: usize) -> Option<Items> {
        carry::places_in(self.window as u16, scene, target, handler)
    }

    fn dropped(&mut self, scene: &mut Scene, target: NodeId, handler: usize) -> Option<NodeId> {
        let found = carry::candidates(self.window as u16, scene, target, handler);
        lent(self.window, scene, || carry::shows_let_go(found))
    }

    fn arrange(&mut self, cx: &mut ArrangeCx<'_>, node: NodeId, limits: Size) -> Size {
        let arrange = with(|rt| {
            let node = rt.nodes.number(self.window as u16, node)?;
            rt.nodes.get(node)?.more.as_ref()?.arrange
        });
        let Some((arrange, data)) = arrange else {
            return Size::default();
        };
        let count = cx.len();
        // SAFETY: this only makes both lifetimes the same: the context isn't used after this function.
        let children: &mut ArrangeCx<'_> = unsafe { &mut *ptr::from_mut(cx).cast() };
        let mut arranging = Arranging {
            children,
            sizes: vec![Size::default(); count],
            host: *self,
        };
        let children = give_list(0..count as u32);
        let before = ARRANGING.replace(ptr::from_mut(&mut arranging).cast());
        // SAFETY: the program gave the function and `data` together. It looks at the children only through `ARRANGING`.
        let size = unsafe { arrange(data, children, events::size(limits)) };
        ARRANGING.set(before);
        // SAFETY: this is the owner that `give_list` made.
        unsafe { free_children(children) };
        Size::new(size.width as f32, size.height as f32)
    }

    fn draw(&mut self, node: NodeId, canvas: &mut Canvas<'_>, size: Size) {
        let draw = with(|rt| {
            let number = rt.nodes.number(self.window as u16, node)?;
            Some((number, rt.nodes.get(number)?.more.as_ref()?.draw?))
        });
        if let Some((number, (draw, data))) = draw {
            canvas::with(canvas, |canvas| {
                // SAFETY: the program gave the function and `data` together, and uses the canvas only now.
                unsafe { draw(data, canvas, events::size(size)) }
            });
            // The program may have given up those that it made for this. They are there until the next turn.
            let mut pictures = Vec::new();
            canvas.each_image(&mut |image| pictures.push(image.0));
            pictures.retain(|number| *number != 0);
            with(|rt| rt.hold(number, DRAWING, pictures));
        }
    }

    fn resized(&mut self, scene: &mut Scene, node: NodeId, watcher: usize, size: Size) {
        let cx = with(|rt| {
            let node = rt.nodes.number(self.window as u16, node)?;
            let more = rt.nodes.get(node)?.more.as_ref()?;
            more.watchers.get(watcher).copied()
        });
        if let Some(cx) = cx {
            let is_told = scene.was_told(node, watcher);
            with(|rt| {
                rt.is_sizing = true;
                rt.told.extend(is_told.then_some(cx));
            });
            // SAFETY: the program gave this pointer for this function. The turn goes on until `settle`.
            lent(self.window, scene, || unsafe {
                mos_resized(cx, events::size(size));
            });
        }
    }

    fn items(&mut self, scene: &mut Scene, node: NodeId, ranges: &[Range<u32>]) {
        let ranges: Vec<_> = (ranges.iter())
            .map(|range| abi::Items {
                from: range.start,
                to: range.end,
            })
            .collect();
        let items = with(|rt| {
            let node = rt.nodes.number(self.window as u16, node)?;
            rt.nodes.get(node)?.more.as_ref()?.items
        });
        if let Some((items, cx)) = items {
            lent(self.window, scene, || {
                Self::end_sizing();
                // SAFETY: the program gave the function and `cx` together, and `mos_settle` ends the turn.
                unsafe {
                    items(cx, ranges.as_ptr(), ranges.len() as u32);
                    mos_settle();
                }
                turn_is_over();
            });
        }
    }

    fn settle(&mut self, scene: &mut Scene, _: f64) {
        lent(self.window, scene, Self::end_sizing);
    }

    fn mounted(&mut self, scene: &mut Scene, _: f64) {
        lent(self.window, scene, || {
            Self::end_sizing();
            // SAFETY: no other code of the program runs.
            if unsafe { mos_mounted() } {
                Self::count_round();
            } else {
                with(|rt| rt.goes_on = false);
            }
        });
    }

    fn wake_at(&self) -> Option<f64> {
        crate::turns::wake_at()
    }

    fn image_wanted(&mut self, scene: &mut Scene, image: ImageRef) {
        lent(self.window, scene, || {
            with(|rt| rt.images.want(image));
            #[cfg(any(feature = "picture", feature = "camera"))]
            if let Some((film, line)) = with(|rt| rt.images.see(image)) {
                (film.see)(line, true);
            }
        });
        // It may be there already, because another window shows it.
        if let Some(picture) = with(|rt| rt.images.picture(image)) {
            scene.set_image(image, Some(picture));
        } else if with(|rt| rt.images.is_broken(image)) {
            scene.no_image(image);
        }
    }

    fn larger_image_wanted(&mut self, _: &mut Scene, image: ImageRef, width: u32, height: u32) {
        with(|rt| rt.images.want_larger(image, (width, height)));
    }
}

/// # Safety
/// `list` is a list of numbers that belongs to the caller.
unsafe fn free_children(list: *mut List<u32>) {
    // SAFETY: made by `give_list`. The program can keep it, though that is of no use.
    unsafe {
        if crate::core::left(list) {
            let size = size_of::<List<u32>>() + (*list).room as usize * 4;
            mos_free(list.cast(), size);
        }
    }
}

/// Whether a listener wants to hear of anything.
pub(crate) fn events_of(listener: &Listener) -> impl Iterator<Item = EventId> + use<> {
    listener
        .handlers
        .iter()
        .filter_map(|handler| EventId::from_u8(handler.event as u8))
}
