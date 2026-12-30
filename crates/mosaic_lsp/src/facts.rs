//! What a `spec` can ask about views, components, states and turns, and what every component knows about its surroundings.
//! No module declares it, so its documentation is here.

/// A fact with the way it is called, if it is, and its documentation.
struct Fact {
    name: &'static str,
    /// Empty for a fact with a type of its own.
    call: &'static str,
    docs: &'static str,
}

const fn fact(name: &'static str, docs: &'static str) -> Fact {
    let call = "";
    Fact { name, call, docs }
}

const fn relation(name: &'static str, call: &'static str, docs: &'static str) -> Fact {
    Fact { name, call, docs }
}

const FACTS: &[Fact] = &[
    fact(
        "dark",
        "Whether it is shown in the dark version of its theme.",
    ),
    fact(
        "reduced_motion",
        "Whether people have asked their system for less motion.",
    ),
    fact(
        "can_hover",
        "Whether the main pointer can be over something without pressing it, as a mouse can and a finger can't.",
    ),
    fact(
        "direction",
        "Whether lines are read from left to right or from right to left.",
    ),
    fact(
        "left",
        "Its left edge, measured from that of the component.",
    ),
    fact(
        "right",
        "Its right edge, measured from the left one of the component.",
    ),
    fact("top", "Its top edge, measured from that of the component."),
    fact(
        "bottom",
        "Its bottom edge, measured from the top one of the component.",
    ),
    fact("width", "How wide it is."),
    fact("height", "How high it is."),
    fact(
        "natural_width",
        "How wide its content would like to be. A text that is less wide breaks or is cut.",
    ),
    fact("natural_height", "How high its content would like to be."),
    fact("children", "The views directly in it, in order."),
    fact("descendants", "All views in it, at any depth."),
    fact("texts", "All texts in it."),
    fact("images", "All pictures and icons in it."),
    fact("controls", "Everything in it that people can use."),
    fact("index", "Its place among the views around it, from 0."),
    fact("parent", "The view that it is in."),
    fact(
        "role",
        "What it is for screen readers. `none` if it is nothing special.",
    ),
    fact("label", "What screen readers call it."),
    fact(
        "overflow",
        "What happens with a text that doesn't fit, such as `.ellipsis`.",
    ),
    fact(
        "visible",
        "Whether anything of it is painted: it has a size, isn't transparent, and isn't clipped away.",
    ),
    fact(
        "contrast",
        "Between its text and what is behind it, from 1 to 21. Reading needs 4.5.",
    ),
    fact(
        "reachable_by_keyboard",
        "Whether the focus gets there without a mouse.",
    ),
    fact(
        "states",
        "All states that the component can get into from the start.",
    ),
    fact(
        "transitions",
        "All turns: what happens in a state, and to which state it leads.",
    ),
    fact("from", "The state before the turn."),
    fact("to", "The state after the turn."),
    fact("event", "What makes the turn happen, such as `\"click\"`."),
    fact(
        "update_time",
        "How long an update takes at most. It is measured by `mosaic bench`.",
    ),
    fact(
        "memory",
        "How much memory it takes. It is measured by `mosaic bench`.",
    ),
    relation(
        "overlaps",
        "overlaps(v: ViewFacts) -> bool",
        "Whether both have a point in common. Edges that touch don't count.",
    ),
    relation(
        "inside",
        "inside(v: ViewFacts) -> bool",
        "Whether nothing of it sticks out of the other one.",
    ),
    relation(
        "handles",
        "handles(event) -> bool",
        "Whether something listens to the event: `handles(click)`.",
    ),
    relation(
        "reaches",
        "reaches(case) -> bool",
        "Whether turns lead from here to a state with this case: `reaches(.paid)`.",
    ),
    relation(
        "calls",
        "calls(f) -> bool",
        "Whether the turn calls the function.",
    ),
];

fn find(name: &str) -> Option<&'static Fact> {
    FACTS.iter().find(|fact| fact.name == name)
}

/// What a fact says.
pub fn docs(name: &str) -> Option<&'static str> {
    find(name).map(|fact| fact.docs)
}

/// What a fact about the window says, such as `window.active`.
pub fn docs_of_window(name: &str) -> Option<&'static str> {
    Some(match name {
        "width" => "How wide the window is.",
        "height" => "How high the window is.",
        "visible" => {
            "Whether the window can be seen: it isn't minimized, and not in a tab or a program in the background. One behind another window is \
             visible. In a service, whether any window is."
        }
        "active" => {
            "Whether the window has the keyboard. Then it is also visible. In a service, whether any window has it."
        }
        "full_screen" => {
            "Whether the window fills the screen, with nothing else on it. A person can change that too, without the program. In a service, \
             whether any window does."
        }
        _ => return None,
    })
}

/// How a fact is called that needs something else, such as `inside(v)`.
pub fn call(name: &str) -> Option<&'static str> {
    find(name)
        .map(|fact| fact.call)
        .filter(|call| !call.is_empty())
}
