//! Random edits: nothing panics, the server knows the same afterwards as one that starts with the result, and what it says at once is still
//! right when everything is checked.

use std::collections::BTreeMap;

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::client::{Client, Folder, list, position};

const HELPER: &str = "/// 🌱\nexport struct Seed { name: string  days: int = 3 }\nexport func sow(seed: Seed) -> List<Seed> = [seed]\n";

const MAIN: &str = r#"import helper.{Seed, sow}

enum Weather { case sun  case rain(mm: float) }

func words(weather: Weather) -> string = match weather {
  case sun => "☀️ dry"
  case rain(mm) => "$mm mm, ${if mm > 10.0 { "a lot" } else { "fine" }}"
}

component Bed {
  property seeds: List<Seed> = sow(Seed(name: "🌱"))
  state weather: Weather = .sun
  event change?(weather: Weather)
  computed total = seeds.count
  Column(gap: space.md) {
    Text("$total seeds: ${words(weather)}")
    for seed in seeds key seed.name {
      Row { Text(seed.name)  Text("${seed.days}") }
    }
    Button(on click => { weather = .rain(mm: 2.5)  change(weather) }) { "Rain" }
  }
}

test "it rains" {
  let view = render Bed()
  view.find(.button, "Rain").click()
  expect view.text.contains("2.5")
}
"#;

/// What is put in: pieces that people type, and some that nobody would.
const PIECES: &[&str] = &[
    "",
    "",
    "",
    "",
    " ",
    "\n",
    ".",
    ",",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    "\"",
    "$",
    "${",
    "}\"",
    ":",
    "=",
    "=>",
    "//",
    "/*",
    "\"\"\"",
    "#",
    "#ff",
    "<",
    ">",
    "?",
    "!",
    "-",
    "0",
    "1.5",
    "x",
    "seed",
    "total",
    "weather.",
    "Text(\"a\")",
    "Seed(",
    "on ",
    "use ",
    "case ",
    "match ",
    "if ",
    "let a = ",
    "func f() {",
    "component X {",
    "import helper.{",
    "🦊",
    "é",
    "\r\n",
    "\u{0}",
    "\u{feff}",
    "struct S { a: S }",
    "_",
    "self",
    "key ",
    "for a in ",
    "return ",
    "some",
    "none",
];

/// Numbers that look random and are always the same.
struct Random(u64);

impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % below.max(1)
    }

    fn place(&mut self, text: &str) -> usize {
        let mut at = self.next(text.len() + 1);
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        // A position of the protocol can't be between these two.
        if text[..at].ends_with('\r') && text[at..].starts_with('\n') {
            at -= 1;
        }
        at
    }
}

/// Everything that can be asked about a place, except for what depends on the time.
fn answers(client: &mut Client, uri: &str, text: &str, at: usize) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let position = position(text, at);
    let document = || obj! { "uri" => uri };
    let mut ask = |method: &str, more: Vec<(&str, Json)>| {
        let mut fields = vec![("textDocument".to_owned(), document())];
        fields.extend(more.into_iter().map(|(key, value)| (key.to_owned(), value)));
        let answer = client.request(&format!("textDocument/{method}"), Json::Obj(fields));
        let answer = match answer {
            Ok(answer) => answer,
            Err(error) => {
                let code = error.get("code").and_then(Json::as_i64);
                // -32803: it can't be done, for a good reason.
                assert_eq!(code, Some(-32803), "{method}: {error}");
                error
            }
        };
        out.insert(method.to_owned(), without_numbers(answer));
    };
    let here = || ("position", position.clone());
    let range = || {
        let end = crate::client::position(text, text.len());
        (
            "range",
            obj! { "start" => obj! { "line" => 0, "character" => 0 }, "end" => end },
        )
    };
    for method in [
        "hover",
        "completion",
        "signatureHelp",
        "definition",
        "typeDefinition",
        "documentHighlight",
        "prepareRename",
    ] {
        ask(method, vec![here()]);
    }
    let context = obj! { "includeDeclaration" => true };
    ask("references", vec![here(), ("context", context)]);
    ask("rename", vec![here(), ("newName", "fresh".into())]);
    ask(
        "selectionRange",
        vec![("positions", vec![position.clone()].into())],
    );
    let context = obj! { "diagnostics" => Json::Arr(Vec::new()) };
    ask("codeAction", vec![range(), ("context", context)]);
    ask("inlayHint", vec![range()]);
    ask("semanticTokens/range", vec![range()]);
    for method in [
        "documentSymbol",
        "foldingRange",
        "documentColor",
        "semanticTokens/full",
    ] {
        ask(method, Vec::new());
    }
    ask("formatting", vec![("options", obj! {})]);
    out
}

