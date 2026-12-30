//! `TestView`, `Found` and `TestRandom`. The clock of tests belongs to the runtime.

use std::rc::Rc;

use mosaic_abi::{Interaction, NodeKind, Role, Tristate};
use mosaic_paint::{Pixmap, Renderer};
use mosaic_scene::{DropItem, FileEntry, Modifiers, NamedKey, NodeId, Point, Scene, Size};

use super::Intrinsic::Now;
use super::Table;
use crate::drawing;
use crate::random::Random;
use crate::testing::{self, Act, Hands, Window};
use crate::value::Handle;
use crate::{Code, Cx, Trap, Value};

pub(super) const TABLE: &Table = &[
    ("found.bounds", Now(bounds)),
    (
        "found.checked",
        Now(|cx, a| {
            look(cx, a, |scene, node| {
                testing::describe(scene, node).checked == Tristate::On
            })
        }),
    ),
    (
        "found.click",
        Now(|cx, a| hands(cx, a, |hands, node, a| hands.click_at(node, spot(&a[1])))),
    ),
    (
        "found.context_menu",
        Now(|cx, a| {
            hands(cx, a, |hands, node, a| {
                hands.context_menu(node, spot(&a[1]))
            })
        }),
    ),
    (
        "found.disabled",
        Now(|cx, a| look(cx, a, |scene, node| scene.is(node, Interaction::Disabled))),
    ),
    (
        "found.double_click",
        Now(|cx, a| hands(cx, a, |hands, node, _| hands.click(node, 2))),
    ),
    ("found.drag", Now(drag)),
    ("found.drop", Now(drop_onto)),
    ("found.find", Now(find)),
    ("found.find_all", Now(find_all)),
    (
        "found.focus",
        Now(|cx, a| hands(cx, a, |hands, node, _| hands.focus(node))),
    ),
    (
        "found.focused",
        Now(|cx, a| look(cx, a, |scene, node| scene.is(node, Interaction::Focused))),
    ),
    (
        "found.hover",
        Now(|cx, a| hands(cx, a, |hands, node, _| hands.hover(node).map(drop))),
    ),
    (
        "found.label",
        Now(|cx, a| look(cx, a, |scene, node| testing::describe(scene, node).label)),
    ),
    (
        "found.pinch",
        Now(|cx, a| {
            hands(cx, a, |hands, node, a| {
                hands.pinch(node, a[1].as_float() as f32)
            })
        }),
    ),
    (
        "found.pull",
        Now(|cx, a| {
            hands(cx, a, |hands, node, a| {
                hands.pull(node, a[1].as_float() as f32)
            })
        }),
    ),
    (
        "found.scroll",
        Now(|cx, a| {
            hands(cx, a, |hands, node, a| {
                hands.scroll(node, drawing::point(&a[1]), modifiers(&a[2]))
            })
        }),
    ),
    (
        "found.selected",
        Now(|cx, a| look(cx, a, |scene, node| testing::describe(scene, node).selected)),
    ),
    ("found.shown", Now(shown)),
    (
        "found.text",
        Now(|cx, a| look(cx, a, |scene, node| testing::text(scene, Some(node)))),
    ),
    ("found.type", Now(fill)),
    (
        "found.value",
        Now(|cx, a| look(cx, a, |scene, node| testing::describe(scene, node).value)),
    ),
    ("testrandom.float", Now(random)),
    (
        "testgamepad.settle",
        Now(|cx, _| cx.settle_now().map(|()| Value::Void)),
    ),
    (
        "testhttp.settle",
        Now(|cx, _| cx.settle_now().map(|()| Value::Void)),
    ),
    (
        "testnotifications.lead",
        Now(|cx, a| cx.lead(a[0].as_str()).map(|()| Value::Void)),
    ),
    (
        "testsocket.settle",
        Now(|cx, _| cx.settle_now().map(|()| Value::Void)),
    ),
    (
        "testlocation.settle",
        Now(|cx, _| cx.settle_now().map(|()| Value::Void)),
    ),
    (
        "testspeech.settle",
        Now(|cx, _| cx.settle_now().map(|()| Value::Void)),
    ),
    ("testview.by_id", Now(by_id)),
    (
        "testview.close",
        Now(|cx, a| cx.close(window(&a[0])).map(Value::from)),
    ),
    (
        "testview.compose",
        Now(|cx, a| keys(cx, a, |hands, a| hands.compose(a[1].as_str()))),
    ),
    (
        "testview.finish",
        Now(|cx, a| keys(cx, a, |hands, a| hands.finish(a[1].as_str()))),
    ),
    (
        "testview.select",
        Now(|cx, a| {
            // Before the start is the start.
            let place = |at: &Value| u32::try_from(at.as_int()).unwrap_or(0);
            keys(cx, a, |hands, a| hands.select(place(&a[1]), place(&a[2])))
        }),
    ),
    ("testview.events", Now(|cx, a| cx.events(window(&a[0])))),
    ("testview.find", Now(find)),
    ("testview.find_all", Now(find_all)),
    ("testview.has", Now(has)),
    (
        "testview.hide",
        Now(|cx, a| cx.show(window(&a[0]), false).map(|()| Value::Void)),
    ),
    ("testview.hold", Now(hold)),
    ("testview.matches_picture", Now(matches_picture)),
    (
        "testview.open",
        Now(|cx, a| cx.open(window(&a[0]), a[1].as_str()).map(Value::from)),
    ),
    (
        "testview.open_files",
        Now(|cx, a| {
            cx.open_files(window(&a[0]), a[1].clone())
                .map(|()| Value::Void)
        }),
    ),
    ("testview.paste", Now(paste)),
    ("testview.press", Now(press)),
    (
        "testview.press_text",
        Now(|cx, a| {
            keys(cx, a, |hands, a| {
                hands.press_text(a[1].as_str(), modifiers(&a[2]))
            })
        }),
    ),
    ("testview.release", Now(release)),
    ("testview.resize", Now(resize)),
    ("testview.restart", Now(restart)),
    (
        "testview.settle",
        Now(|cx, a| cx.settle(window(&a[0])).map(|()| Value::Void)),
    ),
    (
        "testview.shortcut",
        Now(|cx, a| {
            keys(cx, a, |hands, a| {
                hands.shortcut(a[1].as_str(), a[2].as_bool())
            })
        }),
    ),
    (
        "testview.show",
        Now(|cx, a| cx.show(window(&a[0]), true).map(|()| Value::Void)),
    ),
    (
        "testview.announced",
        Now(|cx, a| {
            let said = cx.scene(window(&a[0]))?.announced();
            let said = said.iter().map(|words| Value::from(words.to_string()));
            Ok(said.collect::<Vec<_>>().into())
        }),
    ),
    (
        "testview.spoken",
        Now(|cx, a| {
            Ok(testing::spoken(cx.scene(window(&a[0]))?)
                .into_iter()
                .map(Value::from)
                .collect::<Vec<_>>()
                .into())
        }),
    ),
    (
        "testview.text",
        Now(|cx, a| Ok(testing::text(cx.scene(window(&a[0]))?, None).into())),
    ),
    ("testview.title", Now(|cx, a| cx.title(window(&a[0])))),
    (
        "testview.type",
        Now(|cx, a| keys(cx, a, |hands, a| hands.type_text(a[1].as_str()))),
    ),
];

