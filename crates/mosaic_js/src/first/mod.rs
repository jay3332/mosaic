//! What a program shows at first, as HTML: by section 16 of the runtime's README.
//!
//! The generated script itself is run here, with a page that has no layout, until it has made its views. So the HTML has the same nodes as the browser would
//! make, and nothing is written down twice. What depends on the visitor isn't known here, see [`visitor`]. A program that has to know the time or how large a text is for its first
//! screen has all but the places that depend on it in its HTML, see [`left_out`], or if nothing would be left, no HTML at all.
//!
//! The parts: [`value`] has the values of JavaScript, [`run`] calls, expressions and statements, [`ops`] operators, [`library`], [`text`] and [`regex`] what the language has for lists, numbers and texts, [`dom`] nodes,
//! [`page`] what programs see of them, and [`html`] reads and writes them.

mod dom;
mod facts;
mod html;
mod left_out;
mod library;
mod ops;
mod page;
mod regex;
mod room;
mod run;
mod stops;
#[cfg(test)]
mod tests;
mod text;
mod value;
mod visitor;

use mosaic_base::Symbol;

pub use self::facts::{Told, facts};
use self::html::Marks;
pub use self::run::Wait;
use self::run::{Browser, Result, Stop, asks};
use self::value::{Kind, V};
pub use self::visitor::can_be_left_out;
use crate::js::tree::StmtKind;
use crate::js::{Expr, Script};

/// The first screen of a place.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Screen {
    /// What is in the `<body>`.
    pub html: String,
    /// The title, if a component says one.
    pub title: Option<String>,
    /// JavaScript about the visitor. The HTML is right only for those for whom all of it is true.
    pub conditions: Vec<String>,
    /// What it is about the visitor, for people.
    pub about: Vec<Wait>,
    /// What can happen after it, as far as this place alone tells.
    pub waits: Vec<Wait>,
    /// The page without a script, if nothing can happen after it. Its links may lead to other places of the program.
    pub still: Option<Still>,
    /// The addresses of its links.
    pub links: Vec<String>,
    /// The `id`s of its views.
    pub parts: Vec<String>,
    /// The address of another place that the program has put into the place of its own by now.
    pub goes_to: Option<String>,
}

/// A page on which nothing happens.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Still {
    /// What is in the `<body>`.
    pub html: String,
    /// Whether the program would show another place in this page, when somebody follows a link or goes back.
    pub moves: bool,
    /// Where links lead to that the router of the program would hear of.
    pub leads_to: Vec<String>,
}

/// Room for as many calls inside of each other as the script may have here.
const STACK: usize = 256 << 20;

/// How many bytes of HTML a first screen can have. A larger one arrives later than the program that makes it.
const LARGEST: usize = 1 << 20;

/// Runs a script that ends with `runAdopted`, and wasn't made small yet, until its first screen is there. `place` is the path that the browser would be at, and
/// `css` the style sheet of the page.
///
/// # Errors
/// What it is that can't be known before the program runs in a browser, or isn't there yet, as in "the program asks for …".
pub fn show(script: &Script, place: &str, css: &str) -> std::result::Result<Screen, Wait> {
    with_room(script, place, |first| screen(first, script, place, css))
}

/// Gives a page at `place` to `look`, which may have many calls inside of each other.
fn with_room<'a, T: Send>(
    script: &'a Script,
    place: &str,
    look: impl FnOnce(&Browser<'a>) -> Result<'a, T> + Send,
) -> std::result::Result<T, Wait> {
    let nowhere = |what: String| Wait {
        what,
        at: Vec::new(),
    };
    std::thread::scope(|scope| {
        let run = || {
            let first = Browser::new(script, place);
            look(&first).map_err(|stop| match stop {
                Stop::Asks(what) => first.here(&what),
                Stop::Unknown(what, at) => Wait {
                    what: what.to_owned(),
                    at,
                },
                Stop::Throws(error) => nowhere(format!("an exception ({})", run::message(&error))),
                Stop::Waits(_) => first.here("something that happens later"),
            })
        };
        let thread = std::thread::Builder::new().stack_size(STACK);
        let thread = thread.spawn_scoped(scope, run);
        let result = thread.map_err(|error| nowhere(error.to_string()))?.join();
        result.unwrap_or_else(|_| Err(nowhere("too much".to_owned())))
    })
}

