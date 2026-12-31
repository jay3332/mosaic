use mosaic_abi::{Anchor, EventId, Extent, InputKind, NodeKind, PropId, Role, Tristate};
use mosaic_scene::{
    ArrangeCx, Canvas, EventData, Host, Modifiers, NamedKey, NodeId, Point, Scene, Size, StyleDef,
    StyleValue, Value,
};
use mosaic_text::FontDb;

use super::*;
use crate::{Code, Trap};

/// A window whose program notes what it hears, and keeps what is typed.
struct Screen {
    scene: Scene,
    host: Log,
    now: f64,
}

#[derive(Default)]
struct Log {
    events: Vec<(NodeId, EventId, EventData)>,
    uses_keys: bool,
}

impl Host for Log {
    fn event(&mut self, scene: &mut Scene, node: NodeId, event: EventId, data: &EventData) -> bool {
        self.events.push((node, event, data.clone()));
        if let (EventId::Change, EventData::Text(text)) = (event, data) {
            scene.set(node, 0, 0, Value::Str(text.clone()));
        }
        self.uses_keys && event == EventId::Key
    }
    /// Places the first child, and hides the others.
    fn arrange(&mut self, cx: &mut ArrangeCx<'_>, _: NodeId, _: Size) -> Size {
        cx.place(self, 0, 0.0, 0.0, None, None)
    }
    fn draw(&mut self, _: NodeId, _: &mut Canvas<'_>, _: Size) {}
    fn resized(&mut self, _: &mut Scene, _: NodeId, _: usize, _: Size) {}
    fn items(&mut self, _: &mut Scene, _: NodeId, _: &[std::ops::Range<u32>]) {}
    fn settle(&mut self, _: &mut Scene, _: f64) {}
    fn mounted(&mut self, _: &mut Scene, _: f64) {}
    fn wake_at(&self) -> Option<f64> {
        None
    }
}

impl Window for Screen {
    fn scene(&mut self) -> Result<&mut Scene, Trap> {
        Ok(&mut self.scene)
    }
    fn act(&mut self, act: &mut Act<'_>) -> Result<(), Trap> {
        act(&mut self.scene, &mut self.host, self.now);
        self.scene.frame(self.now, &mut self.host);
        Ok(())
    }
    fn pass(&mut self, by: f64) -> Result<(), Trap> {
        self.now += by;
        self.scene.frame(self.now, &mut self.host);
        Ok(())
    }
}

/// A view with values and what is in it.
struct View {
    kind: NodeKind,
    values: Vec<(PropId, Value)>,
    hears: Vec<EventId>,
    inside: Vec<View>,
}

fn view(kind: NodeKind, inside: impl IntoIterator<Item = View>) -> View {
    View {
        kind,
        values: Vec::new(),
        hears: Vec::new(),
        inside: inside.into_iter().collect(),
    }
}

fn words(text: &str) -> View {
    view(NodeKind::Text, []).with(PropId::Text, text)
}

fn row(inside: impl IntoIterator<Item = View>) -> View {
    view(NodeKind::Row, inside)
}

fn column(inside: impl IntoIterator<Item = View>) -> View {
    view(NodeKind::Column, inside)
}

fn button(label: &str) -> View {
    row([words(label)]).clicks()
}

fn layer(modal: bool, inside: impl IntoIterator<Item = View>) -> View {
    view(NodeKind::Layer, inside)
        .with(PropId::Modal, modal)
        .with(PropId::Anchor, Anchor::Window)
}

impl View {
    fn with(mut self, prop: PropId, value: impl Into<Set>) -> Self {
        self.values.push((prop, value.into().0));
        self
    }
    fn id(self, id: &str) -> Self {
        self.with(PropId::Id, id)
    }
    fn size(self, width: f32, height: f32) -> Self {
        self.with(PropId::Width, Extent::Px(width))
            .with(PropId::Height, Extent::Px(height))
    }
    fn clicks(self) -> Self {
        self.hears(EventId::Click)
    }
    fn hears(mut self, event: EventId) -> Self {
        self.hears.push(event);
        self
    }
    fn build(mut self, scene: &mut Scene) -> NodeId {
        self.values.sort_by_key(|(prop, _)| *prop);
        let mut text = None;
        let value = |(prop, value)| {
            if prop == PropId::Value {
                text = Some(value);
                return (prop, StyleValue::Slot(0));
            }
            (prop, StyleValue::Const(value))
        };
        let base = self.values.into_iter().map(value).collect();
        let style = scene.define_style(StyleDef {
            base,
            rules: Vec::new(),
        });
        let node = scene.create(self.kind, style);
        if let Some(text) = text {
            scene.set(node, 0, 0, text);
        }
        for event in self.hears {
            scene.listen(node, event);
        }
        for child in self.inside {
            let child = child.build(scene);
            scene.insert(node, child, None);
        }
        node
    }
}

/// A value of a property.
struct Set(Value);

macro_rules! set {
    ($($ty:ty => |$v:ident| $e:expr;)*) => { $(impl From<$ty> for Set { fn from($v: $ty) -> Self { Self($e) } })* };
}
set! {
    &str => |v| Value::Str(v.into());
    bool => |v| Value::Bool(v);
    f32 => |v| Value::F32(v);
    i32 => |v| Value::I32(v);
    Extent => |v| Value::Extent(v);
    Role => |v| Value::Enum(v as u8);
    Anchor => |v| Value::Enum(v as u8);
    InputKind => |v| Value::Enum(v as u8);
    Tristate => |v| Value::Enum(v as u8);
}

/// A window of 400 by 300.
fn show(views: impl IntoIterator<Item = View>) -> Screen {
    let mut screen = Screen {
        scene: Scene::new(FontDb::bundled()),
        host: Log::default(),
        now: 0.0,
    };
    let size = mosaic_scene::Input::Resize {
        size: Size::new(400.0, 300.0),
        scale: 1.0,
        insets: [0.0; 4],
    };
    screen.scene.input(size, &mut screen.host);
    let root = screen.scene.root();
    for view in views {
        let node = view.build(&mut screen.scene);
        screen.scene.insert(root, node, None);
    }
    screen.act(&mut |_, _, _| {}).unwrap();
    screen.host.events.clear();
    screen
}

impl Screen {
    /// Every item: how deep it is, its role and its label.
    fn tree(&self) -> Vec<(u32, Role, String)> {
        let items = items(&self.scene);
        assert_eq!(items, self.as_scene_sees_it());
        items
            .into_iter()
            .map(|item| (item.depth, item.role, item.label))
            .collect()
    }
    /// The same from the accessibility tree that the scene makes for assistive technology.
    fn as_scene_sees_it(&self) -> Vec<Item> {
        let tree = self.scene.access_tree();
        let depth = |item: &mosaic_scene::AccessNode| {
            let around = std::iter::successors(item.parent, |at| tree.get(*at)?.parent);
            // The outermost view of the window is always an item there.
            around.count() as u32 - 1
        };
        let others = tree.items.iter().skip(1);
        let item = |item: &mosaic_scene::AccessNode| Item {
            node: item.node,
            depth: depth(item),
            role: item.role,
            label: item.label.as_str().into(),
            value: item.value.as_str().into(),
            hint: item.hint.as_str().into(),
            level: item.level,
            checked: item.checked,
            selected: item.selected,
            expanded: item.expanded,
            disabled: item.disabled,
        };
        others.map(item).collect()
    }
    fn id(&self, id: &str) -> NodeId {
        by_id(&self.scene, id).unwrap()
    }
    /// What the program has heard since the last time.
    fn heard(&mut self) -> Vec<(NodeId, EventId, EventData)> {
        std::mem::take(&mut self.host.events)
    }
    fn typed(&self, field: NodeId) -> String {
        describe(&self.scene, field).value
    }
    fn hands(&mut self) -> Hands<'_> {
        Hands::new(self)
    }
}

