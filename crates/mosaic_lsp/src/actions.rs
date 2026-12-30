//! What can be done about something: fixes of mistakes, and changes that keep the meaning.

use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, Edit, Fix, FixStatus, SourceFile, Span, obj};
use mosaic_check::add_import;
use mosaic_ir::ViewKind;
use mosaic_syntax::ast::{Block, Call, Expr, ExprKind, ItemKind, MemberKind, Stmt, StmtKind};
use mosaic_syntax::format::format_range;

use crate::analysis::Analysis;
use crate::completion::imports;
use crate::formatting::edits;
use crate::hints::can_be_written;
use crate::protocol::{Problem, Reply, read_range, text_edit};
use crate::question::Question;
use crate::rename::workspace_edit;
use crate::walk::{Node, parts, path_to, visit};

/// The kinds of actions, as the protocol names them.
pub const KINDS: &[&str] = &[
    "quickfix",
    "refactor.rewrite",
    "source.organizeImports",
    "source.fixAll",
];

/// Containers that a view can be put into.
const CONTAINERS: &[&str] = &["Row", "Column", "Box"];
/// The one for things in space, and the module of the library that it is from.
const GROUP: (&str, &str) = ("scene3d", "Group");

/// Answers `textDocument/codeAction`.
pub fn reply(question: &Question, analysis: &Arc<Analysis>) -> Reply {
    let within = question.span()?;
    let mut actions = Actions {
        question,
        analysis,
        out: Vec::new(),
    };
    let only = question.params.at("context.only").and_then(Json::as_arr);
    let is_wanted = |kind: &str| {
        only.is_none_or(|only| {
            let mut only = only.iter().filter_map(Json::as_str);
            // `refactor` also asks for `refactor.rewrite`.
            only.any(|only| {
                let rest = kind.strip_prefix(only);
                only.is_empty() || rest.is_some_and(|r| r.is_empty() || r.starts_with('.'))
            })
        })
    };
    if is_wanted("quickfix") {
        actions.fixes(within);
    }
    if is_wanted("refactor.rewrite") {
        actions.changes(within);
    }
    // These are for commands of an editor, not for its list.
    if only.is_some() && is_wanted("source.organizeImports") {
        actions.imports()?;
    }
    if only.is_some() && is_wanted("source.fixAll") {
        actions.fix_all();
    }
    Ok(actions.out.into())
}

/// The module from which an import cures an error, if that is certain.
fn lacks(diagnostic: &Diagnostic) -> Option<&str> {
    let fix = diagnostic.fixes.first()?;
    let path = fix.title.strip_prefix("import it from `")?;
    let path = path.strip_suffix('`')?;
    (fix.status == FixStatus::Certain).then_some(path)
}

struct Actions<'a> {
    question: &'a Question<'a>,
    analysis: &'a Analysis,
    out: Vec<Json>,
}

