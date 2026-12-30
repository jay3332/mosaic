//! Questions about a program in memory, as a page asks them: without opening anything, and without a thread.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::{LOOK_STACK, Project, diagnose};
use mosaic_lsp::Answers;
use mosaic_syntax::token::TokenKind;

use crate::client::{Client, Folder, cursor, list, position, text};
use crate::random::{HELPER, MAIN, PIECES, Random};

const BED: &str = r#"import seeds.{Seed, sow}

/// Where things grow.
component Bed {
  /// What is in it.
  property seeds: List<Seed> = sow(Seed(name: "🌱"))
  computed total = seeds.count
  Column(gap: space.md) {
    Text("$total seeds")
    for seed in seeds key seed.name { Text(seed.name) }
  }
}
import std.ui.{Base}
"#;

const SEEDS: &str = "/// 🌱\nexport struct Seed { name: string, days: int = 3 }\n\n/// Puts it into the ground.\nexport func sow(seed: Seed) -> List<Seed> = [seed]\n";

/// Checks need a large stack, which a page gives to its module.
fn on_large_stack(work: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().stack_size(LOOK_STACK);
    let done = thread.spawn(work).expect("a thread").join();
    done.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
}

fn project(files: &[(&str, &str)]) -> Project {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    for (path, text) in files {
        project.add_file(app, path, *text);
    }
    project
}

/// Asks about a place in a file.
fn at(answers: &mut Answers, method: &str, uri: &str, position: &Json) -> Json {
    let params = obj! { "textDocument" => obj! { "uri" => uri }, "position" => position.clone() };
    ask(answers, &format!("textDocument/{method}"), params)
}

fn ask(answers: &mut Answers, method: &str, params: Json) -> Json {
    let said =
        answers.ask(obj! { "jsonrpc" => "2.0", "id" => 7, "method" => method, "params" => params });
    let [said] = &said[..] else {
        panic!("{} answers to {method}", said.len());
    };
    assert_eq!(said.get("id"), Some(&Json::from(7)));
    let result = said.get("result").cloned();
    result.unwrap_or_else(|| panic!("{method}: {said}"))
}

fn labels(completion: &Json) -> Vec<&str> {
    let items = list(completion, "items").iter();
    items.map(|item| text(item, "label")).collect()
}

#[test]
fn files_are_there_without_being_opened() {
    on_large_stack(|| {
        let mut answers = Answers::new();
        answers.give(project(&[("cards/bed.mos", BED), ("seeds.mos", SEEDS)]).into());
        let bed = "play:///cards/bed.mos";
        let place = |part: &str| position(BED, BED.find(part).expect(part));

        let hover = at(&mut answers, "hover", bed, &place("sow(Seed"));
        assert!(text(&hover, "contents.value").contains("Puts it into the ground."));
        let found = at(&mut answers, "definition", bed, &place("sow(Seed"));
        let [found] = list(&found, "") else {
            panic!("{found}");
        };
        assert_eq!(text(found, "uri"), "play:///seeds.mos");
        let sow = SEEDS.find("sow").expect("it is there");
        assert_eq!(found.at("range.start"), Some(&position(SEEDS, sow)));
        // And back: the other file is asked about in the same way.
        let at_sow = position(SEEDS, sow);
        let hover = at(&mut answers, "hover", "play:///seeds.mos", &at_sow);
        assert!(text(&hover, "contents.value").contains("Puts it into the ground."));

        let signature = at(&mut answers, "signatureHelp", bed, &place("\"🌱\""));
        let [signature] = list(&signature, "signatures") else {
            panic!("{signature}");
        };
        assert_eq!(
            text(signature, "label"),
            "Seed(name: string, days: int = 3) -> Seed"
        );
    });
}

