//! Constants: macros that stand for a value, enums, and variables that never change. They stand in groups, as the header
//! has them.

use std::collections::HashMap;

use super::{Decide, first_line};
use crate::c::lexer::At;
use crate::c::said;
use crate::c::tree::{Constant, Enum, Kind};
use crate::c::value::Value;
use crate::docs::Docs;
use crate::model::{Const, Group, Int, Item, ItemKind, LeftOut, Type};

/// Constants that belong together.
struct Run {
    at: At,
    title: String,
    items: Vec<Item>,
}

impl<'h> Decide<'h> {
    pub(super) fn constants(&mut self, left_out: &mut Vec<LeftOut>) -> Vec<Group> {
        let mut runs = self.macros(left_out);
        for id in 0..self.tree.enums.len() {
            runs.extend(self.enumeration(id, left_out));
        }
        runs.extend(self.variables(left_out));
        runs.sort_by_key(|run| run.at);
        let mut out: Vec<Group> = Vec::new();
        // The file of the last run, and how many items it had.
        let mut last_run = (0, 0);
        for run in runs.into_iter().filter(|run| !run.items.is_empty()) {
            let count = run.items.len();
            // One or two that nobody has given a title can stand together with others.
            let is_small =
                run.title.is_empty() && run.at.file == last_run.0 && (count < 3 || last_run.1 < 3);
            last_run = (run.at.file, count);
            match out.last_mut() {
                Some(last) if last.title.is_none() && is_small => last.items.extend(run.items),
                _ => out.push(Group {
                    title: (!run.title.is_empty()).then_some(run.title),
                    items: run.items,
                }),
            }
        }
        for (name, reason) in std::mem::take(&mut self.others) {
            left_out.push(LeftOut {
                name: name.to_owned(),
                reason: reason.to_owned(),
            });
        }
        out
    }

    /// Declares a constant, unless its name can't be used. Names of constants can't change.
    fn constant(&mut self, name: &str, ty: Type, docs: &str) -> Option<Item> {
        let is_wanted =
            self.wants(name) && !(name.contains("OBSOLETE") || name.contains("DEPRECATED"));
        if !is_wanted || !self.names.keep(name) {
            return None;
        }
        // `/* 0x01 */` and the name again say nothing.
        let said = said::read(docs);
        let text = if said.text.trim_end_matches('.') == name || is_mark(&said.text) {
            String::new()
        } else {
            self.docs(&said.text)
        };
        Some(
            ItemKind::Const(Const {
                name: name.to_owned(),
                ty,
            })
            .item()
            .docs(text),
        )
    }