fn tree(all: &[(u32, Role, &str)]) -> Vec<(u32, Role, String)> {
    all.iter()
        .map(|(depth, role, label)| (*depth, *role, (*label).to_owned()))
        .collect()
}

#[test]
fn roles_and_labels() {
    let screen = show([column([
        words("Title").with(PropId::Level, 1),
        words("plain"),
        words(""),
        view(NodeKind::TextInput, [])
            .with(PropId::Label, "Name")
            .with(PropId::Placeholder, "Ada"),
        view(NodeKind::TextInput, []).with(PropId::Input, InputKind::Search),
        row([words("Docs")]).with(PropId::Href, "/docs").clicks(),
        button("Save"),
        // Neither has a name of its own.
        view(NodeKind::Icon, []),
        row([]).clicks(),
        row([view(NodeKind::Icon, []).with(PropId::Label, "Close")]).clicks(),
        view(NodeKind::Icon, []).with(PropId::Label, "Star"),
        view(NodeKind::SceneView, [view(NodeKind::Mesh, [])]),
        view(NodeKind::SceneView, [view(NodeKind::Mesh, [])]).with(PropId::Label, "A chair"),
        row([view(NodeKind::SceneView, []).with(PropId::Label, "Open the plan")]).clicks(),
        row([words("in a group")]).with(PropId::Label, "Group"),
        row([words("a cell")]).with(PropId::Role, Role::Cell),
        row([words("a list has no name")]).with(PropId::Role, Role::List),
        row([row([words("a row")]).with(PropId::Role, Role::Cell)])
            .with(PropId::Role, Role::TableRow),
        row([row([words("a pressed row")]).with(PropId::Role, Role::Cell)])
            .with(PropId::Role, Role::TableRow)
            .clicks(),
        words("Tab")
            .with(PropId::Role, Role::Tab)
            .with(PropId::Label, "Another name"),
    ])]);
    use Role::*;
    let expected = [
        (0, Heading, "Title"),
        (0, Text, "plain"),
        (0, TextField, "Name"),
        (0, SearchField, ""),
        (0, Link, "Docs"),
        (0, Button, "Save"),
        (0, Button, ""),
        (0, Button, "Close"),
        (0, Image, "Star"),
        (0, Image, "A chair"),
        (0, Button, "Open the plan"),
        (0, Group, "Group"),
        (1, Text, "in a group"),
        (0, Cell, "a cell"),
        (0, List, ""),
        (1, Text, "a list has no name"),
        (0, TableRow, ""),
        (1, Cell, "a row"),
        (0, TableRow, "a pressed row"),
        (1, Cell, "a pressed row"),
        (0, Tab, "Another name"),
    ];
    assert_eq!(screen.tree(), tree(&expected));
}