impl Actions<'_> {
    fn own_diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        let file = self.question.file();
        let all = self.analysis.checked.diagnostics.iter();
        all.filter(move |diagnostic| diagnostic.span.file == file)
    }

    fn add(&mut self, title: &str, kind: &str, edit: Json, more: Vec<(&str, Json)>) {
        let mut action = obj! { "title" => title, "kind" => kind, "edit" => edit };
        if let Json::Obj(fields) = &mut action {
            fields.extend(more.into_iter().map(|(key, value)| (key.to_owned(), value)));
        }
        self.out.push(action);
    }

    /// The changes of one file, which is that of the question.
    fn here(&self, edits: Vec<Json>) -> Json {
        let uri = self
            .question
            .packages
            .uri(self.question.package(), self.question.file());
        workspace_edit(uri.map(|uri| (uri, edits)).into_iter())
    }

    fn fixes(&mut self, within: Span) {
        let touches = |d: &&Diagnostic| d.span.start <= within.end && within.start <= d.span.end;
        let found: Vec<Diagnostic> = self.own_diagnostics().filter(touches).cloned().collect();
        let shown = self.question.params.at("context.diagnostics");
        let shown = shown.and_then(Json::as_arr).unwrap_or_default();
        for diagnostic in &found {
            let about = shown.iter().filter(|shown| {
                shown.get("code").and_then(Json::as_str) == Some(diagnostic.code)
                    && shown.get("range").is_some_and(|range| {
                        let file = self.question.source();
                        read_range(range, file, diagnostic.span.file) == Ok(diagnostic.span)
                    })
            });
            let about: Vec<Json> = about.cloned().collect();
            for (i, fix) in diagnostic.fixes.iter().enumerate() {
                let Some(edit) = self.edit_of(fix) else {
                    continue;
                };
                let mut more = vec![("diagnostics", about.clone().into())];
                if i == 0 && fix.status != FixStatus::Likely {
                    more.push(("isPreferred", true.into()));
                }
                self.add(&capital(&fix.title), "quickfix", edit, more);
            }
        }
        if self.question.project.has_small_prelude() && found.iter().any(|d| lacks(d).is_some()) {
            self.all_imports();
        }
    }

    /// Writes all imports that the file certainly lacks, if there are several.
    fn all_imports(&mut self) {
        let old = self.question.text();
        let mut lacking: Vec<(&str, &str)> = Vec::new();
        for diagnostic in self.own_diagnostics() {
            let name = &old[diagnostic.span.start as usize..diagnostic.span.end as usize];
            if let Some(path) = lacks(diagnostic)
                && !lacking.contains(&(path, name))
            {
                lacking.push((path, name));
            }
        }
        if lacking.len() < 2 {
            return;
        }
        let mut text = old.to_owned();
        for (path, name) in lacking {
            let file = self.question.file();
            let edit = add_import(&text, &mosaic_syntax::parse(file, &text), file, path, name);
            let place = edit.span.start as usize..edit.span.end as usize;
            text.replace_range(place, &edit.text);
        }
        if let Json::Arr(edits) = edits(self.question, &text) {
            let edit = self.here(edits);
            self.add("Add all missing imports", "quickfix", edit, Vec::new());
        }
    }

    /// The changes of a fix. `None` if some are in files that nobody should change.
    fn edit_of(&self, fix: &Fix) -> Option<Json> {
        let package = self.question.package();
        let mut files: Vec<(mosaic_base::FileId, Vec<Json>)> = Vec::new();
        for edit in &fix.edits {
            let span = edit.span;
            if !package.can_edit(span.file) {
                return None;
            }
            let file = self.question.project.sources().file(span.file);
            let edit = text_edit(file, removed(file, edit), &edit.text);
            match files.iter_mut().find(|(file, _)| *file == span.file) {
                Some((_, edits)) => edits.push(edit),
                None => files.push((span.file, vec![edit])),
            }
        }
        let files: Option<Vec<_>> = files
            .into_iter()
            .map(|(file, edits)| Some((self.question.packages.uri(package, file)?, edits)))
            .collect();
        Some(workspace_edit(files?.into_iter()))
    }

    /// All fixes that surely keep the meaning, at once.
    fn fix_all(&mut self) {
        let file = self.question.file();
        let safe = self.own_diagnostics().filter_map(|diagnostic| {
            let fix = diagnostic.fixes.first()?;
            let is_here = fix.edits.iter().all(|edit| edit.span.file == file);
            (fix.status != FixStatus::Likely && is_here).then_some(&fix.edits)
        });
        let mut all: Vec<&Edit> = Vec::new();
        for edits in safe {
            // What overlaps waits for the next time.
            let is_free = edits.iter().all(|edit| {
                all.iter().all(|other| {
                    edit.span.end < other.span.start || other.span.end < edit.span.start
                })
            });
            if is_free {
                all.extend(edits);
            }
        }
        all.sort_by_key(|edit| edit.span.start);
        if !all.is_empty() {
            let file = self.question.source();
            let edits = all
                .iter()
                .map(|edit| text_edit(file, removed(file, edit), &edit.text));
            let edit = self.here(edits.collect());
            self.add(
                "Fix everything that is safe to fix",
                "source.fixAll",
                edit,
                Vec::new(),
            );
        }
    }

    /// Takes out imports that nothing uses, joins those of the same module and sorts them.
    fn imports(&mut self) -> Result<(), Problem> {
        let mut unused: Vec<&Edit> = self
            .own_diagnostics()
            .filter(|diagnostic| diagnostic.code == "import.unused")
            .filter_map(|diagnostic| Some(&diagnostic.fixes.first()?.edits))
            .flatten()
            .collect();
        unused.sort_by_key(|edit| edit.span.start);
        let old = self.question.text();
        let mut text = String::with_capacity(old.len());
        let mut done = 0;
        for edit in unused {
            let start = edit.span.start as usize;
            if start >= done {
                text.push_str(&old[done..start]);
                text.push_str(&edit.text);
                done = edit.span.end as usize;
            }
        }
        text.push_str(&old[done..]);
        let parsed = mosaic_syntax::parse(self.question.file(), &text);
        let imports = parsed.module.items.iter();
        let mut imports = imports.filter(|item| matches!(item.kind, ItemKind::Import(_)));
        if let Some(first) = imports.next() {
            let last = imports.next_back().unwrap_or(first);
            if let Ok(Some(edit)) = format_range(&text, first.span.start..last.span.end) {
                let (start, end) = (edit.span.start as usize, edit.span.end as usize);
                text.replace_range(start..end, &edit.text);
            }
        }
        self.question.go_on()?;
        if let Json::Arr(edits) = edits(self.question, &text)
            && !edits.is_empty()
        {
            let edit = self.here(edits);
            self.add(
                "Sort the imports",
                "source.organizeImports",
                edit,
                Vec::new(),
            );
        }
        Ok(())
    }

    /// Changes of what is selected or under the cursor.
    fn changes(&mut self, within: Span) {
        self.write_type(within);
        self.views(within);
    }

    /// Writes down the type of a variable or member.
    fn write_type(&mut self, within: Span) {
        let mut names: Vec<Span> = Vec::new();
        visit(&self.question.parsed().module, &mut |node| match node {
            Node::Stmt(stmt) => {
                if let StmtKind::Let {
                    pattern, ty: None, ..
                } = &stmt.kind
                {
                    names.extend(Node::Pattern(pattern).name().map(|(_, span)| span));
                }
            }
            Node::Member(member) => {
                if let MemberKind::State(decl) | MemberKind::Computed { decl, .. } = &member.kind
                    && decl.ty.is_none()
                {
                    names.push(decl.name.span);
                }
            }
            Node::Item(item) => {
                if let ItemKind::Const(decl) = &item.kind
                    && decl.ty.is_none()
                {
                    names.push(decl.name.span);
                }
            }
            _ => {}
        });
        let mut names = names.into_iter();
        let name = names.find(|name| name.start <= within.start && within.end <= name.end);
        let found = name.and_then(|name| {
            let id = self.analysis.index().definition_at(name.file, name.start)?;
            Some((name, self.analysis.type_of(id)?))
        });
        if let Some((name, ty)) = found
            && can_be_written(self.analysis, ty)
        {
            let ty = self.analysis.show(ty);
            let edit = text_edit(self.question.source(), name.at_end(), &format!(": {ty}"));
            let edit = self.here(vec![edit]);
            let title = format!("Write the type of `{}`", self.analysis.text(name));
            self.add(&title, "refactor.rewrite", edit, Vec::new());
        }
    }

    /// Puts a view into a container, or takes one away.
    fn views(&mut self, within: Span) {
        let question = self.question;
        if let Some((count, span, kind)) = several_views(question, self.analysis, within) {
            let what = match kind {
                ViewKind::Flat => "views",
                ViewKind::Thing => "things",
            };
            self.contain(span, kind, &format!("{count} {what}"));
            return;
        }
        let Some((view, call, kind)) = view_at(question, self.analysis, within) else {
            return;
        };
        self.contain(view.span, kind, &format!("`{}`", callee(call)));
        let Some(children) = &call.children else {
            return;
        };
        // What is in a scene can't stand where the scene does.
        let is_like_them = kind_in(self.analysis, children).is_none_or(|inside| inside == kind);
        if let (Some(first), Some(last)) = (children.stmts.first(), children.stmts.last())
            && (children.stmts.len() == 1 || has_room(question, view, call))
            && is_like_them
        {
            let inside = first.span.to(last.span);
            let old = self.analysis.text(inside);
            let shift = i64::from(self.column(view.span)) - i64::from(self.column(first.span));
            let new = self.deeper(inside).shift(old, shift);
            let file = self.question.source();
            let edit = self.here(vec![text_edit(file, view.span, &new)]);
            let title = format!("Take away `{}` around its children", callee(call));
            self.add(&title, "refactor.rewrite", edit, Vec::new());
        }
    }

    /// Offers to put a part of the source into each container for views of this kind.
    fn contain(&mut self, views: Span, kind: ViewKind, what: &str) {
        let question = self.question;
        let file = question.source();
        let (containers, import) = match kind {
            ViewKind::Flat => (CONTAINERS, None),
            ViewKind::Thing => {
                let (path, group) = GROUP;
                let (own, text) = (question.parsed(), question.text());
                let import = imports::missing(own, text, path, group, question.file());
                (&[GROUP.1][..], import)
            }
        };
        let text = self.analysis.text(views);
        let start = file.line_start(file.line_index(views.start));
        let before = &self.question.text()[start as usize..views.start as usize];
        // Only a view with nothing before it on its line can go into lines of its own.
        let indent: String = before.chars().take_while(|c| c.is_whitespace()).collect();
        let is_alone = before.trim().is_empty();
        let more = self.deeper(views);
        for container in containers {
            let new = match is_alone && !more.is_empty_in(text) {
                true => {
                    let inside = more.shift(text, 2);
                    format!("{container} {{\n{indent}  {inside}\n{indent}}}")
                }
                false => format!("{container} {{ {text} }}"),
            };
            let mut edits = vec![text_edit(file, views, &new)];
            edits.extend(import.iter().map(|(at, line)| text_edit(file, *at, line)));
            let edit = self.here(edits);
            let title = format!("Put {what} into a `{container}`");
            self.add(&title, "refactor.rewrite", edit, Vec::new());
        }
    }

    fn column(&self, span: Span) -> u32 {
        let file = self.question.source();
        span.start - file.line_start(file.line_index(span.start))
    }

    /// The lines of a part of the source whose spaces mean nothing.
    fn deeper(&self, span: Span) -> Lines {
        let file = self.question.source();
        let (first, last) = (file.line_index(span.start), file.line_index(span.end));
        let tokens = &self.question.parsed().tokens;
        let free = (first + 1..=last).map(|line| {
            let start = file.line_start(line);
            // Not inside of a text with several lines.
            let at = tokens.partition_point(|token| token.span.end <= start);
            tokens.get(at).is_none_or(|token| token.span.start >= start)
        });
        Lines(free.collect())
    }
}

