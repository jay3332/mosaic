//! Input methods.

use super::*;

#[test]
fn composing_and_being_done() {
    let mut desk = Desk::new("a|b", field());
    desk.compose("n", None);
    assert_eq!(desk.state(), "an|b");
    desk.compose("に", Some((1, 1)));
    desk.compose("日本", Some((0, 2)));
    assert_eq!(desk.state(), "a^日本|b");
    desk.world.check();
    desk.insert("日本");
    assert_eq!(desk.state(), "a日本|b");
    assert_eq!(desk.value(), "a日本b");
    // Every step is a change, but not the end, which is no news.
    assert_eq!(*desk.changes.borrow(), ["anb", "aにb", "a日本b"]);
    desk.world.check();
    // All of it is one step.
    desk.key("Control-z");
    assert_eq!(desk.state(), "a|b");
    desk.key("Control-y");
    assert_eq!(desk.state(), "a日本|b");
}

#[test]
fn composing_takes_the_place_of_what_is_selected() {
    let mut desk = Desk::new("a^bc|d", field());
    desk.compose("x", None);
    assert_eq!(desk.state(), "ax|d");
    // It was only tried.
    desk.compose("", None);
    assert_eq!((desk.state().as_str(), &*desk.value()), ("a^bc|d", "abcd"));
    desk.compose("x", None);
    desk.compose("xy", None);
    desk.insert("xyz");
    assert_eq!(desk.state(), "axyz|d");
    desk.key("Control-z");
    assert_eq!(desk.state(), "a^bc|d");
    // An end without a beginning.
    desk.compose("", None);
    assert_eq!(desk.state(), "a^bc|d");
}

/// What is on the screen stays, whatever the program makes of it, and its text counts in the end.
#[test]
fn the_program_waits_until_it_is_done() {
    let mut desk = Desk::with("|", field(), |text| Some(text.to_uppercase()));
    desk.compose("ab", None);
    desk.world.check();
    assert_eq!((desk.state().as_str(), &*desk.value()), ("ab|", "AB"));
    desk.compose("abc", Some((1, 1)));
    assert_eq!((desk.state().as_str(), &*desk.value()), ("a|bc", "ABC"));
    desk.insert("abc");
    assert_eq!((desk.state().as_str(), &*desk.value()), ("ABC|", "ABC"));

    let mut desk = Desk::with("a|b", field(), |_| None);
    desk.compose("x", None);
    desk.world.check();
    assert_eq!((desk.state().as_str(), &*desk.value()), ("ax|b", "ab"));
    desk.insert("x");
    assert_eq!((desk.state().as_str(), &*desk.value()), ("a|b", "ab"));
    // The program changes the text in between.
    desk.compose("x", None);
    desk.world.set(desk.field, 0, string("123"));
    desk.world.check();
    assert_eq!(desk.state(), "ax|b");
    desk.compose("", None);
    desk.world.check();
    assert_eq!(desk.value(), "123");
    assert_eq!(desk.state().replace('|', ""), "123");
}

#[test]
fn how_long_it_may_be_counts_in_the_end() {
    let spec = field().p(PropId::MaxLength, Value::I32(4));
    let mut desk = Desk::new("ab|", spec);
    desk.compose("nihongo", None);
    assert_eq!(desk.state(), "abnihongo|");
    desk.insert("日本語");
    assert_eq!(
        (desk.state().as_str(), &*desk.value()),
        ("ab日本|", "ab日本")
    );
    let spec = field().p(PropId::MaxLength, Value::I32(4));
    let mut desk = Desk::new("ab|", spec);
    desk.compose("nihongo", None);
    desk.focus(false);
    assert_eq!(desk.value(), "abni");
    desk.world.check();
    assert_eq!(desk.state(), "abni|");
}

/// Doing something else ends composing with what is there.
#[test]
fn other_things_end_composing() {
    let mut desk = Desk::new("ab|", field());
    desk.compose("xy", None);
    desk.key("Left");
    assert_eq!(desk.state(), "abx|y");
    assert_eq!(desk.value(), "abxy");
    desk.compose("12", None);
    desk.press(0.0, 5.0, 1);
    assert_eq!(desk.state(), "|abx12y");
    desk.compose("12", None);
    desk.focus(false);
    assert_eq!(desk.state(), "12|abx12y");
    desk.world.check();
    // It has the focus no longer, but nothing breaks.
    desk.compose("12", None);
    desk.world.check();

    // With another program it hears of the end, if it has another text by then.
    let mut desk = Desk::with("ab|", field(), |text| {
        (!text.contains('y')).then(|| text.to_string())
    });
    desk.compose("x", None);
    desk.compose("xy", None);
    desk.focus(false);
    assert_eq!(*desk.changes.borrow(), ["abx", "abxy", "abxy"]);
    assert_eq!(desk.state(), "abx|");
}