#[test]
fn only_controls_in_what_is_named_by_its_texts() {
    let content = || {
        [
            words("Ana"),
            row([
                view(NodeKind::Icon, []).with(PropId::Label, "Admin"),
                words("online"),
            ]),
            button("Remove"),
        ]
    };
    let screen = show([
        row(content()).clicks(),
        row(content()).clicks().with(PropId::Label, "Person"),
    ]);
    use Role::*;
    let expected = [
        (0, Button, "Ana Admin online Remove"),
        (1, Button, "Remove"),
        (0, Button, "Person"),
        (1, Text, "Ana"),
        (1, Image, "Admin"),
        (1, Text, "online"),
        (1, Button, "Remove"),
    ];
    assert_eq!(screen.tree(), tree(&expected));
}

#[test]
fn what_is_left_out() {
    let hidden = |view: View| view.with(PropId::Hidden, true);
    let screen = show([
        hidden(column([
            words("hidden"),
            layer(false, [words("in hidden")]),
        ])),
        row([
            words("shown"),
            hidden(words("no")),
            hidden(view(NodeKind::Icon, []).with(PropId::Label, "no")),
        ])
        .clicks(),
        view(NodeKind::Custom, [words("placed"), words("not placed")]),
    ]);
    assert_eq!(
        screen.tree(),
        tree(&[(0, Role::Button, "shown"), (0, Role::Text, "placed")])
    );
    assert_eq!(text(&screen.scene, None), "shown\nplaced");
}

#[test]
fn modal_layers() {
    let screen = show([
        words("behind"),
        layer(false, [words("menu")]),
        // The view that has the layer is behind it, and so is what comes later.
        column([
            words("around"),
            layer(true, [words("dialog"), layer(false, [words("list")])]),
        ])
        .id("around"),
        words("later"),
    ]);
    assert_eq!(
        screen.tree(),
        tree(&[(0, Role::Text, "dialog"), (0, Role::Text, "list")])
    );
    // Both are in the middle of the window.
    assert_eq!(text(&screen.scene, None), "dialog list");
    assert_eq!(spoken(&screen.scene), ["dialog", "list"]);
    // A view that was found before can still be asked.
    let around = screen.id("around");
    assert_eq!(text(&screen.scene, Some(around)), "around\ndialog list");
}