#[test]
fn the_library_can_be_read() {
    on_large_stack(|| {
        let mut answers = Answers::new();
        answers.give(project(&[("main.mos", BED), ("seeds.mos", SEEDS)]).into());
        let place = position(BED, BED.find("Column").expect("a view"));
        let found = at(&mut answers, "definition", "play:///main.mos", &place);
        let uri = text(&list(&found, "")[0], "uri").to_owned();
        assert!(uri.starts_with("mosaic-std:/ui/"), "{uri}");
        let content = ask(
            &mut answers,
            "workspace/textDocumentContent",
            obj! { "uri" => uri.as_str() },
        );
        let start = list(&found, "")[0].at("range.start").cloned();
        let start = start.expect("a place");
        let source = text(&content, "text");
        assert!(source[crate::client::offset(source, &start)..].starts_with("Column"));
        // Whoever reads it there can go on.
        let hover = at(&mut answers, "hover", &uri, &start);
        assert!(text(&hover, "contents.value").contains("component Column"));
        assert_ne!(at(&mut answers, "definition", &uri, &start), Json::Null);
    });
}

#[test]
fn completion_and_more_about_an_entry() {
    on_large_stack(|| {
        let mut answers = Answers::new();
        let (main, place) = cursor("import seeds.{Seed}\n\nfunc plant() { s‸ }\n");
        answers.give(project(&[("main.mos", &main), ("seeds.mos", SEEDS)]).into());
        let found = at(&mut answers, "completion", "play:///main.mos", &place);
        let mut items = list(&found, "items").iter();
        let sow = items.find(|item| text(item, "label") == "sow");
        let sow = sow.unwrap_or_else(|| panic!("{found}"));
        // It isn't imported yet.
        let edits = list(sow, "additionalTextEdits");
        assert_eq!(text(&edits[0], "newText"), ", sow");
        assert_eq!(text(sow, "textEdit.newText"), "sow($0)");
        // Only the last list is known.
        let (main, place) = cursor("import seeds.{sow}\n\nfunc plant() { s‸ }\n");
        answers.give(project(&[("main.mos", &main), ("seeds.mos", SEEDS)]).into());
        let found = at(&mut answers, "completion", "play:///main.mos", &place);
        let mut items = list(&found, "items").iter();
        let item = items.find(|item| text(item, "label") == "sow");
        let item = item.unwrap_or_else(|| panic!("{found}")).clone();
        let whole = ask(&mut answers, "completionItem/resolve", item);
        assert!(text(&whole, "documentation.value").contains("Puts it into the ground."));
    });
}

#[test]
fn what_cannot_be_answered() {
    on_large_stack(|| {
        let mut answers = Answers::new();
        let code = |said: Vec<Json>| said[0].at("error.code").and_then(Json::as_i64);
        let about = |uri: &str, method: &str| {
            let params =
                obj! { "textDocument" => obj! { "uri" => uri }, "position" => position("", 0) };
            obj! { "id" => "a", "method" => method, "params" => params }
        };
        // Nothing was given yet.
        let hover = "textDocument/hover";
        assert_eq!(
            code(answers.ask(about("play:///main.mos", hover))),
            Some(-32602)
        );
        answers.give(project(&[("main.mos", "")]).into());
        assert_eq!(code(answers.ask(about("play:///main.mos", hover))), None);
        for uri in [
            "play:///other.mos",
            "file:///main.mos",
            "mosaic-std:/a.mos",
            "",
        ] {
            assert_eq!(code(answers.ask(about(uri, hover))), Some(-32602), "{uri}");
        }
        let unknown = about("play:///main.mos", "textDocument/other");
        assert_eq!(code(answers.ask(unknown)), Some(-32601));
        assert_eq!(
            code(answers.ask(obj! { "id" => 1, "method" => hover })),
            Some(-32602)
        );
        assert_eq!(code(answers.ask(obj! { "id" => 1 })), Some(-32600));
        assert_eq!(code(answers.ask(Json::Null)), Some(-32600));
        // Nobody waits for an answer to these.
        assert!(answers.ask(obj! { "method" => hover }).is_empty());
        assert!(
            answers
                .ask(obj! { "method" => "initialized", "params" => obj! {} })
                .is_empty()
        );
    });
}

