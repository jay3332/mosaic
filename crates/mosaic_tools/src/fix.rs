//! Applying the fixes that diagnostics come with.
//!
//! In each round, the program is checked, and all fixes that don't get in each other's way are made. What they make possible
//! or necessary comes in the next round, until there is nothing left to fix. Three things are never done:
//!
//! - A file without mistakes in how it is written doesn't get any.
//! - A fix that didn't help isn't tried again. It didn't if the same fix is proposed for the same problem right there,
//!   also when the fix has moved it.
//! - Warnings aren't fixed in a file that still has errors: an import that nothing uses may be needed when a misspelled name
//!   is corrected.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use mosaic_base::diagnostic::Edit;
use mosaic_base::json::Json;
use mosaic_base::source::is_code;
use mosaic_base::{Diagnostic, FileId, Fix, FixStatus, SourceMap, Span, obj};
use mosaic_check::package::read_manifest;

use crate::answer::{Answer, Exit, Failure};
use crate::files::{describe, line_break, replace, with_breaks};
use crate::position::line_col;
use crate::report::{Report, View, count, thousands};
use crate::style::{Style, printable};
use crate::workspace::Workspace;

/// More rounds than any program needs. A mistake in the compiler must not keep anybody waiting forever.
const ROUNDS: usize = 100;

/// A fix that was made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Applied {
    /// The file with the problem.
    pub file: String,
    /// Where the problem was when it was found. Lines before it can have changed since.
    pub line: u32,
    /// Column in characters.
    pub column: u32,
    /// What was wrong.
    pub code: &'static str,
    /// What was done.
    pub title: String,
}

/// A file with another text.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Changed {
    /// The file.
    pub file: FileId,
    /// Its path as messages show it.
    pub path: String,
    /// Where it is.
    pub place: PathBuf,
    /// What was in it.
    pub before: Arc<str>,
    /// What is in it now.
    pub after: Arc<str>,
}

/// What fixing a program has done.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Fixes {
    /// Every fix, in the order that they were made.
    pub applied: Vec<Applied>,
    /// Every file that is different now.
    pub changed: Vec<Changed>,
    /// How many fixes of warnings weren't made because their files still have errors.
    pub waiting: usize,
}

/// Makes every fix that is certain, or with `likely` also the best of those that are guesses, and changes the files.
pub fn fix(workspace: &mut Workspace, likely: bool) -> Result<Fixes, Failure> {
    let mut all = Fixes::default();
    // What `mosaic.toml` says is read from the disk, so a change there needs another go.
    for _ in 0..ROUNDS {
        let fixes = fix_in_memory(workspace, likely);
        for changed in &fixes.changed {
            save(changed)?;
        }
        all.applied.extend(fixes.applied);
        all.waiting = fixes.waiting;
        let is_manifest = |changed: &Changed| !is_code(&changed.path);
        let again = fixes.changed.iter().any(is_manifest);
        for new in fixes.changed {
            match all.changed.iter_mut().find(|old| old.place == new.place) {
                Some(old) => old.after = new.after,
                None => all.changed.push(new),
            }
        }
        if !again {
            break;
        }
        workspace.refresh()?;
    }
    all.changed
        .retain(|changed| changed.before != changed.after);
    Ok(all)
}

/// The same without writing anything: only the texts in the workspace change.
pub fn fix_in_memory(workspace: &mut Workspace, likely: bool) -> Fixes {
    let mut state = State {
        likely,
        useless: Vec::new(),
        changed: BTreeMap::new(),
        manifests: HashSet::new(),
        data: BTreeMap::new(),
    };
    let mut applied = Vec::new();
    let mut seen: HashSet<Vec<(FileId, Arc<str>)>> = HashSet::new();
    for _ in 0..ROUNDS {
        let done = state.round(workspace);
        if done.is_empty() {
            break;
        }
        applied.extend(done);
        // Two fixes can undo each other.
        let texts = state.changed.keys();
        let texts = texts.map(|f| (*f, workspace.sources().file(*f).text.clone()));
        if !seen.insert(texts.collect()) {
            break;
        }
    }
    let waiting = state.waiting(workspace);
    let changed = state.changed.into_iter().filter_map(|(file, before)| {
        let source = workspace.sources().file(file);
        let after = state.data.get(&file).unwrap_or(&source.text);
        (*after != before).then(|| Changed {
            file,
            path: source.path.clone(),
            place: workspace.place(file).map(Into::into).unwrap_or_default(),
            before,
            after: after.clone(),
        })
    });
    let changed = changed.collect();
    Fixes {
        applied,
        changed,
        waiting,
    }
}

