//! Editing with everything that `input` does before and after it: what a person does in a window.

use super::*;
use crate::tests::column;
use crate::{AssistAction, Input, PointerAction};

type Log = Rc<RefCell<Vec<String>>>;

struct Window {
    world: World,
    log: Log,
}

impl Window {
    /// The program takes all that is typed. Submitting and focus are written down.
    fn new(spec: Spec) -> Self {
        let mut world = World::new(300.0, 300.0);
        world.add(spec);
        let log = Log::default();
        let heard = log.clone();
        world.host.event = Some(Box::new(move |scene, node, event, data| {
            match (event, data) {
                (EventId::Change, EventData::Text(text)) => {
                    scene.set(node, 0, 0, Value::Str(text.clone()));
                }
                _ => heard.borrow_mut().push(format!("{event:?}")),
            }
        }));
        world.check();
        Self { world, log }
    }

    fn node(&self, at: usize) -> NodeId {
        let root = self.world.scene.root();
        self.world.child(self.world.child(root, 0), at)
    }

    /// Text with marks.
    fn state(&self, at: usize) -> String {
        let node = self.node(at);
        let (anchor, caret) = self.world.scene.selection(node).unwrap();
        let ix = self.world.scene.nodes.find(node).unwrap();
        let input = crate::edit::field::field(&self.world.scene, ix).unwrap();
        with_marks(input.text(), anchor, caret)
    }

    fn pointer(&mut self, action: PointerAction, kind: PointerKind, at: (f32, f32)) {
        self.world.input(Input::Pointer {
            time: self.world.now,
            action,
            position: Point::new(at.0, at.1),
            kind,
            id: 1,
            button: Button::Primary,
            pressure: 0.5,
            modifiers: Modifiers::default(),
        });
        self.world.check();
    }

    fn click(&mut self, at: (f32, f32)) {
        self.pointer(PointerAction::Down, PointerKind::Mouse, at);
        self.pointer(PointerAction::Up, PointerKind::Mouse, at);
    }

    fn wait(&mut self, time: f64) {
        self.world.now += time;
        self.world.check();
    }

    /// As the window does it: what a key types comes after the key, if nothing used it.
    fn key(&mut self, name: &str) -> bool {
        let key = parse_key(name, self.world.scene.system);
        let typed = match key.named {
            NamedKey::Character if !key.command => Some(key.text.clone()),
            _ => None,
        };
        let time = self.world.now;
        let World { scene, host, .. } = &mut self.world;
        let used = scene.input(Input::Key { time, key }, host);
        if !used && let Some(text) = typed {
            scene.input(Input::Text(text), host);
        }
        self.world.check();
        used
    }

    /// The middle of a letter in the window.
    fn letter(&self, at: usize, index: usize) -> (f32, f32) {
        let scene = &self.world.scene;
        let node = self.node(at);
        let ix = scene.nodes.find(node).unwrap();
        let block = crate::edit::field::block_of(&scene.nodes[ix]).unwrap();
        let text = block.paragraph.borrow();
        let (a, b) = (text.caret(index.into()), text.caret((index + 1).into()));
        let r = self.world.at(node);
        (r[0] + (a.x + b.x) / 2.0, r[1] + a.y + a.height / 2.0)
    }

    fn offset(&self, at: usize) -> Point {
        let scene = &self.world.scene;
        let ix = scene.nodes.find(self.node(at)).unwrap();
        let inner = crate::edit::field::content_box(scene, ix);
        let input = crate::edit::field::field(scene, ix).unwrap();
        input.offset(inner.width, inner.height)
    }

    /// What the window has to do, apart from the look of the pointer.
    fn asks(&mut self) -> Vec<Ask> {
        let mut asks = self.world.scene.take_asks();
        asks.retain(|ask| !matches!(ask, Ask::Cursor(_)));
        asks
    }
}

fn form() -> Spec {
    let field = || {
        field()
            .size(200.0, 30.0)
            .on(EventId::Submit)
            .on(EventId::Focus)
            .on(EventId::Blur)
    };
    column().with([
        field(),
        field(),
        crate::tests::text("words that can be selected").p(PropId::Selectable, Value::Bool(true)),
        crate::tests::block(200.0, 50.0, 0xddee_ffff),
    ])
}

