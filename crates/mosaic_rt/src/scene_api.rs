//! The functions of `mosaic.h` about nodes.

use mosaic_abi::{EventId, NodeKind, PropId, ValueKind};
use mosaic_scene::Value;

use crate::abi::{self, ArrangeFn, DrawFn, Handler, ItemsFn, Style, TextRef};
use crate::convert;
use crate::core::take;
use crate::events;
use crate::host::events_of;
use crate::images::pictures_of;
use crate::nodes::{Asker, Cx, Listener, Number, Themed};
use crate::runtime::{Runtime, with};
use crate::styles::Use;

/// Makes a node inside `parent`, before the node `before` or at the end.
///
/// # Safety
/// `style` is a style of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_node_new(
    parent: Number,
    before: Number,
    kind: u32,
    style: *mut Style,
) -> Number {
    with(|rt| {
        // SAFETY: the caller promises it.
        let style = unsafe { rt.sheet.style(style) };
        let kind = NodeKind::from_u8(kind as u8).unwrap_or(NodeKind::Box);
        let before = rt.nodes.get(before).and_then(|entry| entry.node);
        let Some((window, Some(parent))) = rt.nodes.get(parent).map(|e| (e.window, e.node)) else {
            return 0;
        };
        let Some((scene, known)) = rt.windows[usize::from(window)].both() else {
            return 0;
        };
        #[cfg(feature = "space")]
        if let Some(space) = rt.space {
            scene.use_space(space);
        }
        let look = rt.sheet.show(style, known, scene);
        let node = scene.create(kind, look);
        scene.insert(parent, node, before);
        rt.nodes.add(window, node, style)
    })
}

/// Another style over those that the node has. Gives the number of this layer.
///
/// # Safety
/// `style` is a style of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_node_layer(node: Number, style: *mut Style) -> u32 {
    with(|rt| {
        // SAFETY: the caller promises it.
        let style = unsafe { rt.sheet.style(style) };
        let Some((window, Some(id))) = rt.nodes.get(node).map(|e| (e.window, e.node)) else {
            return 0;
        };
        let Some((scene, known)) = rt.windows[usize::from(window)].both() else {
            return 0;
        };
        let look = rt.sheet.show(style, known, scene);
        let layer = scene.add_layer(id, look);
        if let Some(more) = rt.nodes.more(node) {
            more.layers.push(style);
        }
        layer.into()
    })
}

/// Moves a node before another child of its parent, or to the end.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_move(node: Number, before: Number) {
    #[cfg(feature = "test-host")]
    crate::test_host::note_moved();
    with(|rt| {
        let before = rt.nodes.get(before).and_then(|entry| entry.node);
        if let Some((scene, node)) = rt.at(node)
            && let Some(parent) = scene.parent(node)
        {
            scene.insert(parent, node, before);
        }
    });
}

/// Takes a node and all inside away.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_remove(node: Number) {
    with(|rt| {
        let Some(window) = rt.nodes.get(node).map(|entry| entry.window) else {
            return;
        };
        let Some((scene, id)) = rt.at(node) else {
            return;
        };
        // First all that is inside, while the scene still knows it.
        let mut all = vec![id];
        let mut at = 0;
        while let Some(&next) = all.get(at) {
            all.extend(scene.children(next));
            at += 1;
        }
        scene.remove(id);
        for id in all {
            // What is leaving already has no number.
            if let Some(number) = rt.nodes.number(window, id) {
                #[cfg(feature = "test-host")]
                crate::test_host::note_removed(number);
                let pictures = rt.nodes.remove(number);
                rt.let_go(pictures);
            }
        }
    });
}

/// Adds handlers with their `cx`.
///
/// # Safety
/// The table lives as long as the program, and `cx` as long as the node.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_node_on(node: Number, handlers: *const Handler, count: u32, cx: Cx) {
    // SAFETY: the caller promises it.
    listen(
        node,
        unsafe { abi::slice(handlers, count as usize) },
        cx,
        false,
    );
}

/// Adds the handlers of a gesture, which hear every event before those of the node and of uses.
///
/// # Safety
/// As for [`mos_node_on`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_node_gesture(
    node: Number,
    handlers: *const Handler,
    count: u32,
    cx: Cx,
) {
    // SAFETY: the caller promises it.
    listen(
        node,
        unsafe { abi::slice(handlers, count as usize) },
        cx,
        true,
    );
}

