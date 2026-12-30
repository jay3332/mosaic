//! What people do, as a window hears of it.

use super::*;

const POINTER_ACTIONS: [PointerAction; 5] = [
    PointerAction::Down,
    PointerAction::Move,
    PointerAction::Up,
    PointerAction::Cancel,
    PointerAction::Leave,
];
const POINTER_KINDS: [PointerKind; 5] = [
    PointerKind::Mouse,
    PointerKind::Touch,
    PointerKind::Pen,
    PointerKind::Keyboard,
    PointerKind::Assistive,
];
const BUTTONS: [Button; 3] = [Button::Primary, Button::Secondary, Button::Middle];

pub(super) fn input(input: &Input) -> Json {
    let texts = |kind: &str, text: &Str| list([kind.into(), (&**text).into()]);
    match input {
        Input::Pointer {
            time,
            action,
            position,
            kind,
            id,
            button,
            pressure,
            modifiers,
        } => list([
            "pointer".into(),
            num(*time),
            place(&POINTER_ACTIONS, action),
            point(*position),
            place(&POINTER_KINDS, kind),
            (*id).into(),
            place(&BUTTONS, button),
            num((*pressure).into()),
            super::modifiers(*modifiers),
        ]),
        Input::Wheel {
            time,
            position,
            delta,
            precise,
            modifiers,
        } => list([
            "wheel".into(),
            num(*time),
            point(*position),
            point(*delta),
            (*precise).into(),
            super::modifiers(*modifiers),
        ]),
        Input::Key { time, key } => list([
            "key".into(),
            num(*time),
            key_number(key.named),
            (&*key.text).into(),
            super::modifiers(key.modifiers),
            key.repeated.into(),
            key.command.into(),
            (&*key.base).into(),
        ]),
        Input::KeyUp { time, key } => list([
            "key_up".into(),
            num(*time),
            key_number(key.named),
            (&*key.base).into(),
        ]),
        Input::HeldKey {
            is_alt,
            pressed,
            modifiers,
        } => list([
            "held_key".into(),
            (*is_alt).into(),
            (*pressed).into(),
            super::modifiers(*modifiers),
        ]),
        Input::Text(text) => texts("text", text),
        Input::Compose {
            text,
            over,
            selection,
        } => {
            let part = |part: &Option<(u32, u32)>| match part {
                Some((from, to)) => list([(*from).into(), (*to).into()]),
                None => Json::Null,
            };
            list([
                "compose".into(),
                (&**text).into(),
                part(over),
                part(selection),
            ])
        }
        Input::Replace { from, to, text } => list([
            "replace".into(),
            (*from).into(),
            (*to).into(),
            (&**text).into(),
        ]),
        Input::Select(from, to) => list(["select".into(), (*from).into(), (*to).into()]),
        Input::WindowFocus(has) => list(["window_focus".into(), (*has).into()]),
        Input::LeaveFocus => list(["leave_focus".into()]),
        Input::WindowShown(is) => list(["window_shown".into(), (*is).into()]),
        Input::WindowFull(is) => list(["window_full".into(), (*is).into()]),
        Input::Resize {
            size,
            scale,
            insets,
        } => list([
            "resize".into(),
            self::size(*size),
            num((*scale).into()),
            list(insets.map(|inset| num(inset.into()))),
        ]),
        Input::DragOver(at) => list(["drag_over".into(), at.map_or(Json::Null, self::point)]),
        Input::Drop { position, items } => list([
            "drop".into(),
            point(*position),
            list(items.iter().map(item)),
        ]),
        Input::Paste(text) => texts("paste", text),
        Input::PasteItems(items) => list(["paste_items".into(), list(items.iter().map(item))]),
        Input::Assist { node, action } => {
            let (kind, text) = match action {
                AssistAction::Press => ("press", None),
                AssistAction::Focus => ("focus", None),
                AssistAction::Increment => ("increment", None),
                AssistAction::Decrement => ("decrement", None),
                AssistAction::SetText(text) => ("set_text", Some(text.to_string())),
                AssistAction::ScrollIntoView => ("scroll_into_view", None),
                AssistAction::Move => ("move", None),
            };
            list([
                "assist".into(),
                node.to_string().into(),
                kind.into(),
                text.into(),
            ])
        }
    }
}

