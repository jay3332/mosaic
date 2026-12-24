//! What the checker says about the examples.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{NOT_SHOWN, loaded};
use crate::Project;
use crate::codes::{Entry, all, files};

/// Codes that the checker doesn't give for their example yet. This list only gets shorter: a code that works has to be
/// taken out, and in the end nothing is left but what [`ELSEWHERE`] and [`NOT_SHOWN`] have.
const NOT_YET: &[&str] = &[
    "access.no_label",
    "app.duplicate",
    "app.provide",
    "app.setting",
    "app.target",
    "app.window",
    "asset.font",
    "bind.property",
    "bind.target",
    "bind.type",
    "budget.form",
    "component.assign_property",
    "component.default",
    "component.duplicate_argument",
    "component.duplicate_member",
    "component.missing_property",
    "component.no_children",
    "component.root",
    "component.self",
    "component.semantics",
    "component.unknown_argument",
    "computed.cycle",
    "context.not_consumed",
    "context.type",
    "effect.not_pure",
    "event.duplicate",
    "event.parameters",
    "event.unhandled",
    "event.unknown",
    "explore.judge",
    "explore.target",
    "extern.close",
    "extern.language",
    "extern.option",
    "extern.out",
    "extern.type",
    "extern.version",
    "generic.infinite",
    // says that lists have no `contains`, instead of what is missing
    "generic.missing",
    "gesture.claim",
    "gesture.go",
    "gesture.handler",
    "gesture.phase",
    "gesture.unreachable",
    "kernel.keep",
    "kernel.lanes",
    "kernel.nothing_to_verify",
    "kernel.over",
    "kernel.target",
    "kernel.type",
    "kernel.unverified",
    "kernel.verify",
    "layout.cyclic",
    "load.call",
    "name.not_a_value",
    "platform.impl",
    "platform.name",
    "platform.target",
    "route.none",
    "route.pattern",
    "route.unreachable",
    "route.value",
    "service.cycle",
    "service.incomplete",
    "service.missing",
    "service.not_a_service",
    "service.signature",
    "spec.fact",
    "spec.given",
    "spec.outside",
    "spec.which_state",
    "state.in_view",
    "state.not_owner",
    "state.order",
    "state.view",
    "style.condition",
    "style.literal",
    "style.rule_property",
    "template.cycle",
    "template.duplicate",
    "template.property",
    "template.unknown",
    "test.duplicate",
    "test.outside_test",
    "test.with",
    "text.children",
    "theme.contrast",
    "theme.cycle",
    "theme.duplicate_token",
    "theme.missing_token",
    "theme.pair",
    "token.no_theme",
    "token.unknown",
    // `extend.clash` comes on top
    "trait.overlap",
    // gives `type.mismatch`, though no type is expected
    "type.no_join",
    "view.key",
    "view.statement",
    "view.type",
    "watch.type",
];

/// Codes whose right example still gets a diagnostic that it shouldn't.
const RIGHT_NOT_YET: &[&str] = &["token.no_theme"];

/// Codes whose fix leaves an error.
const FIX_NOT_YET: &[&str] = &[
    // The declaration gets another name, but its uses keep the old one.
    "name.reserved",
    // `?.` alone still gives an optional where none is expected.
    "type.optional",
];

/// Codes that something else than the checker gives, and what does.
const ELSEWHERE: &[(&str, &str)] = &[
    ("access.small_target", "mosaic_prove"),
    ("app.missing", "running or building"),
    ("export.name", "building a library"),
    ("export.type", "building a library"),
    ("extern.library", "building for a target"),
    ("extern.mismatch", "building for a target"),
    ("extern.target", "building for a target"),
    ("kernel.refuted", "mosaic_prove"),
    ("kernel.too_many_inputs", "mosaic_prove"),
    ("kernel.unknown", "mosaic_prove"),
    ("layout.overflow", "mosaic_prove"),
    ("package.cycle", "the loader"),
    ("package.file", "the loader"),
    ("package.version", "the loader"),
    ("module.name", "the loader"),
    ("spec.contradiction", "mosaic_prove"),
    ("spec.refuted", "mosaic_prove"),
    ("spec.unknown", "mosaic_prove"),
    ("spec.weakened", "comparing with the last version"),
    ("view.duplicate_key", "the running program"),
];

