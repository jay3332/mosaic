//! Routes: which component a path shows.

use std::rc::Rc;

use mosaic_base::{Span, Symbol};
use mosaic_ir::CompId;
use mosaic_scene::Str;

use super::{Runtime, Warning};
use crate::plan::{Part, Quick, UsePlan};
use crate::value::View;
use crate::views::Made;
use crate::{Trap, Value};

/// A route, ready to be shown.
pub(super) struct Route {
    usage: Rc<UsePlan>,
    /// The parameters of its pattern, in the order of the properties of the component.
    names: Vec<Symbol>,
}

impl Runtime {
    /// The view for a path: that of the first route that matches. The same route with other parameters is the same component, which keeps its
    /// state. For any other path it is a value that isn't a view, and a slot shows nothing for it.
    pub(crate) fn route_view(&mut self, path: &str) -> Value {
        let program = self.program.clone();
        let routes = program.app.iter().flat_map(|app| &app.routes);
        let found = routes.enumerate().find_map(|(at, route)| {
            let mut places = route.places.iter().enumerate();
            let (item, found) = places.find_map(|(i, place)| Some((i, matches(place, path)?)))?;
            Some((at, route, item, found))
        });
        let Some((at, shown, item, found)) = found else {
            let warning = Warning {
                message: format!("no `route` matches {path:?}"),
                span: Span::default(),
            };
            if !self.warnings.contains(&warning) {
                self.warn(warning);
            }
            return Value::Void;
        };
        while self.routes.len() <= at {
            self.routes.push(None);
        }
        let route = self.routes[at]
            .get_or_insert_with(|| Rc::new(Route::new(&program, shown.comp)))
            .clone();
        let value = |name: &Symbol| {
            let found = found.iter().find(|(n, _)| *n == name.as_str());
            Value::Str(found.map_or_else(|| Str::new(""), |(_, value)| Str::new(value)))
        };
        let given = match shown.is_many {
            // The number of the item comes before the names.
            true => {
                let names = route.names.iter().skip(1).map(value);
                [Value::Int(item as i64)].into_iter().chain(names).collect()
            }
            false => route.names.iter().map(value).collect(),
        };
        Value::View(Rc::new(View::Comp(Rc::new(Made {
            usage: route.usage.clone(),
            scope: None,
            given,
        }))))
    }

    /// An app without windows has one that shows its current route.
    pub(super) fn open_router(&mut self) -> Result<(), Trap> {
        let program = self.program.clone();
        let router = program
            .comps
            .iter_enumerated()
            .find(|(_, comp)| comp.name.as_str() == "Router");
        match router {
            Some((router, _)) => drop(self.open(router, Vec::new())),
            None => {
                let message = "the `app` has no window, and nothing that shows its routes";
                return Err(Trap::new(crate::Code::Unsupported, message));
            }
        }
        Ok(())
    }
}

impl Route {
    fn new(program: &mosaic_ir::Program, comp: CompId) -> Self {
        let decl = &program.comps[comp];
        let part = |at: usize| Part {
            code: Quick::Given(at as u16),
            at: Part::GIVEN,
            waits: false,
        };
        let props = decl
            .props
            .iter()
            .enumerate()
            .map(|(at, prop)| (prop.cell, part(at)))
            .collect();
        let usage = UsePlan {
            comp,
            props,
            handlers: Vec::new(),
            outer: None,
            given: decl.props.len() as u16,
            span: decl.span,
        };
        Self {
            usage: Rc::new(usage),
            names: decl
                .props
                .iter()
                .map(|prop| decl.cells[prop.cell].name)
                .collect(),
        }
    }
}

/// The parameters of a pattern such as `/notes/:id` or `/files/*path`, if a path matches it.
fn matches<'p>(pattern: &'p str, path: &str) -> Option<Vec<(&'p str, String)>> {
    let path = path.split(['?', '#']).next().unwrap_or("");
    let parts = |text: &'_ str| -> Vec<String> {
        text.split('/')
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let path = parts(path);
    let mut rest = &path[..];
    let mut found = Vec::new();
    for part in pattern.split('/').filter(|part| !part.is_empty()) {
        if let Some(name) = part.strip_prefix('*') {
            let all: Vec<String> = rest.iter().map(|part| decode(part)).collect();
            found.push((name, all.join("/")));
            return Some(found);
        }
        let (first, after) = rest.split_first()?;
        rest = after;
        match part.strip_prefix(':') {
            Some(name) => found.push((name, decode(first))),
            None if decode(first) == decode(part) => {}
            None => return None,
        }
    }
    rest.is_empty().then_some(found)
}

/// Text with `%20` and the like. What isn't valid stays as it is.
fn decode(text: &str) -> String {
    let digit = |byte: Option<&u8>| byte.and_then(|b| char::from(*b).to_digit(16));
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if let (b'%', Some(high), Some(low)) = (
            bytes[at],
            digit(bytes.get(at + 1)),
            digit(bytes.get(at + 2)),
        ) {
            out.push((high * 16 + low) as u8);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::matches;

    fn found(pattern: &str, path: &str) -> Option<String> {
        matches(pattern, path).map(|found| {
            found
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join(" ")
        })
    }

    #[test]
    fn patterns() {
        assert_eq!(found("/", "/").as_deref(), Some(""));
        assert_eq!(found("/", "/a"), None);
        assert_eq!(found("/notes/:id", "/notes/12").as_deref(), Some("id=12"));
        assert_eq!(
            found("/notes/:id", "/notes/a%20b%2Fc?x=1").as_deref(),
            Some("id=a b/c")
        );
        assert_eq!(found("/notes/:id", "/notes"), None);
        assert_eq!(found("/notes/:id", "/notes/1/2"), None);
        assert_eq!(found("/files/*path", "/files").as_deref(), Some("path="));
        assert_eq!(
            found("/files/*path", "/files/a/b%25").as_deref(),
            Some("path=a/b%")
        );
        assert_eq!(found("/*rest", "/").as_deref(), Some("rest="));
        assert_eq!(found("/%zz", "/%zz").as_deref(), Some(""));
        // Values that a `for` has put in: their signs mean nothing.
        assert_eq!(found("/%3Aa", "/:a").as_deref(), Some(""));
        assert_eq!(found("/%3Aa", "/b"), None);
        assert_eq!(found("/100%25/%2A", "/100%25/*").as_deref(), Some(""));
    }
}
