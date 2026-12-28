//! What editors ask about themes, tokens and templates.

mod common;

use common::asked::Asked;
use mosaic_check::DefinitionKind as K;

const MAIN: &str = r#"
/// The colors of the sea.
export theme Sea: Base {
  look { hue = 220.0 }
  /// Water.
  wave {
    /// How high it is.
    height: px = crest(4px)
    deep: Color = color.accent.darker(0.1)
  }
  func crest(size: px) -> px = size * look.density
  use Calm(80%) for Card
}
theme Storm: Sea { wave { height = 12px } }

/// Less of everything.
template Calm(much: Ratio) for Card { set opacity = much; when loud { set pad = wave.height } }
template Wide for View { set width = .fill }

component Card {
  property loud: bool = false
  Column(background: wave.deep) { Text("a") }
}
component Page { Column { Card(use Calm(50%), use Wide, loud: true, theme: Storm) } }
app Main {
  theme = Sea
  window Main { Page() }
}
import std.ui.{Base}
"#;

fn asked() -> Asked {
    Asked::of(&format!("// file: main.mos{MAIN}"))
}

#[test]
fn where_things_come_from() {
    let asked = asked();
    let is = |around: &str, word: &str, kind: K, signature: &str, place: &str| {
        let (found, shown, at) = asked.declared("main.mos", around, word);
        // Lines of the library change.
        let at = match at.starts_with("main.mos") {
            true => &at[..],
            false => at.split(':').next().unwrap(),
        };
        assert_eq!(
            (found, &shown[..], at),
            (kind, signature, place),
            "`{word}` in `{around}`"
        );
    };
    for around in ["theme Sea", "Storm: Sea", "theme = Sea"] {
        is(around, "Sea", K::Other, "Sea", "main.mos:2");
    }
    is("theme: Storm", "Storm", K::Other, "Storm", "main.mos:13");
    for around in ["height: px", "height = 12px", "wave.height"] {
        is(around, "height", K::Cell, "height: px", "main.mos:7");
    }
    is("wave.deep", "deep", K::Cell, "deep: Color", "main.mos:8");
    is("hue = 220.0", "hue", K::Cell, "hue: Hue", "theme.mos");
    is(
        "color.accent",
        "accent",
        K::Cell,
        "accent: Color",
        "theme.mos",
    );
    let crest = "func crest(size: px) -> px";
    is("crest(4px)", "crest", K::Func, crest, "main.mos:10");
    is("size * look", "size", K::Param, "size: px", "main.mos:10");
    for around in ["use Calm(80%) for Card", "use Calm(50%)"] {
        is(around, "Calm", K::Other, "Calm", "main.mos:16");
    }
    for around in ["use Calm(80%) for Card", "(much: Ratio) for Card"] {
        is(
            around,
            "Card",
            K::Component,
            "component Card",
            "main.mos:19",
        );
    }
    is("use Wide", "Wide", K::Other, "Wide", "main.mos:17");
    is(
        "for View",
        "View",
        K::Component,
        "component View",
        "views.mos",
    );
    is(
        "opacity = much",
        "much",
        K::Param,
        "much: Ratio",
        "main.mos:16",
    );
    is(
        "opacity = much",
        "opacity",
        K::Cell,
        "opacity: Ratio",
        "views.mos",
    );
    is("when loud", "loud", K::Cell, "loud: bool", "main.mos:20");
}

#[test]
fn docs_of_tokens() {
    let asked = asked();
    let docs = |around: &str, word: &str| {
        let id = asked.definition("main.mos", around, word);
        let docs = asked.checked.index.definitions[id].docs.as_deref();
        docs.unwrap_or_default().trim().to_owned()
    };
    assert_eq!(docs("wave.height", "height"), "How high it is.");
    assert_eq!(docs("theme = Sea", "Sea"), "The colors of the sea.");
    assert_eq!(docs("use Calm(50%)", "Calm"), "Less of everything.");
}