fn listen(node: Number, handlers: &'static [Handler], cx: Cx, is_gesture: bool) {
    let listener = Listener { handlers, cx };
    with(|rt| {
        let Some(more) = rt.nodes.more(node) else {
            return;
        };
        if is_gesture {
            let at = more.gestures;
            more.listeners.insert(at, listener);
            more.gestures += 1;
            // It hasn't heard of the presses that go on, but those behind it have.
            for press in &mut more.presses {
                press.reached += usize::from(press.reached > at);
            }
        } else {
            more.listeners.push(listener);
        }
        let has_gestures = more.gestures > 0;
        if let Some((scene, id)) = rt.at(node) {
            events_of(&listener).for_each(|event| scene.listen(id, event));
            // A gesture can claim a press, whatever phases it has. The others only hear that it is over if the scene says when it began and ends.
            if has_gestures {
                use EventId as E;
                let presses = [E::PointerDown, E::PointerUp, E::PointerCancel];
                presses
                    .into_iter()
                    .for_each(|event| scene.listen(id, event));
            }
        }
    });
}

/// After a layout that gave the node another width, if `width` is set, or another height, if `height` is, `mos_resized` is
/// called with `cx`. `knows` is the size that it knows already, because its root was another node before.
///
/// # Safety
/// `knows` is null or a size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_node_watch_size(
    node: Number,
    cx: Cx,
    width: bool,
    height: bool,
    knows: *const abi::Size,
) {
    // SAFETY: as above.
    let knows = unsafe { knows.as_ref() };
    let knows = knows.map(|size| mosaic_scene::Size::new(size.width as f32, size.height as f32));
    with(|rt| {
        let is_told = rt.told.contains(&cx);
        if let Some(more) = rt.nodes.more(node) {
            more.watchers.push(cx);
        }
        if let Some((scene, id)) = rt.at(node) {
            match knows {
                Some(knows) => scene.watch_size_after(id, width, height, knows, is_told),
                None => scene.watch_size(id, width, height),
            }
        }
    });
}

/// When the pointer, a press or the focus comes to the node or leaves it, `mos_state_changed` is called with `cx`, if that changes one of those that
/// it `wants`. `holds` are those that it knows from another root.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_watch_state(node: Number, cx: Cx, wants: u32, holds: u32) {
    with(|rt| {
        if let Some(more) = rt.nodes.more(node) {
            more.askers.push(Asker { cx, wants, holds });
        }
        if let Some((scene, id)) = rt.at(node) {
            scene.watch_state(id, holds != 0);
        }
    });
}

/// `focus.to` of this instance finds the node by its `id`.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_named(node: Number, instance: Cx) {
    with(|rt| {
        if let Some(more) = rt.nodes.more(node) {
            more.named.push(instance);
        }
    });
}

/// `claim()` in a gesture whose handlers were added with `gesture`.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_claim(node: Number, gesture: Cx) {
    events::claim(node, gesture);
}

/// Whether a press that this gesture has claimed goes on.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_has_press(node: Number, gesture: Cx) -> bool {
    events::has_press(node, gesture)
}

/// The theme of a node and of all in it: a place in `mos_app.themes`, or `MOS_NO_THEME` for that of what is around it.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_theme(node: Number, theme: u32) {
    use_theme(node, None, theme);
}

/// The same for what the use of a component gives its root, with the number of the layer that it adds there. The node's own theme lies on it.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_theme_around(node: Number, layer: u32, theme: u32) {
    use_theme(node, Some(layer), theme);
}

fn use_theme(node: Number, layer: Option<u32>, theme: u32) {
    with(|rt| {
        let theme = u16::try_from(theme).ok();
        let Some(entry) = rt.nodes.get(node) else {
            return;
        };
        let (window, Some(id)) = (usize::from(entry.window), entry.node) else {
            return;
        };
        let before = entry.more.as_ref().and_then(|more| match layer {
            Some(layer) => {
                let mut around = more.themes_around.iter();
                around.find(|(at, _)| *at == layer).map(|(_, theme)| *theme)
            }
            None => more.theme,
        });
        if before == theme {
            return;
        }
        if let Some(more) = rt.nodes.more(node) {
            match layer {
                Some(layer) => {
                    let around = &mut more.themes_around;
                    around.retain(|(at, _)| *at != layer);
                    let at = around.partition_point(|(at, _)| *at < layer);
                    theme
                        .iter()
                        .for_each(|theme| around.insert(at, (layer, *theme)));
                }
                None => more.theme = theme,
            }
        }
        rt.has_parts = true;
        let Some((scene, known)) = rt.windows[window].both() else {
            return;
        };
        let theme = theme.map(|theme| rt.sheet.part_theme(theme, known, scene));
        match layer {
            Some(layer) => scene.use_theme_around(id, layer, theme),
            None => scene.use_theme(id, theme),
        }
        rt.themes_changed();
    });
}

