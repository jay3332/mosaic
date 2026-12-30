//! Tab, focus groups, and where the focus goes when views come and go.

use std::cell::RefCell;
use std::rc::Rc;

use mosaic_abi::{EventId, Interaction, NodeKind, PropId, Role, Sticky, Tristate};

use super::super::{Spec, block, column, row, view};
use super::{Stage, hears, yes};
use crate::{EventData, Input, NamedKey, Point, Value};

const RED: u32 = 0xff00_00ff;

const FOCUS: [EventId; 2] = [EventId::Focus, EventId::Blur];

/// A view that can have the focus.
fn stop() -> Spec {
    block(20.0, 20.0, RED).p(PropId::Focusable, yes())
}

fn index(at: i32) -> Spec {
    stop().p(PropId::TabIndex, Value::I32(at))
}

/// 0 is vertical, 1 horizontal, 2 both.
fn group(kind: u8) -> Spec {
    column().p(PropId::FocusGroup, Value::Enum(kind))
}

/// Where Tab goes, one after the other.
fn tabs(stage: &mut Stage, count: usize, back: bool) -> String {
    (0..count)
        .map(|_| {
            if back {
                stage.shift(NamedKey::Tab);
            } else {
                stage.key(NamedKey::Tab);
            }
            stage.focused().to_owned()
        })
        .collect()
}

#[test]
fn tab_leaves_a_part_of_another_window() {
    let mut stage = Stage::new(column().with([stop(), stop()]));
    stage.scene.set_tab_leaves(true);
    assert!(stage.key(NamedKey::Tab) && stage.key(NamedKey::Tab));
    assert_eq!(stage.focused(), "c");
    assert!(!stage.key(NamedKey::Tab));
    assert_eq!(stage.scene.focused(), None);
    // It comes back at the end that it is sent to.
    assert!(stage.key(NamedKey::Tab));
    assert_eq!(stage.focused(), "b");
    assert!(!stage.shift(NamedKey::Tab));
    assert!(stage.shift(NamedKey::Tab));
    assert_eq!(stage.focused(), "c");
}

#[test]
fn the_focus_leaves_a_part_of_another_window() {
    let mut stage = Stage::new(column().with([stop(), stop(), stop()]));
    stage.scene.set_tab_leaves(true);
    assert!(stage.key(NamedKey::Tab) && stage.key(NamedKey::Tab));
    assert_eq!(stage.focused(), "c");
    stage.input(Input::LeaveFocus);
    assert_eq!(stage.scene.focused(), None);
    assert!(stage.key(NamedKey::Tab));
    assert_eq!(stage.focused(), "b");
    stage.input(Input::LeaveFocus);
    stage.input(Input::LeaveFocus);
    assert!(stage.shift(NamedKey::Tab));
    assert_eq!(stage.focused(), "d");
}

#[test]
fn tab_goes_through_the_tree() {
    let mut stage = Stage::new(column().with([
        stop(),
        block(20.0, 20.0, RED).on(EventId::Click),
        block(20.0, 20.0, RED),
        row().with([view(NodeKind::TextInput), stop().p(PropId::Disabled, yes())]),
        block(20.0, 20.0, RED).p(PropId::Href, Value::Str("/".into())),
        index(-1),
        index(7),
        index(3).with([index(3)]),
    ]));
    assert_eq!(tabs(&mut stage, 8, false), "klj".to_owned() + "bcfhk");
    assert_eq!(tabs(&mut stage, 8, true), "hfcbjlkh");
    assert_eq!(stage.those(Interaction::FocusVisible), "h");
    // -1 can be reached in other ways.
    let node = stage.node("i");
    stage.scene.focus(Some(node), false);
    assert_eq!(stage.focused(), "i");
}

#[test]
fn a_press_moves_the_focus() {
    let mut stage = Stage::new(hears(row().size(300.0, 20.0), &FOCUS).with([
        hears(stop(), &FOCUS).with([block(10.0, 10.0, RED)]),
        hears(stop(), &FOCUS),
    ]));
    stage.down(5.0, 5.0);
    assert_eq!(stage.log(), ["b focus", "a focus"]);
    assert_eq!(stage.those(Interaction::Focused), "ab");
    assert_eq!(stage.those(Interaction::FocusVisible), "");
    stage.up(5.0, 5.0);
    stage.click(25.0, 5.0);
    assert_eq!(stage.log(), ["b blur", "d focus"]);
    stage.key(NamedKey::Tab);
    assert_eq!(stage.log(), ["d blur", "b focus"]);
    assert_eq!(stage.those(Interaction::FocusVisible), "b");
    // Pressing it again shows that the last input wasn't a key.
    stage.click(5.0, 5.0);
    assert_eq!(stage.log(), Vec::<String>::new());
    assert_eq!(stage.those(Interaction::FocusVisible), "");
    stage.click(200.0, 5.0);
    assert_eq!(stage.log(), ["b blur", "a blur"]);
    assert_eq!(stage.focused(), "");
}