/// Which kind of view an expression is, if it is one.
fn kind_of(analysis: &Analysis, expr: &Expr) -> Option<ViewKind> {
    analysis.index().type_of(expr.span).and_then(ViewKind::of)
}

/// Which kind of views a block holds: that of the first one in it.
fn kind_in(analysis: &Analysis, block: &Block) -> Option<ViewKind> {
    let mut todo = vec![Node::Block(block)];
    while let Some(node) = todo.pop() {
        if let Node::Expr(expr) = node
            && let Some(kind) = kind_of(analysis, expr)
        {
            return Some(kind);
        }
        parts(node, &mut |part| todo.push(part));
    }
    None
}

/// The views next to each other that are selected, if there are several: how many, where they are, and which kind they are.
/// Whoever selects lines can have some spaces too many, or a part of the last view too few.
fn several_views(
    question: &Question,
    analysis: &Analysis,
    within: Span,
) -> Option<(usize, Span, ViewKind)> {
    let selected = |span: Span| span.start < within.end && within.start < span.end;
    let mut found = None;
    visit(&question.parsed().module, &mut |node| {
        let Node::Block(block) = node else {
            return;
        };
        let mut stmts = block.stmts.iter().filter(|stmt| selected(stmt.span));
        let (Some(first), Some(last)) = (stmts.next(), stmts.next_back()) else {
            return;
        };
        let all = || std::iter::once(first).chain(stmts.clone()).chain([last]);
        let kind = all().find_map(|stmt| match &stmt.kind {
            StmtKind::Expr(e) => kind_of(analysis, e),
            _ => None,
        });
        let can_move = |stmt: &Stmt| matches!(stmt.kind, StmtKind::Expr(_) | StmtKind::For { .. });
        if all().all(can_move)
            && let Some(kind) = kind
        {
            found = Some((all().count(), first.span.to(last.span), kind));
        }
    });
    found
}