/// Writes a file, unless somebody else has changed it in the meantime.
fn save(changed: &Changed) -> Result<(), Failure> {
    let path = &changed.path;
    match fs::read(&changed.place) {
        Ok(now) if now == changed.before.as_bytes() => {}
        Ok(_) => {
            return Err(
                Failure::tool(format!("`{path}` was changed while it was being fixed"))
                    .hint("It was left alone. Run `mosaic fix` again."),
            );
        }
        Err(error) => {
            return Err(Failure::tool(format!(
                "`{path}` can't be read: {}",
                describe(&error)
            )));
        }
    }
    replace(&changed.place, changed.after.as_bytes()).map_err(|error| {
        Failure::tool(format!("`{path}` can't be written: {}", describe(&error)))
            .hint("Allow changes to it, then run `mosaic fix` again.")
    })
}

/// A fix that was made and didn't help, or that would have done harm.
struct Useless {
    code: &'static str,
    title: String,
    file: FileId,
    /// Where its problem is now.
    at: u32,
}

/// A problem, and what is proposed for it.
struct Problem {
    code: &'static str,
    file: FileId,
    at: u32,
    titles: Vec<String>,
}

/// The new text of a file.
struct New {
    text: String,
    /// What it was before it was formatted, if that changed something.
    unformatted: Option<String>,
}

/// A problem with the fix that was chosen for it.
struct Chosen {
    code: &'static str,
    span: Span,
    fix: Fix,
}

struct State {
    likely: bool,
    useless: Vec<Useless>,
    /// Files that were changed, with their first text.
    changed: BTreeMap<FileId, Arc<str>>,
    /// Files that aren't modules: those that say which packages there are, and those with data. They are only read again from the disk, so
    /// they are changed once.
    manifests: HashSet<FileId>,
    /// The new texts of those with data.
    data: BTreeMap<FileId, Arc<str>>,
}

impl State {
    /// Makes all fixes that fit together, and gives them.
    fn round(&mut self, workspace: &mut Workspace) -> Vec<Applied> {
        let chosen = self.choose(workspace);
        if chosen.is_empty() {
            return Vec::new();
        }
        // With the small prelude, a file can lack many imports at once.
        let joins = workspace.project().has_small_prelude();
        let join = |edits: &[Edit]| match joins {
            true => with_joined_imports(edits),
            false => edits.to_vec(),
        };
        let mut taken: Vec<Chosen> = Vec::new();
        let mut edits: Vec<Edit> = Vec::new();
        for candidate in chosen {
            if let Some(new) = fits(&edits, &candidate.fix.edits, joins) {
                edits.extend(new);
                taken.push(candidate);
            }
        }
        let texts = match self.texts(workspace, &join(&edits)) {
            Some(texts) => texts,
            // One of them breaks a file. Find out which.
            None => {
                edits.clear();
                let mut good = Vec::new();
                for candidate in taken {
                    let mut with = edits.clone();
                    with.extend(fits(&edits, &candidate.fix.edits, joins).unwrap_or_default());
                    if self.texts(workspace, &join(&with)).is_some() {
                        edits = with;
                        good.push(candidate);
                    } else {
                        self.useless.push(Useless::of(&candidate));
                    }
                }
                taken = good;
                self.texts(workspace, &join(&edits)).unwrap_or_default()
            }
        };
        let edits = join(&edits);
        let applied = taken.iter().map(|chosen| {
            let file = workspace.sources().file(chosen.span.file);
            let at = line_col(file, chosen.span.start);
            Applied {
                file: file.path.clone(),
                line: at.line,
                column: at.col,
                code: chosen.code,
                title: chosen.fix.title.clone(),
            }
        });
        let applied: Vec<Applied> = applied.collect();
        let problems = problems(workspace);
        let mut formatted = Vec::new();
        for (file, New { text, unformatted }) in texts {
            if let Some(unformatted) = unformatted {
                formatted.push((file, unformatted, text.clone()));
            }
            let before = workspace.sources().file(file).text.clone();
            self.changed.entry(file).or_insert(before);
            if !is_code(&workspace.sources().file(file).path) {
                self.manifests.insert(file);
            }
            if SourceMap::is_found(file) {
                self.data.insert(file, text.into());
            } else {
                workspace.change(file, text);
            }
        }
        let moves = Moves {
            edits: &edits,
            formatted: &formatted,
        };
        self.look_back(&taken, &problems, &self::problems(workspace), &moves);
        applied
    }