/// With a finger, it is known only at the end that this isn't scrolling.
#[test]
fn a_finger_moves_the_focus_when_it_is_lifted() {
    use crate::PointerAction::{Down, Move, Up};
    let list = column().with([stop(), stop(), block(20.0, 200.0, RED)]);
    let mut stage = Stage::new(view(NodeKind::Scroll).size(100.0, 60.0).with([list]));
    stage.tap(5.0, 5.0);
    assert_eq!(stage.focused(), "c");
    stage.finger(1, Down, 5.0, 25.0);
    assert_eq!(stage.focused(), "c");
    stage.finger(1, Move, 5.0, 5.0);
    stage.finger(1, Up, 5.0, 5.0);
    assert_eq!(stage.focused(), "c");
}

#[test]
fn a_handler_decides_before_the_press_does() {
    let mut stage = Stage::new(row().with([stop().on(EventId::PointerDown), stop()]));
    let other = stage.node("c");
    stage.on_event(move |scene, _, _, _| scene.focus(Some(other), false));
    stage.click(5.0, 5.0);
    assert_eq!(stage.focused(), "c");
    stage.on_event(move |scene, _, _, _| scene.focus(None, false));
    stage.click(5.0, 5.0);
    assert_eq!(stage.focused(), "");
    stage.host.event = None;
    stage.click(5.0, 5.0);
    assert_eq!(stage.focused(), "b");
}

#[test]
fn focus_from_code() {
    let mut stage = Stage::new(column().with([
        row().with([block(10.0, 10.0, RED), stop(), stop()]),
        row().with([block(10.0, 10.0, RED)]),
        row().slot(PropId::Disabled, 0).with([stop()]),
    ]));
    // After a press, what gets the focus from code doesn't show it.
    stage.click(5.0, 5.0);
    let focus = |stage: &mut Stage, name: &str| {
        let node = stage.node(name);
        stage.scene.focus(Some(node), false);
        stage.focused().to_owned()
    };
    // The first one inside that can have it.
    assert_eq!(focus(&mut stage, "b"), "d");
    assert_eq!(focus(&mut stage, "f"), "d", "nothing happens");
    assert_eq!(focus(&mut stage, "i"), "i");
    assert_eq!(stage.those(Interaction::FocusVisible), "");
    let node = stage.node("h");
    stage.set(node, 0, yes());
    assert_eq!(focus(&mut stage, "b"), "d");
    assert_eq!(focus(&mut stage, "i"), "d");
    // After a key, it is shown.
    stage.key(NamedKey::F1);
    assert_eq!(focus(&mut stage, "e"), "e");
    assert_eq!(stage.those(Interaction::FocusVisible), "e");
}

#[test]
fn focus_groups_are_one_stop() {
    let mut stage =
        Stage::new(column().with([stop(), group(0).with([stop(), stop(), stop()]), stop()]));
    assert_eq!(tabs(&mut stage, 4, false), "bdgb");
    assert_eq!(tabs(&mut stage, 2, false), "dg");
    assert_eq!(tabs(&mut stage, 1, true), "d");
    for (key, to) in [
        (NamedKey::Down, "e"),
        (NamedKey::Down, "f"),
        (NamedKey::Down, "d"),
        (NamedKey::Up, "f"),
        (NamedKey::Home, "d"),
        (NamedKey::End, "f"),
        (NamedKey::Right, "f"),
    ] {
        stage.key(key);
        assert_eq!(stage.focused(), to, "{key:?}");
    }
    // The one that had it last is the stop.
    assert_eq!(tabs(&mut stage, 3, false), "gbf");
    let node = stage.node("f");
    stage.scene.remove(node);
    assert_eq!(tabs(&mut stage, 3, false), "gbd");
}

