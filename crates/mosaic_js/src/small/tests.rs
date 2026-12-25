use mosaic_base::{Span, Symbol};

use super::make_small;
use crate::js::names::Names;
use crate::js::print::Printer;
use crate::js::tree::Item;
use crate::js::{Script, read, scope};

/// The short form of a function whose text is given, with the names that it had.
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
    let names = Names::readable(&script);
    let mut out = Printer::new(&names, false, false);
    out.expr(&script.items[0].value, 0);
    out.finish().0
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
        // Functions that come first use them later.
        (
            "a => { const f = () => c; const b = g(a); const c = b; return h(f, b) }",
            "a=>{let f=()=>b,b=g(a);return h(f,b)}",
        ),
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
            "(a, b) => { const c = a._0; return g(b) + c }",
            "(a,b)=>g(b)+a._0",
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
        (
            "a => { const b = a, c = 1; return b + c }",
            "a=>{let b=a,c=1;return b+c}",
        ),
        ("a => { const b = a; return b + b }", "a=>a+a"),
        ("a => { let b = a; b = g(b); return b }", "a=>g(a)"),
        (
            "a => { const b = g(a); const c = a.x; return 1 }",
            "a=>(g(a),1)",
        ),
    ]);
}

#[test]
fn results_are_taken_apart() {
    let ok = "{ _tag: 0, _0: g(a) }";
    let error = "{ _tag: 1, _0: `${a}` }";
    let check = |rest: &str, wanted: &str| {
        let text = format!("a => {{ const r = h(a) ? {ok} : {error}; {rest} }}");
        assert_eq!(small(&text), wanted, "{text}");
    };
    // `h(a)?`
    check(
        "if (r._tag === 1) return r; const x = r._0; return x * x",
        "a=>{if(!h(a))return{_tag:1,_0:`${a}`};let r=g(a);return r*r}",
    );
    check(
        "if (r._tag === 1) return { _tag: 1, _0: r._0 }; return r._0",
        "a=>h(a)?g(a):{_tag:1,_0:`${a}`}",
    );
    // What isn't looked at is made anyway if that does something.
    check("if (r._tag !== 0) return 2; return 1", "a=>h(a)?(g(a),1):2");
    check("return r._tag === 0 ? r._0 : ''", "a=>h(a)?g(a):\"\"");
    check(
        "if (r._tag === 1) k(r._0, r); else k(r._0); return 1",
        "a=>{if(h(a))k(g(a));else{let r={_tag:1,_0:`${a}`};k(r._0,r)}return 1}",
    );
    // Both cases go on to somebody who asks again.
    let twice =
        format!("a => {{ const r = h(a) ? {ok} : {error}; if (r._tag === 1) k(); return r }}");
    let wanted = "a=>{let r=h(a)?{_tag:0,_0:g(a)}:{_tag:1,_0:`${a}`};return r._tag===1&&k(),r}";
    assert_eq!(small(&twice), wanted);
    // Conditions of styles ask for the case of a value that is made only for that. Parameters stay.
    let asked = "(a, b) => a ? { _tag: 3, _0: b.c }?._tag === 3 : false";
    assert_eq!(small(asked), "(a,b)=>!!a");
    // A `Tristate` made from a `bool` becomes a word.
    let word = "a => [null, 'false', 'true', 'mixed'][(a ? 2 : 1) ?? 0]";
    assert_eq!(small(word), "a=>a?\"true\":\"false\"");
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
            "a=>{let b=a?1:2;g(b,b)}",
        ),
        (
            "a => { if (a) { g(); return } h() }",
            "a=>{if(a){g();return}h()}",
        ),
        (
            "a => { if (a) return 1; else if (g()) { const b = h(); return b * b } else g() }",
            "a=>{if(a)return 1;if(g()){let b=h();return b*b}g()}",
        ),
        (
            "a => { for (;;) if (a) h(); else { g(); break } }",
            "a=>{for(;;){if(!a){g();break}h()}}",
        ),
        (
            "a => { if (!false) g(a); else h(); if (true && !true) h(); return false || a ? 1 : 2 }",
            "a=>(g(a),a?1:2)",
        ),
        ("a => { a = a + 1; a -= 2; return a }", "a=>(++a,a-2)"),
        (
            "a => { let b; const c = g(a); if (c) b = c.x; else b = 2; b = b * b; return b }",
            "a=>{let c=g(a),b=c?c.x:2;return b*b}",
        ),
        // Somebody looks at it later.
        (
            "a => { try { a = g(); return a } finally { h(a) } }",
            "a=>{try{return a=g(),a}finally{h(a)}}",
        ),
        (
            "a => { let b; h(() => b); b = g(a); return b }",
            "a=>{let b;return h(()=>b),b=g(a),b}",
        ),
        ("a => { { g() } return a; h() }", "a=>(g(),a)"),
        ("a => a > 1 ? true : false", "a=>a>1"),
        (
            "a => { let b = 0; for (const c of a) b += c; return b }",
            "a=>{let b=0;for(let c of a)b+=c;return b}",
        ),
    ]);
}