    /// The best fix for a problem that can be made, and hasn't been in vain already.
    fn fresh<'a>(&self, workspace: &Workspace, d: &'a Diagnostic) -> Option<&'a Fix> {
        let is_known = self.useless.iter().any(|useless| useless.is(d));
        let is_fresh = |fix: &&Fix| {
            let can_edit = |edit: &Edit| {
                let file = edit.span.file;
                workspace.can_edit(file) && !self.manifests.contains(&file)
            };
            let is_useless =
                is_known && self.useless.iter().any(|u| u.is(d) && u.title == fix.title);
            (self.likely || fix.status != FixStatus::Likely)
                && !is_useless
                && !fix.edits.is_empty()
                && fix.edits.iter().all(can_edit)
        };
        d.fixes.iter().find(is_fresh)
    }

    /// How many warnings could be fixed if their files had no errors.
    fn waiting(&self, workspace: &Workspace) -> usize {
        let errors = workspace.diagnostics().filter(|d| d.is_error());
        let has_errors: HashSet<FileId> = errors.map(|d| d.span.file).collect();
        let waits = |d: &&Diagnostic| {
            !d.is_error() && has_errors.contains(&d.span.file) && self.fresh(workspace, d).is_some()
        };
        workspace.diagnostics().filter(waits).count()
    }

    /// The problems that can be fixed, the most basic ones first.
    fn choose(&self, workspace: &Workspace) -> Vec<Chosen> {
        let view = View {
            limit: usize::MAX,
            first: None,
        };
        let report = workspace.report(view);
        let has_errors: HashSet<FileId> = report
            .problems
            .iter()
            .filter(|d| d.is_error())
            .map(|d| d.span.file)
            .collect();
        let mut chosen = Vec::new();
        for d in &report.problems {
            if let Some(fix) = self.fresh(workspace, d) {
                chosen.push((d.is_error(), d.span, d.code, fix));
            }
        }
        // What a function doesn't need itself, nobody has to give it, so that goes before what is missing.
        let has_others: HashSet<FileId> = report
            .problems
            .iter()
            .filter(|d| d.is_error() && d.code != "needs.missing")
            .map(|d| d.span.file)
            .collect();
        let goes_first =
            |code: &str, span: Span| code == "needs.unused" && !has_others.contains(&span.file);
        if chosen
            .iter()
            .any(|(_, span, code, _)| goes_first(code, *span))
        {
            chosen.retain(|(is_error, span, code, _)| {
                goes_first(code, *span) || *is_error && *code != "needs.missing"
            });
            return made(chosen);
        }
        // Errors go first, wherever they are: a warning can be about something that nobody would write with them mended.
        let any_error = chosen.iter().any(|(is_error, ..)| *is_error);
        chosen.retain(|(is_error, span, ..)| {
            *is_error || !any_error && !has_errors.contains(&span.file)
        });
        made(chosen)
    }

    /// The files with these edits made, or nothing if a file would no longer be one that can be parsed.
    fn texts(&self, workspace: &Workspace, edits: &[Edit]) -> Option<Vec<(FileId, New)>> {
        let mut by_file: BTreeMap<FileId, Vec<&Edit>> = BTreeMap::new();
        for edit in edits {
            by_file.entry(edit.span.file).or_default().push(edit);
        }
        let mut texts = Vec::new();
        for (file, mut edits) in by_file {
            edits.sort_by_key(|edit| (edit.span.start, edit.span.end));
            let source = workspace.sources().file(file);
            let before = &source.text;
            let line_break = line_break(before);
            let mut after = String::with_capacity(before.len() + 64);
            let mut at = 0;
            for edit in edits {
                let (start, end) = (edit.span.start as usize, edit.span.end as usize);
                after.push_str(before.get(at..start)?);
                after.push_str(&with_breaks(&edit.text, line_break));
                at = end;
            }
            after.push_str(before.get(at..)?);
            let mut unformatted = None;
            if is_code(&source.path) {
                let parsed = workspace.project().parsed(file);
                if parsed.is_ok() {
                    let new = mosaic_syntax::parse(file, &after);
                    if !new.is_ok() {
                        return None;
                    }
                    // What was formatted stays so.
                    let format = |text: &str, parsed| {
                        mosaic_syntax::format_parsed(text, parsed)
                            .map(|new| with_breaks(&new, line_break))
                    };
                    if format(before, parsed).as_deref() == Some(before)
                        && let Some(formatted) = format(&after, &new)
                        && formatted != after
                    {
                        unformatted = Some(std::mem::replace(&mut after, formatted));
                    }
                }
            } else if !SourceMap::is_found(file) {
                let mistakes = |text: &str| read_manifest(file, text).1.len();
                if mistakes(&after) > mistakes(before) {
                    return None;
                }
            }
            let text = after;
            texts.push((file, New { text, unformatted }));
        }
        Some(texts)
    }

    /// Finds the fixes after which their problem is still there.
    fn look_back(
        &mut self,
        taken: &[Chosen],
        before: &[Problem],
        after: &[Problem],
        moves: &Moves,
    ) {
        for useless in &mut self.useless {
            useless.at = moves.point(useless.file, useless.at);
        }
        for chosen in taken {
            let mut useless = Useless::of(chosen);
            if self.manifests.contains(&useless.file) {
                continue;
            }
            let file = useless.file;
            let was = useless.at;
            let now = moves.point(file, was);
            // Where the problem was, and what the fix has changed.
            let mut old = vec![(was, was)];
            let own = chosen.fix.edits.iter().filter(|e| e.span.file == file);
            old.extend(own.map(|e| (e.span.start, e.span.end)));
            let new = old.iter().map(|(from, to)| moves.range(file, *from, *to));
            let new: Vec<(u32, u32)> = new.chain([(now, now), (was, was)]).collect();
            let find = |problems: &[Problem], places: &[(u32, u32)]| -> Vec<u32> {
                let alike = problems.iter().filter(|p| useless.is_like(p)).map(|p| p.at);
                let is_there = |at: &u32| places.iter().any(|(a, b)| (*a..=*b).contains(at));
                alike.filter(is_there).collect()
            };
            // A fix in the middle of others of the same kind has helped if there are fewer of them.
            let left = find(after, &new);
            if left.is_empty() || left.len() < find(before, &old).len() {
                continue;
            }
            let same = left.iter().find(|at| **at == now || **at == was);
            useless.at = *same.unwrap_or(&left[0]);
            self.useless.push(useless);
        }
    }
}

