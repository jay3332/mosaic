//! Links to addresses that lead nowhere.

use mosaic_abi::Address;
use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{FuncId, ServiceId};
use mosaic_syntax::ast::{self, StmtKind, StrPart};

use super::Body;
use super::infer::Given;
use crate::apps::Link;

/// Where an address is used.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Leads {
    /// A link, to a place in the program or outside of it.
    Anywhere,
    /// `window.open_url`, which doesn't show the program itself.
    Outside,
    /// `Redirect`, which shows another place of the program.
    Inside,
    /// `to` of a message of the system, which does the same after a click.
    Message,
}

/// Hardly anywhere more are shown.
const MOST_BUTTONS: usize = 3;

/// Ends of names that look like those of sites and are files.
const FILES: [&str; 9] = [
    "html", "htm", "php", "pdf", "txt", "png", "jpg", "json", "aspx",
];

impl<'a> Body<'_, 'a> {
    /// `notifications.ask()` without anything was once the question for permission. True if it is that, and was reported.
    pub(super) fn asks_for_permission(
        &mut self,
        service: ServiceId,
        func: FuncId,
        given: Given<'a>,
    ) -> bool {
        let is_it = given.args.is_empty()
            && given.children.is_none()
            && self.is_about_messages(service)
            && self.c.sig(func).name == "ask";
        if is_it {
            self.report(
                Diagnostic::error(
                    "notification.request",
                    given.span,
                    "`ask` shows a message with buttons, and has nothing to show here",
                )
                .note("`request` asks the person whether the program may show messages")
                .fix(
                    FixStatus::Likely,
                    "use `request`".to_owned(),
                    given.name,
                    "request",
                ),
            );
        }
        is_it
    }

    fn is_about_messages(&self, service: ServiceId) -> bool {
        let service = &self.c.program.services[service];
        service.name == "notifications" && self.c.project.is_std(service.span.file)
    }

    /// Looks at the place and the buttons of a message.
    pub(super) fn message_given(&mut self, service: ServiceId, given: Given<'a>) {
        if !self.is_about_messages(service) {
            return;
        }
        for arg in given.args {
            let ast::ArgKind::Value {
                name: Some(name),
                value,
                ..
            } = &arg.kind
            else {
                continue;
            };
            match (name.name.as_str(), &value.kind) {
                ("to", _) => self.address(value, Leads::Message),
                ("buttons", ast::ExprKind::List(all)) if all.len() > MOST_BUTTONS => {
                    let count = all.len();
                    self.report(
                        Diagnostic::error(
                            "notification.buttons",
                            all[MOST_BUTTONS].span,
                            format!("a message has at most {MOST_BUTTONS} buttons, and this one has {count}"),
                        )
                        .note("a click on the message opens its `to`, and that page has room for more"),
                    );
                }
                _ => {}
            }
        }
    }

    /// Looks at the address that `window.open_url` is given.
    pub(super) fn address_given(&mut self, service: ServiceId, func: FuncId, given: Given<'a>) {
        let service = &self.c.program.services[service];
        if service.name == "window"
            && self.c.project.is_std(service.span.file)
            && self.c.sig(func).name == "open_url"
            && let [arg] = given.args
            && let ast::ArgKind::Value { value, .. } = &arg.kind
        {
            self.address(value, Leads::Outside);
        }
    }

    /// Warns about an address that is written out and that no target follows.
    pub(super) fn address(&mut self, value: &'a ast::Expr, leads: Leads) {
        match &value.kind {
            ast::ExprKind::Paren(inner) => self.address(inner, leads),
            ast::ExprKind::Binary(ast::BinaryOp::Coalesce, _, b) => self.address(b, leads),
            ast::ExprKind::If(choice) => {
                self.address_in(&choice.then, leads);
                if let Some(block) = &choice.or_else {
                    self.address_in(block, leads);
                }
            }
            ast::ExprKind::Str(parts) => {
                let (text, is_whole) = match &parts[..] {
                    [StrPart::Text(text)] => (text, true),
                    [StrPart::Text(text), ..] => (text, false),
                    _ => return,
                };
                self.written_address(text, is_whole, value.span, leads);
            }
            _ => {}
        }
    }

    fn address_in(&mut self, block: &'a ast::Block, leads: Leads) {
        if let [stmt] = &block.stmts[..]
            && let StmtKind::Expr(value) = &stmt.kind
        {
            self.address(value, leads);
        }
    }

    /// `text` is the address, or what it begins with.
    fn written_address(&mut self, text: &str, is_whole: bool, span: Span, leads: Leads) {
        let is_inside = matches!(Address::read(text), Some(Address::Inside(_)));
        let is_page = is_inside && !text.trim_start().starts_with('#');
        if is_whole && is_page && leads != Leads::Outside && !self.c.project.is_std(span.file) {
            let address = text.to_owned();
            self.c.apps.links.push(Link { address, span });
        }
        if matches!(leads, Leads::Inside | Leads::Message) {
            // Anything else is relative to the place that is shown, as for the router.
            if is_outside(text) {
                let shown = self.c.text(span);
                let (who, note) = match leads {
                    Leads::Message => (
                        "a message",
                        "`window.open_url` opens an address in the browser",
                    ),
                    _ => (
                        "`Redirect`",
                        "a `Link` can lead there, and so can the server that has the pages",
                    ),
                };
                let message = format!(
                    "`{shown}` is outside of the program, and {who} only leads to its places"
                );
                self.report(Diagnostic::warning("link.nowhere", span, message).note(note));
                return;
            }
            if leads == Leads::Inside {
                return;
            }
        }
        // Without an address there is no link.
        if text.trim().is_empty() || !leads_nowhere(text, is_whole, leads) {
            return;
        }
        let shown = self.c.text(span);
        let message = match leads {
            Leads::Outside if is_inside => {
                format!("`{shown}` is a place in the program, and `open_url` opens what is outside")
            }
            _ => format!("`{shown}` leads nowhere"),
        };
        let mut diagnostic = Diagnostic::warning("link.nowhere", span, message);
        let better = match is_inside {
            true => None,
            false => what_is_meant(text).filter(|better| {
                let found = Address::read(better);
                match leads {
                    Leads::Anywhere | Leads::Inside | Leads::Message => found.is_some(),
                    Leads::Outside => matches!(found, Some(Address::Outside(_))),
                }
            }),
        };
        diagnostic = diagnostic.note(match leads {
            Leads::Outside if is_inside => "`router.push(…)` shows a place in the program",
            _ if text.trim().starts_with('#') || is_script(text) => {
                "a `Button` with `on click` does something without leading anywhere"
            }
            Leads::Outside => {
                "an address outside begins with `https:`, `http:`, `mailto:`, `tel:` or `sms:`"
            }
            Leads::Anywhere | Leads::Inside | Leads::Message => {
                "a place in the program begins with `/`, and an address outside with `https:`, `http:`, `mailto:`, `tel:` or `sms:`"
            }
        });
        // Only where the text stands as it is, without escapes.
        let start = Span::new(
            span.file,
            span.start + 1,
            span.start + 1 + text.len() as u32,
        );
        if let Some(better) = better
            && shown.starts_with('"')
            && self.c.text(start) == text
        {
            let title = match is_whole {
                true => format!("write `\"{better}\"`"),
                false => format!("begin with `{better}`"),
            };
            diagnostic = diagnostic.fix(FixStatus::Likely, title, start, better);
        }
        self.report(diagnostic);
    }
}