/// Down and Up go through the lines, and Left and Right through a line and then on in the order.
#[test]
fn arrows_go_where_they_point() {
    let line = |count: usize| row().with((0..count).map(|_| stop()));
    // c d e
    // g h i
    // k l
    let mut stage = Stage::new(group(2).with([line(3), line(3), line(2)]));
    let first = stage.node("c");
    stage.scene.focus(Some(first), false);
    for (key, to) in [
        (NamedKey::Down, "g"),
        (NamedKey::Down, "k"),
        (NamedKey::Down, "c"),
        (NamedKey::Up, "k"),
        (NamedKey::Right, "l"),
        (NamedKey::Up, "h"),
        (NamedKey::Right, "i"),
        // The last line is shorter.
        (NamedKey::Down, "l"),
        (NamedKey::Right, "c"),
        (NamedKey::Right, "d"),
        (NamedKey::Right, "e"),
        (NamedKey::Right, "g"),
        (NamedKey::Left, "e"),
        (NamedKey::End, "l"),
        (NamedKey::Home, "c"),
    ] {
        stage.key(key);
        assert_eq!(stage.focused(), to, "{key:?}");
    }
    stage.scene.set_rtl(true);
    stage.check();
    for (key, to) in [
        (NamedKey::Left, "d"),
        (NamedKey::Down, "h"),
        (NamedKey::Right, "g"),
        (NamedKey::Right, "e"),
    ] {
        stage.key(key);
        assert_eq!(stage.focused(), to, "{key:?} from right to left");
    }
}

/// A tile over two lines is beside both of them.
#[test]
fn arrows_around_a_tall_tile() {
    let tall = || block(20.0, 40.0, RED).p(PropId::Focusable, yes());
    // b | d
    // b | e
    let mut stage = Stage::new(
        row()
            .p(PropId::FocusGroup, Value::Enum(2))
            .with([tall(), column().with([stop(), stop()])]),
    );
    let first = stage.node("e");
    stage.scene.focus(Some(first), false);
    for (key, to) in [
        (NamedKey::Left, "b"),
        (NamedKey::Right, "d"),
        (NamedKey::Down, "e"),
        (NamedKey::Down, "d"),
    ] {
        stage.key(key);
        assert_eq!(stage.focused(), to, "{key:?}");
    }
}

#[test]
fn a_chosen_item_is_the_stop_of_its_group() {
    let chosen = |slot: PropId| stop().slot(slot, 0);
    let mut stage = Stage::new(column().with([
        stop(),
        group(2).with([stop(), chosen(PropId::Selected), chosen(PropId::Checked)]),
    ]));
    let (selected, checked) = (stage.node("e"), stage.node("f"));
    stage.set(checked, 0, Value::Enum(Tristate::On as u8));
    stage.check();
    assert_eq!(tabs(&mut stage, 2, false), "bf");
    stage.key(NamedKey::Right);
    assert_eq!(stage.focused(), "d");
    // Where the focus is now is where Tab goes on from.
    assert_eq!(tabs(&mut stage, 2, false), "bf");
    stage.set(selected, 0, yes());
    stage.check();
    assert_eq!(tabs(&mut stage, 2, false), "be");
}

/// `autofocus` on a list whose third item is chosen begins there, and not at the first one.
#[test]
fn a_group_gets_the_focus_where_tab_goes() {
    let chosen = |slot: PropId| stop().slot(slot, 0);
    let mut stage = Stage::new(column().with([
        stop(),
        column().with([group(2).with([stop(), chosen(PropId::Selected), stop()])]),
    ]));
    let [around, list, first, second, third] = ["c", "d", "e", "f", "g"].map(|n| stage.node(n));
    let focus = |stage: &mut Stage, node| {
        stage.scene.focus(Some(node), false);
        stage.focused().to_owned()
    };
    assert_eq!(focus(&mut stage, around), "e");
    stage.set(second, 0, yes());
    stage.check();
    for node in [around, list] {
        assert_eq!(focus(&mut stage, third), "g");
        // If it is in there already, it stays.
        assert_eq!(focus(&mut stage, node), "g");
        stage.scene.focus(None, false);
        assert_eq!(focus(&mut stage, node), "f");
    }
    // An item itself is an item.
    assert_eq!(focus(&mut stage, first), "e");
}

#[test]
fn groups_from_right_to_left() {
    let mut stage = Stage::new(group(1).with([stop(), stop(), stop()]));
    let node = stage.node("b");
    stage.scene.focus(Some(node), false);
    stage.key(NamedKey::Right);
    assert_eq!(stage.focused(), "c");
    stage.scene.set_rtl(true);
    stage.check();
    stage.key(NamedKey::Left);
    assert_eq!(stage.focused(), "d");
    stage.key(NamedKey::Right);
    assert_eq!(stage.focused(), "c");
    stage.key(NamedKey::Down);
    assert_eq!(stage.focused(), "c");
}

/// Each view belongs to the innermost group around it.
#[test]
fn groups_in_groups() {
    let inner = group(1).with([stop(), stop()]);
    let mut stage = Stage::new(group(0).with([stop(), inner, stop()]));
    assert_eq!(tabs(&mut stage, 3, false), "bdb");
    stage.key(NamedKey::Down);
    assert_eq!(stage.focused(), "f");
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "d");
    stage.key(NamedKey::Right);
    assert_eq!(stage.focused(), "e");
}