// While somebody types

/// What is offered at `‸`, in the order in which it is shown.
fn offered(answers: &mut Answers, code: &str) -> Vec<String> {
    let (code, place) = cursor(code);
    answers.give(project(&[("main.mos", &code)]).into());
    let found = at(answers, "completion", "play:///main.mos", &place);
    labels(&found).into_iter().map(str::to_owned).collect()
}

/// Statements of a component that has `items`, `count` and `is_open`, and a name that has to be among the first ten.
const UNFINISHED: &[(&str, &str)] = &[
    // Nothing is closed.
    ("Column { Row { Te‸", "Text"),
    ("Text(items.f‸", "first"),
    ("Text(\"a\", max‸", "max_lines"),
    ("Text(\"$c‸", "count"),
    ("Text(\"$count of ${i‸", "items"),
    ("Text(\"${items.co‸", "count"),
    ("Text(\"${items.co‸\n  Text(\"b\")", "count"),
    ("Text(if is_open { \"$count\" } else { \"${c‸", "count"),
    ("Button(on click => i‸", "is_open"),
    ("Button(on click => { items.app‸", "append"),
    ("Button(on click => { items.app‸ ) { \"a\" }", "append"),
    ("Column(gap: ‸ {\n    Text(\"a\")\n  }", "space.md"),
    ("Column(‸ {\n    Text(\"a\")\n  }", "gap"),
    ("if is_o‸\n  Text(\"b\")", "is_open"),
    ("if items.is‸\n    Text(\"b\")\n  }", "is_empty"),
    ("for a i‸", "in"),
    ("for a in it‸\n  Text(\"b\")", "items"),
    ("for a in items key a { Text(a‸", "a"),
    (
        "for a in items key a {\n    Row(\n      gap: 1px,\n      al‸",
        "align",
    ),
    ("match count { case 1 => T‸", "Text"),
    ("Text(items[c‸", "count"),
    ("Text(\"a\"\n  Te‸", "Text"),
    // There is something after it.
    ("Text(\"$c‸ times\")", "count"),
    ("Text(\"${c‸} times\")", "count"),
    ("Text(\"a\" over‸)", "overflow"),
    ("let x = items.\n  Te‸", "Text"),
    ("let x = it‸\n  Text(\"$x\")", "items"),
    ("Text(c‸\n  Text(\"b\")", "count"),
    // Something before it is unknown, or wrong.
    ("Unknown(text: c‸)", "count"),
    ("Unknown(on remove => i‸)", "is_open"),
    ("Unknown(on remove(text) => t‸)", "text"),
    ("Unknown(on remove => { items.app‸ })", "append"),
    ("Unknown { T‸ }", "Text"),
    ("Unknown(a: 1) { Text(c‸) }", "count"),
    ("Unknown { Unknown { Unknown { Text(c‸) } } }", "count"),
    ("Text(\"a\", on unknown => c‸)", "count"),
    ("Text(\"a\", unknown: c‸)", "count"),
    ("Text(1, 2, 3, c‸)", "count"),
    ("for a in unknown { Text(a‸) }", "a"),
    ("let x = unknown(c‸)", "count"),
    ("let x = items.unknown(a => a‸)", "a"),
    ("let x: Unknown = c‸", "count"),
    ("if unknown { T‸ }", "Text"),
    ("count = c‸", "color"),
    ("count = it‸", "items"),
    ("use unknown\n  T‸", "Text"),
    ("Text(unknown.other)\n  Text(items.f‸)", "first"),
];

