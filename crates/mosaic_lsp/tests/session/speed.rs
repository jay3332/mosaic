//! Answers in a package with a thousand files, right after an edit.

use std::time::{Duration, Instant};

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::client::{Client, Folder, cursor, list, position, text};

const FILES: usize = 1000;

fn module(i: usize) -> String {
    let other = (i + 1) % FILES;
    let far = (i * 7 + 3) % FILES;
    format!(
        r#"//! Module {i}.
import part_{other}.{{Item{other}, make_{other}}}
import part_{far}.{{make_{far}, size_{far}}}
import std.ui.{{Button}}

/// What module {i} is about.
export struct Item{i} {{
  title: string
  count: int = {i}
  parts: List<string> = []
}}

/// Makes one.
export func make_{i}(title: string) -> Item{i} = Item{i}(title: title, parts: ["a", "b"])

export func size_{i}(item: Item{i}) -> int {{
  var total = item.count
  for part in item.parts {{
    if part.is_empty {{ continue }}
    total += part.count
  }}
  return total + item.title.count + size_{far}(make_{far}("a"))
}}

export func both_{i}() -> string {{
  let next: Item{other} = make_{other}("$i")
  return "${{next.title}} ${{next.count}}"
}}

export component Card{i} {{
  property item: Item{i} = make_{i}("Card")
  state is_open = false
  Column(gap: space.md) {{
    Text(item.title)
    Text("${{size_{i}(item)}}")
    if is_open {{ for part in item.parts key part {{ Text(part) }} }}
    Button(on click => is_open = !is_open) {{ "Open" }}
  }}
}}
"#
    )
    .replace("$i", &i.to_string())
}

/// The times of requests right after an edit, in a package with a thousand files. Prints them. How long they may take
/// depends on the machine and on what else it does, so the limit here is only for something that has gone very wrong;
/// `cargo test --release -p mosaic_lsp speed -- --nocapture` tells how fast it is.
#[test]
fn a_thousand_files() {
    let folder = Folder::package(&[]);
    for i in 0..FILES {
        folder.write(&format!("src/part_{i}.mos"), &module(i));
    }
    let start = Instant::now();
    let mut client = Client::new(&[&folder]);
    let uri = folder.uri("src/part_500.mos");
    let mut now = module(500);
    client.open(&uri, &now);
    let codes = client.codes(&uri);
    assert!(codes.is_empty(), "{codes:?}");
    println!(
        "{FILES} files: everything is known after {:?}",
        start.elapsed()
    );
    let mut times: Vec<(&str, Vec<Duration>)> = Vec::new();
    let whole = |now: &str| obj! { "start" => position("", 0), "end" => position(now, now.len()) };
    for round in 0..12 {
        // One more letter of `let more = item.tit`, which is asked about.
        let typed = format!("  let more_{round} = item.tit‸\n  return total");
        let (line, _) = cursor(&typed);
        let place = now.find("  return total").expect("the function");
        let range = obj! {
            "start" => position(&now, place),
            "end" => position(&now, place + "  return total".len()),
        };
        now.replace_range(place..place + "  return total".len(), &line);
        let at = position(&now, place + typed.find('‸').expect("a cursor"));
        let requests: [(&str, Vec<(&str, Json)>); 7] = [
            ("completion", vec![("position", at.clone())]),
            ("hover", vec![("position", at.clone())]),
            ("signatureHelp", vec![("position", at.clone())]),
            ("semanticTokens/full", Vec::new()),
            ("inlayHint", vec![("range", whole(&now))]),
            ("documentSymbol", Vec::new()),
            (
                "references",
                vec![("position", at.clone()), ("context", obj! {})],
            ),
        ];
        // Each of them comes first after an edit, so that nothing is known yet.
        for (i, (method, more)) in requests.into_iter().enumerate() {
            let change = match i {
                0 => obj! { "range" => range.clone(), "text" => line.as_str() },
                _ => {
                    now.push(' ');
                    let end = position(&now, now.len() - 1);
                    obj! { "range" => obj! { "start" => end.clone(), "end" => end }, "text" => " " }
                }
            };
            client.change(&uri, vec![change]);
            let mut fields = vec![("textDocument".to_owned(), obj! { "uri" => uri.as_str() })];
            fields.extend(more.into_iter().map(|(key, value)| (key.to_owned(), value)));
            let start = Instant::now();
            let answer = client.request(&format!("textDocument/{method}"), Json::Obj(fields));
            let time = start.elapsed();
            let answer = answer.expect("an answer");
            if method == "completion" {
                assert_eq!(text(&list(&answer, "items")[0], "label"), "title");
            }
            match times.iter_mut().find(|(known, _)| *known == method) {
                Some((_, all)) => all.push(time),
                None => times.push((method, vec![time])),
            }
        }
    }
    for (method, all) in &mut times {
        all.sort();
        let (middle, last) = (all[all.len() / 2], all[all.len() - 1]);
        println!("{method:22} {middle:>10.2?} in the middle, {last:>10.2?} at most");
        assert!(middle < Duration::from_secs(5), "{method} takes {middle:?}");
    }
    assert!(client.end());
}
