//! What the script of a page is there for: `mosaic build --explain-size`, and the answer to `--max-script` when it is larger than that.

use std::fmt::Write;

use mosaic_base::json::Json;
use mosaic_base::{SourceMap, Span, obj};
use mosaic_js::{Need, Share};
use mosaic_package::read_size;

use super::parts::CORE;
use super::spare::Spare;
use super::{Part, size};
use crate::answer::Failure;
use crate::style::{Style, printable, table};
use crate::workspace::Workspace;

/// How many reasons people see. All are in the JSON.
const SHOWN: usize = 8;

/// What of the runtime belongs to no use of it.
const REST: &str = "what all programs have";

/// How many places somebody sees for each part of the runtime.
const PLACES: usize = 2;

/// Why there is a script, or a part of one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reason {
    /// What needs it: "the state `count`".
    pub what: String,
    /// `src/main.mos:3:3`, if it is known.
    pub place: Option<String>,
    /// What it does, if that doesn't go without saying.
    pub why: String,
}

impl Reason {
    fn of(need: &Need, sources: &SourceMap) -> Self {
        Self {
            what: need.what.clone(),
            place: (need.at != Span::default()).then(|| sources.locate(need.at)),
            why: need.why.clone(),
        }
    }

    /// All of them, in the same order.
    pub(super) fn all(needs: &[Need], sources: &SourceMap) -> Vec<Self> {
        needs.iter().map(|need| Self::of(need, sources)).collect()
    }

    /// ``the state `count` in src/main.mos:3:3``
    pub(super) fn text(&self) -> String {
        let mut out = self.what.clone();
        if let Some(place) = &self.place {
            let _ = write!(out, " in {place}");
        }
        if !self.why.is_empty() {
            let _ = write!(out, " {}", self.why);
        }
        out
    }

    pub(super) fn json(&self) -> Json {
        obj! {
            "what" => self.what.as_str(),
            "place" => self.place.clone().map_or(Json::Null, Json::from),
            "why" => self.why.as_str(),
        }
    }
}

/// Something that the runtime does for a program.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Used {
    /// For people: "layers".
    pub name: &'static str,
    /// How many bytes smaller the script would be without it.
    pub size: u64,
    /// The same after compression.
    pub compressed: u64,
    /// Who asks for it, the program itself before the library.
    pub by: Vec<Reason>,
}

/// What there is to say about the script of a page.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct About {
    /// Its size in bytes.
    pub size: u64,
    /// The same after compression.
    pub compressed: u64,
    /// Why there is one at all, the nearest first.
    pub needs: Vec<Reason>,
    /// What the runtime in it does, the largest first.
    pub runtime: Vec<Used>,
    /// How many bytes the runtime has besides, for what all programs need and what several of these share.
    pub rest: u64,
    /// What one word in the program would leave out.
    pub spare: Option<Spare>,
}

/// How many bytes a server sends for a text that it has compressed as well as it can.
pub(super) fn compressed(text: &str) -> usize {
    let how = brotli::enc::BrotliEncoderParams {
        quality: 11,
        size_hint: text.len(),
        ..Default::default()
    };
    let mut out = Vec::new();
    match brotli::BrotliCompress(&mut text.as_bytes(), &mut out, &how) {
        Ok(_) => out.len(),
        Err(_) => text.len(),
    }
}

impl About {
    pub(super) fn new(
        script: &str,
        needs: &[Need],
        shares: &[Share],
        parts: &[Part],
        sources: &SourceMap,
    ) -> Self {
        let core = parts.iter().filter(|part| part.name == CORE);
        let core: u64 = core.map(|part| part.size).sum();
        let known: u64 = shares.iter().map(|share| share.size as u64).sum();
        let runtime = shares.iter().map(|share| Used {
            name: share.name,
            size: share.size as u64,
            compressed: share.compressed as u64,
            by: Reason::all(&share.needs, sources),
        });
        Self {
            size: script.len() as u64,
            compressed: compressed(script) as u64,
            needs: Reason::all(needs, sources),
            runtime: runtime.collect(),
            rest: core.saturating_sub(known),
            spare: None,
        }
    }

    pub(super) fn text(&self, style: Style) -> String {
        let mut out = String::new();
        if !self.runtime.is_empty() {
            let _ = writeln!(out, "  {}", style.bold("What the runtime does in it"));
            let both = |raw, compressed| format!("{}, {} compressed", size(raw), size(compressed));
            let rows = self.runtime.iter().map(|used| {
                let mut text = both(used.size, used.compressed);
                let places: Vec<String> = used.by.iter().take(PLACES).map(Reason::text).collect();
                if !places.is_empty() {
                    let _ = write!(text, ", for {}", places.join(", "));
                }
                if used.by.len() > PLACES {
                    let _ = write!(text, " and {} more", used.by.len() - PLACES);
                }
                (used.name.to_owned(), printable(&text).into_owned())
            });
            let rows = rows.chain([
                (REST.to_owned(), size(self.rest)),
                (
                    "the whole script".to_owned(),
                    both(self.size, self.compressed),
                ),
            ]);
            out.push_str(&table(&rows.collect::<Vec<_>>(), style, 4));
        }
        if let Some(spare) = &self.spare {
            let text = style.wrap(&printable(&spare.text()), 4, 6);
            let _ = writeln!(
                out,
                "  {}\n    {text}",
                style.bold("What could be left out")
            );
        }
        out.push_str(&reasons(&self.needs, style, 2));
        out
    }

