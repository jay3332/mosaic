//! The imports of a piece of a program, for whoever puts one into a file: tests, documentation, and makers of programs.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use mosaic_base::FileId;
use mosaic_syntax::ast::{ItemKind, ThemeEntry};
use mosaic_syntax::lex;
use mosaic_syntax::token::TokenKind as T;

use super::{Home, homes};
use crate::project::Project;

/// Names in lower case that are used without being called: `consume toasts`, `at: float3`.
const NEVER_CALLED: [&str; 11] = [
    "arrivals",
    "card_pad",
    "cli",
    "control_taps",
    "float2",
    "float3",
    "float4",
    "icons",
    "in_row_group",
    "socket",
    "toasts",
];

/// Templates of the library for any view. The others come with their component.
const FOR_ANY: [&str; 2] = ["FocusInside", "Outline"];

/// The imports that a piece of a program needs, a line for each module, by the names in it that live in one module of the library. Nothing is
/// imported for a name behind a dot, or that the piece declares or imports itself.
///
/// It only looks at the words. What it leaves out is said when the program is checked.
///
/// ```
/// use mosaic_check::imports_for;
///
/// let code = "Card { Button(\"Now\", use Primary, on click => at = clamp(at, 0, 9)) }";
/// assert_eq!(imports_for(code), "import std.num.{clamp}\nimport std.ui.{Button, Card}\n");
/// assert_eq!(imports_for("Box(pad: space.md) { Text(\"Hi\") }"), "import std.ui.{Base}\n");
/// assert_eq!(imports_for("Row { Text(json.encode(3)) }"), "import std.json\n");
/// assert_eq!(imports_for("struct Button { width: px }\nconst one = Button(3px)"), "");
/// assert_eq!(imports_for("struct Pair<Anchor> { first: Anchor }"), "");
/// assert_eq!(imports_for("import std.ui.{Card}\nBox(pad: space.md)"), "");
/// ```
pub fn imports_for(code: &str) -> String {
    let words = words(code);
    let own: BTreeSet<&str> = words
        .iter()
        .filter(|word| word.is_declared)
        .map(|word| word.text)
        .collect();
    // In a test, `let location = TestLocation()` isn't what a component consumes.
    let own_services: BTreeSet<&str> = words
        .iter()
        .filter(|word| word.is_declared && !word.is_variable)
        .map(|word| word.text)
        .collect();
    let mut found: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    // They come with their component, unless nothing else is of the same module.
    let mut templates: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut whole: BTreeSet<&str> = BTreeSet::new();
    let mut has_tokens = false;
    for word in &words {
        let is_own = match word.is_service {
            true => own_services.contains(word.text),
            false => own.contains(word.text),
        };
        if is_own || word.place == Place::Label {
            continue;
        }
        if let Some(member) = word.member {
            if ["json", "url"].contains(&word.text) {
                whole.insert(word.text);
                continue;
            }
            has_tokens |= TOKENS.contains(&(word.text.to_owned(), member.to_owned()));
        }
        let is_used = word.is_called
            || word.text.starts_with(char::is_uppercase)
            || word.is_service
            || NEVER_CALLED.contains(&word.text);
        if let [Home::Module(module)] = homes(word.text)[..]
            && is_used
        {
            let into = match word.place {
                Place::Use if !FOR_ANY.contains(&word.text) => &mut templates,
                _ => &mut found,
            };
            into.entry(module).or_default().insert(word.text);
        }
    }
    for (module, names) in templates {
        found.entry(module).or_insert(names);
    }
    // Any import of the module brings them.
    if has_tokens && !code.contains("import std.ui") {
        found
            .entry("ui")
            .or_insert_with(|| BTreeSet::from(["Base"]));
    }
    let lines = found.iter().map(|(module, names)| {
        let names: Vec<&str> = names.iter().copied().collect();
        format!("import std.{module}.{{{}}}\n", names.join(", "))
    });
    let whole = whole.iter().map(|module| format!("import std.{module}\n"));
    let mut lines: Vec<String> = lines.chain(whole).collect();
    lines.sort_unstable();
    lines.concat()
}