fn cell(inside: Spec) -> Spec {
    let role = Value::Enum(Role::Cell as u8);
    column().p(PropId::Role, role).with([inside])
}

fn walk(stage: &mut Stage, steps: &[(NamedKey, &str)]) {
    for (n, (key, to)) in steps.iter().enumerate() {
        stage.key(*key);
        assert_eq!(stage.focused(), *to, "step {n}, {key:?}");
    }
}

/// One in a cell is no stop of its own: the arrow keys go through it, and then on in the group around the cell.
#[test]
fn a_group_in_a_cell() {
    use NamedKey::{Down, Enter, F2, Left, Right, Tab};
    let chosen = || stop().p(PropId::Checked, Value::Enum(Tristate::On as u8));
    let segments = || cell(group(1).with([stop(), chosen(), stop()]));
    let line = || row().with([segments(), cell(stop())]);
    // Three and a button in each line: f g h, j | n o p, r. Then s comes.
    let table = group(1).with([line(), line()]);
    let mut stage = Stage::new(column().with([table, stop()]));
    let stops = stage.scene.tab_stops();
    let stops: Vec<&str> = stops.iter().map(|&node| stage.name(node)).collect();
    assert_eq!(stops, ["g", "s"]);
    walk(
        &mut stage,
        &[
            (Tab, "g"),
            (Right, "h"),
            (Right, "j"),
            // From both sides it begins at the chosen one.
            (Right, "o"),
            (Left, "n"),
            (Left, "j"),
            (Left, "g"),
            (NamedKey::Home, "f"),
            (NamedKey::End, "h"),
            (Down, "h"),
            // Nothing else is in the cell.
            (F2, "h"),
            (Enter, "h"),
            (Right, "j"),
            (Tab, "s"),
            (Tab, "j"),
        ],
    );
}

/// The buttons of a row are stops only while Tab goes to that row.
#[test]
fn a_row_with_buttons() {
    use NamedKey::{Down, Enter, Escape, F2, Right, Tab};
    let row = || {
        let row = group(1).p(PropId::Focusable, yes());
        row.with([stop(), stop()])
    };
    // c d e | f g h | i j k, and l after them
    let list = group(0).with([row(), row(), row()]);
    let mut stage = Stage::new(column().with([list, stop()]));
    assert_eq!(tabs(&mut stage, 5, false), "cdlcd");
    walk(
        &mut stage,
        &[
            (Right, "e"),
            (Escape, "c"),
            (Down, "f"),
            (Tab, "g"),
            (Tab, "l"),
            // It comes back to the row that it has left.
            (Tab, "f"),
            (F2, "g"),
            (F2, "h"),
            (F2, "g"),
            (Escape, "f"),
            (Escape, "f"),
            (Enter, "g"),
        ],
    );
    assert_eq!(tabs(&mut stage, 3, true), "flg");
}

/// One in each row, where the last one that was used counts, and not the first one that is on.
#[test]
fn a_switch_that_is_on_is_not_chosen() {
    let on = || stop().p(PropId::Checked, Value::Enum(Tristate::On as u8));
    for (role, first) in [
        (Role::Switch, "c"),
        (Role::Checkbox, "c"),
        (Role::Radio, "d"),
        (Role::MenuItem, "d"),
    ] {
        let with = |spec: Spec| spec.p(PropId::Role, Value::Enum(role as u8));
        let list = group(0).with([with(stop()), with(on()), with(stop())]);
        let mut stage = Stage::new(column().with([list, stop()]));
        assert_eq!(tabs(&mut stage, 2, false), format!("{first}f"), "{role:?}");
        let node = stage.node("e");
        stage.scene.focus(Some(node), false);
        let back = if first == "c" { "fe" } else { "fd" };
        assert_eq!(tabs(&mut stage, 2, false), back, "{role:?}");
    }
}

#[test]
fn a_text_field_in_a_group_keeps_its_own_keys() {
    let field = || view(NodeKind::TextInput).size(80.0, 30.0);
    let mut stage =
        Stage::new(group(2).with([field(), field().p(PropId::Multiline, yes()), stop()]));
    stage.click(5.0, 5.0);
    assert_eq!(stage.focused(), "b");
    for key in [
        NamedKey::Right,
        NamedKey::Left,
        NamedKey::Home,
        NamedKey::End,
    ] {
        stage.key(key);
        assert_eq!(stage.focused(), "b", "{key:?}");
    }
    stage.key(NamedKey::Down);
    assert_eq!(stage.focused(), "c");
    stage.key(NamedKey::Down);
    assert_eq!(stage.focused(), "c", "several lines");
}

