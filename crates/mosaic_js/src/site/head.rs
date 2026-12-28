//! What a page says about itself, for search engines and wherever people link to it.

use mosaic_base::json::Json;
use mosaic_ir::{CompId, PageFact, Program};

use super::address;
use crate::code::view::html::{attribute, escaped};
use crate::code::view::start::written_facts;
use crate::first::Told;

/// What the components of a page say with `page(…)`. The title is part of its first screen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Said {
    pub description: Option<String>,
    /// The address of the picture as the program has it.
    picture: Option<String>,
    pub is_listed: bool,
    /// JSON.
    about: Option<String>,
    also: Vec<String>,
}

impl Default for Said {
    fn default() -> Self {
        Self {
            description: None,
            picture: None,
            is_listed: true,
            about: None,
            also: Vec::new(),
        }
    }
}

impl Said {
    /// From what the components of a page have told.
    pub fn told(facts: Vec<(PageFact, Told)>) -> Self {
        let mut said = Self::default();
        for (fact, told) in facts {
            match (fact, told) {
                (PageFact::Description, Told::Text(text)) if !text.is_empty() => {
                    said.description = Some(text);
                }
                (PageFact::Picture, Told::Text(address)) => said.picture = Some(address),
                (PageFact::Listed, Told::Is(is_listed)) => said.is_listed = is_listed,
                (PageFact::About, Told::Text(json)) => said.about = Some(json),
                (PageFact::Also, Told::Texts(addresses)) => said.also = addresses,
                _ => {}
            }
        }
        said
    }

    /// What the source says without being run, for a page that only the browser can make.
    pub fn written(program: &Program, comps: &[CompId]) -> Self {
        let (description, is_listed) = written_facts(program, comps);
        Self {
            description,
            is_listed,
            ..Self::default()
        }
    }
}

/// Where a page is, as far as its head has to know.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Where<'a> {
    /// The site without a `/` at the end, if the program says where it is.
    pub site: Option<&'a str>,
    /// What stands before the addresses of the program on its server, without a `/` at the end.
    pub home: &'a str,
    /// The address of the page in the program. A page for all other places has none.
    pub page: Option<&'a str>,
}

impl Where<'_> {
    /// The whole address of something that the program shows, if that can be told.
    fn whole(&self, address: &str) -> Option<String> {
        let is_whole = ["https://", "http://"];
        if is_whole.iter().any(|start| address.starts_with(start)) {
            return Some(address.to_owned());
        }
        // Bytes that stand in the address itself are no file.
        if address.starts_with("data:") {
            return None;
        }
        let slash = if address.starts_with('/') { "" } else { "/" };
        let site = self.site?;
        Some(format!("{site}{slash}{}", address::completed(address)))
    }

    /// The whole address of the page.
    pub fn canonical(&self) -> Option<String> {
        Some(format!("{}{}", self.site?, self.page?))
    }
}

/// The tags for all of it but the title and the description, which stand in every page.
pub(crate) fn tags(said: &Said, title: &str, at: Where<'_>) -> String {
    let mut out = String::new();
    if !said.is_listed {
        out.push_str(NOT_LISTED);
    }
    for also in &said.also {
        other_form(&mut out, also, at.home);
    }
    let canonical = at.canonical();
    if let Some(address) = &canonical {
        link_to_itself(&mut out, address);
        preview(&mut out, said, title, address, at);
    }
    if let Some(about) = &said.about
        && let Some(about) = structured(about, said, title, canonical.as_deref(), at)
    {
        // `</script>` in a text would end it.
        let about = about.to_string().replace('<', "\\u003c");
        out.extend(["<script type=application/ld+json>", &about, "</script>"]);
    }
    out
}

/// Search engines leave the page out.
pub(crate) const NOT_LISTED: &str = "<meta name=robots content=noindex>";

/// `<link rel=canonical>`: which of the addresses of a page counts.
pub(crate) fn link_to_itself(out: &mut String, address: &str) {
    out.push_str("<link rel=canonical");
    attribute(out, "href", address);
    out.push('>');
}

/// `<link rel=alternate>`, with the kind of the file by its ending.
fn other_form(out: &mut String, address: &str, home: &str) {
    let path = address.split(['?', '#']).next().unwrap_or(address);
    let ending = path.rsplit_once('.').map_or("", |(_, ending)| ending);
    let kind = match ending {
        "xml" => "application/atom+xml",
        "md" => "text/markdown",
        "json" => "application/json",
        "txt" => "text/plain",
        "pdf" => "application/pdf",
        _ => "",
    };
    out.push_str("<link rel=alternate");
    if !kind.is_empty() {
        attribute(out, "type", kind);
    }
    let home = if address.starts_with('/') { home } else { "" };
    let address = format!("{home}{}", address::completed(address));
    attribute(out, "href", &address);
    out.push('>');
}