pub(super) fn read_input(json: &Json) -> Option<Input> {
    let (kind, rest) = json.as_arr()?.split_first()?;
    Some(match (kind.as_str()?, rest) {
        ("pointer", [time, action, position, kind, id, button, pressure, held]) => Input::Pointer {
            time: read_num(time)?,
            action: read_place(&POINTER_ACTIONS, action)?,
            position: read_point(position)?,
            kind: read_place(&POINTER_KINDS, kind)?,
            id: id.as_i64()?.try_into().ok()?,
            button: read_place(&BUTTONS, button)?,
            pressure: read_small(pressure)?,
            modifiers: read_modifiers(held)?,
        },
        ("wheel", [time, position, delta, precise, held]) => Input::Wheel {
            time: read_num(time)?,
            position: read_point(position)?,
            delta: read_point(delta)?,
            precise: precise.as_bool()?,
            modifiers: read_modifiers(held)?,
        },
        ("key", [time, named, typed, held, repeated, command, base]) => Input::Key {
            time: read_num(time)?,
            key: Key {
                named: read_place(&KEYS, named)?,
                text: text(typed)?,
                modifiers: read_modifiers(held)?,
                repeated: repeated.as_bool()?,
                command: command.as_bool()?,
                base: text(base)?,
            },
        },
        ("key_up", [time, named, base]) => Input::KeyUp {
            time: read_num(time)?,
            key: Key {
                named: read_place(&KEYS, named)?,
                base: text(base)?,
                ..Key::default()
            },
        },
        ("held_key", [is_alt, pressed, held]) => Input::HeldKey {
            is_alt: is_alt.as_bool()?,
            pressed: pressed.as_bool()?,
            modifiers: read_modifiers(held)?,
        },
        ("text", [typed]) => Input::Text(text(typed)?),
        ("compose", [typed, over, selection]) => {
            let part = |part: &Json| match part.as_arr() {
                Some([from, to]) => Some((read_count(from)?, read_count(to)?)),
                _ => None,
            };
            Input::Compose {
                text: text(typed)?,
                over: part(over),
                selection: part(selection),
            }
        }
        ("replace", [from, to, typed]) => Input::Replace {
            from: read_count(from)?,
            to: read_count(to)?,
            text: text(typed)?,
        },
        ("select", [from, to]) => Input::Select(read_count(from)?, read_count(to)?),
        ("window_focus", [has]) => Input::WindowFocus(has.as_bool()?),
        ("leave_focus", []) => Input::LeaveFocus,
        ("window_shown", [is]) => Input::WindowShown(is.as_bool()?),
        ("window_full", [is]) => Input::WindowFull(is.as_bool()?),
        ("resize", [size, scale, insets]) => Input::Resize {
            size: read_size(size)?,
            scale: read_small(scale)?,
            insets: all(insets, read_small)?.try_into().ok()?,
        },
        ("drag_over", [Json::Null]) => Input::DragOver(None),
        ("drag_over", [at]) => Input::DragOver(Some(read_point(at)?)),
        ("drop", [position, items]) => Input::Drop {
            position: read_point(position)?,
            items: all(items, read_item)?,
        },
        ("paste_items", [items]) => Input::PasteItems(all(items, read_item)?),
        ("paste", [typed]) => Input::Paste(text(typed)?),
        ("assist", [node, kind, typed]) => Input::Assist {
            node: node.as_str()?.parse().ok()?,
            action: match kind.as_str()? {
                "press" => AssistAction::Press,
                "focus" => AssistAction::Focus,
                "increment" => AssistAction::Increment,
                "decrement" => AssistAction::Decrement,
                "set_text" => AssistAction::SetText(text(typed)?),
                "scroll_into_view" => AssistAction::ScrollIntoView,
                "move" => AssistAction::Move,
                _ => return None,
            },
        },
        _ => return None,
    })
}

/// A picture is a list of one, and a file has more.
fn item(item: &DropItem) -> Json {
    match item {
        DropItem::Text(text) => (&**text).into(),
        DropItem::File(file) => file_entry(file),
        DropItem::Picture(data) => list([hex(data).into()]),
    }
}

fn read_item(item: &Json) -> Option<DropItem> {
    Some(match item.as_arr() {
        None => DropItem::Text(text(item)?),
        Some([data]) => DropItem::Picture(from_hex(data.as_str()?)?.into()),
        Some(_) => DropItem::File(read_file_entry(item)?),
    })
}