#[test]
fn filling_in_a_form() {
    let mut window = Window::new(form());
    window.asks();
    assert!(!window.key("x"));
    assert_eq!(window.state(0), "|");
    window.click((20.0, 10.0));
    assert!(matches!(&window.asks()[..], [Ask::TextInput(Some(_))]));
    for letter in ["o", "n", "e", "Left", "x"] {
        window.key(letter);
    }
    assert_eq!(window.state(0), "onx|e");
    window.key("Enter");
    assert_eq!(*window.log.borrow(), ["Focus", "Submit"]);
    // Tab selects everything, so that typing takes its place.
    let tab = |shift: bool| Key {
        named: NamedKey::Tab,
        modifiers: Modifiers {
            shift,
            ..Modifiers::default()
        },
        ..Key::default()
    };
    for (shift, first, second) in [(false, "onx|e", "|"), (true, "^onxe|", "|")] {
        let time = window.world.now;
        window.world.input(Input::Key {
            time,
            key: tab(shift),
        });
        window.world.check();
        assert_eq!(
            (window.state(0), window.state(1)),
            (first.into(), second.into())
        );
    }
    window.key("a");
    assert_eq!(window.state(0), "a|");
    // Somewhere else: nothing is typed anymore.
    window.asks();
    window.click((20.0, 130.0));
    window.key("b");
    assert_eq!(window.state(0), "a|");
    assert!(matches!(&window.asks()[..], [Ask::TextInput(None)]));
}

#[test]
fn a_mouse_selects() {
    let mut window = Window::new(form());
    window
        .world
        .set(window.node(0), 0, string("some words here"));
    window.wait(16.0);
    let at = window.letter(0, 7);
    window.click(at);
    window.click(at);
    assert_eq!(window.state(0), "some ^words| here");
    window.click(at);
    assert_eq!(window.state(0), "^some words here|");
    window.wait(1000.0);
    // A press moves the caret at once, and then selects.
    window.pointer(PointerAction::Down, PointerKind::Mouse, at);
    assert!(!window.state(0).contains('^'));
    let to = window.letter(0, 1);
    window.pointer(PointerAction::Move, PointerKind::Mouse, (at.0 - 5.0, at.1));
    window.pointer(PointerAction::Move, PointerKind::Mouse, (to.0 - 2.0, 200.0));
    window.pointer(PointerAction::Up, PointerKind::Mouse, (to.0 - 2.0, 200.0));
    let selected = window.state(0);
    assert!(
        selected.starts_with("s|ome wo") && selected.contains('^'),
        "{selected}"
    );
    window.pointer(PointerAction::Move, PointerKind::Mouse, at);
    assert_eq!(window.state(0), selected);

    // Text that isn't a field. Clicking somewhere else ends it.
    window.wait(1000.0);
    let at = window.letter(2, 7);
    window.click(at);
    window.click(at);
    window.asks();
    assert!(window.key("Control-c"));
    let asks = window.asks();
    assert!(
        matches!(&asks[..], [Ask::Copy(text)] if &**text == "that"),
        "{asks:?}"
    );
    window.click((20.0, 130.0));
    assert!(!window.key("Control-c"));
}

#[test]
fn a_finger_selects() {
    let mut window = Window::new(form());
    window
        .world
        .set(window.node(0), 0, string("some words here"));
    window.wait(16.0);
    let at = window.letter(0, 7);
    window.pointer(PointerAction::Down, PointerKind::Touch, at);
    window.pointer(PointerAction::Up, PointerKind::Touch, at);
    let caret = window.state(0);
    assert!(
        caret == "some wo|rds here" || caret == "some wor|ds here",
        "{caret}"
    );
    assert!(
        window
            .asks()
            .iter()
            .any(|ask| matches!(ask, Ask::TextInput(Some(_))))
    );
    window.wait(1000.0);
    window.pointer(PointerAction::Down, PointerKind::Touch, at);
    window.wait(1000.0);
    assert_eq!(window.state(0), "some ^words| here");
    window.pointer(PointerAction::Up, PointerKind::Touch, at);
    assert_eq!(window.state(0), "some ^words| here");
    // The handle of the end hangs below the text, over the next field.
    let end = window.letter(0, 9);
    let grip = (end.0 + 12.0, end.1 + 20.0);
    window.pointer(PointerAction::Down, PointerKind::Touch, grip);
    let by = window.letter(0, 12).0 - end.0;
    window.pointer(
        PointerAction::Move,
        PointerKind::Touch,
        (grip.0 + by, grip.1),
    );
    window.pointer(PointerAction::Up, PointerKind::Touch, (grip.0 + by, grip.1));
    assert_eq!(window.state(0), "some ^words he|re");
    assert_eq!(window.state(1), "|");
    assert_eq!(window.world.scene.focused(), Some(window.node(0)));
}