/// What the checker says about an example, as `code` for errors and `code?` for warnings, with the messages.
fn found(name: &str, example: &str) -> Vec<(String, String)> {
    let project = if matches!(files(example)[..], [("main.mos", _)]) {
        Project::single("main.mos", example)
    } else {
        loaded(name, example).project
    };
    let diagnostics = crate::check(&project).diagnostics;
    // The library has tests of its own.
    let own = diagnostics
        .iter()
        .filter(|one| !project.is_std(one.span.file));
    own.map(|one| {
        let mark = if one.is_error() { "" } else { "?" };
        let line = project
            .sources()
            .file(one.span.file)
            .line_col(one.span.start)
            .line;
        (
            format!("{}{mark}", one.code),
            format!("{line}: {}", one.message),
        )
    })
    .collect()
}

/// Asks about each entry on several threads, and collects the answers in order.
fn each(ask: impl Fn(&Entry) -> Option<String> + Sync) -> Vec<String> {
    let entries: Vec<&Entry> = all().collect();
    let next = AtomicUsize::new(0);
    let answers = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(entry) = entries.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Some(answer) = ask(entry) {
                        answers.lock().unwrap().push(answer);
                    }
                }
            });
        }
    });
    let mut answers = answers.into_inner().unwrap();
    answers.sort();
    answers
}

#[test]
fn examples_give_their_code() {
    let wrong = each(|entry| {
        let code = entry.code;
        if NOT_SHOWN
            .iter()
            .chain(ELSEWHERE)
            .any(|(other, _)| *other == code)
        {
            return None;
        }
        let found = found(code, entry.wrong);
        // Exactly this one, but the mistake can leave something unused.
        let own = |found: &str| found.trim_end_matches('?') == code;
        let given = found.iter().any(|(found, _)| own(found));
        let others = found
            .iter()
            .any(|(found, _)| !own(found) && !found.ends_with('?'));
        match (given && !others, NOT_YET.contains(&code)) {
            (true, true) => Some(format!("{code} works now: take it out of NOT_YET")),
            (false, false) => Some(format!("{code}: {found:?}")),
            _ => None,
        }
    });
    assert!(wrong.is_empty(), "{} are wrong: {wrong:#?}", wrong.len());
}

#[test]
fn right_examples_have_nothing_wrong() {
    let wrong = each(|entry| {
        let found = found(entry.code, entry.right);
        let is_fine = found.is_empty() != RIGHT_NOT_YET.contains(&entry.code);
        (!is_fine).then(|| format!("{}: {found:?}", entry.code))
    });
    assert!(wrong.is_empty(), "{} are wrong: {wrong:#?}", wrong.len());
}

/// Every fix that is offered for the wrong examples leaves something without errors.
#[test]
fn fixes_help() {
    let wrong = each(|entry| {
        if !matches!(files(entry.wrong)[..], [("main.mos", _)]) {
            return None;
        }
        let project = Project::single("main.mos", entry.wrong);
        let diagnostics = crate::check(&project).diagnostics;
        let mut own = diagnostics
            .iter()
            .filter(|one| !project.is_std(one.span.file) && one.is_error());
        let (Some(only), None) = (own.next(), own.next()) else {
            return None;
        };
        let bad = only.fixes.iter().find_map(|fix| {
            let mut edits: Vec<_> = fix.edits.iter().collect();
            edits.sort_by_key(|edit| std::cmp::Reverse((edit.span.start, edit.span.end)));
            let mut text = entry.wrong.to_owned();
            for edit in edits {
                text.replace_range(edit.span.start as usize..edit.span.end as usize, &edit.text);
            }
            let left = found(entry.code, &text);
            let has_errors = left.iter().any(|(code, _)| !code.ends_with('?'));
            has_errors.then(|| format!("{}, {}: {left:?}", entry.code, fix.title))
        });
        match (bad, FIX_NOT_YET.contains(&entry.code)) {
            (None, true) => Some(format!(
                "{} works now: take it out of FIX_NOT_YET",
                entry.code
            )),
            (Some(bad), false) => Some(bad),
            _ => None,
        }
    });
    assert!(wrong.is_empty(), "{} are wrong: {wrong:#?}", wrong.len());
}