    fn macros(&mut self, left_out: &mut Vec<LeftOut>) -> Vec<Run> {
        let tree = self.tree;
        let mut runs: Vec<Run> = Vec::new();
        let values = self.values.clone();
        // `#define CURLOPT_ENCODING CURLOPT_ACCEPT_ENCODING`: a function that takes one takes the other too.
        let enums = tree.enums.iter().enumerate();
        let enums: HashMap<&str, usize> = enums
            .flat_map(|(id, it)| it.constants.iter().map(move |it| (it.name, id)))
            .collect();
        let same: HashMap<&str, usize> = (tree.macros.iter())
            .filter_map(|it| Some((it.name, *enums.get(it.value.trim_matches(['(', ')', ' ']))?)))
            .collect();
        // `#define CURLOPT_URL CURLOPT_URL` is no other name.
        let is_case = |name: &str| (same.get(name)).is_some_and(|id| self.enums.contains_key(id));
        let (cases, values): (Vec<_>, Vec<_>) =
            values.into_iter().partition(|(name, ..)| is_case(name));
        let others = (cases.iter()).filter(|(name, ..)| !enums.contains_key(name));
        left_out.extend(others.map(|(name, ..)| LeftOut {
            name: (*name).to_owned(),
            reason: "is another name for a case".to_owned(),
        }));
        // A file that tells how the library was built, as `autoconf` writes it.
        let is_built = |name: &str| {
            ["HAVE_", "SIZEOF_", "STDC_HEADERS"]
                .iter()
                .any(|word| name.starts_with(word))
        };
        let mut counts: HashMap<u32, usize> = HashMap::new();
        for (_, at, _) in values.iter().filter(|(name, ..)| is_built(name)) {
            *counts.entry(at.file).or_default() += 1;
        }
        let mut last: Option<At> = None;
        for (i, (name, at, value)) in values.iter().enumerate() {
            if self.options.wanted.only.is_empty() {
                let is_format =
                    |text: &str| text.len() < 5 && text.ends_with(|c: char| "diouxXs".contains(c));
                let reason = match value {
                    _ if is_built(name) || counts.get(&at.file).is_some_and(|count| *count > 9) => {
                        "tells how the library was built"
                    }
                    Value::Text(text) if name.contains("PRI") && is_format(text) => {
                        "is a part of a text for `printf`"
                    }
                    _ => "",
                };
                if !reason.is_empty() {
                    left_out.push(LeftOut {
                        name: (*name).to_owned(),
                        reason: reason.to_owned(),
                    });
                    continue;
                }
            }
            let ty = match value {
                Value::Int { .. } if same.contains_key(name) => self.enum_ty(same[name]),
                Value::Int {
                    value,
                    is_unsigned,
                    bits,
                } => {
                    let is_small = if *is_unsigned {
                        u32::try_from(*value).is_ok()
                    } else {
                        i32::try_from(*value).is_ok()
                    };
                    Type::Int(
                        Int::of(if is_small { *bits } else { 64 }, !is_unsigned)
                            .unwrap_or(Int::Int64),
                    )
                }
                Value::Float(_) => Type::Float,
                Value::Text(_) => Type::String,
                // `NULL` is what everybody calls `none`.
                Value::Pointer { value: 0, .. } => continue,
                Value::Pointer { ty, .. } => match self.constant_handle(ty) {
                    Some(name) => Type::Named(name),
                    None => continue,
                },
            };
            let above = without_code(self.sources.before(tree, *at)).to_owned();
            let next = values
                .get(i + 1)
                .map(|(_, at, _)| *at)
                .filter(|next| next.file == at.file);
            // A comment above several is about all of them.
            let is_title = !above.is_empty()
                && !self.sources.is_doc(tree, *at)
                && next.is_some_and(|next| {
                    without_code(self.sources.before(tree, next)).is_empty()
                        && (at.line + 1..next.line)
                            .all(|line| !self.sources.is_empty(tree, At { line, ..next }))
                });
            let title = if is_title {
                self.title(&above)
            } else {
                String::new()
            };
            let is_apart = last.is_none_or(|last| {
                last.file != at.file
                    || (last.line + 1..at.line)
                        .any(|line| self.sources.is_empty(tree, At { line, ..*at }))
            });
            let is_new = !title.is_empty() || is_apart || runs.is_empty();
            if is_new {
                self.title_below(&mut runs, last);
                runs.push(Run {
                    at: *at,
                    title,
                    items: Vec::new(),
                });
            }
            let behind = self.sources.behind(tree, *at).to_owned();
            let docs = if !behind.is_empty() {
                behind
            } else if is_title {
                String::new()
            } else {
                above
            };
            let item = self.constant(name, ty, &docs);
            if let Some(run) = runs.last_mut() {
                run.items.extend(item);
            }
            last = Some(*at);
        }
        self.title_below(&mut runs, last);
        runs
    }

    /// zlib.h has the comment for a group below it.
    fn title_below(&mut self, runs: &mut [Run], last: Option<At>) {
        let (Some(run), Some(last)) = (runs.last_mut(), last) else {
            return;
        };
        if run.title.is_empty() && run.items.len() > 1 {
            let below = self.sources.after(self.tree, last).to_owned();
            run.title = self.title(&below);
        }
    }

    /// The title of a group, from its comment.
    pub(super) fn title(&self, comment: &str) -> String {
        if self.options.wanted.docs == Docs::None || comment.contains("Copyright") {
            return String::new();
        }
        let said = said::read(comment);
        let title = if said.title.is_empty() {
            first_line(&said.text)
        } else {
            said.title
        };
        // A mark for a tool: `beginning-of-error-codes`.
        let is_title = title.contains(' ')
            || title.starts_with(char::is_uppercase)
            || !title.contains(['-', '_']);
        if is_title && !is_mark(&title) {
            title
        } else {
            String::new()
        }
    }

    fn enumeration(&mut self, id: usize, left_out: &mut Vec<LeftOut>) -> Option<Run> {
        let tree = self.tree;
        let it = &tree.enums[id];
        let first = it
            .constants
            .iter()
            .find(|constant| self.own.contains(&constant.at.file))?;
        let ty = self.enum_ty(id);
        let named = tree
            .typedefs
            .iter()
            .find(|(_, (ty, _))| ty.kind == Kind::Enum(id))
            .map(|(name, _)| *name);
        let above = self.sources.before(tree, it.at).to_owned();
        if self.enums.contains_key(&id) {
            return Some(Run {
                at: first.at,
                title: String::new(),
                items: self
                    .declared_enum(id, &above, left_out)
                    .into_iter()
                    .collect(),
            });
        }
        // `typedef enum { … } name; /* what it is */`
        let title = match (
            named.or(Some(it.tag).filter(|tag| !tag.is_empty())),
            self.title(&above),
        ) {
            (_, title) if self.options.wanted.docs == Docs::None => title,
            (Some(name), title) if title.is_empty() => format!("`{name}`"),
            (Some(name), title) => format!("`{name}`: {title}"),
            (None, title) => title,
        };
        let mut items = Vec::new();
        for constant in it
            .constants
            .iter()
            .filter(|constant| self.own.contains(&constant.at.file))
        {
            if constant.is_deprecated && self.options.wanted.only.is_empty() {
                left_out.push(LeftOut {
                    name: constant.name.to_owned(),
                    reason: "is deprecated".to_owned(),
                });
                continue;
            }
            let docs = self.docs_of(constant, it, &above);
            items.extend(self.constant(constant.name, ty.clone(), &docs));
        }
        Some(Run {
            at: first.at,
            title,
            items,
        })
    }