/// A field in a list of suggestions, for example.
#[test]
fn arrow_keys_in_a_focus_group() {
    // Up and down.
    let mut window = Window::new(form().p(PropId::FocusGroup, Value::Enum(0)));
    let (first, second) = (window.node(0), window.node(1));
    window.world.scene.focus(Some(first), true);
    window.key("a");
    assert!(window.key("Down"));
    assert_eq!(window.world.scene.focused(), Some(second));
    window.key("Up");
    assert_eq!(window.world.scene.focused(), Some(first));
    window.key("Left");
    assert_eq!(window.state(0), "|a");
}

#[test]
fn a_wheel_over_a_field() {
    let lines = "1\n2\n3\n4\n5\n6\n7\n8";
    let mut window = Window::new(column().with([area().size(100.0, 60.0)]));
    window.world.set(window.node(0), 0, string(lines));
    window.wait(16.0);
    let mut wheel = |y: f32| {
        let time = window.world.now;
        let used = window.world.scene.input(
            Input::Wheel {
                time,
                position: Point::new(20.0, 20.0),
                delta: Point::new(0.0, y),
                precise: true,
                modifiers: Modifiers::default(),
            },
            &mut window.world.host,
        );
        window.world.check();
        (used, window.offset(0).y)
    };
    assert_eq!(wheel(30.0), (true, 30.0));
    let (used, end) = wheel(1000.0);
    assert!(used && end > 60.0);
    assert_eq!(wheel(10.0), (false, end));
    assert_eq!(wheel(-2000.0), (true, 0.0));

    // A finger does the same.
    let touch = PointerKind::Touch;
    window.pointer(PointerAction::Down, touch, (20.0, 40.0));
    window.pointer(PointerAction::Move, touch, (20.0, 20.0));
    let before = window.offset(0).y;
    window.pointer(PointerAction::Move, touch, (20.0, 10.0));
    assert_eq!(window.offset(0).y, before + 10.0);
    window.pointer(PointerAction::Up, touch, (20.0, 10.0));
    assert!(window.state(0).ends_with('|'), "the caret stays");
}

/// What a finger has scrolled goes on when it is lifted, as in a `Scroll`, but never beyond the end.
#[test]
fn a_field_glides_on() {
    let touch = PointerKind::Touch;
    let lines: Vec<String> = (0..200).map(|line| line.to_string()).collect();
    for system in [System::Apple, System::Other] {
        let mut window = Window::new(column().with([area().size(100.0, 60.0)]));
        window.world.scene.set_system(system);
        window
            .world
            .set(window.node(0), 0, string(&lines.join("\n")));
        window.wait(16.0);
        // Five steps with two frames after each, so about 600 px per second.
        let throw = |window: &mut Window, by: f32| {
            window.pointer(PointerAction::Down, touch, (20.0, 55.0));
            for step in 1..=5 {
                window.wait(10.0);
                window.pointer(PointerAction::Move, touch, (20.0, 55.0 + by * step as f32));
            }
            window.pointer(PointerAction::Up, touch, (20.0, 55.0 + by * 5.0));
        };
        throw(&mut window, -25.0);
        let lifted = window.offset(0).y;
        for _ in 0..5 {
            window.wait(10.0);
        }
        let later = window.offset(0).y;
        assert!(later > lifted + 30.0, "{lifted} {later}");
        // A finger stops it, and that is no press on the text.
        let before = window.state(0);
        window.pointer(PointerAction::Down, touch, (20.0, 20.0));
        let held = window.offset(0).y;
        window.wait(100.0);
        window.pointer(PointerAction::Up, touch, (20.0, 20.0));
        window.wait(100.0);
        assert_eq!((window.offset(0).y, window.state(0)), (held, before));
        assert!(window.world.scene.focused().is_none());
        // At the end it just stops.
        throw(&mut window, 40.0);
        for _ in 0..300 {
            window.wait(10.0);
            assert!(window.offset(0).y >= 0.0);
        }
        assert_eq!(window.offset(0).y, 0.0);
        // The caret is seen when something is typed, whatever moves.
        window.world.scene.focus(Some(window.node(0)), false);
        window.key("Control-Home");
        window.key("Command-Up");
        throw(&mut window, -25.0);
        window.wait(50.0);
        assert!(window.offset(0).y > 60.0);
        window.key("x");
        window.wait(500.0);
        assert_eq!(window.offset(0).y, 0.0);
    }
}

