//! What the components of a page say about it, which a running page has no use for.

use mosaic_base::Symbol;
use mosaic_ir::PageFact;

use super::run::{Browser, Result, Wait};
use super::value::{Kind, V};
use super::{made, with_room};
use crate::js::Script;

/// A fact about a page.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Told {
    Text(String),
    Is(bool),
    Texts(Vec<String>),
}

/// Runs a script made with `Options::tells_facts` until its views are there, and gives what they say about the page at `place`. What can't be known before
/// the program runs in a browser isn't in the list, so a page says nothing rather than something wrong.
///
/// # Errors
/// As in [`super::show`].
pub fn facts(script: &Script, place: &str) -> std::result::Result<Vec<(PageFact, Told)>, Wait> {
    with_room(script, place, |browser| {
        let said = said(browser)?;
        let unknown = browser.named("unknown")?;
        let known = PageFact::ALL.into_iter().filter_map(|fact| {
            // The innermost that is known counts, as for titles.
            let mut reads = said.iter().filter(|said| said.fact == fact);
            let value = reads.find_map(|said| match browser.call(&said.read, Vec::new()) {
                Ok(value) if value.is(&unknown) => None,
                value => Some(value.ok()),
            })??;
            Some((fact, told(browser, &value).ok()??))
        });
        Ok(known.collect())
    })
}

struct Said<'a> {
    /// Where the component is in the tree.
    place: Vec<i64>,
    fact: PageFact,
    /// A function for the value.
    read: V<'a>,
}

/// All that is said, the last in the order of the tree first.
fn said<'a>(browser: &Browser<'a>) -> Result<'a, Vec<Said<'a>>> {
    let root = made(browser)?;
    let body = browser.node(browser.body);
    browser.call(&browser.named("placeNodes")?, vec![root, body, V::Null])?;
    let (top, place_in) = (browser.named("top")?, browser.named("placeInTree")?);
    let all = browser.get(&browser.named("titles")?, Symbol::new("_all"))?;
    let mut said = Vec::new();
    for one in browser.items(&all)? {
        let one = browser.items(&one)?;
        let [owner, fact] = one.as_slice() else {
            continue;
        };
        let fact = browser.items(fact)?;
        let [name, read] = fact.as_slice() else {
            continue;
        };
        let place = browser.call(&place_in, vec![owner.clone(), top.clone()])?;
        // It was there for a moment only.
        if !matches!(place.kind(), Some(Kind::List(_))) {
            continue;
        }
        let place = browser.items(&place)?;
        if let Some(fact) = PageFact::named(&browser.text(name)?) {
            let place = place.iter().filter_map(V::number).map(|at| at as i64);
            said.push(Said {
                place: place.collect(),
                fact,
                read: read.clone(),
            });
        }
    }
    said.sort_by(|a, b| b.place.cmp(&a.place));
    Ok(said)
}

fn told<'a>(browser: &Browser<'a>, value: &V<'a>) -> Result<'a, Option<Told>> {
    let value = browser.seen(value)?;
    Ok(match &value {
        V::Bool(is) => Some(Told::Is(*is)),
        V::Str(text) => Some(Told::Text(text.to_string())),
        V::Obj(o) if matches!(o.kind, Kind::List(_)) => {
            let mut texts = Vec::new();
            for item in browser.items(&value)? {
                texts.push(browser.text(&browser.seen(&item)?)?.to_string());
            }
            Some(Told::Texts(texts))
        }
        _ => None,
    })
}