/// The innermost view whose name is at a place, or that is selected.
fn view_at<'a>(
    question: &'a Question,
    analysis: &Analysis,
    within: Span,
) -> Option<(&'a Expr, &'a Call, ViewKind)> {
    let mut found = None;
    let mut todo: Vec<Node> = Vec::new();
    todo.extend(question.parsed().module.items.iter().map(Node::Item));
    while let Some(node) = todo.pop() {
        if let Node::Expr(expr) = node
            && let ExprKind::Call(call) = &expr.kind
        {
            let name = call.callee.span;
            let is_named = name.start <= within.start && within.end <= name.end;
            if (is_named || expr.span == within)
                && let Some(kind) = kind_of(analysis, expr)
            {
                found = Some((expr, &**call, kind));
            }
        }
        parts(node, &mut |part| {
            let is_around = |s: Span| s.start <= within.start && within.end <= s.end;
            if part.span().is_none_or(is_around) {
                todo.push(part);
            }
        });
    }
    found
}

/// Whether several views can stand in the place of one: it is among the children of another.
fn has_room(question: &Question, view: &Expr, call: &Call) -> bool {
    let name = Node::Expr(&call.callee).name().map(|(_, span)| span);
    let path = name.and_then(|name| path_to(&question.parsed().module, name));
    let path = path.unwrap_or_default();
    let mut above = path.iter().rev();
    above.find(|node| matches!(node, Node::Expr(e) if e.span == view.span));
    let around = above.find_map(|node| match node {
        Node::Expr(e) => match e.kind {
            ExprKind::Call(_) | ExprKind::Views(_) => Some(true),
            ExprKind::If(_) | ExprKind::Match(_) | ExprKind::Block(_) => None,
            _ => Some(false),
        },
        Node::Member(_) | Node::Func(_) | Node::Item(_) | Node::Arg(_) => Some(false),
        _ => None,
    });
    around == Some(true)
}