    pub(super) fn json(&self) -> Json {
        let runtime = self.runtime.iter().map(|used| {
            obj! {
                "name" => used.name,
                "size" => used.size as f64,
                "compressed" => used.compressed as f64,
                "by" => used.by.iter().map(Reason::json).collect::<Vec<_>>(),
            }
        });
        obj! {
            "size" => self.size as f64,
            "compressed" => self.compressed as f64,
            "needs" => self.needs.iter().map(Reason::json).collect::<Vec<_>>(),
            "runtime" => runtime.collect::<Vec<_>>(),
            "rest" => self.rest as f64,
            "spare" => self.spare.as_ref().map_or(Json::Null, Spare::json),
        }
    }
}

/// A list of reasons, with `indent` spaces in front of its title.
fn reasons(needs: &[Reason], style: Style, indent: usize) -> String {
    let mut out = String::new();
    if needs.is_empty() {
        return out;
    }
    let (front, inner) = (" ".repeat(indent), indent + 2);
    let _ = writeln!(out, "{front}{}", style.bold("Why there is a script"));
    for reason in needs.iter().take(SHOWN) {
        let text = style.wrap(&printable(&reason.text()), inner, inner + 2);
        let _ = writeln!(out, "{front}  {text}");
    }
    if needs.len() > SHOWN {
        let _ = writeln!(out, "{front}  and {} more", needs.len() - SHOWN);
    }
    out
}

/// How large the script of a page may be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Most {
    pub bytes: u64,
    /// It stands in `mosaic.toml`, and not in the command.
    is_in_package: bool,
}

impl Most {
    /// What the command says, or else the package.
    ///
    /// # Errors
    /// When it isn't a size.
    pub fn of(wanted: Option<&str>, workspace: &Workspace) -> Result<Option<Self>, Failure> {
        let Some(text) = wanted else {
            let found = workspace.package().max_script;
            return Ok(found.map(|bytes| Self {
                bytes,
                is_in_package: true,
            }));
        };
        let bytes = read_size(text).ok_or_else(|| {
            Failure::usage(format!("`--max-script` can't be `{}`", printable(text)))
                .hint("It is a size such as `4kB`, `12.5kB` or `800B`. `0` is for a page without a script.")
        })?;
        Ok(Some(Self {
            bytes,
            is_in_package: false,
        }))
    }
}

/// The script of a page is larger than somebody wants, so nothing was built.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TooLarge {
    /// In bytes.
    size: u64,
    most: Most,
    needs: Vec<Reason>,
    /// The largest things in it: files and what the runtime does.
    parts: Vec<(String, u64)>,
}

impl TooLarge {
    pub(super) fn new(size: u64, most: Most, about: About, parts: &[Part]) -> Self {
        let of_runtime = about.runtime.iter();
        let of_runtime =
            of_runtime.map(|used| (format!("the runtime for {}", used.name), used.size));
        let files = parts.iter().filter(|part| part.name != CORE);
        let files = files.flat_map(|part| part.of.iter().cloned());
        let mut parts: Vec<(String, u64)> = files.chain(of_runtime).collect();
        if about.rest > 0 {
            parts.push((REST.to_owned(), about.rest));
        }
        parts.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
        Self {
            size,
            most,
            needs: about.needs,
            parts,
        }
    }

    pub(super) fn text(&self, style: Style) -> String {
        let who = match self.most.is_in_package {
            true => "`max_script` in `mosaic.toml`",
            false => "`--max-script`",
        };
        // `4.0 kB` isn't more than `4.0 kB`.
        let is_near = size(self.size) == size(self.most.bytes);
        let shown = |bytes: u64| match is_near {
            true => format!("{bytes} B"),
            false => size(bytes),
        };
        let most = match self.most.bytes {
            0 => "none".to_owned(),
            bytes => format!("at most {}", shown(bytes)),
        };
        let mut out = format!(
            "{}: the script of the page has {}, and {who} allows {most}\n",
            style.error("error"),
            shown(self.size),
        );
        out.push_str(&reasons(&self.needs, style, 0));
        let _ = writeln!(out, "{}", style.bold("What is largest in it"));
        let rows = self.parts.iter().take(SHOWN);
        let rows = rows.map(|(name, bytes)| (printable(name).into_owned(), size(*bytes)));
        out.push_str(&table(&rows.collect::<Vec<_>>(), style, 2));
        out
    }

    pub(super) fn json(&self) -> Json {
        let part =
            |(name, size): &(String, u64)| obj! { "name" => name.as_str(), "size" => *size as f64 };
        obj! {
            "ok" => false,
            "script" => obj! {
                "size" => self.size as f64,
                "most" => self.most.bytes as f64,
                "needs" => self.needs.iter().map(Reason::json).collect::<Vec<_>>(),
                "parts" => self.parts.iter().map(part).collect::<Vec<_>>(),
            },
        }
    }
}