/// A `Column` whose items only exist while they are near.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_lazy(node: Number, items: ItemsFn, cx: Cx) {
    with(|rt| {
        if let Some(more) = rt.nodes.more(node) {
            more.items = Some((items, cx));
        }
        if let Some((scene, id)) = rt.at(node) {
            scene.set_items(id, 0);
        }
    });
}

/// Items were taken out of a lazy `Column` at a place, and others put in there.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_splice(node: Number, at: u32, taken: u32, put: u32) {
    #[cfg(feature = "test-host")]
    crate::test_host::note_items(node, taken, put);
    with(|rt| {
        if let Some((scene, id)) = rt.at(node) {
            scene.splice_items(id, at, taken, put);
        }
    });
}

/// The views in a lazy `Column` are now those of these items.
///
/// # Safety
/// There are `count` numbers at `items`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_node_exist(node: Number, items: *const u32, count: u32) {
    // SAFETY: the caller promises it.
    let items = unsafe { abi::slice(items, count as usize) };
    with(|rt| {
        if let Some((scene, id)) = rt.at(node) {
            scene.name_items(id, items.iter().copied());
        }
    });
}

/// `draw`
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_draw(node: Number, paint: DrawFn, cx: Cx) {
    with(|rt| {
        if let Some(more) = rt.nodes.more(node) {
            more.draw = Some((paint, cx));
        }
        if let Some((scene, id)) = rt.at(node) {
            scene.redraw(id);
        }
    });
}

/// What `draw` reads has changed.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_redraw(node: Number) {
    with(|rt| {
        if let Some((scene, id)) = rt.at(node) {
            scene.redraw(id);
        }
    });
}

/// `layout`
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_arrange(node: Number, arrange: ArrangeFn, cx: Cx) {
    with(|rt| {
        if let Some(more) = rt.nodes.more(node) {
            more.arrange = Some((arrange, cx));
        }
        if let Some((scene, id)) = rt.at(node) {
            scene.redraw(id);
        }
    });
}

/// What `layout` reads has changed.
#[unsafe(no_mangle)]
pub extern "C" fn mos_node_rearrange(node: Number) {
    with(|rt| {
        if let Some((scene, id)) = rt.at(node) {
            scene.redraw(id);
        }
    });
}

// Slots

pub(crate) fn set(node: Number, slot: u32, value: Value) {
    #[cfg(feature = "test-host")]
    crate::test_host::note_set(node, slot, &value);
    with(|rt| {
        if rt.has_themed
            && let Some(entry) = rt.nodes.get_mut(node)
            && let Some(more) = &mut entry.more
        {
            more.themed.retain(|(other, _)| *other != slot);
        }
        rt.hold(node, slot, pictures_of(&value));
        if let Some((scene, id)) = rt.at(node) {
            scene.set(id, (slot >> 8) as u8, slot as u8, value);
        }
    });
}

/// A value that follows the theme.
fn set_themed(node: Number, slot: u32, value: impl FnOnce(PropId) -> Option<Themed>) {
    with(|rt| {
        let Some(prop) = rt.prop_of(node, slot) else {
            return;
        };
        let Some(value) = value(prop) else { return };
        let Some(more) = rt.nodes.more(node) else {
            return;
        };
        more.themed.retain(|(other, _)| *other != slot);
        more.themed.push((slot, value));
        let at = more.themed.len() - 1;
        rt.has_themed = true;
        rt.hold(node, slot, Vec::new());
        rt.set_themed(node, at);
    });
}

impl Runtime {
    /// What a slot of a node is for.
    fn prop_of(&self, node: Number, slot: u32) -> Option<PropId> {
        let entry = self.nodes.get(node)?;
        let style = match slot >> 8 {
            0 => entry.style,
            layer => *entry.more.as_ref()?.layers.get(layer as usize - 1)?,
        };
        self.sheet.slot(style, slot as u8)
    }
}

/// A number: px, an angle, a ratio.
#[unsafe(no_mangle)]
pub extern "C" fn mos_set_f32(node: Number, slot: u32, value: f64) {
    set(node, slot, Value::F32(value as f32));
}

/// A whole number.
#[unsafe(no_mangle)]
pub extern "C" fn mos_set_i32(node: Number, slot: u32, value: i32) {
    set(node, slot, Value::I32(value));
}