#[test]
fn layers_dont_name_what_they_belong_to() {
    let tip = layer(false, [words("Saves the file"), button("Learn more")]);
    let screen = show([row([words("Save"), tip]).clicks()]);
    use Role::*;
    let expected = [
        (0, Button, "Save"),
        (1, Text, "Saves the file"),
        (1, Button, "Learn more"),
    ];
    assert_eq!(screen.tree(), tree(&expected));
}

#[test]
fn finding() {
    let screen = show([
        button("Save").id("one"),
        button("Cancel"),
        button("Cancel"),
        words("a").id("two"),
        words("b").id("two"),
    ]);
    let scene = &screen.scene;
    let find = |label: &str| find(scene, None, Role::Button, label);
    assert_eq!(
        find("Save").only("button \"Save\"").unwrap(),
        screen.id("one")
    );
    assert_eq!(
        (
            find("Cancel").found.len(),
            find("").found.len(),
            find("cancel").found.len()
        ),
        (2, 3, 0)
    );
    assert_eq!(find_all(scene, None, Role::Text).len(), 2);
    let on_screen = " On the screen are:\n  button \"Save\"\n  button \"Cancel\"\n  button \"Cancel\"\n  text \"a\"\n  text \"b\"";
    for (trap, message) in [
        (
            find("Send").only("button \"Send\"").unwrap_err(),
            "there is no button \"Send\".",
        ),
        (
            super::find(scene, None, Role::Link, "Save")
                .only("link \"Save\"")
                .unwrap_err(),
            "there is no link \"Save\", but a view with this label and the role `button`.",
        ),
        (
            find("Cancel").only("button \"Cancel\"").unwrap_err(),
            "there are 2 views where one button \"Cancel\" is meant.",
        ),
        (
            by_id(scene, "three").unwrap_err(),
            "there is no view with the id \"three\".",
        ),
        (
            by_id(scene, "two").unwrap_err(),
            "there are 2 views where one view with the id \"two\" is meant.",
        ),
    ] {
        assert_eq!(trap.code(), Code::TestNotFound);
        assert_eq!(trap.message(), format!("{message}{on_screen}"));
    }
}

#[test]
fn finding_inside_of_a_view() {
    let screen = show([
        button("Save"),
        column([button("Save").id("inner"), words("a")])
            .with(PropId::Role, Role::Group)
            .with(PropId::Label, "Answers")
            .id("answers"),
        words("empty").id("empty"),
    ]);
    let scene = &screen.scene;
    let view = Some(screen.id("answers"));
    let save = find(scene, view, Role::Button, "Save");
    assert_eq!(save.only("button \"Save\"").unwrap(), screen.id("inner"));
    assert_eq!(find_all(scene, view, Role::Button).len(), 1);
    // The view itself isn't inside of it.
    assert_eq!(find_all(scene, view, Role::Group).len(), 0);
    let message = |id: &str| {
        let found = find(scene, Some(screen.id(id)), Role::Button, "Send");
        found
            .only("button \"Send\"")
            .unwrap_err()
            .message()
            .to_owned()
    };
    assert_eq!(
        message("answers"),
        "there is no button \"Send\" in this group \"Answers\". In it are:\n  button \"Save\"\n  text \"a\""
    );
    assert_eq!(
        message("empty"),
        "there is no button \"Send\" in this text \"empty\". Nothing is in it"
    );
}

#[test]
fn text_has_the_lines_of_the_screen() {
    let tall = |text: &str, height: f32| words(text).with(PropId::Height, Extent::Px(height));
    let field = |value: &str| {
        view(NodeKind::TextInput, [])
            .with(PropId::Value, value)
            .with(PropId::Placeholder, "Search")
    };
    let screen = show([
        row([words("a"), words("b")]),
        // The lower box has all of its height in common with the higher one.
        row([tall("c", 60.0), tall("d", 20.0)]),
        // 9px of 20px, and then 11px.
        view(
            NodeKind::Box,
            [tall("e", 20.0), tall("f", 20.0).with(PropId::OffsetY, 11.0)],
        )
        .size(100.0, 40.0),
        view(
            NodeKind::Box,
            [tall("g", 20.0), tall("h", 20.0).with(PropId::OffsetY, 9.0)],
        )
        .id("gh"),
        row([
            field(""),
            field("x"),
            field("👍🏽é").with(PropId::Secure, true),
        ]),
        words("").size(10.0, 10.0),
    ]);
    assert_eq!(
        text(&screen.scene, None),
        "a b\nc d\ne\nf\ng h\nSearch x ••"
    );
    assert_eq!(text(&screen.scene, Some(screen.id("gh"))), "g h");
}