/// What was chosen, on its own: whether it is for an error, where, for what, and the fix.
fn made(chosen: Vec<(bool, Span, &'static str, &Fix)>) -> Vec<Chosen> {
    chosen
        .into_iter()
        .map(|(_, span, code, fix)| Chosen {
            code,
            span,
            fix: fix.clone(),
        })
        .collect()
}

/// All problems there are, with the titles of their fixes.
fn problems(workspace: &Workspace) -> Vec<Problem> {
    let all = workspace.diagnostics().map(|d| Problem {
        code: d.code,
        file: d.span.file,
        at: d.span.start,
        titles: d.fixes.iter().map(|fix| fix.title.clone()).collect(),
    });
    all.collect()
}

/// Where places are after a round.
struct Moves<'a> {
    edits: &'a [Edit],
    /// Files that were formatted afterwards, with their text before and after that.
    formatted: &'a [(FileId, String, String)],
}

impl Moves<'_> {
    /// Where a place is now. What was added right there is behind it.
    fn point(&self, file: FileId, at: u32) -> u32 {
        self.formatted(file, moved(self.edits, file, at), false)
    }

    /// The text that stands where a range was, with what was added at its ends.
    fn range(&self, file: FileId, from: u32, to: u32) -> (u32, u32) {
        let start = moved(self.edits, file, from);
        let added = self.edits.iter().filter(|e| e.span.file == file);
        let added = added.filter(|e| e.span.is_empty() && e.span.start == to);
        let added: usize = added.map(|e| e.text.len()).sum();
        let end = moved(self.edits, file, to) + added as u32;
        let (start, end) = (start.min(end), start.max(end));
        (
            self.formatted(file, start, false),
            self.formatted(file, end, true),
        )
    }

    /// The same place after formatting, which changes little else than spaces and lines.
    fn formatted(&self, file: FileId, at: u32, from_end: bool) -> u32 {
        match self.formatted.iter().find(|(f, ..)| *f == file) {
            Some((_, before, after)) => aligned(before, after, at as usize, from_end) as u32,
            None => at,
        }
    }
}