/// The number of the window of a `TestView`.
fn window(view: &Value) -> u32 {
    match view.as_handle() {
        Handle::TestView(window) => window.get(),
        other => unreachable!("{other:?} instead of a TestView"),
    }
}

/// The window and the node of a `Found`, which must still be in it.
fn found(cx: &mut Cx<'_>, found: &Value) -> Result<(u32, NodeId), Trap> {
    let Handle::Found { window, node } = *found.as_handle() else {
        unreachable!("{found:?} instead of a Found");
    };
    if testing::is_there(cx.scene(window)?, node) {
        Ok((window, node))
    } else {
        Err(Trap::new(Code::TestGone, "this view has been removed"))
    }
}

fn found_value(window: u32, node: NodeId) -> Value {
    Value::Handle(Rc::new(Handle::Found { window, node }))
}

/// A window of a test, for [`Hands`].
struct Rendered<'c, 'a> {
    cx: &'c mut Cx<'a>,
    window: u32,
}

impl Window for Rendered<'_, '_> {
    fn scene(&mut self) -> Result<&mut Scene, Trap> {
        self.cx.scene(self.window)
    }

    fn act(&mut self, act: &mut Act<'_>) -> Result<(), Trap> {
        self.cx.act(self.window, act)
    }

    fn pass(&mut self, by: f64) -> Result<(), Trap> {
        self.cx.pass(self.window, by)
    }
}

