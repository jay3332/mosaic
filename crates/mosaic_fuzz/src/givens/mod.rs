//! Pairs of components that are the same: one gets a value and has a `spec` that says which one it is, as in `given a == "Play"`, and the
//! other has that value itself. So the prover has to say the same about both.
//!
//! What is asked needn't be true. [`judge`] only compares the two answers.

#[cfg(feature = "prove")]
pub mod judge;

use crate::rng::Rng;

/// Two components that are the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    /// What the value is and how the condition says so, for the name of a finding: `string: a == v`.
    pub kind: String,
    /// The component with the condition, called `Given`.
    pub given: String,
    /// The one with the value, called `Literal`.
    pub literal: String,
}

/// What both components can use.
pub const COMMON: &str = r#"enum Way {
  case short
  case middle
  case long
  computed title: string = match self {
    case short => "Go"
    case middle => "Go on"
    case long => "Go on to the next page"
  }
}

struct Person {
  name: string
  age: int
}

component Lower {
  property words: string
  Button(on click {}, label: "Lower") { words }
}
"#;

const TEXTS: [&str; 7] = [
    "\"Play\"",
    "\"Li\"",
    "\"\"",
    "\"W\"",
    "\" Ada \"",
    "\"Playing cards\"",
    "\"one\\ntwo\"",
];