/// The place in a text that has as many characters other than spaces before it, or behind it, as a place in another one.
fn aligned(before: &str, after: &str, at: usize, from_end: bool) -> usize {
    let is_text = |b: &u8| !b.is_ascii_whitespace();
    let (before, after) = (before.as_bytes(), after.as_bytes());
    let at = at.min(before.len());
    if from_end {
        let count = before[at..].iter().filter(|b| is_text(b)).count();
        let mut places = (0..after.len()).rev().filter(|i| is_text(&after[*i]));
        return match count {
            0 => after.len(),
            _ => places.nth(count - 1).unwrap_or(0),
        };
    }
    let count = before[..at].iter().filter(|b| is_text(b)).count();
    let mut places = (0..after.len()).filter(|i| is_text(&after[*i]));
    places.nth(count).unwrap_or(after.len())
}

impl Useless {
    fn of(chosen: &Chosen) -> Self {
        Self {
            code: chosen.code,
            title: chosen.fix.title.clone(),
            file: chosen.span.file,
            at: chosen.span.start,
        }
    }

    /// Whether a problem is of the same kind, with the same fix.
    fn is_like(&self, p: &Problem) -> bool {
        (self.code, self.file) == (p.code, p.file) && p.titles.contains(&self.title)
    }

    fn is(&self, d: &Diagnostic) -> bool {
        (self.code, self.file, self.at) == (d.code, d.span.file, d.span.start)
    }
}

/// Where a place is after edits.
fn moved(edits: &[Edit], file: FileId, at: u32) -> u32 {
    let mut to = i64::from(at);
    for edit in edits {
        if edit.span.file == file && edit.span.start < at {
            let end = edit.span.end.min(at);
            to += edit.text.len() as i64 - i64::from(end - edit.span.start);
        }
    }
    u32::try_from(to).unwrap_or(0)
}

/// The edits of a fix that are new, if all of them can be made together with those that are `taken`. Two fixes often want the
/// same thing, such as one import for two names. `joins` says whether imports at one place are put together.
fn fits(taken: &[Edit], new: &[Edit], joins: bool) -> Option<Vec<Edit>> {
    let added: Vec<Edit> = new
        .iter()
        .filter(|edit| !taken.contains(edit))
        .cloned()
        .collect();
    let is_free = |edit: &Edit| !taken.iter().any(|other| clash(other, edit, joins));
    // One of two equal edits isn't enough for the other fix, if that wants more.
    let is_partly_done = !added.is_empty() && added.len() < new.len();
    (!is_partly_done && added.iter().all(is_free)).then_some(added)
}

/// Whether the result would depend on which of two edits comes first.
fn clash(a: &Edit, b: &Edit, joins: bool) -> bool {
    if a.span.file != b.span.file {
        return false;
    }
    let (from, to) = (a.span.start.max(b.span.start), a.span.end.min(b.span.end));
    // Whole lines can be added in any order, and so can imports and more names for one.
    let is_line = |edit: &Edit| edit.text.ends_with('\n') || joins && added_import(edit).is_some();
    let is_name = |edit: &Edit| joins && edit.text.strip_prefix(", ").is_some_and(is_word);
    match (a.span.is_empty(), b.span.is_empty()) {
        (false, false) => from < to,
        (true, true) => from == to && !(is_line(a) && is_line(b) || is_name(a) && is_name(b)),
        _ => from <= to,
    }
}