#[test]
fn completion_in_code_that_is_not_finished() {
    on_large_stack(|| {
        let mut answers = Answers::new();
        for (code, expected) in UNFINISHED {
            for rest in ["\n}\n", "\n}\n\ncomponent Other { Text(\"b\") }\n", ""] {
                let code = format!(
                    "import std.ui.{{Button}}\n\ncomponent App {{\n  state items = [\"a\"]\n  state count = 0\n  state is_open = false\n  {code}{rest}"
                );
                let labels = offered(&mut answers, &code);
                let place = labels.iter().position(|label| label == expected);
                assert!(
                    place.is_some_and(|place| place < 10),
                    "{expected} is at {place:?} of {labels:?} in\n{code}"
                );
            }
        }
    });
}

#[test]
fn nothing_is_offered_where_nothing_fits() {
    on_large_stack(|| {
        let mut answers = Answers::new();
        for code in [
            "const a = \"b‸\"",
            "const a = \"b‸",
            "const a = \"${1}b‸",
            "const a = \"${1}‸",
            "const a = \"$b ‸",
            "// a‸",
            "const a = 1‸",
            "component A‸",
            "func a(b‸",
        ] {
            let labels = offered(&mut answers, code);
            assert!(labels.is_empty(), "{code}: {labels:?}");
        }
        // What is being declared can't be a part of its own value.
        for code in [
            "component App {\n  state other = o‸\n}",
            "component App {\n  computed other = o‸\n}",
            "const other = o‸",
        ] {
            let labels = offered(&mut answers, code);
            assert!(!labels.iter().any(|label| label == "other"), "{labels:?}");
        }
    });
}

fn example(name: &str) -> String {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    std::fs::read_to_string(format!("{folder}/{name}.mos")).expect("an example")
}

/// The words of a program: where each starts, the word, and the token before it.
fn words(code: &str) -> Vec<(usize, String, String)> {
    let project = Project::single("main.mos", code);
    let file = project.find("main.mos").expect("it is there");
    let tokens = &project.parsed(file).tokens;
    let slice = |i: usize| &code[tokens[i].span.start as usize..tokens[i].span.end as usize];
    let words = (0..tokens.len())
        .filter(|i| tokens[*i].kind.is_word() || tokens[*i].kind == TokenKind::StrName);
    let words = words.map(|i| {
        let word = slice(i).trim_start_matches('$');
        let before = i.checked_sub(1).map_or("", slice);
        let start = tokens[i].span.end as usize - word.len();
        (start, word.to_owned(), before.to_owned())
    });
    words.collect()
}

#[test]
fn the_next_word_is_offered_after_its_first_letter() {
    on_large_stack(|| {
        // Words before a name that somebody invents.
        const DECLARES: &str = "app component computed const enum event for func let property service state struct test";
        for (name, step) in [("counter", 1), ("todo", 5), ("chat", 7)] {
            let code = example(name);
            let mut answers = Answers::new();
            let mut missed = [Vec::new(), Vec::new()];
            let mut all = 0;
            for (start, word, before) in words(&code).into_iter().step_by(step) {
                let rest = &code[start + word.len()..];
                // `case all` in an enum names something new, and `case all => 1` means one that is there.
                let is_invented = DECLARES.split(' ').any(|declares| before == declares)
                    || before == "case" && !rest.starts_with(" =>");
                // `text: string`, where the name is new, too.
                let is_named = rest.starts_with(": ") && matches!(&*before, "(" | "{" | ",");
                if word.len() < 2 || is_invented || is_named {
                    continue;
                }
                all += 1;
                let begun = &code[..=start];
                for (rest, missed) in ["", rest].into_iter().zip(&mut missed) {
                    let labels = offered(&mut answers, &format!("{begun}‸{rest}"));
                    let is_it = |label: &String| {
                        let label = label.trim_start_matches('.');
                        let more = label.strip_prefix(&*word);
                        more.is_some_and(|more| {
                            more.is_empty() || more.starts_with([' ', ':', '(', '.'])
                        })
                    };
                    if !labels.iter().take(12).any(is_it) {
                        let line = begun.matches('\n').count() + 1;
                        missed.push(format!("{line}: {word}"));
                    }
                }
            }
            // Things that come later in the file aren't known at its end so far.
            for (missed, most) in missed.iter().zip([12, 6]) {
                let part = missed.len() * 100 / all;
                assert!(part <= most, "{name}: {part} % of {all}: {missed:?}");
            }
        }
    });
}

