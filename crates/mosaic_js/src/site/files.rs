//! Files beside the pages, for search engines, and pages that only send people to another one.

use std::fmt::Write as _;

use mosaic_base::Span;
use mosaic_ir::{CompId, CompUse, Program, Route, View};

use super::address;
use super::pages::{Places, Shown};
use crate::code::view::html::{attribute, escaped};

/// `Redirect` of the standard library.
const REDIRECT: &str = "ui.basics.Redirect";

/// Whether a route shows nothing but `Redirect`. Another component may do more before it leads on.
pub(crate) fn only_redirects(program: &Program, route: &Route) -> bool {
    way_to_redirect(program, route).is_some()
}

/// Where the components stand that a route shows, from the page to `Redirect`, if it shows nothing else.
pub(crate) fn way_to_redirect(program: &Program, route: &Route) -> Option<Vec<Span>> {
    let mut comp = route.comp;
    let mut way = Vec::new();
    // The page of a route, one of its item, and `Redirect`.
    for _ in 0..4 {
        if program.comps[comp].path.as_str() == REDIRECT {
            return Some(way);
        }
        let inner = only_view(program, comp)?;
        way.push(inner.span);
        comp = inner.comp;
    }
    None
}

/// The component that is the only thing in another one, which does nothing itself.
fn only_view(program: &Program, comp: CompId) -> Option<&CompUse> {
    let of = &program.comps[comp];
    if !(of.mounts.is_empty() && of.watches.is_empty() && of.page.is_empty()) {
        return None;
    }
    let mut views = of.blocks.iter().flat_map(|block| &block.views);
    match (views.next(), views.next()) {
        (Some(View::Comp(usage)), None) => Some(usage),
        _ => None,
    }
}

/// `<meta http-equiv=refresh>`: browsers go to the address by themselves, without a script.
pub(crate) fn sends_to(out: &mut String, address: &str) {
    out.push_str("<meta http-equiv=refresh");
    let address = address::completed(address);
    attribute(out, "content", &format!("0;url={address}"));
    out.push('>');
}

pub(crate) fn link(address: &str, text: &str) -> String {
    let mut out = "<a".to_owned();
    attribute(&mut out, "href", &address::completed(address));
    let _ = write!(out, ">{}</a>", escaped(text, false));
    out
}

/// How many addresses a map may have.
const MOST: usize = 50_000;

/// `sitemap.xml` with the pages that search engines may list, and `robots.txt`, which says where it is. Both need to know where the site is.
pub(crate) fn about_the_site(
    places: &Places<'_>,
    pages: &[Shown<'_>],
    program: &Program,
) -> Vec<(String, String)> {
    let Some(site) = places.site else {
        return Vec::new();
    };
    let routes = program.app.iter().flat_map(|app| &app.routes);
    // Without a route for it, the first page is there for the script only.
    let has_home = places.fixed.len() == 1
        || routes
            .clone()
            .any(|route| address::fits(&route.pattern, "/"))
        || routes
            .flat_map(|route| &route.places)
            .any(|place| place == "/");
    let listed = pages.iter().filter(|page| {
        page.said.is_listed && page.goes_to.is_none() && (has_home || page.place != "/")
    });
    let listed: Vec<String> = listed
        .map(|page| format!("{site}{}", address::of_page(page.place)))
        .collect();
    let mut files = maps(site, &listed);
    // Only the one at the root of a server counts.
    let host = site.split_once("://").map_or(site, |(_, host)| host);
    if !host.contains('/') {
        let text = format!("User-agent: *\nAllow: /\n\nSitemap: {site}/sitemap.xml\n");
        files.push(("robots.txt".to_owned(), text));
    }
    files
}

/// One map, or several with a list of them.
fn maps(site: &str, listed: &[String]) -> Vec<(String, String)> {
    let map = "sitemap.xml".to_owned();
    if listed.len() <= MOST {
        return vec![(map, list("urlset", "url", listed))];
    }
    let mut files = Vec::new();
    let mut parts = Vec::new();
    for (i, part) in listed.chunks(MOST).enumerate() {
        let name = format!("sitemap-{}.xml", i + 1);
        parts.push(format!("{site}/{name}"));
        files.push((name, list("urlset", "url", part)));
    }
    files.push((map, list("sitemapindex", "sitemap", &parts)));
    files
}

fn list(all: &str, one: &str, addresses: &[String]) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<{all} xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n"
    );
    for address in addresses {
        // Other signs that XML has a meaning for are written in another way in addresses.
        let address = address.replace('&', "&amp;").replace('\'', "&apos;");
        let _ = writeln!(out, "<{one}><loc>{address}</loc></{one}>");
    }
    let _ = writeln!(out, "</{all}>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_map_is_several() {
        let listed: Vec<String> = (0..=MOST)
            .map(|i| format!("https://a.example/{i}/"))
            .collect();
        let files = maps("https://a.example", &listed);
        let names: Vec<&str> = files.iter().map(|(name, _)| &**name).collect();
        assert_eq!(names, ["sitemap-1.xml", "sitemap-2.xml", "sitemap.xml"]);
        assert!(
            files[1]
                .1
                .contains("<url><loc>https://a.example/50000/</loc></url>")
        );
        assert!(
            files[2]
                .1
                .contains("<sitemap><loc>https://a.example/sitemap-2.xml</loc></sitemap>")
        );
        let one = maps("https://a.example", &["https://a.example/r&b/".to_owned()]);
        assert_eq!(
            one[0].1,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n\
             <url><loc>https://a.example/r&amp;b/</loc></url>\n</urlset>\n"
        );
    }
}
