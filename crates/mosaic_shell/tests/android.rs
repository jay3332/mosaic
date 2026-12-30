//! Rust and Java have to agree on the methods that each calls of the other. No compiler sees both, and a mistake would only show on a device, so
//! this compares the sources.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// The types of a method: parameters and result, as Rust names them.
type Signature = (Vec<String>, String);

fn read(path: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

/// Leaves out comments and joins everything into words that are one space apart.
fn plain(source: &str) -> String {
    let mut text = String::new();
    let mut rest = source;
    while let Some(start) = rest.find("/*") {
        text.push_str(&rest[..start]);
        rest = &rest[start..];
        rest = &rest[rest.find("*/").unwrap() + 2..];
    }
    text.push_str(rest);
    let lines = text
        .lines()
        .map(|l| l.split(" //").next().unwrap().trim_start());
    let lines = lines.filter(|l| !l.starts_with("//") && !l.starts_with('@'));
    let words = lines.collect::<Vec<_>>().join(" ");
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    words
        .replace("( ", "(")
        .replace(" )", ")")
        .replace(",)", ")")
}

/// What is between the parentheses that open here, and what follows them.
fn parentheses(text: &str) -> (&str, &str) {
    assert!(text.starts_with('('), "{}", &text[..40.min(text.len())]);
    let mut depth = 0;
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return (&text[1..i], &text[i + 1..]);
        }
    }
    panic!("not closed");
}

fn from_java(name: &str) -> String {
    let known = [
        ("void", "void"),
        ("boolean", "jboolean"),
        ("int", "jint"),
        ("long", "jlong"),
        ("float", "jfloat"),
        ("double", "jdouble"),
        ("String", "JString"),
        ("String[]", "[JString]"),
        ("long[]", "[jlong]"),
        ("CharSequence", "java.lang.CharSequence"),
        ("Class<?>", "java.lang.Class"),
        ("Part", "dev.mosaic.Part"),
        ("Context", "android.content.Context"),
        ("Bundle", "android.os.Bundle"),
        ("View", "android.view.View"),
        ("Surface", "android.view.Surface"),
        (
            "AccessibilityNodeInfo",
            "android.view.accessibility.AccessibilityNodeInfo",
        ),
    ];
    known
        .iter()
        .find(|k| k.0 == name)
        .map_or_else(|| format!("? {name}"), |k| k.1.into())
}

/// The methods of a class: those that Rust implements, and those that Java does. Either the static ones, or those of objects.
fn java_methods(class: &str, is_static: bool) -> [BTreeMap<String, Signature>; 2] {
    let source = plain(&read(&format!("android/java/dev/mosaic/{class}.java")));
    let mut methods = [BTreeMap::new(), BTreeMap::new()];
    // A declaration follows the end of another or of a field.
    for part in source.split_inclusive(['{', '}', ';']) {
        let Some(open) = part.find('(') else { continue };
        let words: Vec<_> = part[..open].split_whitespace().collect();
        let known = [
            "private",
            "protected",
            "public",
            "static",
            "native",
            "final",
        ];
        let own: Vec<_> = words.iter().filter(|w| !known.contains(w)).collect();
        let [result, name] = own[..] else { continue };
        let native = words.contains(&"native");
        if words.contains(&"static") != is_static
            || !(native || part.ends_with('{'))
            || *result == "new"
            || *result == "else"
        {
            continue;
        }
        let parameters = parentheses(&part[open..]).0;
        let types = parameters.split(", ").filter(|p| !p.is_empty()).map(|p| {
            let words: Vec<_> = p.split(' ').filter(|w| *w != "final").collect();
            from_java(words[0])
        });
        methods[usize::from(!native)]
            .insert(name.to_string(), (types.collect(), from_java(result)));
    }
    methods
}

/// Reads `(a: T, b: U) -> R`, where the result can be missing.
fn from_rust(text: &str) -> Signature {
    let (parameters, rest) = parentheses(text);
    let types = parameters
        .split(", ")
        .filter(|p| !p.is_empty())
        .map(|p| p.split_once(": ").unwrap().1.to_owned());
    let result = rest.trim_start().strip_prefix("-> ");
    let result = result.map_or("void", |r| r.split([' ', ')', '}']).next().unwrap());
    (types.collect(), result.to_owned())
}

/// `low_memory` as `lowMemory`.
fn camel(name: &str) -> String {
    let mut words = name.split('_');
    let first = words.next().unwrap().to_owned();
    words.fold(first, |all, word| {
        all + &word[..1].to_uppercase() + &word[1..]
    })
}

#[test]
fn rust_implements_what_the_activity_declares() {
    let [native, _] = java_methods("MosaicActivity", false);
    assert!(native.len() > 20, "{native:?}");
    assert_eq!(native, implemented("src/android/natives.rs", "fn "));
}

/// The native methods that Rust has there.
fn implemented(file: &str, start: &str) -> BTreeMap<String, Signature> {
    let source = plain(&read(file));
    let start = format!("native_method! {{ {start}");
    let methods = source.split(&start).skip(1);
    let method = |part: &str| {
        let (name, _) = part.split_once('(').unwrap();
        (camel(name), from_rust(&part[name.len()..]))
    };
    methods.map(method).collect()
}

#[test]
fn rust_and_the_clipboard_agree() {
    let [native, java] = java_methods("Clipboard", true);
    assert_eq!(native.len(), 1);
    assert_eq!(native, implemented("src/android/forms.rs", "static fn "));
    let source = plain(&read("src/android/forms.rs"));
    let mut calls = 0;
    for part in source.split("jni_sig!(").skip(1) {
        let signature = from_rust(parentheses(&format!("({part}")).0.trim());
        let name = part.split_once("jni_str!(\"").unwrap().1;
        let name = name.split('"').next().unwrap();
        assert_eq!(java.get(name), Some(&signature), "{name}");
        calls += 1;
    }
    assert_eq!(calls, 5);
}

#[test]
fn the_activity_has_what_rust_calls() {
    let [_, mut java] = java_methods("MosaicActivity", false);
    // From `android.app.Activity`.
    let system = [
        ("finish", vec![], "void"),
        ("setTitle", vec!["java.lang.CharSequence"], "void"),
        ("moveTaskToBack", vec!["jboolean"], "jboolean"),
    ];
    for (name, parameters, result) in system {
        java.insert(
            name.into(),
            (
                parameters.into_iter().map(String::from).collect(),
                result.into(),
            ),
        );
    }
    let source = plain(&read("src/android/activity.rs"));
    let (mut calls, mut of_parts) = (0, 0);
    // Each function calls one method.
    for function in source.split("fn ").filter(|f| f.contains("jni_str!(")) {
        let name = function
            .split_once("jni_str!(\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        let signature = if function.contains("self.simple(") {
            (vec![], "void".into())
        } else if function.contains("self.flag(") {
            (vec!["jboolean".into()], "void".into())
        } else {
            let start = function.find("jni_sig!(").unwrap() + "jni_sig!".len();
            from_rust(parentheses(&function[start..]).0)
        };
        let part = function.split_once("self.part(\"");
        let part = part.map(|(_, rest)| rest.split('"').next().unwrap());
        let of_part = part.map(|class| {
            let [_, java] = java_methods(class, false);
            java
        });
        let java = of_part.as_ref().unwrap_or(&java);
        assert_eq!(java.get(name), Some(&signature), "{part:?} {name}");
        calls += 1;
        of_parts += usize::from(part.is_some());
    }
    assert!(calls > 15, "{calls}");
    assert_eq!(of_parts, 6);
}
