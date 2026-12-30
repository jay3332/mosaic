//! Recordings as JSON. Numbers are exact.

use mosaic_abi::{NoLocation, Place, Role};
use mosaic_base::json::Json;
use mosaic_base::{Symbol, obj};
use mosaic_scene::{
    AssistAction, Button, DropItem, FileEntry, Input, Key, Modifiers, NodeId, Point, PointerAction,
    PointerKind, Size, Str,
};

use super::action::{Action, Handed, Held, Keys, Target};
use super::lookout::Awaited;
use super::outside::{self, Outside};
use super::recording::Step;
use super::session::{Given, Setup};
use crate::data::{Data, from_hex, hex};
use crate::intrinsics::KEYS;
use crate::platform::{
    Answer, Chosen, Converted, FileFailure, Heard, HttpFailure, HttpResponse, Located, NotAwake,
    PadAxes, PadNews, PictureFailure, Scheduled, SecretTold, Seen, Sense, Sharing, Shot, Sight,
    SocketNews, Spoken, StorageProblem, TapeNews, TapeWhat,
};
use crate::runtime::{CellRole, CellState, HIDDEN, InstanceState, Snapshot};
use crate::{Code, Look, Trap, Value};

mod answers;
mod input;
#[cfg(test)]
mod tests;

pub(super) use answers::{outside, read_outside};
use input::{input, read_input};

fn list(items: impl IntoIterator<Item = Json>) -> Json {
    Json::Arr(items.into_iter().collect())
}

fn all<T>(json: &Json, read: impl FnMut(&Json) -> Option<T>) -> Option<Vec<T>> {
    json.as_arr()?.iter().map(read).collect()
}

/// JSON has neither -0 nor numbers that aren't finite.
fn num(number: f64) -> Json {
    if number.is_finite() && !(number == 0.0 && number.is_sign_negative()) {
        Json::Num(number)
    } else {
        format!("{:016x}", number.to_bits()).into()
    }
}

fn read_num(json: &Json) -> Option<f64> {
    match json {
        Json::Num(number) => Some(*number),
        Json::Str(bits) => u64::from_str_radix(bits, 16).ok().map(f64::from_bits),
        _ => None,
    }
}

fn read_small(json: &Json) -> Option<f32> {
    read_num(json).map(|number| number as f32)
}

fn read_count(json: &Json) -> Option<u32> {
    json.as_i64()?.try_into().ok()
}

fn text(json: &Json) -> Option<Str> {
    json.as_str().map(Str::new)
}

fn string(json: &Json) -> Option<String> {
    json.as_str().map(str::to_owned)
}

fn file_entry(file: &FileEntry) -> Json {
    list([
        (&*file.path).into(),
        (&*file.name).into(),
        num(file.size as f64),
        file.changed.map_or(Json::Null, num),
        file.is_folder.into(),
    ])
}

fn read_file_entry(json: &Json) -> Option<FileEntry> {
    let [path, name, size, changed, is_folder] = json.as_arr()? else {
        return None;
    };
    Some(FileEntry {
        path: text(path)?,
        name: text(name)?,
        size: read_num(size)? as u64,
        changed: read_num(changed),
        is_folder: is_folder.as_bool()?,
    })
}

fn point(at: Point) -> Json {
    list([num(at.x.into()), num(at.y.into())])
}

fn read_point(json: &Json) -> Option<Point> {
    match json.as_arr()? {
        [x, y] => Some(Point::new(read_small(x)?, read_small(y)?)),
        _ => None,
    }
}

fn size(size: Size) -> Json {
    point(Point::new(size.width, size.height))
}

fn read_size(json: &Json) -> Option<Size> {
    read_point(json).map(|at| Size::new(at.x, at.y))
}

fn look(look: Look) -> Json {
    let rtl = look.rtl.map_or(Json::Null, Json::from);
    let (dark, reduced_motion) = (look.dark.into(), look.reduced_motion.into());
    let text_size = i64::from(look.text_size).into();
    let (can_hover, high_contrast) = (look.can_hover.into(), look.high_contrast.into());
    list([
        dark,
        reduced_motion,
        rtl,
        can_hover,
        text_size,
        high_contrast,
    ])
}