    /// The comment about a constant of an enum. `above` is the one above the enum.
    pub(super) fn docs_of(
        &mut self,
        constant: &Constant<'_>,
        it: &Enum<'_>,
        above: &str,
    ) -> String {
        let docs = self.sources.of(self.tree, constant.at, constant.at);
        // `CURLE_SSH, /* 79 - error from the SSH layer */`
        if let Some(value) = constant.value
            && let Some(text) = docs.strip_prefix(&value.to_string())
            && text.starts_with(' ')
        {
            return text.trim_start_matches([' ', '-', ':']).to_owned();
        }
        // The comment for the enum is above it, not above the first constant.
        if constant.at.line == it.at.line && docs == above {
            return String::new();
        }
        docs.to_owned()
    }

    /// The type of an enum: compilers other than Visual Studio's take one without a sign if no value needs it.
    pub(super) fn enum_ty(&self, id: usize) -> Type {
        let it = &self.tree.enums[id];
        if let Some(ty) = it.base.as_ref().and_then(|base| self.number(base)) {
            return ty;
        }
        let has_sign = it
            .constants
            .iter()
            .any(|constant| constant.value.is_none_or(|value| value < 0));
        let is_large = it.constants.iter().any(|constant| {
            constant.value.is_some_and(|value| {
                value > i128::from(if has_sign { i32::MAX as u32 } else { u32::MAX })
            })
        });
        let fits = it.constants.iter().all(|constant| {
            constant
                .value
                .is_none_or(|value| value <= i128::from(i32::MAX))
        });
        let is_msvc = self.tree.macros.iter().any(|it| it.name == "_MSC_VER");
        Type::Int(match (has_sign, is_large) {
            (_, false) if is_msvc => Int::Int32,
            // Values of an enum without a name are just `int`.
            (false, false) if fits && it.tag.is_empty() && self.is_unnamed(id) => Int::Int32,
            (true, false) => Int::Int32,
            (false, false) => Int::Uint32,
            (true, true) => Int::Int64,
            (false, true) => Int::Uint64,
        })
    }

    /// Whether no type is this enum, so that its values are only constants.
    fn is_unnamed(&self, id: usize) -> bool {
        !self
            .tree
            .typedefs
            .values()
            .any(|(ty, _)| ty.kind == Kind::Enum(id))
    }

    /// `extern const char sqlite3_version[];`
    fn variables(&mut self, left_out: &mut Vec<LeftOut>) -> Vec<Run> {
        let tree = self.tree;
        let mut runs = Vec::new();
        for it in tree
            .variables
            .iter()
            .filter(|it| self.own.contains(&it.from.file))
        {
            let bare = tree.bare(&it.ty);
            let is_text = |of: &crate::c::tree::Ty<'_>| {
                *tree.bare(of).kind == Kind::Char && tree.bare(of).is_const
            };
            let ty = match bare.kind {
                Kind::Array(of, _) if is_text(of) => Some(Type::String),
                Kind::Pointer(of) if is_text(of) && bare.is_const => Some(Type::String.optional()),
                _ if bare.is_const => self.number(&it.ty),
                _ => None,
            };
            let Some(ty) = ty else {
                left_out.push(LeftOut {
                    name: it.name.to_owned(),
                    reason: "is a variable".to_owned(),
                });
                continue;
            };
            let docs = self.sources.of(tree, it.from, it.to).to_owned();
            let items = self.constant(it.name, ty, &docs).into_iter().collect();
            runs.push(Run {
                at: it.from,
                title: String::new(),
                items,
            });
        }
        runs
    }
}

/// Whether a comment is a line of a table or a number of a requirement: `3rd ****** 4th ******`, `IMP: R-37514-35566`,
/// `C J M`.
pub(super) fn is_mark(text: &str) -> bool {
    let has = |is: fn(char) -> bool| text.contains(is);
    text.contains("***")
        || text.split_whitespace().all(|word| word.len() == 1)
        || text.starts_with("TODO")
        || has(|c| c.is_ascii_digit()) && !has(char::is_lowercase)
}

/// A comment that isn't a line of code which somebody has switched off, or a mark for a tool: `beginning-of-error-codes`.
fn without_code(comment: &str) -> &str {
    let is_word = !comment.is_empty() && comment.chars().all(char::is_alphabetic);
    let is_text = is_word || !comment.starts_with('#') && comment.contains(char::is_whitespace);
    if is_text { comment } else { "" }
}
