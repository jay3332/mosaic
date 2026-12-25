//! Types programs and looks whether the next word is offered.
use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::{LOOK_STACK, Project};
use mosaic_lsp::Answers;
use mosaic_syntax::token::TokenKind;

fn position(text: &str, at: usize) -> Json {
    let before = &text[..at];
    let line = before.matches('\n').count();
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    obj! { "line" => line, "character" => text[start..at].encode_utf16().count() }
}

fn ask(answers: &mut Answers, base: &Project, text: &str, method: &str, at: usize) -> Json {
    let mut project = base.clone();
    let app = project.add_package("app", "");
    project.add_file(app, "main.mos", text);
    answers.give(project.into());
    let message = obj! { "id" => 1, "method" => format!("textDocument/{method}"), "params" => obj! {
    "textDocument" => obj! { "uri" => "play:///main.mos" }, "position" => position(text, at) } };
    let said = answers.ask(message);
    said[0]
        .get("result")
        .cloned()
        .unwrap_or_else(|| panic!("{}", said[0]))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::thread::Builder::new()
        .stack_size(LOOK_STACK)
        .spawn(move || run(&args))
        .unwrap()
        .join()
        .unwrap();
}

fn run(args: &[String]) {
    let verbose = std::env::var("V").is_ok();
    let every: usize = std::env::var("EVERY").map_or(1, |n| n.parse().unwrap());
    let (mut all, mut good, mut first, mut ten) = ([0; 2], [0; 2], [0; 2], [0; 2]);
    for path in args {
        let whole = std::fs::read_to_string(path).unwrap();
        let project = Project::single("main.mos", whole.as_str());
        let file = project.find("main.mos").unwrap();
        let parsed = project.parsed(file).clone();
        let mut answers = Answers::new();
        let base = Project::new();
        for (i, token) in parsed.tokens.iter().enumerate() {
            if !(token.kind.is_word() || token.kind == TokenKind::StrName) || i % every != 0 {
                continue;
            }
            let word = &whole[token.span.start as usize..token.span.end as usize];
            let word = word.trim_start_matches('$');
            if word.len() < 2 {
                continue;
            }
            // Whoever declares a name invents it.
            let before = i.checked_sub(1).map(|b| parsed.tokens[b]);
            let before = before
                .map(|b| &whole[b.span.start as usize..b.span.end as usize])
                .unwrap_or("");
            if matches!(
                before,
                "component"
                    | "func"
                    | "let"
                    | "var"
                    | "state"
                    | "computed"
                    | "property"
                    | "event"
                    | "const"
                    | "struct"
                    | "enum"
                    | "case"
                    | "for"
                    | "theme"
                    | "app"
                    | "test"
                    | "template"
                    | "service"
                    | "context"
                    | "draw"
                    | "layout"
                    | "gesture"
                    | "trait"
                    | "type"
                    | "memo"
            ) {
                continue;
            }
            let start = token.span.end as usize - word.len();
            let letters = 1.max(0);
            let at = start
                + word
                    .char_indices()
                    .nth(letters)
                    .map_or(word.len(), |(i, _)| i);
            for (mode, rest) in ["", &whole[token.span.end as usize..]]
                .into_iter()
                .enumerate()
            {
                let text = format!("{}{rest}", &whole[..at]);
                let result = ask(&mut answers, &base, &text, "completion", at);
                let items = result.get("items").and_then(Json::as_arr).unwrap();
                let is = |item: &Json| {
                    let label = item.get("label").and_then(Json::as_str).unwrap();
                    let label = label.trim_start_matches(['.', '$', '#']);
                    label == word
                        || label.starts_with(word)
                            && label[word.len()..].starts_with([' ', ':', '('])
                };
                let place = items.iter().position(is);
                all[mode] += 1;
                good[mode] += usize::from(place.is_some());
                first[mode] += usize::from(place == Some(0));
                ten[mode] += usize::from(place.is_some_and(|p| p < 10));
                if verbose && place.is_none_or(|p| p > 30) {
                    let line = whole[..start].matches('\n').count() + 1;
                    let lines = whole.lines().nth(line - 1).unwrap();
                    println!(
                        "{path}:{line} mode {mode} `{word}` {place:?} of {}: {}",
                        items.len(),
                        lines.trim()
                    );
                }
            }
        }
    }
    for mode in 0..2 {
        println!(
            "{}: {} words, offered {}, among ten {}, first {}",
            ["at the end", "in the middle"][mode],
            all[mode],
            good[mode],
            ten[mode],
            first[mode]
        );
    }
}
