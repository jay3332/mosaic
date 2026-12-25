//! Every name that could be a word of the language, in every place, through the checker.

mod common;

use mosaic_bind::model::{
    Effect, Enum, Field, Func, Group, Handle, ItemKind, Library, Origin, Param, Pass, Struct, Type,
};
use mosaic_bind::names::{Names, Params, is_case, is_field, is_usable};
use mosaic_bind::write;

const WORDS: &[&str] = &[
    // JavaScript, C and Mosaic.
    "abstract",
    "action",
    "actor",
    "and",
    "animate",
    "any",
    "as",
    "async",
    "await",
    "bool",
    "break",
    "case",
    "catch",
    "char",
    "class",
    "close",
    "component",
    "computed",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "derived",
    "do",
    "effect",
    "element",
    "else",
    "enum",
    "env",
    "export",
    "extends",
    "extern",
    "false",
    "file",
    "final",
    "finally",
    "float",
    "for",
    "from",
    "func",
    "function",
    "get",
    "global",
    "goto",
    "hook",
    "if",
    "implements",
    "import",
    "in",
    "init",
    "instanceof",
    "int",
    "interface",
    "is",
    "it",
    "key",
    "lambda",
    "let",
    "link",
    "list",
    "long",
    "loop",
    "macro",
    "map",
    "match",
    "me",
    "mod",
    "module",
    "move",
    "mut",
    "needs",
    "new",
    "nil",
    "none",
    "not",
    "null",
    "of",
    "on",
    "operator",
    "or",
    "out",
    "package",
    "private",
    "prop",
    "protected",
    "provide",
    "pub",
    "public",
    "pure",
    "raise",
    "ref",
    "register",
    "render",
    "repeat",
    "return",
    "self",
    "service",
    "set",
    "short",
    "signal",
    "signed",
    "sizeof",
    "spec",
    "state",
    "static",
    "store",
    "string",
    "struct",
    "style",
    "super",
    "switch",
    "sync",
    "task",
    "template",
    "test",
    "then",
    "this",
    "throw",
    "to",
    "token",
    "trait",
    "true",
    "try",
    "type",
    "typedef",
    "typeof",
    "union",
    "unsigned",
    "use",
    "using",
    "var",
    "variant",
    "version",
    "view",
    "void",
    "volatile",
    "watch",
    "when",
    "where",
    "while",
    "with",
    "yield",
    "_",
    "__",
    "$",
    "$a",
    "a$b",
    "a b",
    "a-b",
    "1a",
    "é",
    "Ünit",
    "",
    "Map",
    "List",
    "String",
    "Result",
    "View",
    "HTMLElement",
];

#[test]
fn accepted() {
    let mut library = Library::new(Origin::Js {
        package: "words".into(),
        version: Some("1".into()),
    });
    let mut names = Names::new("words");
    let (mut funcs, mut params, mut types) = (Vec::new(), Vec::new(), Vec::new());
    let mut made = Params::default();
    for word in WORDS {
        let name = names.function(word);
        funcs.push(
            ItemKind::Func(Func {
                foreign: (name != *word).then(|| "a".to_owned()),
                name,
                params: Vec::new(),
                result: Type::Void,
                effect: Effect::UNKNOWN,
            })
            .item(),
        );
        params.push(Param {
            name: made.name(word),
            ty: Type::Float,
            pass: Pass::In,
        });
    }
    let name = names.function("everything");
    funcs.push(
        ItemKind::Func(Func {
            name,
            foreign: None,
            params,
            result: Type::Void,
            effect: Effect::UNKNOWN,
        })
        .item(),
    );
    for word in WORDS {
        types.push(
            ItemKind::Handle(Handle {
                name: names.ty(word),
                foreign: "a".into(),
                close: None,
            })
            .item(),
        );
    }
    let fields = (WORDS.iter())
        .filter(|word| is_usable(word) && is_field(word))
        .map(|word| Field {
            name: (*word).into(),
            ty: Type::Float,
            can_leave_out: false,
            docs: String::new(),
        })
        .collect();
    types.push(
        ItemKind::Struct(Struct {
            name: names.ty("fields"),
            fields,
        })
        .item(),
    );
    let cases = WORDS
        .iter()
        .filter(|word| is_case(word))
        .map(|word| (*word).to_owned())
        .collect();
    library.enums.push(Enum {
        name: names.ty("cases"),
        cases,
        docs: String::new(),
    });
    library
        .groups
        .extend([types, funcs].map(|items| Group { title: None, items }));
    let text = write::write(&library).unwrap();
    common::accepted("words", &text);
}