/// Whether no target follows an address that begins with `text`, whatever comes after it.
fn leads_nowhere(text: &str, is_whole: bool, leads: Leads) -> bool {
    match (Address::read(text), leads) {
        (Some(Address::Outside(_)), _)
        | (Some(Address::Inside(_)), Leads::Anywhere | Leads::Inside | Leads::Message) => {
            return false;
        }
        (Some(Address::Inside(_)), Leads::Outside) => return true,
        (None, _) if is_whole => return true,
        (None, _) => {}
    }
    let text = text.trim_start_matches(' ');
    // `"https$rest"` and `"$scheme:"` can become an address, and so can `"/"` with something after it.
    let can_be_scheme = text.chars().all(|c| c.is_ascii_alphabetic());
    let is_known = text.split_once(':').is_some_and(|(scheme, rest)| {
        rest.is_empty() && Address::read(&format!("{scheme}:x")).is_some()
    });
    !(can_be_scheme || is_known)
}

/// Whether an address that begins with `text` is one of those that the system opens: it begins with `https:`, or with another scheme that links can have.
fn is_outside(text: &str) -> bool {
    let scheme = text.split_once(':').map(|(scheme, _)| scheme);
    scheme.is_some_and(|scheme| Address::is_outside(&format!("{scheme}:x")))
}