#[test]
fn speaking() {
    let checkbox = |on: Tristate| {
        button("Buy milk")
            .with(PropId::Role, Role::Checkbox)
            .with(PropId::Checked, on)
    };
    let mut screen = show([
        words("Settings").with(PropId::Level, 2),
        words("Loud").with(PropId::Role, Role::Heading),
        checkbox(Tristate::Off),
        checkbox(Tristate::Mixed),
        row([checkbox(Tristate::On)]).with(PropId::Disabled, true),
        view(NodeKind::TextInput, [])
            .with(PropId::Label, "Key")
            .with(PropId::Value, "abc")
            .with(PropId::Secure, true),
        row([])
            .with(PropId::Role, Role::Slider)
            .with(PropId::ValueMax, 1.0)
            .with(PropId::ValueNow, 0.1)
            .with(PropId::Label, "Volume"),
        row([])
            .with(PropId::Role, Role::Progress)
            .with(PropId::ValueNow, 3.0)
            .with(PropId::ValueText, "3 of 4"),
        button("Files")
            .with(PropId::Expanded, Tristate::Off)
            .with(PropId::Selected, true)
            .with(PropId::Hint, "Shows files"),
        view(NodeKind::Image, []).with(PropId::Label, "A cat"),
        row([])
            .with(PropId::Role, Role::Progress)
            .with(PropId::ValueMax, 1.0),
    ]);
    let expected = [
        "Settings, heading level 2",
        "Loud, heading",
        "Buy milk, checkbox, not checked",
        "Buy milk, checkbox, partly checked",
        "Buy milk, checkbox, checked, disabled",
        "Key, text field, •••",
        "Volume, slider, 0.1",
        "progress, 3 of 4",
        "Files, button, selected, collapsed, Shows files",
        "A cat",
        "progress, 0",
    ];
    assert_eq!(spoken(&screen.scene), expected);
    screen.scene.set_rtl(true);
    assert_eq!(spoken(&screen.scene), expected);
}

fn at(screen: &Screen, node: NodeId) -> [f32; 2] {
    let (at, _) = screen.scene.rect(node).unwrap();
    [at.x, at.y]
}

#[test]
fn scrolls_only_as_far_as_needed() {
    let item = |id: &str| row([]).size(50.0, 40.0).id(id);
    let inner = view(NodeKind::Scroll, ["x", "y", "z"].map(item))
        .size(100.0, 60.0)
        .with(PropId::BorderTop, 5.0);
    let mut screen = show([view(
        NodeKind::Scroll,
        [item("a"), item("b"), item("c"), inner, item("d")],
    )
    .size(100.0, 100.0)
    .id("outer")]);
    let [a, b, c, x, z] = ["a", "b", "c", "x", "z"].map(|id| screen.id(id));
    let mut show = |node| {
        hands::reveal(&mut screen, node).unwrap();
        at(&screen, node)
    };
    assert_eq!(show(b), [0.0, 40.0]);
    assert_eq!(show(c), [0.0, 60.0]);
    assert_eq!(show(b), [0.0, 20.0]);
    assert_eq!(show(a), [0.0, 0.0]);
    // Both have to scroll. The lower edge of the inner one is that of its content.
    assert_eq!(show(z), [0.0, 60.0]);
    assert_eq!(show(x), [0.0, 45.0]);
}