fn read_look(json: &Json) -> Option<Look> {
    let [
        dark,
        reduced_motion,
        rtl,
        can_hover,
        text_size,
        high_contrast,
    ] = json.as_arr()?
    else {
        return None;
    };
    Some(Look {
        dark: dark.as_bool()?,
        reduced_motion: reduced_motion.as_bool()?,
        rtl: rtl.as_bool(),
        can_hover: can_hover.as_bool()?,
        text_size: text_size.as_i64()?.try_into().ok()?,
        high_contrast: high_contrast.as_bool()?,
    })
}

fn given(given: &Given) -> Json {
    match given {
        Given::Json(json) => obj! { "json" => json.to_string() },
        Given::Data(data) => obj! { "data" => data.to_json() },
    }
}

fn read_given(json: &Json) -> Option<Given> {
    match json.get("json") {
        Some(text) => Some(Given::Json(Json::parse(text.as_str()?).ok()?)),
        None => Some(Given::Data(Data::from_json(json.get("data")?)?)),
    }
}

fn named<T>(items: &[(String, T)], write: impl Fn(&T) -> Json) -> Json {
    list(
        items
            .iter()
            .map(|(name, item)| list([Json::from(name.as_str()), write(item)])),
    )
}

fn read_named<T>(json: &Json, read: impl Fn(&Json) -> Option<T>) -> Option<Vec<(String, T)>> {
    all(json, |pair| match pair.as_arr()? {
        [name, item] => Some((string(name)?, read(item)?)),
        _ => None,
    })
}

pub(super) fn setup(setup: &Setup) -> Json {
    obj! {
        "component" => setup.component.clone(),
        "props" => named(&setup.props, given),
        "samples" => setup.samples,
        "size" => size(setup.size),
        "scale" => num(setup.scale.into()),
        "look" => look(setup.look),
        "theme" => setup.theme.clone(),
        "tokens" => named(&setup.tokens, Data::to_json),
        "services" => named(&setup.services, |name| name.as_str().into()),
        "still" => setup.still,
    }
}

pub(super) fn read_setup(json: &Json) -> Option<Setup> {
    let maybe = |key: &str| json.get(key).and_then(string);
    Some(Setup {
        component: maybe("component"),
        props: read_named(json.get("props")?, read_given)?,
        samples: json.get("samples")?.as_bool()?,
        size: read_size(json.get("size")?)?,
        scale: read_small(json.get("scale")?)?,
        look: read_look(json.get("look")?)?,
        theme: maybe("theme"),
        tokens: read_named(json.get("tokens")?, Data::from_json)?,
        services: read_named(json.get("services")?, string)?,
        still: json.get("still")?.as_bool()?,
    })
}

pub(super) fn step(step: &Step) -> Json {
    match step {
        Step::Input(window, input) => obj! { "input" => self::input(input), "window" => *window },
        Step::Pass(ms) => obj! { "pass" => num(*ms) },
        Step::Act(window, action) => obj! { "act" => self::action(action), "window" => *window },
        Step::Look(look) => obj! { "look" => self::look(*look) },
        Step::Travelled => obj! { "travelled" => true },
        Step::Close(window, by_program) => {
            obj! { "close" => *by_program, "window" => *window }
        }
        Step::Open(address) => obj! { "open" => address.as_str() },
        Step::Size(size) => obj! { "size" => self::size(*size) },
        Step::Restore(state) => obj! { "restore" => snapshot(state) },
    }
}