/// What is shown where people link to the page.
fn preview(out: &mut String, said: &Said, title: &str, address: &str, at: Where<'_>) {
    let is_article = said.about.as_deref().is_some_and(is_article);
    let kind = if is_article { "article" } else { "website" };
    let picture = said.picture.as_deref();
    let picture = picture.and_then(|picture| at.whole(picture));
    let has_picture = picture.is_some();
    let facts = [
        ("og:type", Some(kind)),
        ("og:url", Some(address)),
        ("og:title", Some(title)),
        ("og:description", said.description.as_deref()),
        ("og:image", picture.as_deref()),
    ];
    for (name, value) in facts {
        if let Some(value) = value {
            out.push_str("<meta");
            attribute(out, "property", name);
            attribute(out, "content", value);
            out.push('>');
        }
    }
    if has_picture {
        out.push_str("<meta name=twitter:card content=summary_large_image>");
    }
}

fn is_article(about: &str) -> bool {
    let about = Json::parse(about).unwrap_or_default();
    let kind = about.get("@type").and_then(Json::as_str);
    kind.is_some_and(|kind| kind.ends_with("Article") || kind == "BlogPosting")
}

/// Structured data with what the page says anyway, where the program hasn't said something else. `None` if there is nothing.
fn structured(
    about: &str,
    said: &Said,
    title: &str,
    address: Option<&str>,
    at: Where<'_>,
) -> Option<Json> {
    let name = if is_article(about) {
        "headline"
    } else {
        "name"
    };
    let mut fields = match Json::parse(about).ok()? {
        Json::Obj(fields) => fields,
        // Several things, each with everything about it.
        all @ Json::Arr(_) => return Some(all),
        _ => return None,
    };
    let picture = said.picture.as_deref();
    let more = [
        (name, Some(title.to_owned())),
        ("description", said.description.clone()),
        ("image", picture.and_then(|picture| at.whole(picture))),
        ("url", address.map(str::to_owned)),
    ];
    let has = |fields: &[(String, Json)], name: &str| fields.iter().any(|(own, _)| own == name);
    if !has(&fields, "@context") {
        let context = ("@context".to_owned(), Json::from("https://schema.org"));
        fields.insert(0, context);
    }
    for (name, value) in more {
        if let Some(value) = value.filter(|_| !has(&fields, name)) {
            fields.push((name.to_owned(), Json::Str(value)));
        }
    }
    Some(Json::Obj(fields))
}

/// The title and the description as they stand in every page.
pub(crate) fn named(title: &str, description: Option<&str>) -> String {
    let mut out = format!("<title>{}</title>", escaped(title, false));
    if let Some(text) = description {
        out.push_str("<meta name=description");
        attribute(&mut out, "content", text);
        out.push('>');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Where<'_> = Where {
        site: Some("https://ana.example/docs"),
        home: "/docs",
        page: Some("/rice/"),
    };

    #[test]
    fn a_page_says_where_it_is() {
        let said = Said {
            description: Some("Wash it \"first\"".to_owned()),
            picture: Some("assets/a b.png".to_owned()),
            also: vec!["/feed.xml".to_owned()],
            ..Said::default()
        };
        assert_eq!(
            tags(&said, "Rice", AT),
            "<link rel=alternate type=application/atom+xml href=/docs/feed.xml>\
             <link rel=canonical href=\"https://ana.example/docs/rice/\">\
             <meta property=og:type content=website>\
             <meta property=og:url content=\"https://ana.example/docs/rice/\">\
             <meta property=og:title content=Rice>\
             <meta property=og:description content=\"Wash it &quot;first&quot;\">\
             <meta property=og:image content=https://ana.example/docs/assets/a%20b.png>\
             <meta name=twitter:card content=summary_large_image>"
        );
    }

    #[test]
    fn without_a_site_nothing_has_a_whole_address() {
        let said = Said {
            picture: Some("assets/a.png".to_owned()),
            is_listed: false,
            ..Said::default()
        };
        let at = Where { site: None, ..AT };
        assert_eq!(tags(&said, "Rice", at), NOT_LISTED);
    }

    #[test]
    fn structured_data_gets_what_the_page_says() {
        let said = Said {
            about: Some("{\"@type\":\"BlogPosting\",\"url\":\"/own\"}".to_owned()),
            ..Said::default()
        };
        let found = tags(&said, "</script>", AT);
        let about = "<script type=application/ld+json>{\"@context\":\"https://schema.org\",\"@type\":\"BlogPosting\",\"url\":\"/own\",\
             \"headline\":\"\\u003c/script>\"}</script>";
        assert!(found.ends_with(about), "{found}");
        assert!(
            found.contains("<meta property=og:type content=article>"),
            "{found}"
        );
        let nothing = Said {
            about: Some("null".to_owned()),
            ..Said::default()
        };
        assert!(!tags(&nothing, "Rice", AT).contains("ld+json"));
    }
}
