//! What the server can do, as it tells the client.

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::protocol::Client;
use crate::{actions, tokens, uri};

/// The answer to `initialize`.
pub fn server(client: &Client) -> Json {
    let strings = |items: &[&str]| -> Json {
        let items = items.iter().map(|item| Json::from(*item));
        Json::Arr(items.collect())
    };
    let completion = obj! {
        // A space and the others give something only where one thing is meant, such as an event after `on`.
        "triggerCharacters" => strings(&[".", " ", "(", ",", ":", "{", "$"]),
        "resolveProvider" => true,
        "completionItem" => obj! { "labelDetailsSupport" => true },
    };
    let semantic = obj! {
        "legend" => obj! {
            "tokenTypes" => strings(tokens::TYPES),
            "tokenModifiers" => strings(tokens::MODIFIERS),
        },
        "range" => true,
        "full" => obj! { "delta" => true },
    };
    let kinds = strings(actions::KINDS);
    let mut can = obj! {
        "positionEncoding" => "utf-16",
        "textDocumentSync" => obj! {
            "openClose" => true,
            "change" => 2,
            "save" => true,
        },
        "completionProvider" => completion,
        "hoverProvider" => true,
        "signatureHelpProvider" => obj! {
            "triggerCharacters" => strings(&["(", ","]),
            "retriggerCharacters" => strings(&[")"]),
        },
        "definitionProvider" => true,
        "typeDefinitionProvider" => true,
        "referencesProvider" => true,
        "documentHighlightProvider" => true,
        "documentSymbolProvider" => true,
        "workspaceSymbolProvider" => true,
        "codeActionProvider" => obj! { "codeActionKinds" => kinds },
        "documentFormattingProvider" => true,
        "documentRangeFormattingProvider" => true,
        "documentOnTypeFormattingProvider" => obj! { "firstTriggerCharacter" => "}" },
        "renameProvider" => match client.prepare_rename {
            true => obj! { "prepareProvider" => true },
            false => true.into(),
        },
        "foldingRangeProvider" => true,
        "selectionRangeProvider" => true,
        "colorProvider" => true,
        "semanticTokensProvider" => semantic,
        "inlayHintProvider" => true,
    };
    let mut workspace = obj! {
        "workspaceFolders" => obj! { "supported" => true, "changeNotifications" => true },
    };
    if client.documents_of_server
        && let Json::Obj(fields) = &mut workspace
    {
        let content = obj! { "schemes" => strings(&[uri::STD]) };
        fields.push(("textDocumentContent".into(), content));
    }
    if let Json::Obj(fields) = &mut can {
        fields.push(("workspace".into(), workspace));
    }
    obj! {
        "capabilities" => can,
        "serverInfo" => obj! { "name" => "mosaic", "version" => env!("CARGO_PKG_VERSION") },
    }
}