/// Answers a question about a view.
fn look<T: Into<Value>>(
    cx: &mut Cx<'_>,
    args: &[Value],
    f: fn(&Scene, NodeId) -> T,
) -> Result<Value, Trap> {
    let (window, node) = found(cx, &args[0])?;
    Ok(f(cx.scene(window)?, node).into())
}

/// Does something with a view.
fn hands(
    cx: &mut Cx<'_>,
    args: &[Value],
    f: fn(&mut Hands<'_>, NodeId, &[Value]) -> Result<(), Trap>,
) -> Result<Value, Trap> {
    let (window, node) = found(cx, &args[0])?;
    f(&mut Hands::new(&mut Rendered { cx, window }), node, args)?;
    Ok(Value::Void)
}

/// A place in a view, if one is given.
fn spot(at: &Value) -> Option<Point> {
    at.clone().into_option().map(|at| drawing::point(&at))
}

fn drag(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (window, node) = found(cx, &args[0])?;
    let to = match args[3].clone().into_option() {
        Some(to) => Some(found(cx, &to)?.1),
        None => None,
    };
    let (by, over) = (drawing::point(&args[1]), args[2].as_float());
    Hands::new(&mut Rendered { cx, window }).drag(node, by, to, over)?;
    Ok(Value::Void)
}

/// Lets go of something from another program over a view.
fn drop_onto(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (window, node) = found(cx, &args[0])?;
    let items = drop_items(&args[1]);
    Hands::new(&mut Rendered { cx, window }).drop(node, &items)?;
    Ok(Value::Void)
}

fn paste(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let items = drop_items(&args[1]);
    keys(cx, args, |hands, _| hands.paste(&items))
}

fn drop_items(list: &Value) -> Vec<DropItem> {
    list.as_list().iter().map(|item| drop_item(&item)).collect()
}

/// The cases of `DropItem`, in their order.
fn drop_item(value: &Value) -> DropItem {
    let Value::Enum(case, parts) = value else {
        unreachable!("{value:?} instead of a DropItem");
    };
    let part = &parts.as_slice()[0];
    match case {
        0 => return DropItem::Text(part.as_str().clone()),
        2 => return DropItem::Picture(part.as_list().to_bytes().into_owned().into()),
        _ => {}
    }
    let file = part.as_struct();
    DropItem::File(FileEntry {
        path: file[0].as_str().clone(),
        name: file[1].as_str().clone(),
        size: file[2].as_int().max(0).cast_unsigned(),
        changed: file[3]
            .clone()
            .into_option()
            .map(|at| at.as_struct()[0].as_float()),
        is_folder: file[4].as_bool(),
    })
}

/// Uses the keyboard in a window.
fn keys(
    cx: &mut Cx<'_>,
    args: &[Value],
    f: impl FnOnce(&mut Hands<'_>, &[Value]) -> Result<(), Trap>,
) -> Result<Value, Trap> {
    let window = window(&args[0]);
    f(&mut Hands::new(&mut Rendered { cx, window }), args)?;
    Ok(Value::Void)
}

fn bounds(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (window, node) = found(cx, &args[0])?;
    let place = cx.look_at_rest(window, |scene| testing::place(scene, node))?;
    let Some((at, size)) = place else {
        return Err(Trap::new(
            Code::TestGone,
            "this view isn't shown, so it has no bounds",
        ));
    };
    Ok(rect(at, size))
}

/// `Rect`
fn rect(at: Point, size: Size) -> Value {
    Value::structure([at.x, at.y, size.width, size.height].map(|side| f64::from(side).into()))
}

/// How a view is painted, also while it leaves.
fn shown(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let Handle::Found { window, node } = *args[0].as_handle() else {
        unreachable!("{:?} instead of a Found", args[0]);
    };
    let scene = cx.scene(window)?;
    let Some(shown) = scene.shown(node) else {
        return Err(Trap::new(
            Code::TestGone,
            "this view isn't on the screen any more",
        ));
    };
    let [opacity, scale, rotate] =
        [shown.opacity, shown.scale, shown.rotate].map(|part| f64::from(part).into());
    // A link in a text has no box of its own. What is around its letters is known.
    let letters = (scene.kind(node) == Some(NodeKind::Span)).then(|| testing::place(scene, node));
    let (at, size) = letters.flatten().unwrap_or((shown.at, shown.size));
    Ok(Value::structure([rect(at, size), opacity, scale, rotate]))
}

fn fill(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (window, node) = found(cx, &args[0])?;
    let field = testing::text_field(cx.scene(window)?, node)?;
    Hands::new(&mut Rendered { cx, window }).fill(field, args[1].as_str())?;
    Ok(Value::Void)
}

fn role(value: &Value) -> Role {
    Role::from_u8(value.as_case() as u8).expect("the cases of `Role` are those of the scene")
}

/// Where to look: in a window, or in a view of it.
fn place(cx: &mut Cx<'_>, value: &Value) -> Result<(u32, Option<NodeId>), Trap> {
    if let Handle::TestView(window) = value.as_handle() {
        return Ok((window.get(), None));
    }
    found(cx, value).map(|(window, view)| (window, Some(view)))
}

fn find(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (window, view) = place(cx, &args[0])?;
    let (role, label) = (role(&args[1]), args[2].as_str());
    let name = role.name();
    let what = if label.is_empty() {
        name.to_owned()
    } else {
        format!("{name} {:?}", label.as_str())
    };
    Ok(found_value(
        window,
        testing::find(cx.scene(window)?, view, role, label).only(&what)?,
    ))
}

fn find_all(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (window, view) = place(cx, &args[0])?;
    let all = testing::find_all(cx.scene(window)?, view, role(&args[1]));
    Ok(Value::list(
        all.into_iter()
            .map(|node| found_value(window, node))
            .collect(),
    ))
}

fn has(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let scene = cx.scene(window(&args[0]))?;
    Ok(
        (!testing::find(scene, None, role(&args[1]), args[2].as_str())
            .found
            .is_empty())
        .into(),
    )
}

fn by_id(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let window = window(&args[0]);
    Ok(found_value(
        window,
        testing::by_id(cx.scene(window)?, args[1].as_str())?,
    ))
}

/// The cases of `NamedKey`, in their order.
pub(crate) const KEYS: [NamedKey; 30] = {
    use NamedKey::*;
    [
        Character, Enter, Tab, Space, Escape, Backspace, Delete, Up, Down, Left, Right, Home, End,
        PageUp, PageDown, Insert, Menu, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, Other,
    ]
};

/// A key with a name, and what it types.
fn key(case: &Value) -> (NamedKey, &'static str) {
    let named = KEYS[case.as_case() as usize];
    (named, if named == NamedKey::Space { " " } else { "" })
}

fn modifiers(held: &Value) -> Modifiers {
    let held = held.as_struct();
    Modifiers {
        shift: held[0].as_bool(),
        control: held[1].as_bool(),
        alt: held[2].as_bool(),
        meta: held[3].as_bool(),
    }
}

fn press(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (named, text) = key(&args[1]);
    let modifiers = modifiers(&args[2]);
    keys(cx, args, |hands, _| hands.press(named, text, modifiers))
}

fn hold(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (named, text) = key(&args[1]);
    let modifiers = modifiers(&args[2]);
    keys(cx, args, |hands, _| hands.hold(named, text, modifiers))
}

fn release(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (named, text) = key(&args[1]);
    keys(cx, args, |hands, _| hands.release(named, text))
}

fn resize(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let [width, height] = [1, 2].map(|i| args[i].as_float() as f32);
    cx.resize(window(&args[0]), Size::new(width, height))?;
    Ok(Value::Void)
}

fn restart(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let Handle::TestView(window) = args[0].as_handle() else {
        unreachable!("{:?} instead of a TestView", args[0]);
    };
    cx.runtime.restart(window)?;
    Ok(Value::Void)
}

fn matches_picture(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let scene = cx.scene(window(&args[0]))?;
    // Windows of tests have one device pixel for each px.
    let Size { width, height } = scene.window_size();
    let mut picture = Pixmap::new(
        width.round().max(0.0) as u32,
        height.round().max(0.0) as u32,
    );
    let area = picture.bounds();
    let mut renderer = Renderer::new();
    scene.paint(&mut renderer.paint(&mut picture, area), area);
    let file = cx.span().file;
    Ok(cx
        .platform()
        .matches_picture(file, args[1].as_str(), &picture)?
        .into())
}

fn random(cx: &mut Cx<'_>, _: &mut [Value]) -> Result<Value, Trap> {
    let seed = cx.property("seed").as_int();
    let numbers =
        |random: &mut Option<Random>| random.get_or_insert_with(|| Random::new(seed)).float();
    Ok(cx.instance().native(numbers).into())
}
