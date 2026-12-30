//! What each piece of the runtime adds to the script of a program, and who asks for it. `mosaic build --explain-size` shows that.
//!
//! [`USES`] puts the parts and functions of the runtime together into what people know: links, layers, drawings. The size of each is measured: it is how
//! much smaller the script would be without it. What several of them need is therefore in none.

use std::collections::{HashMap, HashSet};

use mosaic_base::SourceMap;
use mosaic_ir::Program;

use crate::code::needs::Need;
use crate::code::{Gen, Missing};
use crate::js::{Vars, read};
use crate::output::{Options, Output, generated, make_small, text_of};
use crate::runtime::{MODULES, Part};

/// Something that the runtime does for a program.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Share {
    /// For people: "links".
    pub name: &'static str,
    /// How many bytes smaller the script would be without it.
    pub size: usize,
    /// The same after compression.
    pub compressed: usize,
    /// Who asks for it, the program itself before the library.
    pub needs: Vec<Need>,
}

/// Something that the runtime can do, and what of it is only there for that.
struct Use {
    name: &'static str,
    /// What programs write for it, if it is always the same.
    word: &'static str,
    parts: &'static [Part],
    /// Functions that generated code calls.
    functions: &'static [&'static str],
    /// All functions of these modules, but for those that another one names.
    modules: &'static [&'static str],
}

const NO_USE: Use = Use {
    name: "",
    word: "",
    parts: &[],
    functions: &[],
    modules: &[],
};