/// An answer as text, without the numbers that count answers.
fn without_numbers(answer: Json) -> String {
    fn clean(json: Json) -> Json {
        match json {
            Json::Obj(fields) => {
                // The data of a completion is only for the server, while that of colors is a list of its own.
                let is_tokens =
                    fields.iter().any(|(key, _)| key == "resultId") || fields.len() == 1;
                let fields = fields.into_iter();
                let fields =
                    fields.filter(|(key, _)| key != "resultId" && (key != "data" || is_tokens));
                Json::Obj(fields.map(|(key, value)| (key, clean(value))).collect())
            }
            Json::Arr(items) => Json::Arr(items.into_iter().map(clean).collect()),
            other => other,
        }
    }
    clean(answer).to_string()
}

fn run(seed: u64, rounds: usize) {
    let folder = Folder::package(&[("helper.mos", HELPER), ("main.mos", MAIN)]);
    let uri = folder.uri("src/main.mos");
    let helper = folder.uri("src/helper.mos");
    let mut client = Client::new(&[&folder]);
    client.open(&uri, MAIN);
    let mut random = Random(seed);
    let mut text = MAIN.to_owned();
    for round in 0..rounds {
        // Mostly small steps, and back to something whole from time to time.
        if random.next(12) == 0 {
            MAIN.clone_into(&mut text);
            client.replace(&uri, &text);
        }
        let mut changes = Vec::new();
        let mut at = 0;
        for _ in 0..=random.next(3) {
            let start = random.place(&text);
            let most = if random.next(8) == 0 { 60 } else { 6 };
            let mut end = start + random.next(most);
            while !text.is_char_boundary(end.min(text.len())) {
                end += 1;
            }
            let end = end.min(text.len());
            let end =
                end + usize::from(text[..end].ends_with('\r') && text[end..].starts_with('\n'));
            let new = PIECES[random.next(PIECES.len())];
            let range = obj! { "start" => position(&text, start), "end" => position(&text, end) };
            changes.push(obj! { "range" => range, "text" => new });
            text.replace_range(start..end, new);
            at = start + new.len();
        }
        client.change(&uri, changes);
        // Several edits can come before anybody asks, and questions while everything is still being checked.
        if random.next(3) == 0 {
            continue;
        }
        let known = answers(&mut client, &uri, &text, at.min(text.len()));
        if round % 4 == 0 {
            let mut fresh = Client::new(&[&folder]);
            fresh.open(&uri, &text);
            let expected = answers(&mut fresh, &uri, &text, at.min(text.len()));
            for (method, answer) in &expected {
                assert_eq!(answer, &known[method], "{method} at {at} of\n{text}");
            }
            for name in [&uri, &helper] {
                let codes = |client: &mut Client| {
                    client.codes(&uri);
                    let known = client.diagnostics.get(name);
                    known.map(|known| Json::Arr(list(known, "diagnostics").to_vec()).to_string())
                };
                let expected = codes(&mut fresh).filter(|all| all != "[]");
                assert_eq!(
                    expected,
                    codes(&mut client).filter(|all| all != "[]"),
                    "{text}"
                );
            }
            assert!(fresh.end());
        }
    }
    assert!(client.end());
}

#[test]
fn edits_leave_no_trace() {
    // More with `MOSAIC_ROUNDS=2000 cargo test -p mosaic_lsp random`.
    let rounds = std::env::var("MOSAIC_ROUNDS").ok();
    let rounds = rounds.and_then(|rounds| rounds.parse().ok()).unwrap_or(40);
    std::thread::scope(|scope| {
        for seed in [0x9e37_79b9_7f4a_7c15, 0x2545_f491_4f6c_dd1d] {
            scope.spawn(move || run(seed, rounds));
        }
    });
}

const LIST: &str = r#"import helper.{Seed, sow}
import main.{Bed, words}

const FEW: int = 2

/// All beds.
export component Beds {
  property seeds: List<Seed> = []
  computed many = seeds.count > FEW
  Column {
    if many { Text(words(.rain(mm: 1.0))) }
    for seed in seeds key seed.name { Bed(seeds: sow(seed)) }
  }
}