/// A phone selects a word to replace it.
#[test]
fn an_input_method_corrects_a_word() {
    let mut desk = Desk::new("teh cat|", field());
    let ix = desk.ix();
    crate::edit::select(&mut desk.world.scene, ix, 0, 3);
    assert_eq!(desk.state(), "^teh| cat");
    desk.insert("the");
    assert_eq!(desk.state(), "the| cat");
    crate::edit::select(&mut desk.world.scene, ix, 100, 2);
    assert_eq!(desk.state(), "th|e cat^");
}

/// It is one change, and one step to undo. The program never has the text without the word.
#[test]
fn a_correction_is_one_change() {
    let mut desk = Desk::new("teh cat|", field());
    desk.replace((0, 3), "the");
    assert_eq!(desk.state(), "the| cat");
    assert_eq!(*desk.changes.borrow(), ["the cat"]);
    desk.key("Control-z");
    assert_eq!(desk.state(), "teh cat|");
    // Out of the text, and the wrong way around.
    desk.replace((100, 4), "dog");
    assert_eq!(desk.state(), "teh dog|");
    // What was being composed counts no longer.
    desk.compose("xy", None);
    desk.replace((0, 3), "the");
    assert_eq!(desk.state(), "the| dog");
}

/// A keyboard on a phone takes in the word that the caret touches.
#[test]
fn a_word_is_composed_again() {
    let mut desk = Desk::new("say hel|o now", field());
    let word = Some((4, 8));
    desk.compose_for("helo", word, Some((3, 3)));
    assert_eq!(desk.state(), "say hel|o now");
    // Nothing has changed, so the program hears nothing.
    assert!(desk.changes.borrow().is_empty());
    desk.compose_for("hello", word, None);
    assert_eq!(desk.state(), "say hello| now");
    assert_eq!(desk.value(), "say hello now");
    desk.world.check();
    // It was only tried, and the word is there again.
    desk.compose("", None);
    assert_eq!(desk.state(), "say hel|o now");
    assert_eq!(desk.value(), "say helo now");
    desk.compose_for("hello", word, None);
    desk.insert("hello");
    assert_eq!(desk.state(), "say hello| now");
    // One step, and what was selected is selected again.
    desk.key("Control-z");
    assert_eq!(desk.state(), "say hel|o now");
    desk.key("Control-y");
    assert_eq!(desk.state(), "say hello| now");
    // All of it is deleted.
    desk.compose_for("hello", Some((4, 9)), None);
    desk.insert("");
    assert_eq!(desk.state(), "say | now");
    desk.key("Control-z");
    assert_eq!(desk.state(), "say hello| now");
}

/// Looking at a word is no step.
#[test]
fn a_word_that_was_only_touched() {
    let mut desk = Desk::new("a |", field());
    desk.run("'b'");
    desk.compose_for("b", Some((2, 3)), None);
    desk.insert("b");
    assert_eq!(desk.state(), "a b|");
    desk.key("Control-z");
    assert_eq!(desk.state(), "a |");
}

#[test]
fn composed_text_is_underlined() {
    let spec = field().size(100.0, 30.0);
    let mut desk = Desk::new("abc|", spec.clone());
    desk.world.scene.set_reduced_motion(true);
    desk.compose("mno", None);
    desk.world.check();
    let composing = desk.world.whole();
    desk.insert("mno");
    desk.world.check();
    let done = desk.world.whole();
    assert!(crate::tests::difference(&composing, &done).is_some());
    let mut other = Desk::new("abcmno|", spec);
    other.world.scene.set_reduced_motion(true);
    other.world.check();
    assert_eq!(crate::tests::difference(&other.world.whole(), &done), None);
    // A part that is being chosen looks different again.
    desk.run("Control-z");
    desk.compose("mno", Some((0, 2)));
    desk.world.check();
    assert!(crate::tests::difference(&composing, &desk.world.whole()).is_some());
}

/// Dots, but still composing. Some systems do that for passwords.
#[test]
fn composing_a_secret() {
    let mut desk = Desk::new("a👍🏽|b", field().p(PropId::Secure, Value::Bool(true)));
    desk.compose("한글", Some((1, 2)));
    desk.world.check();
    assert_eq!(desk.state(), "a👍🏽한^글|b");
    desk.insert("한글");
    assert_eq!(desk.value(), "a👍🏽한글b");
}