/// Yes or no, also for a condition.
#[unsafe(no_mangle)]
pub extern "C" fn mos_set_bool(node: Number, slot: u32, value: bool) {
    let kind = with(|rt| rt.prop_of(node, slot)).map(PropId::kind);
    // `checked: done` is a case of `Tristate`.
    let value = match kind {
        Some(ValueKind::Enum) => Value::Enum(value.into()),
        _ => Value::Bool(value),
    };
    set(node, slot, value);
}

/// A case of an enum.
#[unsafe(no_mangle)]
pub extern "C" fn mos_set_enum(node: Number, slot: u32, value: u32) {
    set(node, slot, Value::Enum(value as u8));
}

/// A color, also as a paint.
#[unsafe(no_mangle)]
pub extern "C" fn mos_set_color(node: Number, slot: u32, value: u32) {
    set(node, slot, Value::Color(value));
}

/// A size.
#[unsafe(no_mangle)]
pub extern "C" fn mos_set_extent(node: Number, slot: u32, value: abi::Extent) {
    let value = convert::extent(value.tag, value.value as f32);
    set(node, slot, Value::Extent(value));
}

/// The value of a token, also after the theme has changed.
#[unsafe(no_mangle)]
pub extern "C" fn mos_set_token(node: Number, slot: u32, token: u32) {
    set_themed(node, slot, |prop| {
        Some(Themed::Use(Use::Token(token as u16, prop.kind())))
    });
}

/// As if the property weren't there.
#[unsafe(no_mangle)]
pub extern "C" fn mos_set_unset(node: Number, slot: u32) {
    set(node, slot, Value::Unset);
}

/// A string, which is taken over.
///
/// # Safety
/// The caller owns `given`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_set_str(node: Number, slot: u32, given: TextRef) {
    // SAFETY: the caller promises it.
    set(node, slot, Value::Str(unsafe { take(given) }));
}

/// Functions for values that the program lends.
macro_rules! lent_values {
    ($($(#[$doc:meta])* $name:ident($ty:ty) = $value:expr;)*) => {
        $(
            $(#[$doc])*
            ///
            /// # Safety
            /// `value` is one of the program.
            #[unsafe(no_mangle)]
            pub unsafe extern "C" fn $name(node: Number, slot: u32, value: *const $ty) {
                let make: unsafe fn(&$ty) -> Value = $value;
                // SAFETY: the caller promises it.
                set(node, slot, unsafe { make(&*value) });
            }
        )*
    };
}

lent_values! {
    /// A font.
    mos_set_font(abi::Font) = |font| Value::Font(unsafe { convert::font(font) }.into());
    /// A paint.
    mos_set_paint(abi::Paint) = |paint| unsafe { convert::paint_value(paint) };
    /// A shadow.
    mos_set_shadow(abi::Shadow) = |shadow| Value::Shadow(unsafe { convert::shadow(shadow) });
    /// How changes move.
    mos_set_motion(abi::Motion) = |motion| Value::Motion(unsafe { convert::motion(motion) }.into());
    /// How changes of each part move.
    mos_set_motions(abi::Motions) = |motions| {
        Value::Motions(unsafe { convert::motions(motions, mosaic_scene::Motion::Instant) }.into())
    };
    /// The columns of a grid.
    mos_set_tracks(abi::Tracks) = |tracks| Value::Tracks(unsafe { convert::tracks(tracks) }.into());
    /// An icon.
    mos_set_icon(abi::Icon) = |icon| Value::Icon(unsafe { convert::icon(icon) }.into());
}

/// How a view comes or goes.
///
/// # Safety
/// `value` is one of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_set_transition(
    node: Number,
    slot: u32,
    value: *const abi::Transition,
) {
    // SAFETY: the caller promises it.
    let value = unsafe { &*value };
    // SAFETY: as above.
    let made = unsafe { convert::transition(value, mosaic_scene::Motion::Instant) };
    if convert::wants_motion(value) {
        let missing = convert::missing_motions(value);
        set_themed(node, slot, |prop| {
            Some(Themed::Transition(made, missing, prop == PropId::Exit))
        });
    } else {
        set(node, slot, Value::Transition(made.into()));
    }
}

/// A picture; null is none. The node is another owner of it.
///
/// # Safety
/// `value` is one of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_set_image(node: Number, slot: u32, value: *const abi::Image) {
    // SAFETY: the caller promises it.
    set(node, slot, Value::Image(unsafe { convert::image(value) }));
}