#[test]
fn views_that_cant_be_reached() {
    let mut screen = show([
        view(
            NodeKind::Box,
            [
                button("under").size(100.0, 40.0).id("under"),
                button("over").size(60.0, 40.0).id("over"),
            ],
        ),
        view(
            NodeKind::Custom,
            [words("placed"), words("not placed").id("unplaced")],
        ),
        button("outside")
            .with(PropId::OffsetX, 1000.0)
            .id("outside"),
        button("a")
            .size(100.0, 40.0)
            .with(PropId::OffsetX, -80.0)
            .id("half"),
        view(NodeKind::Box, [row([]).size(500.0, 10.0).id("cut")])
            .size(40.0, 10.0)
            .with(PropId::Clip, true),
    ]);
    let reach = |screen: &mut Screen, id: &str| {
        let node = screen.id(id);
        hands::reach(screen, node, None).map_err(|trap| (trap.code(), trap.message().to_owned()))
    };
    for (id, message) in [
        (
            "under",
            "the button \"under\" can't be reached: at its middle is the button \"over\"",
        ),
        ("unplaced", "the text \"not placed\" isn't shown"),
        (
            "outside",
            "the button \"outside\" is outside of what can be seen",
        ),
    ] {
        assert_eq!(
            reach(&mut screen, id),
            Err((Code::TestGone, message.to_owned()))
        );
    }
    // In the middle of the part that can be seen.
    assert_eq!(reach(&mut screen, "half").unwrap().x, 10.0);
    assert_eq!(reach(&mut screen, "cut").unwrap().x, 20.0);
    // At a place that counts from the start and the top.
    let under = screen.id("under");
    let mut reach_at = |x: f32, y: f32| {
        hands::reach(&mut screen, under, Some(Point::new(x, y)))
            .map_err(|trap| trap.message().to_owned())
    };
    assert_eq!(reach_at(80.0, 20.0), Ok(Point::new(80.0, 20.0)));
    assert_eq!(
        reach_at(55.5, 20.0),
        Err(
            "the button \"under\" can't be reached: at 55.5px, 20px is the button \"over\""
                .to_owned()
        )
    );
    assert_eq!(
        reach_at(100.0, 0.0),
        Err("the button \"under\" can't be seen at 100px, 0px".to_owned())
    );
}

#[test]
fn the_mouse_and_the_wheel() {
    let item = |id: &str| row([]).size(50.0, 80.0).id(id);
    let mut screen = show([view(NodeKind::Scroll, ["a", "b", "c"].map(item))
        .size(100.0, 100.0)
        .id("scroll")]);
    let [a, b, scroll] = ["a", "b", "scroll"].map(|id| screen.id(id));
    assert_eq!(screen.hands().hover(a), Ok(Point::new(25.0, 40.0)));
    assert!(screen.scene.is(a, mosaic_abi::Interaction::Hovered));
    screen
        .hands()
        .scroll(scroll, Point::new(0.0, 30.0), Modifiers::default())
        .unwrap();
    assert_eq!(at(&screen, a), [0.0, -30.0]);
    assert_eq!(
        screen.hands().hover(b),
        Ok(Point::new(25.0, 60.0)),
        "80px don't fit below 50px"
    );
}

#[test]
fn the_focus() {
    let mut screen = show([
        view(NodeKind::TextInput, []).id("field"),
        button("Off").with(PropId::Disabled, true).id("off"),
        words("text").id("text"),
        row([]).with(PropId::Focusable, true).id("row"),
    ]);
    for (id, can) in [
        ("field", true),
        ("off", false),
        ("text", false),
        ("row", true),
    ] {
        let node = screen.id(id);
        let result = screen.hands().focus(node);
        assert_eq!(result.is_ok(), can, "{id}");
        assert_eq!(screen.scene.focused() == Some(node), can, "{id}");
    }
    let mut screen = show([
        button("behind").id("behind"),
        layer(true, [button("front").id("front")]),
    ]);
    let [behind, front] = ["behind", "front"].map(|id| screen.id(id));
    assert_eq!(
        screen.hands().focus(behind).unwrap_err().code(),
        Code::TestGone
    );
    assert_eq!(screen.hands().focus(front), Ok(()));
}

#[test]
fn fields_to_type_into() {
    let field = || view(NodeKind::TextInput, []);
    let screen = show([
        row([words("Name"), field().id("field")]).id("one"),
        row([field(), field()]).id("two"),
        words("none").id("none"),
    ]);
    let find = |id: &str| text_field(&screen.scene, screen.id(id));
    assert_eq!(
        (find("field").unwrap(), find("one").unwrap()),
        (screen.id("field"), screen.id("field"))
    );
    for id in ["two", "none"] {
        assert_eq!(find(id).unwrap_err().code(), Code::TestNotFound);
    }
}