#[test]
fn removing_what_has_the_focus() {
    let item = || row().with([stop(), stop()]);
    let mut stage = Stage::new(hears(column(), &FOCUS).with([item(), item(), item()]));
    let node = stage.node("f");
    stage.scene.focus(Some(node), false);
    stage.check();
    stage.log();
    stage.remove("e");
    stage.check();
    assert_eq!(stage.focused(), "");
    // The place is still in there.
    assert!(stage.log().is_empty());
    assert_eq!(stage.those(Interaction::Focused), "");
    // Tab goes on from where it was, in both directions.
    assert_eq!(tabs(&mut stage, 1, false), "i");
    stage.scene.focus(Some(node), false);
    let node = stage.node("i");
    stage.scene.focus(Some(node), false);
    stage.remove("h");
    // What came after it is gone too, before anyone looks.
    assert_eq!(tabs(&mut stage, 1, true), "d");
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "c", "around the end");
}

#[test]
fn disabling_what_has_the_focus() {
    let field = view(NodeKind::TextInput).slot(PropId::Disabled, 0);
    let mut stage = Stage::new(column().with([stop(), field.on(EventId::Blur), stop()]));
    let node = stage.node("c");
    stage.scene.focus(Some(node), false);
    stage.set(node, 0, yes());
    stage.check();
    assert_eq!(stage.focused(), "");
    assert_eq!(stage.log(), ["c blur"]);
    assert_eq!(tabs(&mut stage, 1, false), "d");
    stage.set(node, 0, Value::Bool(false));
    assert_eq!(tabs(&mut stage, 1, true), "c");
}

/// If the view with the focus goes away, those around it hear of it when the focus goes somewhere else.
#[test]
fn blur_after_the_view_with_the_focus_is_gone() {
    let list = |inside: [Spec; 2]| hears(row().size(50.0, 20.0), &FOCUS).with(inside);
    let inner = || hears(stop(), &FOCUS);
    let lists = [list([inner(), inner()]), list([inner(), stop()])];
    let mut stage = Stage::new(hears(column(), &FOCUS).with(lists));
    stage.key(NamedKey::Tab);
    assert_eq!(stage.log(), ["c focus", "b focus", "a focus"]);
    stage.remove("c");
    stage.check();
    assert_eq!(stage.focused(), "");
    assert!(stage.log().is_empty());
    // Nothing had the focus, so this takes it from nobody.
    stage.scene.focus(None, false);
    stage.check();
    assert!(stage.log().is_empty());
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "d");
    assert_eq!(stage.log(), ["d focus"]);
    stage.remove("d");
    stage.check();
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "f");
    assert_eq!(stage.log(), ["b blur", "f focus", "e focus"]);
    let node = stage.node("f");
    stage.scene.focus(None, false);
    stage.check();
    assert_eq!(stage.log(), ["f blur", "e blur", "a blur"]);
    stage.scene.focus(Some(node), false);
    stage.check();
    assert_eq!(stage.log(), ["f focus", "e focus", "a focus"]);
}

/// `focus_back` goes to what had the focus before it came into a view.
#[test]
fn going_back() {
    let inner = column().with([stop(), stop()]);
    let mut stage = Stage::new(column().with([stop(), stop(), inner, stop()]));
    let [b, c, d, e] = ["b", "c", "d", "e"].map(|name| stage.node(name));
    for node in [b, c, e] {
        stage.scene.focus(Some(node), false);
    }
    // It is outside of this one.
    stage.scene.focus_back(Some(b));
    assert_eq!(stage.focused(), "e");
    stage.key(NamedKey::Tab);
    assert_eq!(stage.focused(), "f");
    stage.scene.focus_back(Some(d));
    assert_eq!(stage.focused(), "c");
    stage.scene.focus(Some(e), false);
    stage.remove("c");
    stage.scene.focus_back(Some(d));
    assert_eq!(
        stage.focused(),
        "b",
        "what had it before the one that is gone"
    );
    stage.scene.focus(Some(e), false);
    stage.remove("d");
    stage.scene.focus_back(Some(d));
    assert_eq!(stage.focused(), "b");
}

