//! What a program shows at first, as HTML: by section 16 of the runtime's README.
//!
//! The generated script itself is run here, with a page that has no layout, until it has made its views. So the HTML has the same nodes as the browser would
//! make, and nothing is written down twice. What depends on the visitor isn't known here, see [`visitor`]: a program that has to know the time before its first
//! screen has no HTML, and makes everything in the browser.
//!
//! The parts: [`value`] has the values of JavaScript, [`run`] calls, expressions and statements, [`ops`] operators, [`library`], [`text`] and [`regex`] what the language has for lists, numbers and texts, [`dom`] nodes,
//! [`page`] what programs see of them, and [`html`] reads and writes them.

mod dom;
mod html;
mod library;
mod ops;
mod page;
mod regex;
mod run;
#[cfg(test)]
mod tests;
mod text;
mod value;
mod visitor;

use mosaic_base::Symbol;

use self::html::Marks;
use self::run::{Browser, Result, Stop, asks};
use self::value::{Kind, V};
use crate::js::tree::StmtKind;
use crate::js::{Expr, Script};

/// The first screen of a place.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Screen {
    /// What is in the `<body>`.
    pub html: String,
    /// The title, if a component says one.
    pub title: Option<String>,
    /// Whether anything can happen after it.
    pub needs_script: bool,
    /// JavaScript about the visitor. The HTML is right only for those for whom all of it is true.
    pub conditions: Vec<String>,
}

/// Room for as many calls inside of each other as the script may have here.
const STACK: usize = 256 << 20;

/// How many bytes of HTML a first screen can have. A larger one arrives later than the program that makes it.
const LARGEST: usize = 1 << 20;

/// Runs a script that ends with `runAdopted`, and wasn't made small yet, until its first screen is there. `place` is the path that the browser would be at.
///
/// # Errors
/// What it is that can't be known before the program runs in a browser, or isn't there yet, as in "the program asks for …".
pub fn show(script: &Script, place: &str) -> std::result::Result<Screen, String> {
    std::thread::scope(|scope| {
        let run = || {
            screen(script, place).map_err(|stop| match stop {
                Stop::Asks(what) => what,
                Stop::Throws(error) => format!("an exception ({})", run::message(&error)),
                Stop::Waits(_) => "something that happens later".to_owned(),
            })
        };
        let thread = std::thread::Builder::new().stack_size(STACK);
        let thread = thread.spawn_scoped(scope, run);
        let result = thread.map_err(|error| error.to_string())?.join();
        result.unwrap_or_else(|_| Err("too much".to_owned()))
    })
}

fn screen<'a>(script: &'a Script, place: &str) -> Result<'a, Screen> {
    let first = Browser::new(script, place);
    let root = made(&first)?;
    let body = first.node(first.body);
    let node = first.get(&root, Symbol::new("_n"))?;
    first.call(&first.named("placeNodes")?, vec![root, body, V::Null])?;
    if !matches!(node.kind(), Some(Kind::Node(id)) if first.dom.borrow().is_written(*id)) {
        return asks("a root that isn't made from HTML");
    }
    let html = marked(&first)?;
    let conditions = first.assumed.borrow().clone();

    // What the title depends on doesn't matter for the rest of the page. If it is another one for somebody, the script sets it.
    let say_title = |browser: &Browser<'a>| -> Result<'a, ()> {
        if let Some(f) = browser.runtime("sayTitle") {
            browser.call(&browser.item(f)?, Vec::new())?;
        }
        Ok(())
    };
    let is_said = say_title(&first).is_ok() && first.assumed.borrow().len() == conditions.len();
    let title = first.title.borrow().clone();

    // A program that waits for nothing now never does anything again.
    let is_done = || -> Result<'a, bool> {
        first.call(&first.named("settle")?, Vec::new())?;
        // This is there only if something wants it.
        if let Some(f) = first.runtime("afterLayout") {
            first.call(&first.item(f)?, Vec::new())?;
        }
        Ok(!first.waits.get())
    };
    if conditions.is_empty() && is_said && is_done().unwrap_or(false) {
        let mut html = String::new();
        if html::write(&first.dom.borrow(), first.body, None, &mut html).is_some() {
            return Ok(Screen {
                html,
                title,
                needs_script: false,
                conditions,
            });
        }
    }
    if !is_adopted(script, place, &html)? {
        return asks("a page that isn't read as it was written");
    }
    Ok(Screen {
        html,
        title,
        needs_script: true,
        conditions,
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