#[test]
fn removed_views() {
    let mut screen = show([column([words("a").id("a")]).id("column")]);
    let [column, a] = ["column", "a"].map(|id| screen.id(id));
    assert!(is_there(&screen.scene, a) && is_there(&screen.scene, column));
    screen.act(&mut |scene, _, _| scene.remove(column)).unwrap();
    assert!(!is_there(&screen.scene, a) && !is_there(&screen.scene, column));
}

#[test]
fn links_in_texts() {
    let span = |text: &str| view(NodeKind::Span, []).with(PropId::Text, text);
    let screen = show([
        view(
            NodeKind::Text,
            [
                span("Read "),
                span("the docs").with(PropId::Href, "/docs"),
                span(" first"),
            ],
        ),
        button("Save"),
    ]);
    let expected = [
        (0, Role::Text, "Read the docs first"),
        (1, Role::Link, "the docs"),
        (0, Role::Button, "Save"),
    ];
    assert_eq!(screen.tree(), tree(&expected));
    assert_eq!(text(&screen.scene, None), "Read the docs first\nSave");
    let link = find(&screen.scene, None, Role::Link, "the docs").found[0];
    assert_eq!(text(&screen.scene, Some(link)), "the docs");
    assert_eq!(spoken(&screen.scene)[1], "the docs, link");
}

#[test]
fn clicks() {
    let mut screen = show([
        button("Save").hears(EventId::DoubleClick).id("save"),
        view(
            NodeKind::Scroll,
            [row([]).size(50.0, 500.0), button("Far").id("far")],
        )
        .size(100.0, 100.0),
        button("Off").with(PropId::Disabled, true).id("off"),
    ]);
    let [save, far, off] = ["save", "far", "off"].map(|id| screen.id(id));
    let clicks = |screen: &mut Screen| -> Vec<_> {
        let events = screen.heard().into_iter();
        let count = |data: &EventData| {
            if let EventData::Pointer(p) = data {
                p.clicks
            } else {
                0
            }
        };
        events
            .map(|(node, event, data)| (node, event, count(&data)))
            .collect()
    };
    screen.hands().click(save, 1).unwrap();
    assert_eq!(clicks(&mut screen), [(save, EventId::Click, 1)]);
    screen.now += 1000.0;
    screen.hands().click(save, 2).unwrap();
    let twice = [
        (save, EventId::Click, 1),
        (save, EventId::Click, 2),
        (save, EventId::DoubleClick, 2),
    ];
    assert_eq!(clicks(&mut screen), twice);
    screen.hands().click(far, 1).unwrap();
    assert_eq!(clicks(&mut screen), [(far, EventId::Click, 1)]);
    screen.hands().click(off, 1).unwrap();
    assert_eq!(clicks(&mut screen), []);
}

#[test]
fn links_can_be_clicked() {
    let span = |text: &str| view(NodeKind::Span, []).with(PropId::Text, text);
    let screen = |width: u16| {
        let link = span("a link").with(PropId::Href, "/on").clicks().id("link");
        let texts = [
            span("These words are quite long, and this is "),
            link,
            span(" with more of these words after it"),
        ];
        show([view(NodeKind::Text, texts).size(width.into(), 200.0)])
    };
    let middle = |screen: &Screen| {
        let (at, size) = place(&screen.scene, screen.id("link")).unwrap();
        let middle = Point::new(at.x + size.width / 2.0, at.y + size.height / 2.0);
        screen.scene.view_at(middle)
    };
    let in_one_line = screen(390);
    assert_eq!(middle(&in_one_line), Some(in_one_line.id("link")));
    // It begins at the end of a line and ends in the next one, so other words are in the middle.
    let in_two_lines = (100..390)
        .map(screen)
        .find(|screen| middle(screen) != Some(screen.id("link")))
        .expect("a width at which the link is broken");
    for mut screen in [in_one_line, in_two_lines] {
        let link = screen.id("link");
        screen.hands().click(link, 1).unwrap();
        let heard: Vec<_> = screen
            .heard()
            .into_iter()
            .map(|(node, event, _)| (node, event))
            .collect();
        assert_eq!(heard, [(link, EventId::Click)]);
        let asks = screen.scene.take_asks();
        let is_open = |ask: &&mosaic_scene::Ask| matches!(ask, mosaic_scene::Ask::Open(_));
        assert_eq!(asks.iter().filter(is_open).count(), 1);
        assert_eq!(screen.hands().focus(link), Ok(()));
    }
}

