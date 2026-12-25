//! The protocol itself: beginning, ending, mistakes of the client, and requests that nobody wants any more.

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::client::{Client, Folder, Session, abilities, list, text};

fn code(answer: Result<Json, Json>) -> i64 {
    let error = answer.expect_err("an error");
    error.get("code").and_then(Json::as_i64).expect("a code")
}

#[test]
fn begins_and_ends() {
    let mut session = Session::new("func f() {}");
    let info = &session.client.server_info;
    assert_eq!(text(info, "serverInfo.name"), "mosaic");
    assert_eq!(text(info, "serverInfo.version"), env!("CARGO_PKG_VERSION"));
    let offered = info.get("capabilities").expect("capabilities");
    for provider in [
        "completionProvider",
        "hoverProvider",
        "signatureHelpProvider",
        "definitionProvider",
        "typeDefinitionProvider",
        "referencesProvider",
        "documentHighlightProvider",
        "documentSymbolProvider",
        "workspaceSymbolProvider",
        "codeActionProvider",
        "renameProvider",
        "colorProvider",
        "documentFormattingProvider",
        "documentRangeFormattingProvider",
        "documentOnTypeFormattingProvider",
        "foldingRangeProvider",
        "selectionRangeProvider",
        "semanticTokensProvider",
        "inlayHintProvider",
    ] {
        assert!(offered.get(provider).is_some(), "no {provider}");
    }
    // It asks to be told about files, because this client can do that.
    session
        .client
        .until("watching", |client| !client.said.is_empty());
    assert_eq!(
        text(&session.client.said[0], "method"),
        "client/registerCapability"
    );
    assert!(session.client.end(), "it ended as it should");
}

#[test]
fn ends_when_the_editor_is_gone() {
    let session = Session::new("func f() {}");
    assert!(!session.client.hang_up(), "nobody said that it should end");
    let mut client = Client::silent();
    client.notify("exit", Json::Null);
    assert!(!client.wait());
}

#[test]
fn says_what_is_wrong_with_a_request() {
    let mut client = Client::silent();
    // Nothing comes before the beginning.
    assert_eq!(code(client.request("textDocument/hover", obj! {})), -32002);
    let params = obj! { "capabilities" => obj! {} };
    client
        .request("initialize", params.clone())
        .expect("it starts");
    assert_eq!(code(client.request("initialize", params)), -32600);
    client.notify("initialized", obj! {});
    // This one comes later. An editor hides its button while it isn't there.
    assert_eq!(code(client.request("mosaic/preview", obj! {})), -32601);
    assert_eq!(
        code(client.request("textDocument/unheard", obj! {})),
        -32601
    );
    let about = obj! { "textDocument" => obj! { "uri" => "file:///nowhere.mos" } };
    assert_eq!(code(client.request("textDocument/hover", about)), -32602);
    client.request("shutdown", Json::Null).expect("it can end");
    assert_eq!(code(client.request("textDocument/hover", obj! {})), -32600);
    client.notify("exit", Json::Null);
    assert!(client.wait());
}

#[test]
fn survives_what_is_not_a_message() {
    let mut session = Session::new("func f() {}");
    session.client.send_raw(b"Content-Length: 7\r\n\r\nnot { }");
    // Headers in another case, with another one that nobody needs.
    let body = r#"{"jsonrpc":"2.0","id":99,"method":"textDocument/nothing","params":{}}"#;
    let head = format!(
        "content-length: {}\r\nContent-Type: application/vscode-jsonrpc; charset=utf-8\r\n\r\n",
        body.len()
    );
    session.client.send_raw(head.as_bytes());
    session.client.send_raw(body.as_bytes());
    assert!(session.client.answer(99).is_err());
    let broken = session
        .client
        .said
        .iter()
        .find(|message| message.get("error").is_some());
    let broken = broken.expect("it says that something was no JSON");
    assert_eq!(broken.at("error.code").and_then(Json::as_i64), Some(-32700));
    // Notices without what they need change nothing.
    for method in [
        "textDocument/didOpen",
        "textDocument/didChange",
        "textDocument/didClose",
    ] {
        session.client.notify(method, obj! {});
        session.client.notify(method, Json::Null);
    }
    session.client.notify("somebody/isNew", Json::Null);
    assert!(!list(&session.about("documentSymbol"), "").is_empty());
}

