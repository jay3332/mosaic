//! Fields whose program knows what is selected in them.

use mosaic_abi::Anchor;

use super::*;
use crate::tests::{block, column, px};
use crate::{DropItem, Input, PointerAction, TextRange};

/// What the program has.
#[derive(Clone, Debug)]
struct Given {
    text: String,
    start: i32,
    end: i32,
    caret_first: bool,
}

/// What it does when it hears of a new text or selection.
type Answer = Box<dyn FnMut(&mut Given, Option<&str>, TextRange)>;

struct Seat {
    world: World,
    field: NodeId,
    log: Rc<RefCell<Vec<String>>>,
}

fn seat() -> Spec {
    field()
        .slot(PropId::SelectionStart, 1)
        .slot(PropId::SelectionEnd, 2)
        .slot(PropId::CaretFirst, 3)
        .on(EventId::SelectionChange)
}

/// Takes all of it.
fn takes(given: &mut Given, text: Option<&str>, range: TextRange) {
    if let Some(text) = text {
        text.clone_into(&mut given.text);
    }
    (given.start, given.end) = (range.start as i32, range.end as i32);
    given.caret_first = range.caret_first;
}

fn put(scene: &mut crate::Scene, field: NodeId, given: &Given) {
    let values = [
        string(&given.text),
        Value::I32(given.start),
        Value::I32(given.end),
        Value::Bool(given.caret_first),
    ];
    for (slot, value) in (0..).zip(values) {
        scene.set(field, 0, slot, value);
    }
}

impl Seat {
    fn new(
        marked: &str,
        spec: Spec,
        answer: impl FnMut(&mut Given, Option<&str>, TextRange) + 'static,
    ) -> Self {
        let mut world = World::new(400.0, 300.0);
        let field = world.add(spec);
        Self::at(world, field, marked, Box::new(answer))
    }

    fn at(mut world: World, field: NodeId, marked: &str, mut answer: Answer) -> Self {
        let (text, anchor, caret) = marks(marked);
        let mut given = Given {
            text,
            start: anchor.min(caret) as i32,
            end: anchor.max(caret) as i32,
            caret_first: caret < anchor,
        };
        put(&mut world.scene, field, &given);
        let log = Rc::new(RefCell::new(Vec::new()));
        let heard = log.clone();
        world.host.event = Some(Box::new(move |scene, node, event, data| {
            if node != field {
                heard.borrow_mut().push(format!("{event:?}"));
                return;
            }
            let (text, range) = match (event, data) {
                (EventId::SelectionChange, EventData::Range(range)) => (None, *range),
                (EventId::Change, EventData::Edited { text, selection }) => {
                    (Some(text.to_string()), *selection)
                }
                other => {
                    heard.borrow_mut().push(format!("{:?}", other.0));
                    return;
                }
            };
            let sign = if range.caret_first { "<" } else { "" };
            let words = text.as_ref().map(|text| format!("{text:?} "));
            let words = words.unwrap_or_default();
            heard
                .borrow_mut()
                .push(format!("{words}{}..{}{sign}", range.start, range.end));
            answer(&mut given, text.as_deref(), range);
            put(scene, node, &given);
        }));
        world.check();
        world.scene.focus(Some(field), false);
        world.check();
        Self { world, field, log }
    }

    /// What was told since the last time.
    fn told(&mut self) -> Vec<String> {
        self.world.check();
        std::mem::take(&mut self.log.borrow_mut())
    }

    fn state(&self) -> String {
        let (anchor, caret) = self.world.scene.selection(self.field).expect("a field");
        let ix = self.world.scene.nodes.find(self.field).expect("gone");
        let input = crate::edit::field::field(&self.world.scene, ix).expect("a field");
        with_marks(input.text(), anchor, caret)
    }

    /// As the window does it: what a key types comes after the key, if nothing used it.
    fn key(&mut self, name: &str) -> bool {
        let key = parse_key(name, self.world.scene.system);
        let types = key.named == NamedKey::Character && !key.command;
        let typed = types.then(|| key.text.clone());
        let time = self.world.now;
        let World { scene, host, .. } = &mut self.world;
        let used = scene.input(Input::Key { time, key }, host);
        if !used && let Some(text) = typed {
            scene.input(Input::Text(text), host);
        }
        used
    }

    fn compose(&mut self, text: &str) {
        self.world.input(Input::Compose {
            text: text.into(),
            over: None,
            selection: None,
        });
    }
}

#[test]
fn a_program_hears_what_is_selected() {
    let mut seat = Seat::new("abc|", seat(), takes);
    assert_eq!(seat.told(), [""; 0]);
    seat.key("Left");
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["2..2".into()], "ab|c".into())
    );
    seat.key("Shift-Left");
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["1..2<".into()], "a|b^c".into())
    );
    // The text and the place come together.
    seat.key("x");
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["\"axc\" 2..2".into()], "ax|c".into())
    );
    seat.world.input(Input::Select(0, 3));
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["0..3".into()], "^axc|".into())
    );
    // What is selected already is nothing new.
    seat.world.input(Input::Select(0, 3));
    assert_eq!(seat.told(), [""; 0]);
}