#[test]
fn drags() {
    let mut screen = show([row([]).size(50.0, 50.0).hears(EventId::Drag).id("handle")]);
    let handle = screen.id("handle");
    screen
        .hands()
        .drag(handle, Point::new(100.0, 50.0), None, 0.0)
        .unwrap();
    let heard = screen.heard();
    let offsets = heard
        .iter()
        .filter_map(|(_, event, data)| match (event, data) {
            (EventId::Drag, EventData::Drag(drag)) => Some(drag.offset),
            _ => None,
        });
    let offsets: Vec<Point> = offsets.collect();
    assert_eq!(offsets.last(), Some(&Point::new(100.0, 50.0)));
    assert!(offsets.len() >= 10, "{offsets:?}");
}

#[test]
fn typing() {
    let field = |text: &str| {
        view(NodeKind::TextInput, [])
            .with(PropId::Value, text)
            .hears(EventId::Change)
    };
    let mut screen = show([
        field("old").id("one"),
        field("").with(PropId::Multiline, true).id("many"),
        button("Send").id("send"),
    ]);
    let [one, many, send] = ["one", "many", "send"].map(|id| screen.id(id));
    screen.hands().fill(one, "Zo\u{eb} e\u{301}a").unwrap();
    assert_eq!(screen.typed(one), "Zo\u{eb} e\u{301}a");
    let changes = screen
        .heard()
        .into_iter()
        .filter(|(_, event, _)| *event == EventId::Change);
    assert_eq!(changes.count(), 6, "one for each key");
    screen.hands().fill(one, "").unwrap();
    assert_eq!(screen.typed(one), "");

    screen.hands().fill(many, "a\nb").unwrap();
    assert_eq!(screen.typed(many), "a\nb");
    screen
        .hands()
        .press(NamedKey::Backspace, "", Modifiers::default())
        .unwrap();
    screen.hands().type_text("c d").unwrap();
    assert_eq!(screen.typed(many), "a\nc d");
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    screen.hands().press_text("x", alt).unwrap();
    assert_eq!(screen.typed(many), "a\nc d", "it types nothing");
    screen.hands().shortcut("z", false).unwrap();
    assert_ne!(screen.typed(many), "a\nc d", "undone");

    // Tab goes on, and Space clicks a button.
    screen.hands().type_text("\t").unwrap();
    assert_eq!(screen.scene.focused(), Some(send));
    screen.heard();
    screen.hands().type_text(" x").unwrap();
    let heard: Vec<_> = screen
        .heard()
        .into_iter()
        .map(|(node, event, _)| (node, event))
        .collect();
    assert_eq!(heard, [(send, EventId::Click)]);
}

#[test]
fn keys_that_the_program_uses_arent_typed() {
    let field = view(NodeKind::TextInput, [])
        .with(PropId::Value, "")
        .hears(EventId::Change)
        .hears(EventId::Key)
        .id("field");
    let mut screen = show([row([field])]);
    let field = screen.id("field");
    screen.hands().fill(field, "ab").unwrap();
    assert_eq!(screen.typed(field), "ab");
    screen.host.uses_keys = true;
    screen.heard();
    screen.hands().type_text("c ").unwrap();
    assert_eq!(screen.typed(field), "ab");
    let texts: Vec<_> = screen
        .heard()
        .into_iter()
        .filter_map(|(_, _, data)| {
            if let EventData::Key(key) = data {
                Some((key.named, key.text))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        texts,
        [
            (NamedKey::Character, "c".into()),
            (NamedKey::Space, " ".into())
        ]
    );
}

#[test]
fn views_around_a_field_take_no_letter_from_it() {
    let field = view(NodeKind::TextInput, [])
        .with(PropId::Value, "")
        .hears(EventId::Change)
        .id("field");
    let mut screen = show([row([field]).hears(EventId::Key)]);
    let field = screen.id("field");
    screen.host.uses_keys = true;
    screen.hands().focus(field).unwrap();
    screen.hands().type_text("c ").unwrap();
    assert_eq!(screen.typed(field), "c ");
}
