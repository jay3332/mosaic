//! Tests of the answers.

use mosaic_scene::{NodeId, Value};

use super::chain::Looker;
use super::{Now, Origin, Question, Updates, Why, sizes, value};
use crate::Answer;
use crate::stage::{Extent, Refusal, Stage, Steps, Subject, Surroundings};
use crate::workspace::Workspace;

const CARDS: &str = "\
theme Look: Base {
  use Calm for Card
}
template Calm for Card { set background = color.surface_raised }
template Danger(tint: Color) for Card {
  set background = tint
  when hovered { set background = color.accent }
}
component Card {
  property name: string
  property wide: bool = false
  Box(background: color.surface, pad: space.sm, pad_x: if wide { space.xl } else { space.md }) { Text(name) }
}
template Loud for Card {
  set wide = true
  when dark { set wide = false }
}
component App {
  state count = 1
  Column(color: color.danger, pad: 10px, pad_top: 3px) {
    Card(name: \"One\", id: \"one\", use Danger(color.danger), background: raw #1f6feb, when hovered {
      set background = color.surface
    })
    Card(name: \"Two\", id: \"two\")
    Card(name: \"Three\", id: \"three\", use Loud)
    Text(\"$count things\", id: \"count\")
    for i in 0..<count { Text(\"Row $i\", id: \"row$i\", color: if i == 0 { color.text } else { color.danger }) }
    Row(gap: 8px, width: .fill, id: \"row\") {
      Box(width: 2fr, height: 10px, id: \"rest\")
      Box(width: 1fr, height: 10px, max_width: 50px, id: \"small\")
      Box(width: 40px, height: 10px, id: \"fixed\")
    }
    Button(\"More\", id: \"more\", on click => count += 1)
  }
}
import std.ui.{Base, Button}
";

fn cards() -> Workspace {
    let mut workspace = Workspace::in_memory("cards");
    workspace.set_modules(&[("cards.mos", CARDS)]);
    workspace
}

/// Where something is written in the program: `cards.mos:4:40`.
fn place(text: &str) -> String {
    let at = CARDS.find(text).expect("it is in the program");
    let line = CARDS[..at].matches('\n').count() + 1;
    let column = at - CARDS[..at].rfind('\n').map_or(0, |at| at + 1) + 1;
    format!("cards.mos:{line}:{column}")
}

fn said(refusal: Refusal) -> String {
    match refusal {
        Refusal::Failure(failure) => {
            format!("{}\n{}", failure.message, failure.hints.join("\n"))
        }
        Refusal::Errors(view) => panic!("the program has errors: {view:?}"),
    }
}

fn asked(view: &str, property: &str, around: &Surroundings) -> Result<Why, String> {
    let workspace = cards();
    let some = |word| Some(word).filter(|word: &&str| !word.is_empty());
    let question = Question::find(&workspace, "App", some(view), some(property));
    let question = question.map_err(|failure| said(failure.into()))?;
    Why::of(&workspace, &question, around).map_err(said)
}

fn why(view: &str, property: &str) -> Why {
    asked(view, property, &after("")).expect("an answer")
}

fn after(actions: &str) -> Surroundings {
    Surroundings {
        after: actions.to_owned(),
        theme: Some("Look".to_owned()),
        ..Surroundings::default()
    }
}

/// A chain in short: whether each counts, how it is written, and who says it.
fn chain(why: &Why, at: usize) -> Vec<(Now, String, String)> {
    let chain = why.reasons[at].chain.iter();
    chain
        .map(|said| (said.now, said.text.clone(), said.origin.to_string()))
        .collect()
}

fn line(now: Now, text: &str, origin: &str) -> (Now, String, String) {
    (now, text.to_owned(), origin.to_owned())
}

/// Every view on a stage.
fn all_nodes(stage: &mut Stage) -> Vec<NodeId> {
    let mut nodes = vec![stage.session().scene().root()];
    let mut at = 0;
    while at < nodes.len() {
        nodes.extend(stage.session().scene().children(nodes[at]));
        at += 1;
    }
    nodes.split_off(1)
}

/// Looks at everything that is said about every view of a program, and gives what doesn't fit to what the scene has.
fn wrong_answers(workspace: &Workspace, subject: &Subject, around: &Surroundings) -> Vec<String> {
    let Ok(mut stage) = Stage::open(workspace, subject, around) else {
        return Vec::new();
    };
    let mut wrong = Vec::new();
    let nodes = all_nodes(&mut stage);
    let mut looker = Looker::new(workspace, &mut stage);
    for node in nodes {
        let layers = looker.layers(node);
        let mut props: Vec<_> = layers.iter().flat_map(|layer| layer.props()).collect();
        props.sort();
        props.dedup();
        let place = layers
            .first()
            .map(|layer| workspace.sources().locate(layer.span));
        let place = place.unwrap_or_default();
        for prop in props {
            let reason = looker.reason(node, &layers, prop);
            let said = looker.stage.session().scene().said(node, prop);
            let counts = said
                .iter()
                .find(|(now, value)| *now && *value != Value::Unset);
            let decides = reason.chain.iter().find(|said| said.now == Now::Decides);
            let name = prop.name();
            match (counts, decides) {
                (None, None) => {}
                (Some((_, counts)), Some(decides)) => {
                    let counts = value::written(prop, counts);
                    if decides.value.as_ref() != Some(&counts) {
                        wrong.push(format!("{place} {name}: {counts} counts, not {decides:?}"));
                    }
                }
                _ if reason.around.is_some() => {}
                (counts, decides) => wrong.push(format!(
                    "{place} {name}: {counts:?} counts, not {decides:?}"
                )),
            }
            let texts = reason.chain.iter().filter(|said| said.text.is_empty());
            wrong.extend(texts.map(|said| format!("{place} {name}: {said:?} says nothing")));
        }
        for is_width in [true, false] {
            let scene = looker.stage.session().scene();
            let Some((_, size)) = scene.rect(node) else {
                continue;
            };
            let size = if is_width { size.width } else { size.height };
            let steps = sizes::steps(scene, node, is_width, "it");
            // What comes before the result, or a limit that counts.
            let before = steps.iter().rev().find(|step| match step.name {
                "result" => false,
                "limit" => !step.text.ends_with("changes nothing"),
                _ => true,
            });
            let before = before.and_then(|step| step.size);
            if before.is_none_or(|before| (before - size).abs() > 1.0) {
                let steps: Vec<_> = steps
                    .iter()
                    .map(|step| format!("{} {:?} {}", step.name, step.size, step.text))
                    .collect();
                wrong.push(format!(
                    "{place} {}: {}",
                    if is_width { "width" } else { "height" },
                    steps.join(" / ")
                ));
            }
        }
    }
    wrong
}

#[test]
fn says_who_decides() {
    let answer = why("#one", "background");
    let calm = "template Calm, which the theme Look uses for Card";
    // From the strongest to the weakest. What has a condition is stronger than what stands beside it without one.
    let mut expected = [
        line(Now::No, "color.surface", "argument of Card"),
        line(Now::Decides, "raw #1f6feb", "argument of Card"),
        line(Now::Weaker, "color.accent", "template Danger"),
        line(Now::Weaker, "tint", "template Danger"),
        line(Now::Weaker, "color.surface_raised", calm),
        line(Now::Weaker, "color.surface", "root of Card"),
    ];
    assert_eq!(chain(&answer, 0), expected);
    let reason = &answer.reasons[0];
    assert_eq!((&*reason.value, &reason.component), ("#1f6feb", &None));
    assert_eq!(reason.chain[0].when.as_deref(), Some("hovered"));
    let text = answer.text(Default::default());
    let at = place("#1f6feb");
    assert!(
        text.contains(&format!(" argument of Card, {at}\n")),
        "{text}"
    );

    // The mouse is over it.
    let around = after("hover #one");
    let answer = asked("#one", "background", &around).expect("an answer");
    expected[0].0 = Now::Decides;
    expected[1].0 = Now::Weaker;
    assert_eq!(chain(&answer, 0), expected);

    // Without an argument, the template of the theme.
    let answer = why("#two", "background");
    assert_eq!(
        chain(&answer, 0),
        [
            line(Now::Decides, "color.surface_raised", calm),
            line(Now::Weaker, "color.surface", "root of Card"),
        ]
    );
    let used = &answer.reasons[0].uses[0];
    assert_eq!((used.kind, &*used.name), ("token", "color.surface_raised"));
    assert_eq!(used.value.as_ref(), Some(&answer.reasons[0].value));
    // Another theme doesn't use it.
    let answer = asked("#two", "background", &Surroundings::default()).expect("an answer");
    assert_eq!(
        chain(&answer, 0),
        [line(Now::Decides, "color.surface", "root of Card")]
    );
}

#[test]
fn says_what_comes_from_around() {
    let answer = why("#count", "color");
    let reason = &answer.reasons[0];
    assert_eq!(reason.around.as_deref(), Some("Column"));
    assert_eq!(
        chain(&answer, 0),
        [line(Now::Decides, "color.danger", "root of App")]
    );
    // What isn't said anywhere.
    let answer = why("#count", "background");
    assert_eq!(answer.reasons[0].chain, []);
    let text = answer.text(Default::default());
    assert!(text.contains("nothing says anything about it"), "{text}");
}

#[test]
fn says_what_a_short_form_means() {
    // `pad_x` and `pad_y` come from different places.
    let answer = why("#two", "pad");
    let names: Vec<_> = answer.reasons.iter().map(|r| &*r.property).collect();
    assert_eq!(names, ["pad_y", "pad_x"]);
    assert_eq!(
        chain(&answer, 1),
        [
            line(
                Now::Decides,
                "if wide { space.xl } else { space.md }",
                "root of Card"
            ),
            line(Now::Weaker, "space.sm", "root of Card"),
        ]
    );
    let wide = &answer.reasons[1].uses[0];
    assert_eq!((wide.kind, &*wide.name), ("property", "wide"));
    assert_eq!(wide.value.as_deref(), Some("false"));
}

#[test]
fn says_where_a_property_of_a_component_is_from() {
    let answer = why("#two", "name");
    assert_eq!(answer.reasons[0].component.as_deref(), Some("Card"));
    assert_eq!(answer.reasons[0].value, "\"Two\"");
    assert_eq!(
        answer.reasons[0].chain[0].origin,
        Origin::Argument("Card".into())
    );
    let answer = why("#two", "wide");
    assert_eq!(
        chain(&answer, 0),
        [line(Now::Decides, "false", "default of Card")]
    );
    // Which condition holds can't be seen from outside, so nobody claims to know.
    let answer = why("#three", "wide");
    assert_eq!(answer.reasons[0].value, "true");
    assert_eq!(
        chain(&answer, 0),
        [
            line(Now::Perhaps, "false", "template Loud"),
            line(Now::Perhaps, "true", "template Loud"),
            line(Now::Weaker, "false", "default of Card"),
        ]
    );
}

#[test]
fn says_how_the_layout_comes_to_a_size() {
    let steps = |view: &str, property: &str| {
        let answer = why(view, property);
        let steps = answer.reasons[0].steps.iter();
        steps.map(|step| (step.name, step.size)).collect::<Vec<_>>()
    };
    // 390 without the padding of the column, 40 of the last box and two gaps are 314. The second box asks for a third of it and
    // may only have 50, so the first one has all of the rest.
    assert_eq!(
        steps("#small", "width"),
        [
            ("natural", Some(0.0)),
            ("free", Some(314.0)),
            ("share", Some(314.0 / 3.0)),
            ("limit", Some(50.0)),
            ("result", Some(50.0))
        ]
    );
    assert_eq!(
        steps("#rest", "width"),
        [
            ("natural", Some(0.0)),
            ("free", Some(264.0)),
            ("share", Some(264.0)),
            ("result", Some(264.0))
        ]
    );
    assert_eq!(
        steps("#fixed", "width"),
        [
            ("natural", Some(0.0)),
            ("asked", Some(40.0)),
            ("result", Some(40.0))
        ]
    );
    let two = steps("#two", "width");
    assert_eq!(
        two[1..],
        [("stretched", Some(370.0)), ("result", Some(370.0))]
    );
    // Both at once.
    assert_eq!(why("#two", "size").reasons.len(), 2);
}

/// A part of a column that is as wide as its text is always too little for that text.
#[test]
fn says_what_a_part_is_a_part_of() {
    let source = "\
component App {
  Column {
    Row {
      Column(id: \"around\") { Text(\"Hello there\", max_width: 80%, id: \"hugged\") }
    }
    Column(width: 50px) { Text(\"Hello there\", max_width: 80%, id: \"given\") }
    Column { Text(\"Hello there\", max_width: 80%, id: \"wide\") }
    Text(\"Hello there\", max_width: 80px, id: \"length\")
  }
}
";
    let mut workspace = Workspace::in_memory("parts");
    workspace.set_modules(&[("parts.mos", source)]);
    let why = |view: &str, property: &str| {
        let question = Question::find(&workspace, "App", Some(view), Some(property));
        let question = question.expect("a question");
        Why::of(&workspace, &question, &Surroundings::default()).expect("an answer")
    };
    let limit = |view: &str| {
        let answer = why(view, "width");
        let mut steps = answer.reasons[0].steps.iter();
        steps
            .find(|step| step.name == "limit")
            .unwrap()
            .text
            .clone()
    };
    let text = limit("#hugged");
    assert!(
        text.starts_with("`max_width` says at most this, 80% of the "),
        "{text}"
    );
    assert!(
        text.contains("is only as wide as this view needs"),
        "{text}"
    );
    assert_eq!(
        limit("#given"),
        "`max_width` says at most this, 80% of the 50px inside Column"
    );
    assert_eq!(
        limit("#wide"),
        "`max_width` says at most this, 80% of the 390px inside Column"
    );
    assert!(!limit("#length").contains('%'));
    // Both forms have one name, and only the one that is written is told.
    for (view, value) in [("#given", "80%"), ("#length", "80px")] {
        let answer = why(view, "max_width");
        let told: Vec<_> = answer
            .reasons
            .iter()
            .map(|r| (&*r.property, &*r.value))
            .collect();
        assert_eq!(told, [("max_width", value)]);
    }
}

#[test]
fn shows_all_in_short() {
    let answer = why("#one", "");
    assert!(answer.is_overview);
    let names: Vec<_> = answer.reasons.iter().map(|r| &*r.property).collect();
    for name in ["name", "width", "height", "pad_x", "background", "id"] {
        assert!(names.contains(&name), "{name} is missing: {names:?}");
    }
    assert!(!names.contains(&"border"), "{names:?}");
    // A row of a list is one of several from the same place.
    let around = after("click #more; click #more");
    let row = place("Text(\"Row $i\"");
    let answer = asked(&row, "", &around).expect("an answer");
    assert_eq!((&*answer.view, answer.others), ("Text #row0 \"Row 0\"", 2));
}

#[test]
fn finds_what_somebody_asks_about() {
    let line = place("Card(name: \"Two\"");
    let short = line.strip_prefix("cards.mos:").expect("a line");
    let (without_column, _) = line.rsplit_once(':').expect("a column");
    for view in ["#two", &line, without_column, short, "text \"Two\""] {
        let answer = why(view, "width");
        let expected = match view.starts_with("text") {
            // Words lead to the view that has them.
            true => "Text \"Two\"",
            false => "Card #two",
        };
        assert_eq!(answer.view, expected, "{view}");
    }
    // A property that is written at the place is asked about.
    let answer = why(&place("raw #1f6feb"), "");
    assert!(!answer.is_overview);
    assert_eq!(
        (&*answer.view, &*answer.reasons[0].property),
        ("Card #one", "background")
    );
    // The inside of a component of the library is that component.
    assert_eq!(why("button \"More\"", "").view, "button #more \"More\"");

    let around = Surroundings::default();
    for (view, property, expected) in [
        ("#tow", "", "nothing has the id `tow`"),
        ("#two", "colour", "Is it `color`?"),
        ("999", "", "`cards.mos` has only 35 lines"),
        ("7", "", "App makes no view at cards.mos:7:3"),
    ] {
        let message = asked(view, property, &around).expect_err("it is wrong");
        assert!(message.contains(expected), "{view} {property}: {message}");
    }
    // A place says by itself what to show, if it is in a component.
    let workspace = cards();
    let at = |text: &str| Question::find_at(&workspace, None, &place(text), None);
    let shown = at("Card(name: \"Two\"").expect("a question").subject;
    assert!(
        matches!(&shown, Subject::Component { name, .. } if name == "App"),
        "{shown:?}"
    );
    for (text, expected) in [
        ("template Calm", "`Calm` is a template"),
        ("theme Look", "`Look` is a theme"),
    ] {
        let message = said(at(text).expect_err("it isn't shown").into());
        assert!(message.contains(expected), "{message}");
    }
}

#[test]
fn says_what_makes_views_update() {
    let workspace = cards();
    let subject = Subject::find(&workspace, "App").expect("it is there");
    let steps = Steps::read("click #more; click #nothing; click #more").expect("actions");
    let updates = Updates::of(&workspace, &subject, &Surroundings::default(), &steps);
    let updates = updates.map_err(said).expect("an answer");
    let [click, nothing] = &updates.steps[..] else {
        panic!("it stops at what can't be done: {updates:?}");
    };
    let state = &click.states[0];
    assert_eq!(
        (&*state.name, &*state.from, &*state.to),
        ("App.count", "1", "2")
    );
    assert_eq!(state.by[0].0, "App.on_click");
    let parts: Vec<_> = click
        .ran
        .iter()
        .map(|ran| (&*ran.part, &ran.because))
        .collect();
    assert!(
        parts.contains(&("text", &vec!["count".to_owned()])),
        "{parts:?}"
    );
    assert_eq!(click.made, ["Text #row1 \"Row 1\""]);
    assert_eq!(click.removed, Vec::<String>::new());
    // Views that don't read it stay as they are.
    let cards = click.ran.iter().filter(|ran| ran.view.contains("Card"));
    assert_eq!(cards.count(), 0, "{:?}", click.ran);
    assert!(
        nothing
            .refused
            .as_ref()
            .is_some_and(|why| why.contains("`nothing`"))
    );
}

/// What is told about each view of all examples is what the scene and the layout really do.
#[test]
fn is_right_about_the_examples() {
    let examples = std::fs::read_dir("../../examples").expect("the examples");
    let mut files: Vec<_> = examples.map(|file| file.expect("a file").path()).collect();
    files.sort();
    let mut seen = 0;
    for file in files {
        let Ok(workspace) = Workspace::open(&file) else {
            continue;
        };
        let subject = match workspace.file_at(&file) {
            Some(id) => Subject::of_file(&workspace, id),
            None => Subject::of_package(&workspace),
        };
        // Some only have functions.
        let Ok(subject) = subject else {
            continue;
        };
        seen += 1;
        for width in [390.0, 1280.0] {
            let size = Some(Extent {
                width,
                height: None,
            });
            let around = Surroundings {
                size,
                ..Surroundings::default()
            };
            let wrong = wrong_answers(&workspace, &subject, &around);
            assert_eq!(wrong, Vec::<String>::new(), "{} {width}", file.display());
        }
    }
    assert!(seen > 10, "only {seen} examples");
}