fn screen<'a>(
    first: &Browser<'a>,
    script: &'a Script,
    place: &str,
    css: &str,
) -> Result<'a, Screen> {
    let root = made(first)?;
    let body = first.node(first.body);
    let node = first.get(&root, Symbol::new("_n"))?;
    first.call(&first.named("placeNodes")?, vec![root, body, V::Null])?;
    if !matches!(node.kind(), Some(Kind::Node(id)) if first.dom.borrow().is_written(*id)) {
        return asks("a root that isn't made from HTML");
    }
    hide(first, css)?;
    let html = marked(first)?;
    let conditions = first.assumed.borrow().clone();

    // What the title depends on doesn't matter for the rest of the page. If it is another one for somebody, the script sets it.
    let say_title = |browser: &Browser<'a>| -> Result<'a, ()> {
        if let Some(f) = browser.runtime("sayTitle") {
            browser.call(&browser.item(f)?, Vec::new())?;
        }
        Ok(())
    };
    let is_said = say_title(first).is_ok() && first.assumed.borrow().len() == conditions.len();
    let title = first.title.borrow().clone();

    // A program that waits for nothing now never does anything again.
    let is_done = first.named("settle").and_then(|settle| {
        first.call(&settle, Vec::new())?;
        // This is there only if something wants it.
        match first.runtime("afterLayout") {
            Some(f) => first.call(&first.item(f)?, Vec::new()).map(|_| ()),
            None => Ok(()),
        }
    });
    match is_done {
        Ok(()) if is_said => {}
        Err(Stop::Asks(what)) => first.waits_for(&what),
        _ => first.waits_for("something that depends on the visitor"),
    }
    let leads_to = first.hears_clicks().unwrap_or_else(|what| {
        first.waits_for(what);
        Vec::new()
    });
    if first.scrolls_with_keys() {
        first.waits_for("a key");
    }
    let waits = first.waits.borrow().clone();
    let mut still = None;
    if first.assumed.borrow().is_empty() && waits.is_empty() {
        let mut html = String::new();
        stops::add(&mut first.dom.borrow_mut(), first.body);
        if html::write(&first.dom.borrow(), first.body, None, &mut html).is_some() {
            let moves = first.moves.get();
            still = Some(Still {
                html,
                moves,
                leads_to,
            });
        }
    }
    let needs_script = still.as_ref().is_none_or(|still| still.moves);
    if needs_script && !is_adopted(script, place, &html)? {
        return asks("a page that isn't read as it was written");
    }
    let about = first.about.borrow().clone();
    let went = first.went.borrow().clone();
    Ok(Screen {
        html,
        title,
        conditions,
        about,
        waits,
        still,
        links: first.values_of("href"),
        parts: first.values_of("id"),
        goes_to: went.filter(|to| to != place),
    })
}

/// Loads the script and makes its views, which are then in no page.
fn made<'a>(browser: &Browser<'a>) -> Result<'a> {
    let script = browser.script;
    browser.load()?;
    let Some((last, before)) = script.start.split_last() else {
        return asks("a start");
    };
    for stmt in before {
        browser.start(stmt)?;
    }
    let StmtKind::Expr(Expr::Call(run)) = &last.kind else {
        return asks("a start");
    };
    let make = browser.value(&run.args[0])?;
    let top = browser.named("top")?;
    let now = browser.named("now")?;
    browser.set_at(&now, &V::str("_busy"), V::Num(1.0))?;
    let root = browser.call(&make, vec![top.clone()])?;
    browser.set_at(&top, &V::str("_root"), root.clone())?;
    Ok(root)
}

/// Hides what could be seen of the places that are left out, or move because of them, until `withAdopted` shows it.
fn hide<'a>(browser: &Browser<'a>, css: &str) -> Result<'a, ()> {
    let holes = browser.holes.borrow();
    // Without anything unknown, the page is as it always was.
    if !browser.was_unsure.get() {
        return Ok(());
    }
    let all = [&holes[..], &browser.later.borrow()[..]].concat();
    let Some(first) = all.first() else {
        return Ok(());
    };
    let hidden = room::around(&browser.dom.borrow(), browser.body, &all, css);
    let Some(hidden) = hidden else {
        return Err(Stop::Unknown(first.what, first.at.clone()));
    };
    let mut dom = browser.dom.borrow_mut();
    for id in hidden {
        dom.set_attribute(id, "_w", Some(""));
        dom.set_style(id, "visibility", "hidden");
    }
    Ok(())
}

/// The page with marks for the nodes of each template.
fn marked<'a>(browser: &Browser<'a>) -> Result<'a, String> {
    let dom = browser.dom.borrow();
    let mut marks = Marks::new();
    for (number, (first, last)) in browser.made.borrow().iter().enumerate() {
        let is_there = dom.around(*first).any(|id| id == browser.body);
        let siblings = dom
            .parent(*first)
            .map_or(&[][..], |parent| dom.children(parent));
        let mut siblings = siblings.iter().filter(|id| dom.is_written(**id));
        let more = siblings.by_ref().position(|id| id == first).and_then(|_| {
            if first == last {
                Some(0)
            } else {
                siblings.position(|id| id == last).map(|more| more + 1)
            }
        });
        match more {
            Some(more) if is_there => marks.insert(*first, (number, more)),
            _ => return asks("a view that isn't in the page"),
        };
    }
    let mut out = String::new();
    match html::write(&dom, browser.body, Some(&marks), &mut out) {
        Some(()) if out.len() > LARGEST => asks("a page of more than a megabyte"),
        Some(()) => Ok(out),
        None => asks("a page that isn't read as it was written"),
    }
}

/// Whether the program finds all of its nodes in this HTML, and changes nothing about it.
fn is_adopted<'a>(script: &'a Script, place: &str, html: &str) -> Result<'a, bool> {
    let browser = Browser::new(script, place);
    let is_read = html::read(&mut browser.dom.borrow_mut(), browser.body, html).is_some();
    if !is_read {
        return Ok(false);
    }
    let body = browser.node(browser.body);
    browser.call(&browser.named("findAdopted")?, vec![body])?;
    match made(&browser) {
        Err(Stop::Throws(_)) => return Ok(false),
        other => other?,
    };
    let adopting = browser.named("adopting")?;
    let part = |name: &str| browser.get(&adopting, Symbol::new(name));
    let count = browser.get(&part("_nodes")?, Symbol::new("length"))?;
    let mut again = String::new();
    // With marks, but no new ones, so that only what was in the HTML is looked at.
    let marks = Marks::new();
    let is_same = html::write(
        &browser.dom.borrow(),
        browser.body,
        Some(&marks),
        &mut again,
    );
    Ok(is_same.is_some() && again == html && count.is(&part("_i")?))
}