/// Tab goes on from the last place, however the focus was lost there.
#[test]
fn tab_goes_on_where_the_focus_was() {
    let mut stage = Stage::new(column().with([stop(), stop(), stop(), stop()]));
    let [b, c, d] = ["b", "c", "d"].map(|name| stage.node(name));
    let clear = |stage: &mut Stage, node| {
        stage.scene.focus(Some(node), false);
        stage.scene.focus(None, false);
    };
    clear(&mut stage, c);
    assert_eq!(tabs(&mut stage, 1, false), "d");
    // What had it is still there, so this leads back to it.
    clear(&mut stage, c);
    assert_eq!(tabs(&mut stage, 1, true), "c");
    // `focus_back` to nothing goes back to that place, too.
    clear(&mut stage, b);
    stage.scene.focus(Some(d), false);
    stage.scene.focus_back(Some(d));
    assert_eq!(stage.focused(), "");
    assert_eq!(tabs(&mut stage, 1, false), "c");
}

/// Whoever goes back to an earlier state goes the same way again.
#[test]
fn tab_goes_the_same_way_again() {
    let items = || group(0).with([stop(), stop()]);
    let mut stage = Stage::new(column().with([stop(), items(), stop()]));
    let [b, e] = ["b", "e"].map(|name| stage.node(name));
    let before = stage.scene.focus_past();
    stage.scene.focus(Some(e), false);
    stage.scene.focus(Some(b), false);
    stage.scene.focus(None, false);
    stage.scene.set_focus_past(before);
    assert_eq!(tabs(&mut stage, 3, false), "bdf");
}

/// A menu or a dialog can delete what it was opened from.
#[test]
fn tab_goes_on_where_a_layer_was_opened() {
    let item = || row().size(100.0, 20.0).with([stop()]);
    let layer = |modal: bool| {
        let layer = view(NodeKind::Layer).on(EventId::Dismiss);
        let first = stop().p(PropId::Autofocus, yes());
        let modal = Value::Bool(modal);
        layer.p(PropId::Modal, modal).with([first])
    };
    for back in [false, true] {
        let mut stage = Stage::new(column().with([item(), item(), item(), item()]));
        let from = stage.node("e");
        stage.scene.focus(Some(from), false);
        let layer = stage.put(layer(true));
        stage.check();
        assert_eq!(stage.focused(), "k");
        stage.remove("d");
        stage.scene.remove(layer);
        stage.check();
        assert_eq!(stage.focused(), "");
        let to = if back { "c" } else { "g" };
        assert_eq!(tabs(&mut stage, 1, back), to);
    }
    // Where nothing had the focus, it was the place of a press.
    let mut stage = Stage::new(column().with([item(), item(), item(), item()]));
    stage.click(60.0, 50.0);
    let menu = stage.put(layer(false));
    stage.check();
    assert_eq!(stage.focused(), "k");
    stage.scene.remove(menu);
    stage.check();
    assert_eq!(tabs(&mut stage, 1, false), "g");
    // A press beside the layer comes later.
    let from = stage.node("c");
    stage.scene.focus(Some(from), false);
    let menu = stage.put(layer(false));
    stage.check();
    stage.click(60.0, 50.0);
    assert_eq!(stage.focused(), "");
    stage.remove("b");
    stage.scene.remove(menu);
    stage.check();
    assert_eq!(tabs(&mut stage, 1, false), "g");
}

/// A view that is moved in the tree keeps the focus. Only those hear of it that are around it no longer, or now.
#[test]
fn moving_what_has_the_focus() {
    let list = |inside: Option<Spec>| hears(row().size(50.0, 20.0), &FOCUS).with(inside);
    let inner = hears(stop(), &FOCUS);
    let mut stage = Stage::new(hears(column(), &FOCUS).with([list(Some(inner)), list(None)]));
    stage.key(NamedKey::Tab);
    assert_eq!(stage.log(), ["c focus", "b focus", "a focus"]);
    let (inner, other) = (stage.node("c"), stage.node("d"));
    stage.scene.insert(other, inner, None);
    stage.check();
    assert_eq!(stage.focused(), "c");
    assert_eq!(stage.log(), ["b blur", "d focus"]);
    assert_eq!(stage.those(Interaction::Focused), "acd");
    assert_eq!(stage.those(Interaction::FocusVisible), "c");
}