pub(super) fn read_step(json: &Json) -> Option<Step> {
    let Json::Obj(entries) = json else {
        return None;
    };
    let (kind, value) = entries.first()?;
    let window = || json.get("window").and_then(read_count);
    Some(match kind.as_str() {
        "input" => Step::Input(window()?, read_input(value)?),
        "pass" => Step::Pass(read_num(value)?),
        "act" => Step::Act(window()?, read_action(value)?),
        "look" => Step::Look(read_look(value)?),
        "travelled" => Step::Travelled,
        "close" => Step::Close(window()?, value.as_bool()?),
        "open" => Step::Open(string(value)?),
        "size" => Step::Size(read_size(value)?),
        "restore" => Step::Restore(Box::new(read_snapshot(value)?)),
        _ => return None,
    })
}

// Actions. Their text is for people: it has values of the program only in a short form.

fn action(action: &Action) -> Json {
    let on = |kind: &str, target: &Target| list([kind.into(), self::target(target)]);
    match action {
        Action::Click(target) => on("click", target),
        Action::DoubleClick(target) => on("double_click", target),
        Action::ContextMenu(target) => on("context_menu", target),
        Action::Hover(target) => on("hover", target),
        Action::Focus(target) => on("focus", target),
        Action::Type(target, text) => list([
            "type".into(),
            target.as_ref().map(self::target).into(),
            text.as_str().into(),
        ]),
        Action::Press(keys) => {
            let [named, text, held] = self::keys(keys);
            list(["press".into(), named, text, held])
        }
        Action::Shortcut(key, shift) => {
            let key = if *shift {
                format!("shift+{key}")
            } else {
                key.clone()
            };
            list(["shortcut".into(), key.as_str().into()])
        }
        Action::Pad(name) => list(["pad".into(), name.as_str().into()]),
        Action::Hold(held) => list(["hold".into(), self::held(held)]),
        Action::Release(held) => list(["release".into(), self::held(held)]),
        Action::Drag(target, by) => list(["drag".into(), self::target(target), point(*by)]),
        Action::Scroll(target, by) => list(["scroll".into(), self::target(target), point(*by)]),
        Action::Pinch(target, times) => {
            list(["pinch".into(), self::target(target), num(f64::from(*times))])
        }
        Action::Paste(target, handed) => list([
            "paste".into(),
            target.as_ref().map(self::target).into(),
            self::handed(handed),
        ]),
        Action::Drop(target, handed) => {
            list(["drop".into(), self::target(target), self::handed(handed)])
        }
        Action::Select(target, from, to) => list([
            "select".into(),
            target.as_ref().map(self::target).into(),
            (*from).into(),
            (*to).into(),
        ]),
        Action::Wait(ms) => list(["wait".into(), num(*ms)]),
        Action::WaitFor(what, within) => {
            let (kind, text) = match what {
                Awaited::Idle => ("idle", None),
                Awaited::Text(text) => ("text", Some(text)),
                Awaited::Gone(text) => ("gone", Some(text)),
            };
            list([
                "wait_for".into(),
                kind.into(),
                text.map(String::as_str).into(),
                within.map(num).into(),
            ])
        }
        Action::Resize(size) => list(["resize".into(), self::size(*size)]),
        Action::Back => list(["back".into()]),
        Action::Set(name, value) => list(["set".into(), name.as_str().into(), given(value)]),
    }
}