app Garden {
  id: "com.example.garden"
  Window(title: "Garden") { Beds(seeds: sow(Seed(name: "🌱"))) }
}
"#;

/// Whatever the server says about a change before everything is checked must be said in the end too, or have been there before. A message can
/// come late, but it may not come and go.
fn watch(seed: u64, rounds: usize) {
    let whole = [("helper", HELPER), ("main", MAIN), ("list", LIST)];
    let folder = Folder::package(&whole.map(|(name, text)| match name {
        "helper" => ("helper.mos", text),
        "main" => ("main.mos", text),
        _ => ("list.mos", text),
    }));
    let uris = whole.map(|(name, _)| folder.uri(&format!("src/{name}.mos")));
    let mut texts = whole.map(|(_, text)| text.to_owned());
    let mut client = Client::new(&[&folder]);
    for (uri, text) in uris.iter().zip(&texts) {
        client.open(uri, text);
    }
    let mut random = Random(seed);
    let mut quick = 0;
    for _ in 0..rounds {
        for uri in &uris {
            client.codes(uri);
        }
        // The answer comes after everything that was said until then.
        client.about("foldingRange", &uris[0]).expect("ranges");
        let before = client.diagnostics.clone();
        client.published.clear();
        let file = random.next(3);
        let text = &mut texts[file];
        if random.next(4) == 0 {
            whole[file].1.clone_into(text);
        } else {
            let start = random.place(text);
            let mut end = start + random.next(8);
            while !text.is_char_boundary(end.min(text.len())) {
                end += 1;
            }
            text.replace_range(
                start..end.min(text.len()),
                PIECES[random.next(PIECES.len())],
            );
        }
        client.replace(&uris[file], text);
        client.codes(&uris[file]);
        client.about("foldingRange", &uris[0]).expect("ranges");
        for said in &client.published {
            let uri = said.get("uri").and_then(Json::as_str).expect("a uri");
            let all =
                |of: Option<&Json>| of.map_or_else(Vec::new, |of| list(of, "diagnostics").to_vec());
            let (mut old, mut new) = (all(before.get(uri)), all(client.diagnostics.get(uri)));
            quick += usize::from(said.get("version").is_none());
            for message in list(said, "diagnostics") {
                if let Some(same) = new.iter().position(|other| other == message) {
                    new.remove(same);
                    continue;
                }
                // Places move with the text.
                let is_old = |other: &Json| {
                    ["code", "message"].map(|key| other.get(key))
                        == ["code", "message"].map(|key| message.get(key))
                };
                match old.iter().position(is_old) {
                    Some(same) => drop(old.remove(same)),
                    None => panic!(
                        "{message} came and went in {uri} after a change of {}:\n{}\nthen {}",
                        uris[file], texts[file], client.diagnostics[uri]
                    ),
                }
            }
        }
    }
    // Somebody who types needn't wait for the check of everything.
    assert!(quick > rounds / 4, "{quick} in {rounds} rounds");
    assert!(client.end());
}

#[test]
fn nothing_comes_and_goes() {
    let rounds = std::env::var("MOSAIC_ROUNDS").ok();
    let rounds = rounds.and_then(|rounds| rounds.parse().ok()).unwrap_or(150);
    std::thread::scope(|scope| {
        for seed in [0x9e37_79b9_7f4a_7c15, 0x2545_f491_4f6c_dd1d] {
            scope.spawn(move || watch(seed, rounds));
        }
    });
}

#[test]
fn every_prefix_can_be_worked_with() {
    // A file as it is while it is written from the first to the last letter.
    let folder = Folder::package(&[("helper.mos", HELPER), ("main.mos", "")]);
    let uri = folder.uri("src/main.mos");
    let mut client = Client::new(&[&folder]);
    client.open(&uri, "");
    let ends = MAIN
        .char_indices()
        .map(|(at, _)| at)
        .filter(|at| at % 7 == 0);
    for end in ends {
        client.replace(&uri, &MAIN[..end]);
        let at = position(MAIN, end);
        for method in ["completion", "signatureHelp", "hover"] {
            client.at(method, &uri, &at).expect("an answer");
        }
        client.about("semanticTokens/full", &uri).expect("colors");
    }
    assert!(client.end());
}