/// Where a name stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// In front of a `:`.
    Label,
    /// Behind `use`.
    Use,
    Other,
}

struct Word<'a> {
    text: &'a str,
    /// Where it ends in the text.
    end: u32,
    place: Place,
    is_declared: bool,
    /// Behind `let` or `var`.
    is_variable: bool,
    is_called: bool,
    /// Behind `consume` or in `needs { … }`. A name such as `location` can be a variable elsewhere.
    is_service: bool,
    /// The name behind the dot that follows.
    member: Option<&'a str>,
}

/// The names in a piece of a program that don't stand behind a dot.
fn words(code: &str) -> Vec<Word<'_>> {
    let lexed = lex(FileId(0), code);
    let tokens = &lexed.tokens;
    let kind = |i: usize| tokens.get(i).map_or(T::Eof, |token| token.kind);
    let text = |i: usize| {
        let span = tokens[i].span;
        &code[span.start as usize..span.end as usize]
    };
    let mut words = Vec::new();
    let mut in_import = false;
    let mut in_services = false;
    // How many `<` are open behind a name that is declared, or behind `extend`: `struct Pair<A, B>`.
    let mut in_params = 0;
    for (i, token) in tokens.iter().enumerate() {
        in_import = match kind(i) {
            T::Import => true,
            T::RBrace => false,
            _ => in_import && !(token.newline_before && kind(i - 1).is_name()),
        };
        let before = i.checked_sub(1).map_or(T::Eof, kind);
        in_services = match kind(i) {
            T::Consume | T::Needs => true,
            T::LBrace => before == T::Needs,
            T::Comma => in_services,
            kind if kind.is_name() => {
                in_services && matches!(before, T::Consume | T::LBrace | T::Comma)
            }
            _ => false,
        };
        in_params = match kind(i) {
            T::Lt if in_params > 0 => in_params + 1,
            T::Lt if before == T::Extend => 1,
            T::Lt
                if words.last().is_some_and(|word: &Word<'_>| {
                    word.is_declared && !in_import && tokens[i].span.start == word.end
                }) =>
            {
                1
            }
            T::Gt if in_params > 0 => in_params - 1,
            T::LBrace => 0,
            _ => in_params,
        };
        let is_behind_dot = matches!(before, T::Dot | T::QuestionDot);
        if !kind(i).is_name() || is_behind_dot && !in_import {
            continue;
        }
        let is_lower = text(i).starts_with(char::is_lowercase);
        let is_declared = match before {
            T::Let | T::Var | T::Func | T::Struct | T::Enum | T::Trait | T::Const => true,
            T::Type | T::Component | T::Service | T::Context | T::Theme | T::Template => true,
            T::State | T::Property | T::Computed | T::Event | T::Gesture | T::Layout => true,
            T::Draw | T::Platform | T::Kernel | T::App | T::As => true,
            // `for x in xs`, but `template Tall for Button`.
            T::For => is_lower,
            T::Lt | T::Comma if in_params == 1 => true,
            // `gamepad` in `import std.gamepad.{Rumble}` is only the way there.
            _ => in_import && kind(i + 1) != T::Dot,
        };
        words.push(Word {
            text: text(i),
            end: token.span.end,
            place: match (before, kind(i + 1)) {
                (T::Use, _) => Place::Use,
                (_, T::Colon) => Place::Label,
                _ => Place::Other,
            },
            is_declared,
            is_variable: matches!(before, T::Let | T::Var),
            is_called: kind(i + 1) == T::LParen,
            is_service: in_services,
            member: (kind(i + 1) == T::Dot && kind(i + 2).is_word()).then(|| text(i + 2)),
        });
    }
    words
}