/// A value and all that is known about it.
struct Value {
    ty: &'static str,
    text: String,
    /// Conditions that are only met by this value, each with a name. `a` is the property.
    ways: Vec<(&'static str, String)>,
    /// Texts, numbers and conditions that are made of it.
    texts: Vec<&'static str>,
    numbers: Vec<&'static str>,
    truths: Vec<&'static str>,
}

fn value(rng: &mut Rng) -> Value {
    let text = (*rng.pick(&TEXTS)).to_owned();
    let number = rng.range(-3, 120);
    match rng.below(9) {
        0..=2 => Value {
            ty: "string",
            ways: vec![
                ("a == v", format!("a == {text}")),
                ("v == a", format!("{text} == a")),
                ("[v].contains(a)", format!("[{text}].contains(a)")),
                ("!(a != v)", format!("!(a != {text})")),
                ("joined", format!("\"<$a>\" == \"<\" + {text} + \">\"")),
                ("same", format!("same == {text}")),
                ("greeting", format!("greeting == \"Hi \" + {text}")),
                ("a == v || false", format!("a == {text} || a == {text}")),
            ],
            text,
            texts: vec!["a", "\"Hi $a\"", "a + \"!\"", "a.upper()", "a.trim()"],
            numbers: vec!["a.count"],
            truths: vec!["a.is_empty", "a == \"Play\"", "a.starts_with(\"P\")"],
        },
        3 => Value {
            ty: "int",
            text: number.to_string(),
            ways: vec![
                ("a == v", format!("a == {number}")),
                ("a in v..v", format!("a in {number}..{number}")),
                ("two limits", format!("a >= {number} && a <= {number}")),
                ("a + 1 == v", format!("a + 1 == {}", number + 1)),
                ("same", format!("same == {number}")),
            ],
            texts: vec!["\"$a\"", "\"$a files\""],
            numbers: vec!["a", "a * a", "a / 7", "a % 7"],
            truths: vec!["a > 50", "a == 3"],
        },
        4 => {
            let is = rng.chance(50);
            let conditions = match is {
                true => ["a", "a == true", "a != false", "same"],
                false => ["!a", "a == false", "a != true", "!same"],
            };
            Value {
                ty: "bool",
                text: is.to_string(),
                ways: conditions.map(|way| (way, way.to_owned())).into(),
                texts: vec!["(if a { \"Yes\" } else { \"No, not at all\" })"],
                numbers: vec!["(if a { 3 } else { 90 })"],
                truths: vec!["a", "!a"],
            }
        }
        5 => {
            let cases = ["short", "middle", "long"];
            let own = rng.below(3);
            let others: Vec<String> = (0..3)
                .filter(|other| *other != own)
                .map(|other| format!("a != .{}", cases[other]))
                .collect();
            Value {
                ty: "Way",
                text: format!("Way.{}", cases[own]),
                ways: vec![
                    ("a == v", format!("a == .{}", cases[own])),
                    ("a is v", format!("a is .{}", cases[own])),
                    ("no other", others.join(" && ")),
                    ("same", format!("same is .{}", cases[own])),
                ],
                texts: vec!["a.title", "\"${a.title}!\""],
                numbers: vec!["a.title.count"],
                truths: vec!["a is .long", "a == .short"],
            }
        }
        6 => {
            let is_there = rng.chance(75);
            let ways = match is_there {
                true => vec![
                    ("a == v", format!("a == {text}")),
                    ("a ?? v", format!("a != none && (a ?? \"\") == {text}")),
                    ("same", format!("same == {text}")),
                ],
                false => vec![
                    ("a == none", "a == none".to_owned()),
                    ("a is none", "a is none".to_owned()),
                ],
            };
            Value {
                ty: "string?",
                text: if is_there { text } else { "none".into() },
                ways,
                texts: vec!["(a ?? \"Nobody\")", "\"Hi ${a ?? \"you\"}\""],
                numbers: vec!["(a ?? \"Nobody\").count"],
                truths: vec!["a != none", "a == \"Play\""],
            }
        }
        7 => Value {
            ty: "Person",
            text: format!("Person({text}, {number})"),
            ways: vec![
                ("a == v", format!("a == Person({text}, {number})")),
                (
                    "each field",
                    format!("a.name == {text} && a.age == {number}"),
                ),
                (
                    "same",
                    format!("same.name == {text} && same.age == {number}"),
                ),
            ],
            texts: vec!["a.name", "\"${a.name}, ${a.age}\""],
            numbers: vec!["a.age", "a.name.count"],
            truths: vec!["a.age >= 18", "a.name == \"Play\""],
        },
        _ => Value {
            ty: "List<string>",
            ways: vec![
                ("a == v", format!("a == [\"Go\", {text}]")),
                (
                    "each item",
                    format!("a.count == 2 && a[0] == \"Go\" && a[1] == {text}"),
                ),
            ],
            text: format!("[\"Go\", {text}]"),
            texts: vec!["a.join(\", \")", "\"${a.count} items\""],
            numbers: vec!["a.count"],
            truths: vec!["a.is_empty", "a.contains(\"Play\")"],
        },
    }
}

/// Something with a text in it.
fn view(rng: &mut Rng, value: &Value, text: &str) -> String {
    let number = *rng.pick(&value.numbers);
    let truth = *rng.pick(&value.truths);
    match rng.below(8) {
        0 | 1 => format!("Button(on click {{}}, label: \"Go\") {{ {text} }}"),
        2 => format!("Text({text}, max_lines: 1)"),
        3 => format!("Row(gap: 8px) {{ Text({text}); Box(width: 200px, height: 10px) }}"),
        4 => format!("Lower({text})"),
        5 => {
            format!("Box(width: px(float({number})) * 9.0 + 40px, height: 20px) {{ Text({text}) }}")
        }
        6 => format!("if {truth} {{ Text({text}, size: 28px) }} else {{ Box(size: 500px) }}"),
        _ => format!("Box(width: if {truth} {{ 60px }} else {{ 700px }}, height: 20px)"),
    }
}

fn question(rng: &mut Rng) -> String {
    let size = rng.range(2, 60) * 10;
    match rng.below(5) {
        0 | 1 => "fits(self)".to_owned(),
        2 => format!("self.height <= {size}px"),
        3 => format!("forall t in self.texts {{ t.width <= {size}px }}"),
        _ => "forall t in self.texts { t.width >= t.natural_width }".to_owned(),
    }
}

/// The pair of a seed.
pub fn pair(seed: u64) -> Pair {
    let mut rng = Rng::new(seed);
    let value = value(&mut rng);
    let (way, condition) = rng.pick(&value.ways).clone();
    let mut views = Vec::new();
    for _ in 0..=rng.below(2) {
        let mut text = (*rng.pick(&value.texts)).to_owned();
        // Something that isn't known beside it.
        if rng.chance(20) {
            text = format!("{text} + \" $other\"");
        }
        views.push(format!("    {}\n", view(&mut rng, &value, &text)));
    }
    let questions: String = (0..=rng.below(2))
        .map(|_| format!("    assert {}\n", question(&mut rng)))
        .collect();
    let of = |name: &str, first: String, given: String| {
        let greeting = match value.ty {
            "string" => "  computed greeting = \"Hi $a\"\n",
            _ => "",
        };
        format!(
            "component {name} {{\n  {first}\n  property other: int\n  computed same = a\n{greeting}  \
             Column(align: .center, pad: 24px) {{\n{}  }}\n  spec {{\n    given self.width in 320px..1200px\n    \
             given other in 0..9\n{given}{questions}  }}\n}}\n",
            views.concat()
        )
    };
    let ty = value.ty;
    Pair {
        kind: format!("{ty}: {way}"),
        given: of(
            "Given",
            format!("property a: {ty}"),
            format!("    given {condition}\n"),
        ),
        literal: of(
            "Literal",
            format!("computed a: {ty} = {}", value.text),
            String::new(),
        ),
    }
}