#[test]
fn autofocus() {
    let wants = || {
        stop()
            .slot(PropId::Autofocus, 0)
            .p(PropId::Autofocus, yes())
    };
    let mut stage = Stage::new(column().with([stop(), wants(), wants()]));
    assert_eq!(stage.focused(), "c", "the first of two");
    // It counts only when a view is made.
    let node = stage.node("b");
    stage.scene.focus(Some(node), false);
    let (list, wanted) = (stage.node("a"), stage.node("d"));
    stage.scene.insert(list, wanted, Some(node));
    stage.check();
    assert_eq!(stage.focused(), "b");
    let late = stage.put_in("a", stop().slot(PropId::Autofocus, 0));
    stage.check();
    stage.set(late, 0, yes());
    stage.check();
    assert_eq!(stage.focused(), "b");
    // A call in the same turn counts more, whatever comes first.
    let other = stage.node("c");
    stage.put_in("a", wants());
    stage.scene.focus(Some(other), false);
    stage.check();
    assert_eq!(stage.focused(), "c");
    stage.put_in("a", wants().p(PropId::Disabled, yes()));
    stage.check();
    assert_eq!(stage.focused(), "c");
    stage.put_in("a", row().with([block(1.0, 1.0, RED), wants()]));
    stage.check();
    assert_ne!(stage.focused(), "c");
}

/// A window that begins with a focused view shows its ring, as in browsers, until something is pressed.
#[test]
fn the_ring_at_the_start() {
    let wants = stop()
        .slot(PropId::Autofocus, 0)
        .p(PropId::Autofocus, yes());
    let mut stage = Stage::new(column().with([wants, stop()]));
    let [first, second] = ["b", "c"].map(|n| stage.node(n));
    assert_eq!(stage.focused(), "b");
    assert_eq!(stage.those(Interaction::FocusVisible), "b");
    stage.click(10.0, 10.0);
    stage.scene.focus(Some(second), false);
    assert_eq!(stage.those(Interaction::FocusVisible), "");
    stage.key(NamedKey::Escape);
    stage.scene.focus(Some(first), false);
    assert_eq!(stage.those(Interaction::FocusVisible), "b");
}

/// All keys of a word can come before the next frame, in a terminal for example.
#[test]
fn no_key_is_lost_after_autofocus() {
    let wants = || {
        view(NodeKind::TextInput)
            .size(80.0, 20.0)
            .p(PropId::Autofocus, yes())
            .slot(PropId::Value, 0)
            .on(EventId::Change)
    };
    let mut stage = Stage::new(column().on(EventId::Key).with([stop()]));
    let root = stage.node("a");
    let typed = Rc::new(RefCell::new(String::new()));
    let hears = typed.clone();
    stage.on_event(move |scene, node, event, data| {
        if let EventData::Text(text) = data {
            *hears.borrow_mut() = text.to_string();
            scene.set(node, 0, 0, Value::Str(text.clone()));
        } else if node == root && event == EventId::Key && scene.focused().is_none() {
            let field = wants().build(scene);
            scene.insert(root, field, None);
        }
    });
    stage.key(NamedKey::F1);
    assert_eq!(stage.log(), ["a key"]);
    stage.input(Input::Text("c".into()));
    let field = stage.scene.focused().expect("the field");
    assert_eq!(stage.scene.kind(field), Some(NodeKind::TextInput));
    // Without a frame in between.
    stage.input(Input::Text("a".into()));
    assert_eq!(*typed.borrow(), "ca");
}

/// A dialog that has just opened gets the key that comes next, and what was behind it the one after it has gone.
#[test]
fn keys_right_after_a_layer_came_or_went() {
    let listens = || hears(stop(), &FOCUS).on(EventId::Key);
    let mut stage = Stage::new(column().with([listens(), stop()]));
    let first = stage.node("b");
    stage.scene.focus(Some(first), false);
    stage.check();
    stage.log();
    let dialog = view(NodeKind::Layer)
        .p(PropId::Modal, yes())
        .with([listens()]);
    let layer = stage.put(dialog);
    stage.key(NamedKey::Enter);
    assert_eq!(stage.focused(), "e");
    assert_eq!(stage.log(), ["b blur", "e focus", "e key"]);
    stage.scene.remove(layer);
    stage.key(NamedKey::Enter);
    assert_eq!(stage.focused(), "b");
    assert_eq!(stage.log(), ["b focus", "b key"]);
}

/// Nothing is laid out for a key that can't be for anything new.
#[test]
fn other_keys_wait_for_the_frame() {
    let mut stage = Stage::new(column().with([stop().on(EventId::Key)]));
    let node = stage.node("b");
    stage.scene.focus(Some(node), false);
    stage.check();
    let late = stage.put(stop());
    stage.key(NamedKey::Enter);
    assert_eq!(stage.scene.rect(late).map_or(0.0, |r| r.1.width), 0.0);
    stage.check();
    assert_eq!(stage.at(late)[2], 20.0);
}