fn read_action(json: &Json) -> Option<Action> {
    let (kind, rest) = json.as_arr()?.split_first()?;
    Some(match (kind.as_str()?, rest) {
        ("click", [target]) => Action::Click(read_target(target)?),
        ("double_click", [target]) => Action::DoubleClick(read_target(target)?),
        ("context_menu", [target]) => Action::ContextMenu(read_target(target)?),
        ("hover", [target]) => Action::Hover(read_target(target)?),
        ("focus", [target]) => Action::Focus(read_target(target)?),
        ("type", [Json::Null, text]) => Action::Type(None, string(text)?),
        ("type", [target, text]) => Action::Type(Some(read_target(target)?), string(text)?),
        ("press", keys) => Action::Press(read_keys(keys)?),
        ("shortcut", [key]) => Action::shortcut(&string(key)?),
        ("pad", [name]) => Action::Pad(string(name)?),
        ("hold", [held]) => Action::Hold(read_held(held)?),
        ("release", [held]) => Action::Release(read_held(held)?),
        ("drag", [target, by]) => Action::Drag(read_target(target)?, read_point(by)?),
        ("scroll", [target, by]) => Action::Scroll(read_target(target)?, read_point(by)?),
        ("pinch", [target, times]) => Action::Pinch(read_target(target)?, read_small(times)?),
        ("paste", [target, handed]) => {
            let target = match target {
                Json::Null => None,
                target => Some(read_target(target)?),
            };
            Action::Paste(target, read_handed(handed)?)
        }
        ("drop", [target, handed]) => Action::Drop(read_target(target)?, read_handed(handed)?),
        ("select", [target, from, to]) => {
            let target = match target {
                Json::Null => None,
                target => Some(read_target(target)?),
            };
            Action::Select(target, read_count(from)?, read_count(to)?)
        }
        ("wait", [ms]) => Action::Wait(read_num(ms)?),
        ("wait_for", [kind, text, within]) => {
            let what = match (kind.as_str()?, text) {
                ("idle", Json::Null) => Awaited::Idle,
                ("text", text) => Awaited::Text(string(text)?),
                ("gone", text) => Awaited::Gone(string(text)?),
                _ => return None,
            };
            let within = match within {
                Json::Null => None,
                ms => Some(read_num(ms)?),
            };
            Action::WaitFor(what, within)
        }
        ("resize", [size]) => Action::Resize(read_size(size)?),
        ("back", []) => Action::Back,
        ("set", [name, value]) => Action::Set(string(name)?, read_given(value)?),
        _ => return None,
    })
}

fn keys(keys: &Keys) -> [Json; 3] {
    [
        key_number(keys.named),
        keys.text.as_str().into(),
        modifiers(keys.modifiers),
    ]
}

fn read_keys(json: &[Json]) -> Option<Keys> {
    let [named, text, held] = json else {
        return None;
    };
    Some(Keys {
        named: *KEYS.get(read_count(named)? as usize)?,
        text: string(text)?,
        modifiers: read_modifiers(held)?,
    })
}

/// A button of a gamepad is a text, and a key a list.
fn held(held: &Held) -> Json {
    match held {
        Held::Key(keys) => list(self::keys(keys)),
        Held::Pad(name) => name.as_str().into(),
    }
}

fn read_held(json: &Json) -> Option<Held> {
    Some(match json.as_arr() {
        Some(keys) => Held::Key(read_keys(keys)?),
        None => Held::Pad(string(json)?),
    })
}

/// A text is alone, and paths are in a list behind what they are.
fn handed(handed: &Handed) -> Json {
    match handed {
        Handed::Text(text) => text.as_str().into(),
        Handed::Files(paths) => {
            let paths = paths.iter().map(|path| path.as_str().into());
            Json::Arr(std::iter::once("files".into()).chain(paths).collect())
        }
        Handed::Picture(path) => list(["picture".into(), path.as_str().into()]),
    }
}

fn read_handed(json: &Json) -> Option<Handed> {
    let Some((kind, paths)) = json.as_arr().and_then(|all| all.split_first()) else {
        return Some(Handed::Text(string(json)?));
    };
    Some(match (kind.as_str()?, paths) {
        ("files", paths) => Handed::Files(paths.iter().map(string).collect::<Option<_>>()?),
        ("picture", [path]) => Handed::Picture(string(path)?),
        _ => return None,
    })
}

fn target(target: &Target) -> Json {
    match target {
        Target::Role(role, label) => {
            list(["role".into(), role.name().into(), label.as_str().into()])
        }
        Target::Id(id) => list(["id".into(), id.as_str().into()]),
        Target::Text(text) => list(["text".into(), text.as_str().into()]),
        Target::Nth(target, nth) => list(["nth".into(), self::target(target), (*nth).into()]),
        // As text, because it can have more digits than JSON keeps.
        Target::View(node) => list(["view".into(), node.to_u64().to_string().into()]),
    }
}