/// What is said about each name of a program, at its line and column.
fn hovers(answers: &mut Answers, code: &str) -> Vec<(usize, usize, String)> {
    let mut found = Vec::new();
    for (start, ..) in words(code) {
        let place = position(code, start);
        let hover = at(answers, "hover", "play:///main.mos", &place);
        if let Some(Json::Str(about)) = hover.at("contents.value") {
            let number = |name| place.get(name).and_then(Json::as_i64).expect("a number") as usize;
            found.push((number("line"), number("character"), about.to_string()));
        }
    }
    found
}

#[test]
fn a_line_that_is_begun_hides_nothing_around_it() {
    on_large_stack(|| {
        const BEGUN: &[&str] = &[
            "Text(",
            "Text(\"a",
            "Text(\"$",
            "Text(\"${",
            "if ",
            "if is",
            "for a in ",
            "let x = ",
            "x.",
            "Row {",
            "a = ",
            ".",
            "(",
            "[",
            "use ",
            "state x",
            "computed x =",
            "on ",
            "Button(on click => ",
            "func f(",
        ];
        let code = example("counter");
        let lines: Vec<&str> = code.lines().collect();
        let mut answers = Answers::new();
        answers.give(project(&[("main.mos", &code)]).into());
        let names = hovers(&mut answers, &code);
        assert!(names.len() > 40, "{}", names.len());
        for begun in BEGUN {
            let (mut all, mut missed) = (0, Vec::new());
            let inside = lines
                .iter()
                .enumerate()
                .filter(|(_, line)| line.starts_with("  "));
            // Every line, because a single one can hide a whole component, and a few of them would count too much then.
            for (new, line) in inside {
                let indent = &line[..line.len() - line.trim_start().len()];
                let mut changed = lines.clone();
                let typed = format!("{indent}{begun}");
                changed.insert(new, &typed);
                answers.give(project(&[("main.mos", &changed.join("\n"))]).into());
                for (line, character, about) in &names {
                    let line = line + usize::from(*line >= new);
                    let place = obj! { "line" => line, "character" => *character };
                    let hover = at(&mut answers, "hover", "play:///main.mos", &place);
                    all += 1;
                    if hover.at("contents.value").and_then(Json::as_str) != Some(about) {
                        missed.push((new + 1, line + 1, *character));
                    }
                }
            }
            let part = missed.len() * 100 / all;
            assert!(part <= 7, "{begun}: {part} % of {all}: {missed:?}");
        }
    });
}

#[test]
fn one_declaration_is_enough() {
    on_large_stack(|| {
        for name in ["counter", "todo", "settings", "pomodoro"] {
            let code = example(name);
            let (mut one, mut whole) = (Answers::new(), Answers::new());
            let project = std::sync::Arc::new(project(&[("main.mos", &code)]));
            let checked = std::sync::Arc::new(diagnose(&project));
            one.give(project.clone());
            whole.give(project);
            whole.give_checked(&checked);
            for (start, word, _) in words(&code) {
                let place = position(&code, start);
                for method in ["hover", "definition", "typeDefinition"] {
                    let expected = at(&mut whole, method, "play:///main.mos", &place);
                    let found = at(&mut one, method, "play:///main.mos", &place);
                    assert_eq!(found, expected, "{method} of {word} at {place} in {name}");
                }
            }
        }
    });
}