fn is_script(text: &str) -> bool {
    text.trim_start()
        .get(..11)
        .is_some_and(|start| start.eq_ignore_ascii_case("javascript:"))
}

/// The address that somebody most likely means.
fn what_is_meant(text: &str) -> Option<String> {
    let text = text.trim();
    if text.contains(char::is_control) || text.starts_with(['#', '\\', '-']) {
        return None;
    }
    if let Some(rest) = text.strip_prefix("//") {
        return Some(format!("https://{rest}"));
    }
    let path = text.trim_start_matches("../").trim_start_matches("./");
    if path != text || text.starts_with('?') {
        return Some(format!("/{path}"));
    }
    let site = text.split(['/', '?', '#']).next().unwrap_or(text);
    let (host, port) = site.split_once(':').unwrap_or((site, ""));
    let is_port = port.chars().all(|c| c.is_ascii_digit());
    if host == "localhost" && is_port {
        return Some(format!("http://{text}"));
    }
    if !is_port || text.contains(' ') {
        return None;
    }
    let end = host.rsplit_once('.').map(|(_, end)| end);
    let is_site = end.is_some_and(|end| {
        end.len() >= 2 && end.chars().all(char::is_alphabetic) && !FILES.contains(&end)
    });
    match () {
        () if is_site && host.contains('@') => Some(format!("mailto:{text}")),
        () if is_site => Some(format!("https://{text}")),
        () if !site.contains(':') => Some(format!("/{text}")),
        () => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Leads, leads_nowhere, what_is_meant};

    #[test]
    fn what_somebody_means() {
        for (text, better) in [
            ("about", Some("/about")),
            ("about/team?a=1", Some("/about/team?a=1")),
            ("./about", Some("/about")),
            ("../../about", Some("/about")),
            ("?page=2", Some("/?page=2")),
            ("index.html", Some("/index.html")),
            ("example.org", Some("https://example.org")),
            ("www.example.org/a", Some("https://www.example.org/a")),
            ("example.org:8080/a", Some("https://example.org:8080/a")),
            ("//example.org", Some("https://example.org")),
            ("someone@example.org", Some("mailto:someone@example.org")),
            ("localhost:3000", Some("http://localhost:3000")),
            ("#", None),
            ("#top", None),
            ("javascript:alert(1)", None),
            ("ftp://example.org", None),
            ("file:///a", None),
            ("two words", None),
        ] {
            assert_eq!(what_is_meant(text).as_deref(), better, "{text}");
        }
    }

    #[test]
    fn beginnings_of_addresses() {
        let nowhere = |text| leads_nowhere(text, false, Leads::Anywhere);
        for text in [
            "/notes/", "/", "https://", "https:", "http", "h", "mailto:", " /a",
        ] {
            assert!(!nowhere(text), "{text}");
        }
        for text in ["notes/", "#", "//", "javascript:", "ftp://", "www.", "./"] {
            assert!(nowhere(text), "{text}");
        }
    }
}