const USES: &[Use] = {
    use Part::*;
    &[
        Use {
            name: "moving siblings",
            word: "`animate`",
            parts: &[PLACES, SPRING],
            ..NO_USE
        },
        Use {
            name: "coming and going",
            word: "`enter` or `exit`",
            parts: &[ENTER, EXIT, STAGE, DEEP, COLLAPSE, MOTIONS],
            functions: &["goesBy"],
            ..NO_USE
        },
        Use {
            name: "shared views",
            word: "`shared`",
            parts: &[SHARED],
            functions: &["shareView"],
            ..NO_USE
        },
        Use {
            name: "motions",
            modules: &["motion"],
            ..NO_USE
        },
        Use {
            name: "layers",
            word: "`Layer`",
            parts: &[LAYER, STACK, MODAL, DISMISS, POINTER],
            modules: &["layer"],
            ..NO_USE
        },
        Use {
            name: "tooltips",
            word: "`tooltip`",
            parts: &[HINT],
            functions: &["hint", "hintNear", "onHint", "onHintKey", "isOnHint"],
            ..NO_USE
        },
        Use {
            name: "links",
            word: "`href`",
            parts: &[LINK, OPENS],
            functions: &["setLink"],
            ..NO_USE
        },
        Use {
            name: "places",
            word: "`Router`",
            parts: &[ROUTER, FILES],
            modules: &["router"],
            ..NO_USE
        },
        Use {
            name: "clicks",
            word: "`on click`",
            parts: &[KIND],
            functions: &["onClick", "onDoubleClick", "onRepeat"],
            ..NO_USE
        },
        Use {
            name: "presses and gestures",
            parts: &[PRESS, DRAG, CLAIM, HOLD, LOST, TURNED],
            functions: &[
                "onPointerDown",
                "onPointerMove",
                "onPointerUp",
                "onPointerCancel",
                "onContextMenu",
                "onMouseDown",
                "pointer",
                "holding",
                "claim",
                "mayClaim",
            ],
            ..NO_USE
        },
        Use {
            name: "carrying",
            word: "`carry`",
            parts: &[CARRY],
            modules: &["carry"],
            ..NO_USE
        },
        Use {
            name: "wheels and drops",
            functions: &["onWheel", "onPhaseWheel", "hearWheel", "onDrop"],
            ..NO_USE
        },
        Use {
            name: "pasting",
            word: "`on paste`",
            functions: &["onPaste"],
            ..NO_USE
        },
        Use {
            name: "hovering",
            word: "`hover`",
            functions: &[
                "onPointerOver",
                "onPointerOut",
                "noteMouse",
                "isNews",
                "lookUnder",
                "changeTo",
            ],
            ..NO_USE
        },
        Use {
            name: "states of views",
            word: "`self.hovered`, `self.pressed` or `self.focused`",
            parts: &[STATE],
            modules: &["state"],
            ..NO_USE
        },
        Use {
            name: "focus and keys",
            parts: &[FOCUS, BACK, GROUP, SOMETIMES, STEPS, RELEASE],
            functions: &["keyData"],
            modules: &["focus"],
            ..NO_USE
        },
        Use {
            name: "commands",
            word: "`command` or `commands`",
            parts: &[HISTORY],
            modules: &["command"],
            ..NO_USE
        },
        Use {
            name: "text fields",
            word: "`TextInput`",
            parts: &[FIELD, LIMIT, SENDS],
            modules: &["field"],
            ..NO_USE
        },
        Use {
            name: "selections of fields",
            word: "`selection`",
            parts: &[SELECTION],
            functions: &["setSelection", "onSelect"],
            ..NO_USE
        },
        Use {
            name: "layers at the caret",
            word: "`Layer(anchor: .caret)`",
            parts: &[CARET],
            functions: &["caretBox", "isAtCaret"],
            ..NO_USE
        },
        Use {
            name: "lists that a field chooses in",
            word: "`selected` in a list, and `TextInput`",
            parts: &[CHOSEN],
            functions: &["sayChosen"],
            ..NO_USE
        },
        Use {
            name: "scrolling",
            functions: &[
                "onScroll",
                "onPull",
                "stickToEnd",
                "placeScroll",
                "inStep",
                "onPressed",
                "onScrollKey",
            ],
            ..NO_USE
        },
        Use {
            name: "Tab to what scrolls sideways",
            word: "`Scroll(axis: .horizontal)`",
            parts: &[SIDEWAYS],
            functions: &["stopSideways"],
            ..NO_USE
        },
        Use {
            name: "long lists",
            word: "`for` in a `Scroll`",
            functions: &["eachLazy"],
            ..NO_USE
        },
        Use {
            name: "sizes of views",
            parts: &[SIZE, FIRST],
            modules: &["scroll"],
            ..NO_USE
        },
        Use {
            name: "layouts",
            word: "`layout`",
            modules: &["arrange", "ruler"],
            ..NO_USE
        },
        Use {
            name: "drawings",
            modules: &["canvas"],
            ..NO_USE
        },
        Use {
            name: "effects",
            modules: &["effect", "shader"],
            ..NO_USE
        },
        Use {
            name: "lists of views",
            word: "`for`",
            parts: &[KEYS],
            functions: &["each", "eachKeyed", "eachVarying"],
            ..NO_USE
        },
        Use {
            name: "views as values",
            word: "`View`",
            parts: &[SLOT, FRESH],
            functions: &["view", "viewWith"],
            ..NO_USE
        },
        Use {
            name: "code that waits",
            word: "`async`",
            parts: &[TASKS, UNTIL, ASYNC, PARK],
            functions: &["load", "startLoads", "reload", "sleep"],
            modules: &["task", "work", "apart", "card"],
        },
        Use {
            name: "watches",
            word: "`watch`",
            parts: &[WATCH],
            modules: &["watch"],
            ..NO_USE
        },
        Use {
            name: "mounting",
            word: "`mount` or `disappear`",
            parts: &[MOUNT, GONE],
            functions: &["mount", "gone"],
            ..NO_USE
        },
        Use {
            name: "remembered values",
            word: "`computed` or `let`",
            parts: &[MEMO],
            functions: &["memo", "whenAsked"],
            ..NO_USE
        },
        Use {
            name: "contexts, services and themes",
            parts: &[SCOPE, THEME, WAYS, DIRECTION, PROBLEM, TYPING, FULL],
            modules: &["env"],
            ..NO_USE
        },
        Use {
            name: "the time",
            word: "`clock`",
            parts: &[TIME],
            functions: &[
                "turnTime",
                "clock",
                "followClocks",
                "utcOffset",
                "zoneOffset",
            ],
            ..NO_USE
        },
        Use {
            name: "what browsers offer",
            parts: &[TITLE, LEADS],
            modules: &[
                "service", "answers", "files", "socket", "gamepad", "location", "launch", "pixels",
                "outside",
            ],
            ..NO_USE
        },
        Use {
            name: "sound, video, the microphone and the camera",
            parts: &[LIVE],
            modules: &["sound", "microphone", "video", "camera"],
            ..NO_USE
        },
        Use {
            name: "foreign code",
            word: "`extern js`",
            modules: &["extern"],
            ..NO_USE
        },
        Use {
            name: "JSON",
            parts: &[LONG],
            modules: &["json"],
            ..NO_USE
        },
        Use {
            name: "lists, sets and maps",
            modules: &["value", "bytes"],
            ..NO_USE
        },
        Use {
            name: "texts",
            modules: &["text"],
            ..NO_USE
        },
        Use {
            name: "numbers",
            modules: &["number"],
            ..NO_USE
        },
        Use {
            name: "colors and styles",
            modules: &["color", "style"],
            ..NO_USE
        },
        Use {
            name: "dates",
            modules: &["moment"],
            ..NO_USE
        },
        Use {
            name: "scenes",
            word: "`Scene3D`",
            parts: &[SPACE, HITS],
            modules: &["scene"],
            ..NO_USE
        },
        Use {
            name: "languages",
            modules: &["locale"],
            ..NO_USE
        },
        Use {
            name: "the first screen in the page",
            parts: &[ADOPT, SEVERAL],
            ..NO_USE
        },
        Use {
            name: "tests",
            parts: &[HOME, LOOKED, RESTART, WINDOWS, TESTED],
            modules: &["test", "hands"],
            ..NO_USE
        },
        Use {
            name: "development",
            parts: &[DEV, AGAIN],
            modules: &["again"],
            ..NO_USE
        },
        Use {
            name: "elements for other pages",
            parts: &[GUEST],
            modules: &["part"],
            ..NO_USE
        },
    ]
};