fn read_target(json: &Json) -> Option<Target> {
    let (kind, rest) = json.as_arr()?.split_first()?;
    Some(match (kind.as_str()?, rest) {
        ("role", [role, label]) => Target::Role(Role::from_name(role.as_str()?)?, string(label)?),
        ("id", [id]) => Target::Id(string(id)?),
        ("text", [text]) => Target::Text(string(text)?),
        ("nth", [target, nth]) => {
            Target::Nth(Box::new(read_target(target)?), read_count(nth)? as usize)
        }
        ("view", [node]) => Target::View(NodeId::from_u64(node.as_str()?.parse().ok()?)?),
        _ => return None,
    })
}

fn key_number(named: mosaic_scene::NamedKey) -> Json {
    let at = KEYS.iter().position(|key| *key == named);
    at.unwrap_or(KEYS.len() - 1).into()
}

fn modifiers(held: Modifiers) -> Json {
    list([held.shift, held.control, held.alt, held.meta].map(Json::from))
}

fn read_modifiers(json: &Json) -> Option<Modifiers> {
    match all(json, Json::as_bool)?[..] {
        [shift, control, alt, meta] => Some(Modifiers {
            shift,
            control,
            alt,
            meta,
        }),
        _ => None,
    }
}

/// The place of something in a table.
fn place<T: PartialEq>(table: &[T], one: &T) -> Json {
    let at = table.iter().position(|other| other == one);
    at.expect("the table has all of them").into()
}

fn read_place<T: Copy>(table: &[T], json: &Json) -> Option<T> {
    table.get(read_count(json)? as usize).copied()
}

// States

const ROLES: [CellRole; 5] = [
    CellRole::Property,
    CellRole::State,
    CellRole::Computed,
    CellRole::Load,
    CellRole::Last,
];

fn snapshot(snapshot: &Snapshot) -> Json {
    let cell = |cell: &CellState| {
        obj! {
            "name" => cell.name.as_str(),
            "kind" => place(&ROLES, &cell.kind),
            "type" => cell.ty.as_str(),
            "shown" => cell.shown.as_str(),
            // `none` is `null` itself.
            "data" => list(cell.data.iter().map(Data::to_json)),
            "inputs" => cell.inputs.as_ref().map(|inputs| list(inputs.iter().map(Data::to_json))),
        }
    };
    let instance = |instance: &InstanceState| {
        obj! {
            "path" => instance.path.as_str(),
            "component" => instance.component.as_str(),
            "cells" => list(instance.cells.iter().map(cell)),
        }
    };
    let scrolled = snapshot.scrolled.iter();
    obj! {
        "instances" => list(snapshot.instances.iter().map(instance)),
        "focus" => snapshot.focus.clone(),
        "scrolled" => list(scrolled.map(|(path, at)| list([path.as_str().into(), point(*at)]))),
    }
}

fn read_snapshot(json: &Json) -> Option<Snapshot> {
    let cell = |json: &Json| {
        Some(CellState {
            name: Symbol::new(json.get("name")?.as_str()?),
            kind: read_place(&ROLES, json.get("kind")?)?,
            ty: string(json.get("type")?)?,
            shown: string(json.get("shown")?)?,
            data: all(json.get("data")?, Data::from_json)?.pop(),
            inputs: match json.get("inputs")? {
                Json::Null => None,
                inputs => Some(all(inputs, Data::from_json)?),
            },
        })
    };
    let instance = |json: &Json| {
        Some(InstanceState {
            path: string(json.get("path")?)?,
            component: Symbol::new(json.get("component")?.as_str()?),
            cells: all(json.get("cells")?, cell)?,
        })
    };
    Some(Snapshot {
        instances: all(json.get("instances")?, instance)?,
        focus: json.get("focus").and_then(string),
        scrolled: read_named(json.get("scrolled")?, read_point)?,
    })
}