fn is_word(text: &str) -> bool {
    text.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// The import that an edit adds, without the lines around it.
fn added_import(edit: &Edit) -> Option<&str> {
    let import = edit.text.trim();
    let is_import = edit.span.is_empty() && import.starts_with("import ") && !import.contains('\n');
    is_import.then_some(import)
}

/// The same edits with all imports that are added at one place in a single one: a line for each module.
fn with_joined_imports(edits: &[Edit]) -> Vec<Edit> {
    let mut joined: Vec<Edit> = Vec::new();
    let mut imports: BTreeMap<(FileId, u32), BTreeMap<&str, Vec<&str>>> = BTreeMap::new();
    for edit in edits {
        let Some(import) = added_import(edit) else {
            joined.push(edit.clone());
            continue;
        };
        let place = (edit.span.file, edit.span.start);
        let modules = imports.entry(place).or_insert_with(|| {
            joined.push(edit.clone());
            BTreeMap::new()
        });
        let (module, names) = match import.split_once(".{") {
            Some((module, names)) => (module, names.trim_end_matches('}')),
            None => (import, ""),
        };
        modules.entry(module).or_default().push(names);
    }
    for edit in &mut joined {
        let place = (edit.span.file, edit.span.start);
        if added_import(edit).is_none() {
            continue;
        }
        let Some(modules) = imports.get(&place) else {
            continue;
        };
        let mut lines = Vec::new();
        for (module, names) in modules {
            // As a whole, and names out of it.
            if names.contains(&"") {
                lines.push((*module).to_owned());
            }
            let mut names: Vec<&str> = names.iter().copied().filter(|n| !n.is_empty()).collect();
            names.sort_unstable();
            if !names.is_empty() {
                lines.push(format!("{module}.{{{}}}", names.join(", ")));
            }
        }
        let start = edit.text.len() - edit.text.trim_start().len();
        let end = edit.text.trim_end().len();
        edit.text.replace_range(start..end, &lines.join("\n"));
    }
    joined
}

/// What `mosaic fix` says: what was done, and what is left.
#[derive(Clone, Debug)]
pub struct FixReport<'a> {
    /// What was done.
    pub fixes: Fixes,
    /// What is left.
    pub rest: Report<'a>,
    /// How many of those that were made are listed.
    pub limit: usize,
}

impl FixReport<'_> {
    /// How many fixes aren't listed.
    fn omitted(&self) -> usize {
        self.fixes.applied.len().saturating_sub(self.limit)
    }
}

impl Answer for FixReport<'_> {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for fix in self.fixes.applied.iter().take(self.limit) {
            let place = format!("{}:{}:{}", printable(&fix.file), fix.line, fix.column);
            let code = style.dim(&format!("({})", fix.code));
            out.push_str(&format!(
                "{} {place} {} {code}\n",
                style.good("fixed"),
                printable(&fix.title)
            ));
        }
        let done = self.fixes.applied.len();
        if done > 0 {
            let problems = count(done, "problem");
            let files = count(self.fixes.changed.len(), "file");
            out.push_str(&format!("{problems} fixed in {files}"));
            if self.omitted() > 0 {
                let omitted = thousands(self.omitted());
                out.push_str(&format!(", {omitted} not shown"));
            }
            out.push('\n');
            if !self.rest.problems.is_empty() {
                out.push('\n');
            }
        } else if self.rest.problems.is_empty() {
            return format!("nothing to fix in {}\n", self.rest.subject);
        }
        if done == 0 || !self.rest.problems.is_empty() {
            out.push_str(&self.rest.text(style));
        }
        if self.fixes.waiting > 0 {
            let waiting = match self.fixes.waiting {
                1 => "1 fix waits".to_owned(),
                more => format!("{} fixes wait", thousands(more)),
            };
            out.push_str(&format!(
                "{waiting} for the errors to be corrected. Then run `mosaic fix` again\n"
            ));
        }
        out
    }

    fn json(&self) -> Json {
        let applied = self.fixes.applied.iter().take(self.limit).map(|fix| {
            obj! {
                "file" => fix.file.as_str(), "line" => fix.line, "column" => fix.column,
                "code" => fix.code, "title" => fix.title.as_str(),
            }
        });
        let changed = self.fixes.changed.iter().map(|c| c.path.as_str().into());
        let mut answer = obj! {
            "ok" => self.rest.is_ok(),
            "fixed" => Json::Arr(applied.collect()),
            "files" => Json::Arr(changed.collect()),
        };
        if self.omitted() > 0
            && let Json::Obj(fields) = &mut answer
        {
            fields.push(("fixed_omitted".into(), self.omitted().into()));
        }
        if self.fixes.waiting > 0
            && let Json::Obj(fields) = &mut answer
        {
            fields.push(("waiting".into(), self.fixes.waiting.into()));
        }
        if let (Json::Obj(fields), Json::Obj(rest)) = (&mut answer, self.rest.json()) {
            fields.extend(rest.into_iter().filter(|(key, _)| key != "ok"));
        }
        answer
    }

    fn exit(&self) -> Exit {
        self.rest.exit()
    }
}