/// Modules that every program has something of. What generated code calls in them belongs to no use, unless one names it.
const OF_ALL: &[&str] = &["stop", "tree", "block", "event"];

/// Which use the parts and functions of the runtime belong to, by their names. There is nothing for what all programs have.
struct Belongings(HashMap<&'static str, usize>);

impl Belongings {
    fn new() -> Self {
        let mut all = HashMap::new();
        for (module, text) in MODULES {
            let of = USES.iter().position(|of| of.modules.contains(module));
            let Some(of) = of else {
                debug_assert!(OF_ALL.contains(module), "nothing uses `{module}`");
                continue;
            };
            let mut vars = Vars::default();
            let items = read::module(text, &mut vars).unwrap_or_default();
            all.extend(items.iter().map(|item| (item.name.as_str(), of)));
        }
        for (i, of) in USES.iter().enumerate() {
            all.extend(of.parts.iter().map(|part| (part.name(), i)));
            all.extend(of.functions.iter().map(|name| (*name, i)));
        }
        Self(all)
    }

    fn of(&self, name: &str) -> Option<usize> {
        self.0.get(name).copied()
    }
}

/// What the runtime does in the script of `output`, which [`crate::generate`] has made of the same program, sources and options. The largest comes first.
/// `compress` gives the size of a script after compression.
///
/// # Errors
/// When the program has something that can't be generated yet.
pub fn explain(
    program: &Program,
    sources: &SourceMap,
    options: &Options,
    output: &Output,
    compress: &dyn Fn(&str) -> usize,
) -> Result<Vec<Share>, Vec<Missing>> {
    if output.text("app.js").is_none() {
        return Ok(Vec::new());
    }
    // A program whose first screens can't be in its pages has nothing that finds them there.
    let mut options = options.clone();
    options.prerender &= !output.is_empty_at_first();
    generated(program, Some(sources), &options, &HashSet::new(), |g| {
        shares(g, &options, compress)
    })
}

fn shares(
    g: Gen<'_>,
    options: &Options,
    compress: &dyn Fn(&str) -> usize,
) -> Result<Vec<Share>, Vec<Missing>> {
    let belongings = Belongings::new();
    let needs: Vec<Vec<Need>> = (USES.iter().enumerate())
        .map(|(i, of)| g.who_asks(of.word, |name| belongings.of(name) == Some(i)))
        .collect();
    let (unlinked, runtime) = g.unlinked()?;
    let sizes = |is_out: &dyn Fn(&str) -> bool| {
        let mut script = unlinked.clone();
        runtime.clone().link_without(&mut script, is_out);
        make_small(&mut script, options);
        let script = text_of(&script, options);
        (script.len(), compress(&script))
    };
    let whole = sizes(&|_| false);
    let mut out = Vec::new();
    for (i, (of, needs)) in USES.iter().zip(needs).enumerate() {
        let is_out = |name: &str| belongings.of(name) == Some(i);
        if !runtime.has_any(is_out) {
            continue;
        }
        let without = sizes(&is_out);
        let size = whole.0.saturating_sub(without.0);
        if size > 0 {
            out.push(Share {
                name: of.name,
                size,
                compressed: whole.1.saturating_sub(without.1),
                needs,
            });
        }
    }
    out.sort_by_key(|share| std::cmp::Reverse(share.size));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// What no use has is in the size of all programs, so somebody has to have decided that.
    #[test]
    fn everything_has_a_use() {
        use Part::*;
        let belongings = Belongings::new();
        let without: Vec<Part> = (Part::ALL.iter().copied())
            .filter(|part| belongings.of(part.name()).is_none())
            .collect();
        // Others ask for them, the runtime itself for `UNDO`, components for `ORDER`, works in the background for `CUT` and `CARD`, these and an `async computed` for `LATE`, and that and a
        // `watch` for `OFF`.
        assert_eq!(
            without,
            [
                SETTLE, LOOP, UNDO, ENDS, ORDER, AFTER, SHOW, CUT, CARD, LATE, OFF
            ]
        );
        for (module, _) in MODULES {
            let uses = USES.iter().filter(|of| of.modules.contains(module)).count();
            assert_eq!(uses, usize::from(!OF_ALL.contains(module)), "{module}");
        }
        let mut names = HashSet::new();
        for (_, text) in MODULES {
            let items = read::module(text, &mut Vars::default()).expect("a module");
            names.extend(items.iter().map(|item| item.name.as_str()));
        }
        for of in USES {
            for name in of.functions {
                assert!(names.contains(name), "the runtime has no `{name}`");
            }
        }
        for (i, of) in USES.iter().enumerate() {
            for name in of
                .parts
                .iter()
                .map(|part| part.name())
                .chain(of.functions.iter().copied())
            {
                assert_eq!(belongings.of(name), Some(i), "{name} is there twice");
            }
        }
    }
}