#[test]
fn pasting_tells_the_text_and_the_place_together() {
    let mut seat = Seat::new("a^bc|d", seat(), takes);
    seat.world.input(Input::Paste("xyz".into()));
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["\"axyzd\" 4..4".into()], "axyz|d".into())
    );
    let items = ["1", "2"].map(|text| DropItem::Text(text.into()));
    seat.world.input(Input::PasteItems(items.into()));
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["\"axyz12d\" 6..6".into()], "axyz12|d".into())
    );
    // What stands there already only moves the caret.
    seat.world.input(Input::Select(1, 4));
    seat.told();
    seat.world.input(Input::Paste("xyz".into()));
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["4..4".into()], "axyz|12d".into())
    );
}

#[test]
fn what_a_program_does_not_take_stays() {
    let mut seat = Seat::new("a|bc", seat(), |_, _, _| {});
    seat.key("Right");
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["2..2".into()], "a|bc".into())
    );
    seat.key("x");
    assert_eq!(seat.told(), ["\"axbc\" 2..2"]);
    assert_eq!(seat.state(), "a|bc");
}

/// A field that only takes digits needs no code for its caret.
#[test]
fn a_refused_text_gives_the_place_back() {
    let digits = |given: &mut Given, text: Option<&str>, range: TextRange| {
        let text = text.filter(|text| text.chars().all(|c| c.is_ascii_digit()));
        takes(given, text, range);
    };
    let mut seat = Seat::new("1|2", seat(), digits);
    seat.key("x");
    assert_eq!(seat.told(), ["\"1x2\" 2..2", "1..1"]);
    assert_eq!(seat.state(), "1|2");
    seat.key("3");
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["\"132\" 2..2".into()], "13|2".into())
    );
}

/// The program writes something else and says itself where the caret is.
#[test]
fn a_program_that_moves_the_caret_wins() {
    let doubles = |given: &mut Given, text: Option<&str>, range: TextRange| {
        takes(given, text, range);
        if text.is_some() {
            given.text.push_str("--");
            (given.start, given.end) = (0, 1);
        }
    };
    let mut seat = Seat::new("ab|", seat(), doubles);
    seat.key("c");
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["\"abc\" 3..3".into()], "^a|bc--".into())
    );
}

#[test]
fn places_are_between_characters_and_in_the_text() {
    let mut seat = Seat::new("|", seat(), takes);
    let mut shows = |text: &str, start: i32, end: i32| {
        let given = Given {
            text: text.into(),
            start,
            end,
            caret_first: false,
        };
        put(&mut seat.world.scene, seat.field, &given);
        // The program has done this itself.
        assert_eq!(seat.told(), [""; 0]);
        seat.state()
    };
    assert_eq!(shows("abc", 9, 9), "abc|");
    assert_eq!(shows("abc", -4, 2), "^ab|c");
    assert_eq!(shows("abc", 2, 1), "ab|c");
    assert_eq!(shows("e\u{301}x", 1, 1), "|e\u{301}x");
    assert_eq!(shows("e\u{301}x", 0, 1), "^e\u{301}|x");
}

#[test]
fn places_count_the_dots_of_a_secret() {
    let mut seat = Seat::new("|", seat().p(PropId::Secure, Value::Bool(true)), takes);
    seat.world.input(Input::Text("e\u{301}x".into()));
    // As `{:?}` writes a character that stands on the one before.
    assert_eq!(seat.told(), ["\"e\\u{301}x\" 2..2"]);
    seat.key("Left");
    assert_eq!(seat.told(), ["1..1"]);
}

#[test]
fn a_composed_word_has_its_end() {
    let mut seat = Seat::new("a|b", seat(), takes);
    seat.compose("に");
    assert_eq!(seat.told(), ["\"aにb\" 2..2"]);
    seat.compose("にほ");
    assert_eq!(seat.told(), ["\"aにほb\" 3..3"]);
    seat.world.input(Input::Text("日本".into()));
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["\"a日本b\" 3..3".into()], "a日本|b".into())
    );
    // Taken back, everything is as before.
    seat.compose("x");
    seat.compose("");
    assert_eq!(seat.told(), ["\"a日本xb\" 4..4", "\"a日本b\" 3..3"]);
    assert_eq!(seat.state(), "a日本|b");
}