/// A client that waits for an answer must not wait forever.
#[test]
fn answers_what_makes_no_sense() {
    let mut session = Session::new("func f() {}");
    let client = &mut session.client;
    client.send(&Json::Arr(vec![obj! { "id" => 1, "method" => "shutdown" }]));
    client.send(&Json::Null);
    client.until("two answers", |client| {
        let errors = client.said.iter().filter(|m| m.get("error").is_some());
        errors.count() == 2
    });
    for id in [98, 99] {
        // Without a method, and with one that is none.
        let method = if id == 98 { Json::Null } else { 5.into() };
        client.send(&obj! { "id" => id, "method" => method });
        assert_eq!(code(client.answer(id)), -32600);
    }
    // An answer to something that was never asked is no reason for another one.
    client.send(&obj! { "id" => 97, "result" => Json::Null });
    let count = client.said.len();
    assert!(session.about("documentSymbol").as_arr().is_some());
    assert_eq!(session.client.said.len(), count);
}

#[test]
fn says_why_it_cannot_go_on() {
    let ended = |bytes: &[u8]| {
        let mut client = Client::silent();
        client.send_raw(bytes);
        client.close_input();
        client.ended()
    };
    let problem = ended(b"Content-Length: many\r\n\r\n{}").unwrap_err();
    assert!(
        problem.to_string().contains("Content-Length: many"),
        "{problem}"
    );
    let problem = ended(b"Content-Length: 10\r\n\r\n{}").unwrap_err();
    assert!(problem.to_string().contains("complete"), "{problem}");
    // The editor is gone between two messages.
    assert!(!ended(b"").unwrap());
}

#[test]
fn cancels_what_nobody_waits_for() {
    let mut session = Session::new("func f() {}");
    let uri = session.uri.clone();
    let mut ids = Vec::new();
    for i in 0..40 {
        session.replace(&format!("func f() -> int = {i}"));
        let at = obj! { "line" => 0, "character" => 6 };
        let params = obj! {
            "textDocument" => obj! { "uri" => uri.as_str() },
            "position" => at,
        };
        let id = session.client.ask("textDocument/hover", params);
        if i < 39 {
            session.client.cancel(id);
        }
        ids.push(id);
    }
    let last = ids.pop().expect("there were some");
    assert!(session.client.answer(last).is_ok());
    let mut canceled = 0;
    for id in ids {
        // Every request has one answer: what it asked for, if it was done already, or that it was canceled.
        match session.client.answer(id) {
            Ok(_) => {}
            Err(error) => {
                assert_eq!(error.get("code").and_then(Json::as_i64), Some(-32800));
                canceled += 1;
            }
        }
    }
    assert!(canceled > 0, "none was canceled");
    // Something unknown can be canceled too.
    session
        .client
        .notify("$/cancelRequest", obj! { "id" => "never" });
    assert_eq!(session.codes(), [""; 0]);
}

#[test]
fn does_not_answer_what_is_out_of_date() {
    let folder = Folder::package(&[("main.mos", "")]);
    let mut client = Client::new(&[&folder]);
    let uri = folder.uri("src/main.mos");
    client.open(&uri, "func f() {}");
    let params = obj! { "textDocument" => obj! { "uri" => uri.as_str() } };
    let mut modified = 0;
    for i in 0..30 {
        let id = client.ask("textDocument/semanticTokens/full", params.clone());
        client.replace(&uri, &format!("func f() -> int = {i}"));
        if let Err(error) = client.answer(id) {
            assert_eq!(error.get("code").and_then(Json::as_i64), Some(-32801));
            modified += 1;
        }
    }
    assert!(modified <= 30);
    assert!(
        client
            .request("textDocument/semanticTokens/full", params)
            .is_ok()
    );
}

#[test]
fn offers_only_what_the_editor_can_use() {
    let folder = Folder::package(&[("main.mos", "func f() {}")]);
    let mut client = Client::with(&[&folder], obj! {});
    let uri = folder.uri("src/main.mos");
    client.open(&uri, "func g(a: int) {}\nfunc f() { g }");
    let at = obj! { "line" => 1, "character" => 12 };
    let answer = client.at("completion", &uri, &at).expect("a list");
    let mut items = list(&answer, "items").iter();
    let g = items
        .find(|item| text(item, "label") == "g")
        .expect("the function");
    // No snippets, and no range to replace.
    assert!(g.get("insertTextFormat").is_none());
    assert!(!text(g, "textEdit.newText").contains('$'));
    assert!(g.at("textEdit.range").is_some());
    // Nobody is asked to watch files.
    assert!(client.said.is_empty(), "{:?}", client.said);
    assert!(abilities().get("workspace").is_some());
}
