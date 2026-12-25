//! Questions about a program in memory, as a page asks them: without opening anything, and without a thread.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::{Checked, LOOK_STACK, Project};
use mosaic_lsp::Answers;
use mosaic_syntax::token::TokenKind;

use crate::client::{cursor, list, position, text};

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
"#;

const SEEDS: &str = "/// 🌱\nexport struct Seed { name: string  days: int = 3 }\n\n/// Puts it into the ground.\nexport func sow(seed: Seed) -> List<Seed> = [seed]\n";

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
            "Seed(name: string, days: int = 3)"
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
        let item = list(&found, "items")[0].clone();
        assert_eq!(text(&item, "label"), "sow");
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