#[test]
fn input_methods_and_assistive_technology() {
    let mut window = Window::new(form());
    let node = window.node(0);
    window.world.input(Input::Assist {
        node: node.to_u64(),
        action: AssistAction::SetText("spoken".into()),
    });
    window.world.check();
    assert_eq!(window.state(0), "spoken|");
    window.world.scene.focus(Some(node), false);
    window.world.check();
    // What a keyboard on a phone does to correct a word.
    window.world.input(Input::Select(2, 5));
    window.world.input(Input::Text("in".into()));
    window.world.check();
    assert_eq!(window.state(0), "spin|n");
    window.world.input(Input::Compose {
        text: "に".into(),
        over: None,
        selection: None,
    });
    window.world.check();
    // The window loses the keyboard in the middle of it.
    window.world.input(Input::WindowFocus(false));
    window.world.check();
    assert_eq!(window.state(0), "spinに|n");
    window.world.input(Input::WindowFocus(true));
    window.world.input(Input::Paste("!".into()));
    window.world.check();
    assert_eq!(window.state(0), "spinに!|n");
}

/// The field is moved to another place in the tree, and stays the one that is typed into.
#[test]
fn a_field_that_moves() {
    let mut window = Window::new(form());
    let field = window.node(0);
    window.click((20.0, 10.0));
    window.key("a");
    let parent = window.world.scene.parent(field).unwrap();
    window.world.scene.insert(parent, field, None);
    window.world.check();
    window.key("b");
    assert_eq!(window.world.scene.selection(field), Some((2, 2)));
    let ix = window.world.scene.nodes.find(field).unwrap();
    let input = crate::edit::field::field(&window.world.scene, ix).unwrap();
    assert!(input.is_active() && input.editor.as_ref().unwrap().caret_on);
    // Then it is gone.
    window.world.scene.remove(field);
    window.world.check();
    window.key("c");
    window.asks();
    window.world.check();
    assert!(window.asks().is_empty());
}

#[test]
fn a_field_that_gets_the_keyboard_shows_its_caret() {
    let mut window = Window::new(
        column().with([field()
            .size(100.0, 30.0)
            .p(PropId::Autofocus, Value::Bool(true))]),
    );
    let long = field()
        .size(100.0, 30.0)
        .p(PropId::Autofocus, Value::Bool(true));
    let parent = window.world.child(window.world.scene.root(), 0);
    let late = long.build(&mut window.world.scene);
    let text = "a name that is longer than its field, by far";
    window.world.scene.set(late, 0, 0, string(text));
    window.world.scene.insert(parent, late, None);
    window.world.check();
    assert_eq!(window.state(1), format!("{text}|"));
    let end = window.offset(1).x;
    assert!(end > 100.0, "{end}");
    window.key("Left");
    assert_eq!(window.offset(1).x, end);
    // It shows its start as long as the window doesn't have the keyboard.
    window.world.input(Input::WindowFocus(false));
    window.world.check();
    assert_eq!(window.offset(1).x, 0.0);
    window.world.input(Input::WindowFocus(true));
    window.world.check();
    assert!(window.offset(1).x > 100.0);
}