/// What the program wants during composing waits until its end.
#[test]
fn a_program_waits_for_a_composed_word() {
    let to_start = |given: &mut Given, text: Option<&str>, range: TextRange| {
        takes(given, text, range);
        (given.start, given.end) = (0, 0);
    };
    let mut seat = Seat::new("a|", seat(), to_start);
    seat.compose("に");
    assert_eq!(seat.state(), "aに|");
    seat.world.input(Input::Text("に".into()));
    assert_eq!(seat.state(), "|aに");
}

#[test]
fn undo_goes_on_without_a_step() {
    let mut seat = Seat::new("a|", seat(), takes);
    assert!(!seat.key("Control-z"));
    assert!(!seat.key("Control-c"));
    // Cutting is only for the field.
    assert!(seat.key("Control-x"));
    seat.key("b");
    assert!(seat.key("Control-z"));
    assert_eq!(seat.told(), ["\"ab\" 2..2", "\"a\" 1..1"]);
    assert!(!seat.key("Control-z"));
    assert!(seat.key("Control-Shift-z") || seat.key("Control-y"));
    assert_eq!(seat.state(), "ab|");
}

#[test]
fn enter_submits_a_field_with_many_lines() {
    let chat = seat()
        .p(PropId::Multiline, Value::Bool(true))
        .p(PropId::EnterSubmits, Value::Bool(true))
        .on(EventId::Submit);
    let mut seat = Seat::new("a|", chat, takes);
    seat.key("Enter");
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["Submit".into()], "a|".into())
    );
    seat.key("Shift-Enter");
    assert_eq!(
        (seat.told(), seat.state()),
        (vec!["\"a\\n\" 2..2".into()], "a\n|".into())
    );
    seat.key("Control-Enter");
    assert_eq!(seat.told(), ["Submit"]);
}

/// Without a `selection`, everything is as it always was.
#[test]
fn a_field_can_keep_it_to_itself() {
    let mut desk = Desk::new("abc|", field().on(EventId::SelectionChange));
    desk.run("Left 'x'");
    assert_eq!(
        (desk.state(), desk.changes.borrow().len()),
        ("abx|c".into(), 1)
    );
}

/// A field with a layer at its caret, and a view in that.
fn named(marked: &str) -> (Seat, NodeId, NodeId) {
    let mut world = World::new(400.0, 300.0);
    let layer = view(NodeKind::Layer)
        .p(PropId::Anchor, Value::Enum(Anchor::Caret as u8))
        .with([block(60.0, 20.0, 0xff).on(EventId::Click)]);
    let area = seat()
        .p(PropId::Multiline, Value::Bool(true))
        .p(PropId::Width, px(200.0));
    let outer = world.add(column().size(200.0, 120.0).with([area, layer]));
    let (field, layer) = (world.child(outer, 0), world.child(outer, 1));
    (
        Seat::at(world, field, marked, Box::new(takes)),
        layer,
        outer,
    )
}

#[test]
fn a_layer_stands_below_the_line_with_the_caret() {
    let (mut seat, layer, outer) = named("|ab\ncd\nef");
    let [x, y, ..] = seat.world.at(layer);
    let line = seat.world.at(seat.field)[3] / 3.0;
    assert!((y - line).abs() < 1.0, "{y} {line}");
    seat.key("Right");
    seat.key("Down");
    seat.told();
    let [right, lower, ..] = seat.world.at(layer);
    assert!(
        right > x && (lower - 2.0 * line).abs() < 1.0,
        "{right} {lower}"
    );
    // Without the focus, it is below what it is written in.
    seat.world.scene.focus(None, false);
    seat.world.check();
    let [left, top, _, height] = seat.world.at(outer);
    let [x, y, ..] = seat.world.at(layer);
    assert_eq!([x, y], [left, top + height]);
}

#[test]
fn a_press_in_that_layer_leaves_the_focus() {
    let (mut seat, layer, _) = named("a|b");
    let [x, y, ..] = seat.world.at(layer);
    for action in [PointerAction::Down, PointerAction::Up] {
        seat.world.input(Input::Pointer {
            time: seat.world.now,
            action,
            position: Point::new(x + 5.0, y + 5.0),
            kind: PointerKind::Mouse,
            id: 1,
            button: Button::Primary,
            pressure: 0.5,
            modifiers: Modifiers::default(),
        });
        seat.world.check();
    }
    assert_eq!(seat.told(), ["Click"]);
    assert_eq!(seat.world.scene.focused(), Some(seat.field));
    seat.key("x");
    assert_eq!(seat.state(), "ax|b");
}

#[test]
fn a_place_in_a_character_selects_all_of_it() {
    let mut seat = named("|a👍🏽b").0;
    for (from, to, left) in [
        (2, 2, "a|👍🏽b"),
        (0, 2, "^a👍🏽|b"),
        (2, 0, "|a👍🏽^b"),
        (2, 4, "a^👍🏽b|"),
    ] {
        seat.world.input(Input::Select(from, to));
        seat.world.check();
        assert_eq!(seat.state(), left, "{from} to {to}");
    }
}