#[test]
fn more_letters_of_a_word_find_the_same_as_the_whole_word() {
    on_large_stack(|| {
        let start = "component App {\n  state counted = 0\n  ";
        for (code, word) in [
            ("Text(\"a\", ‸)", "underline"),
            ("Text(\"${‸}\")", "counted"),
            ("‸", "TextField"),
            ("Text(\"a\", on click => ‸", "counted"),
            ("let a = [1].‸\n  Text(\"b\")", "first"),
        ] {
            let mut answers = Answers::new();
            for end in 1..=word.len() {
                let code = format!(
                    "{start}{}\n}}\n",
                    code.replace('‸', &format!("{}‸", &word[..end]))
                );
                let (whole, place) = cursor(&code);
                let mut fresh = Answers::new();
                let ask = |answers: &mut Answers| {
                    answers.give(project(&[("main.mos", &whole)]).into());
                    at(answers, "completion", "play:///main.mos", &place)
                };
                // The number of the list and of the definition are only for the server itself.
                let without_data = |list: Json| {
                    let list = list.to_string();
                    let mut parts = list.split(",\"data\":[");
                    let first = parts.next().unwrap_or_default().to_owned();
                    let rest = parts.filter_map(|part| part.split_once(']'));
                    rest.fold(first, |all, (_, rest)| all + rest)
                };
                let (found, expected) = (ask(&mut answers), ask(&mut fresh));
                assert!(labels(&expected).contains(&word), "{code}");
                assert_eq!(without_data(found), without_data(expected), "{code}");
                // Another question between them changes nothing.
                at(&mut answers, "hover", "play:///main.mos", &place);
            }
        }
        // A word that is the same in another text is another one.
        let mut answers = Answers::new();
        let labels = offered(&mut answers, "const one = 1\nconst a = o‸");
        assert!(labels.contains(&"one".to_owned()));
        let labels = offered(&mut answers, "const two = 1\nconst a = on‸");
        assert!(!labels.contains(&"one".to_owned()));
    });
}

#[test]
fn a_page_gets_what_an_editor_gets() {
    let folder = Folder::package(&[("helper.mos", HELPER), ("main.mos", MAIN)]);
    let uri = folder.uri("src/main.mos");
    let abilities = obj! {
        "textDocument" => obj! { "completion" => obj! { "completionItem" => obj! {
            "snippetSupport" => true, "insertReplaceSupport" => true, "labelDetailsSupport" => true,
        } } },
        "workspace" => obj! { "textDocumentContent" => obj! { "dynamicRegistration" => true } },
    };
    let mut client = Client::with(&[&folder], abilities);
    client.open(&uri, MAIN);
    let source = uri.strip_suffix("main.mos").expect("its folder").to_owned();
    on_large_stack(move || {
        let mut answers = Answers::new();
        let mut random = Random(0x5851_f42d_4c95_7f2d);
        let mut code = MAIN.to_owned();
        for round in 0..40 {
            if round % 9 == 8 {
                MAIN.clone_into(&mut code);
            }
            let start = random.place(&code);
            let mut end = start + random.next(5);
            while end < code.len() && !code.is_char_boundary(end) {
                end += 1;
            }
            let new = PIECES[random.next(PIECES.len())];
            code.replace_range(start..end.min(code.len()), new);
            client.replace(&uri, &code);
            answers.give(project(&[("helper.mos", HELPER), ("main.mos", &code)]).into());
            // Where something changed, and somewhere else.
            for offset in [start + new.len(), random.place(&code)] {
                let place = position(&code, offset);
                for method in ["completion", "hover", "definition", "signatureHelp"] {
                    let expected = client.at(method, &uri, &place).expect("an answer");
                    let found = at(&mut answers, method, "play:///main.mos", &place);
                    let expected = expected.to_string().replace(&source, "play:///");
                    assert_eq!(
                        found.to_string(),
                        expected,
                        "{method} at {place} of\n{code}"
                    );
                }
            }
        }
        assert!(client.end());
    });
}