/// The tokens that come with `std.ui`, with their groups.
static TOKENS: LazyLock<BTreeSet<(String, String)>> = LazyLock::new(|| {
    let project = Project::new();
    let mut tokens = BTreeSet::new();
    let mut plain = BTreeSet::new();
    for file in project.files().filter(|file| !project.has_icons(*file)) {
        for item in &project.parsed(file).module.items {
            let ItemKind::Theme(theme) = &item.kind else {
                continue;
            };
            let into = match theme.name.name.as_str() {
                "Base" => &mut tokens,
                "Plain" => &mut plain,
                _ => continue,
            };
            for entry in &theme.entries {
                let ThemeEntry::Group(group, entries) = entry else {
                    continue;
                };
                let names = entries.iter().filter_map(|entry| match entry {
                    ThemeEntry::Token(token) => Some(token.name.name),
                    _ => None,
                });
                into.extend(names.map(|name| (group.name.to_string(), name.to_string())));
            }
        }
    }
    &tokens - &plain
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_piece_needs() {
        for (code, expected) in [
            ("", ""),
            ("Row { Text(\"a\") }", ""),
            // Two modules have one, or the service has it.
            ("let a = parts(text)", ""),
            ("consume files", ""),
            ("consume toasts", "import std.ui.{toasts}\n"),
            (
                "consume clock, location\nlet speech = 1",
                "import std.location.{location}\n",
            ),
            (
                "func a() needs { secrets, haptics } { haptics.tap(.light) }",
                "import std.haptics.{haptics}\nimport std.secrets.{secrets}\n",
            ),
            // What a test puts in its place isn't the service.
            (
                "component A { consume location }\ntest \"a\" { let location = TestLocation() }",
                "import std.location.{location}\nimport std.test.{TestLocation}\n",
            ),
            (
                "service secrets { }\ncomponent A { consume secrets }\ntest \"a\" { let secrets = 1 }",
                "",
            ),
            ("func a(location: string) -> string = location.trim()", ""),
            ("let days: List<Date> = []", "import std.time.{Date}\n"),
            // Its own.
            ("import std.time.{Date}\nconst day = Date(2026, 1, 1)", ""),
            (
                "import cards.{Card}\ncomponent A { Card() Badge(\"a\") }",
                "import std.ui.{Badge}\n",
            ),
            ("import std.json\nfunc a() -> string = json.encode(1)", ""),
            (
                "import std.gamepad.{Rumble}\ncomponent A { consume gamepad }",
                "import std.gamepad.{gamepad}\n",
            ),
            ("func clamp(a: int) -> int = a\nconst b = clamp(3)", ""),
            // A name of an argument, or of something else that isn't called.
            ("TextField(search: true)", "import std.ui.{TextField}\n"),
            ("let search = 3\nlet b = search + 1", ""),
            ("Text(\"$clamp\")", ""),
            ("Text(\"${clamp(3, 1, 2)}\")", "import std.num.{clamp}\n"),
            ("const middle = float3.zero", "import std.num.{float3}\n"),
            // Templates come with their component.
            ("Button(\"a\", use Quiet)", "import std.ui.{Button}\n"),
            ("Box(use Outline) { }", "import std.ui.{Outline}\n"),
            ("Card(use Outline) { }", "import std.ui.{Card, Outline}\n"),
            ("extend<Role: Codable, Anchor> Pair<Role, Anchor> { }", ""),
            (
                "template Tall for Button { height = 9px }",
                "import std.ui.{Button}\n",
            ),
            // Tokens come with anything of `std.ui`.
            ("Box(background: color.surface) { }", ""),
            (
                "Box(background: color.accent) { }",
                "import std.ui.{Base}\n",
            ),
            ("Card(pad: space.md) { }", "import std.ui.{Card}\n"),
            ("theme Mine: Base { }", "import std.ui.{Base}\n"),
        ] {
            assert_eq!(imports_for(code), expected, "{code}");
        }
    }
}