#[test]
fn autofocus_of_a_view_that_has_the_control_inside() {
    let wants = |inside| {
        column()
            .slot(PropId::Autofocus, 0)
            .p(PropId::Autofocus, yes())
            .with(inside)
    };
    let stage = Stage::new(column().with([
        stop(),
        wants(vec![block(1.0, 1.0, RED), row().with([stop()])]),
    ]));
    assert_eq!(stage.focused(), "f");
    let nothing = Stage::new(column().with([wants(vec![block(1.0, 1.0, RED)])]));
    assert_eq!(nothing.focused(), "");
}

/// What stays at the top of a scroll covers what is scrolled behind it.
#[test]
fn the_focus_goes_below_a_head_that_stays() {
    let head = || block(100.0, 30.0, RED).p(PropId::Sticky, Value::Enum(Sticky::Top as u8));
    let stops = [
        stop(),
        stop(),
        stop(),
        stop(),
        stop(),
        stop(),
        stop(),
        stop(),
    ];
    // The second head only covers what comes after it.
    let rest = [head(), block(100.0, 300.0, RED)];
    let list = column().with([head()].into_iter().chain(stops).chain(rest));
    let mut stage = Stage::new(view(NodeKind::Scroll).size(100.0, 100.0).with([list]));
    stage.scene.set_reduced_motion(true);
    let mut at = Vec::new();
    for _ in 0..8 {
        stage.key(NamedKey::Tab);
    }
    stage.check();
    for _ in 0..8 {
        let node = stage.node(stage.focused());
        at.push((stage.at(node)[1], stage.offset("a").y));
        stage.shift(NamedKey::Tab);
        stage.check();
    }
    let expected = [
        (80.0, 90.0),
        (60.0, 90.0),
        (40.0, 90.0),
        (30.0, 80.0),
        (30.0, 60.0),
        (30.0, 40.0),
        (30.0, 20.0),
        (30.0, 0.0),
    ];
    assert_eq!(at, expected);
}

#[test]
fn what_gets_the_focus_is_scrolled_into_view() {
    let inner = || {
        let list = column().with([block(100.0, 200.0, RED), stop(), block(100.0, 200.0, RED)]);
        view(NodeKind::Scroll).size(100.0, 100.0).with([list])
    };
    let list = column().with([stop(), block(100.0, 300.0, RED), inner(), stop()]);
    let mut stage = Stage::new(view(NodeKind::Scroll).size(200.0, 150.0).with([list]));
    stage.scene.set_reduced_motion(true);
    stage.key(NamedKey::Tab);
    stage.key(NamedKey::Tab);
    stage.check();
    let node = stage.node("h");
    assert_eq!(stage.focused(), "h");
    assert_eq!(stage.offset("e").y, 120.0);
    assert_eq!(stage.offset("a").y, 270.0);
    assert_eq!(stage.at(node)[1], 130.0);
    stage.key(NamedKey::Tab);
    stage.check();
    assert_eq!(stage.offset("a").y, 290.0);
    // A press doesn't scroll.
    let first = stage.node("a");
    stage.scene.scroll_to(first, Point::new(0.0, 280.0));
    stage.check();
    stage.click(5.0, 145.0);
    stage.check();
    assert_eq!(stage.focused(), "j");
    assert_eq!(stage.offset("a").y, 280.0);
    stage.key(NamedKey::Tab);
    stage.check();
    assert_eq!((stage.focused(), stage.offset("a").y), ("c", 0.0));
}

/// The window can lose the keyboard. What has the focus keeps it.
#[test]
fn the_window_goes_away() {
    let field = hears(view(NodeKind::TextInput), &FOCUS);
    let mut stage = Stage::new(column().with([field]));
    stage.key(NamedKey::Tab);
    stage.log();
    stage.input(crate::Input::WindowFocus(false));
    stage.check();
    assert!(stage.log().is_empty());
    assert_eq!(stage.those(Interaction::Focused), "ab");
}

/// What is pressed that can't have the focus is a place in the tree too.
#[test]
fn tab_goes_on_from_what_was_pressed() {
    let part = || row().size(100.0, 40.0).with([stop()]);
    let mut stage = Stage::new(column().with([part(), part(), part()]));
    stage.click(60.0, 60.0);
    assert_eq!(tabs(&mut stage, 1, false), "e");
    stage.click(60.0, 60.0);
    assert_eq!(tabs(&mut stage, 1, true), "c");
}

#[test]
fn the_stops_are_where_tab_goes() {
    let mut stage = Stage::new(column().with([stop(), group(0).with([stop(), stop()]), index(2)]));
    stage.key(NamedKey::Tab);
    let stops = stage.scene.tab_stops();
    let names: String = stops.iter().map(|node| stage.name(*node)).collect();
    assert_eq!(names, "fbd");
    assert_eq!(tabs(&mut stage, 3, false), "bdf");
}
