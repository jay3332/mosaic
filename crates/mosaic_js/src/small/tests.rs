use mosaic_base::{Span, Symbol};

use super::make_small;
use crate::js::Script;
use crate::js::read;
use crate::js::scope;
use crate::js::tree::Item;
use crate::js::write::{Style, write};

/// The short form of `f`, whose text is given.
fn small(text: &str) -> String {
    let mut script = Script::default();
    let text = format!("export const f = {text};\n");
    let items = read::module(&text, &mut script.vars).expect("JavaScript");
    let mut value = items.into_iter().next().expect("f").value;
    scope::resolve(&mut value, &Default::default(), &script.vars);
    let var = script.vars.add(Symbol::new("f"));
    script.items.push(Item {
        var,
        value,
        at: Span::default(),
        pure: true,
    });
    make_small(&mut script);
    let style = Style {
        is_readable: false,
        shortens_properties: false,
        maps: false,
    };
    let code = write(&script, style).code;
    let code = code.trim_end().strip_suffix(';').expect("one constant");
    code.split_once('=').expect("a value").1.to_owned()
}

#[track_caller]
fn check(all: &[(&str, &str)]) {
    for (text, wanted) in all {
        assert_eq!(small(text), *wanted, "{text}");
    }
}

#[test]
fn values_move() {
    check(&[
        ("a => { const b = g(a); return b + 1 }", "a=>g(a)+1"),
        (
            "(a, b) => { const c = g(a); const d = g(b); return h(c, d) }",
            "(a,b)=>h(g(a),g(b))",
        ),
        // The order of effects stays.
        (
            "(a, b) => { const c = g(a); const d = g(b); return h(d, c) }",
            "(a,b)=>{let c=g(a);return h(g(b),c)}",
        ),
        (
            "(a, b) => { const c = g(a); return b && c }",
            "(a,b)=>{let c=g(a);return b&&c}",
        ),
        (
            "(a, b) => { const c = a.x; return b.y && c }",
            "(a,b)=>b.y&&a.x",
        ),
        (
            "(a, b) => { const c = a.x; return g(b) + c }",
            "(a,b)=>{let c=a.x;return g(b)+c}",
        ),
        // Into functions and loops, nothing goes.
        (
            "a => { const b = a.x; return () => b }",
            "a=>{let b=a.x;return()=>b}",
        ),
        (
            "a => { const b = []; while (g()) b.push(a) }",
            "a=>{let b=[];while(g())b.push(a)}",
        ),
        // A method keeps its object only where it had it.
        (
            "a => { const b = a.x; return b(1) }",
            "a=>{let b=a.x;return b(1)}",
        ),
        ("a => { const b = a, c = 1; return b + c }", "a=>{let b=a,c=1;return b+c}"),
        ("a => { const b = a; return b + b }", "a=>a+a"),
        (
            "a => { let b = a; b = g(b); return b }",
            "a=>{let b=a;return b=g(b),b}",
        ),
        ("a => { const b = g(a); const c = a.x; return 1 }", "a=>(g(a),1)"),
    ]);
}

#[test]
fn statements_join() {
    check(&[
        ("a => { g(); if (a) h(); return 1 }", "a=>(g(),a&&h(),1)"),
        ("a => { if (!a) h(); else g() }", "a=>{a?g():h()}"),
        (
            "a => { if (a) return 1; if (g()) return 2; return 3 }",
            "a=>a?1:g()?2:3",
        ),
        (
            "a => { let b; if (a) b = 1; else b = 2; g(b, b) }",
            "a=>{let b;b=a?1:2,g(b,b)}",
        ),
        ("a => { if (a) { g(); return } h() }", "a=>{if(a){g();return}h()}"),
        ("a => { a = a + 1; a -= 2; return a }", "a=>(++a,a-=2,a)"),
        ("a => { { g() } return a; h() }", "a=>(g(),a)"),
        ("a => a > 1 ? true : false", "a=>a>1"),
        ("a => { let b = 0; for (const c of a) b += c; return b }", "a=>{let b=0;for(let c of a)b+=c;return b}"),
    ]);
}