/// Which lines after the first one can be moved.
struct Lines(Vec<bool>);

impl Lines {
    /// Whether a text has nothing that lines of its own would help.
    fn is_empty_in(&self, text: &str) -> bool {
        self.0.is_empty() && text.len() < 40
    }

    /// Moves lines to the right, or to the left with a negative number.
    fn shift(&self, text: &str, by: i64) -> String {
        let mut out = String::with_capacity(text.len());
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                out.push('\n');
            }
            let is_free = i > 0 && self.0.get(i - 1).copied().unwrap_or(true);
            if !is_free || line.trim().is_empty() {
                out.push_str(line);
            } else if by >= 0 {
                out.push_str(&" ".repeat(by as usize));
                out.push_str(line);
            } else {
                let spaces = line.len() - line.trim_start_matches(' ').len();
                out.push_str(&line[spaces.min(by.unsigned_abs() as usize)..]);
            }
        }
        out
    }
}

/// The place of an edit. If it takes out what is on some lines with the line break, the spaces before that go too, because they
/// would come before the next line.
fn removed(file: &SourceFile, edit: &Edit) -> Span {
    let span = edit.span;
    let before = &file.text[..span.start as usize];
    let start = before.trim_end_matches([' ', '\t']).len();
    let is_line = file.text[..span.end as usize].ends_with('\n') && !span.is_empty();
    let is_whole = is_line && !before[..start].ends_with(|c| c != '\n');
    match edit.text.is_empty() && is_whole {
        true => Span::new(span.file, start as u32, span.end),
        false => span,
    }
}

fn callee(call: &Call) -> &str {
    match &call.callee.kind {
        ExprKind::Name(name) => name.as_str(),
        ExprKind::Member { name, .. } => name.name.as_str(),
        _ => "it",
    }
}

fn capital(title: &str) -> String {
    let mut chars = title.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
