//! The machine against Node: both calculate the same expressions, in the kinds of JavaScript that the runtime and generated code have.

use std::process::Command;

use mosaic_base::json::Json;

use super::run::{Browser, Stop};
use super::value::V;
use crate::js::{Script, read};

const SHOW: &str = "const show = v => Array.isArray(v) ? '[' + v.map(show).join() + ']' : v instanceof Map ? 'Map' + show([...v]) \
    : v && typeof v === 'object' ? '{' + Object.entries(v).map(([k, x]) => k + ':' + show(x)).join() + '}' : typeof v + ' ' + String(v);\n";

const CASES: &[&str] = &[
    "[1 / 3, 1e21, 1e-7, -0, 123456789012, 5e-324, 1.7976931348623157e308, 0.1 + 0.2, NaN, 1 / 0]",
    "[(1234.5678).toFixed(2), (0.5).toFixed(0), (1.005).toFixed(2), (255).toString(16), (1e21).toString()]",
    "[7 % 3, -7 % 3, 2 ** 10, 5 / 0, 7 | 0, -1 >>> 0, 1 << 31, -5 >> 1, ~5, 6 & 3, 6 ^ 3, 2 ** 32 | 0, 1.9 | 0]",
    "['5' * 2, '5' + 2, 5 + '2', +'', +' 12 ', +'0x1f', +'1e3', +'x', +null, +undefined, +true, null + 1, [] + 1, [1, 2] + '']",
    "[1 == '1', null == undefined, null == 0, '' == 0, NaN != NaN, 'b' > 'a', 'a' < 'B', '10' < '9', 10 < '9', undefined < 1]",
    "[0 || 'x', '' ?? 'x', null ?? 'x', 1 && 2, 0 && 2, !!'', typeof null, typeof (() => 1), typeof 1n, void 0]",
    "[Math.round(-0.5), Math.round(2.5), Math.round(-2.5), Math.max(), Math.min(1, '0'), Math.hypot(3, 4), Math.sign(-3), Math.trunc(-1.5), Math.clz32(1)]",
    "[parseInt('12px'), parseInt('x'), parseInt('-7.9'), parseFloat('1.5em'), parseFloat('.5'), parseFloat('-1e2x'), parseFloat('e'), Number.isInteger(5.0)]",
    "[parseInt('ff0080ff', 16), parseInt('-0x1F'), parseInt('0x'), parseInt('102', 2), parseInt('zz', 36), parseInt('12', 1), parseInt('9', 0), parseInt('0x1f', 10)]",
    "(() => { try { throw Error('a') } catch (e) { return [e.message, e instanceof Error, TypeError('b') instanceof TypeError] } })()",
    "[12345678901234567890n * 3n, -7n / 2n, -7n % 2n, 1n << 70n, BigInt.asIntN(64, 1n << 63n), BigInt.asUintN(64, -1n), BigInt(12) === 12n, 2n > 1, Number(5n), 10n ** 20n + '']",
    "[[1, 2][-1], [][0 - 1], 'ab'[-1], [1][0.5], [1][NaN], ({})[-1], 'ab'[5], 'ab'[1], [1, 2]['1']]",
    "'a,b,,c'.split(',').concat('héllo wörld'.split(' '), ''.split(''), 'x'.split(''))",
    "['abcabc'.indexOf('c'), 'abcabc'.indexOf('c', 3), 'abc'.indexOf('x'), 'abcabc'.lastIndexOf('b'), 'a'.padStart(3, '-+'), 'ab'.repeat(2), ' x\\n'.trim(), 'ß'.toUpperCase()]",
    "['hello'.slice(-3), 'hello'.slice(1, -1), 'hello'.substring(3, 1), 'hello'.at(-1), 'hello'[1], 'hello'[9], 'h😀'.length, 'h😀'.codePointAt(1), [...'h😀'].length]",
    "['a-b-c'.replace('-', '+'), 'a-b-c'.replaceAll('-', () => '$&'), '2024-05'.replace(/(\\d+)-(\\d+)/, '$2/$1'), 'aXbX'.replace(/x/gi, m => m + '!'), 'abc'.replace(/(?<=a)b/, '[$&]')]",
    "['1234567.891'.replace(/\\B(?=(\\d{3})+$)/g, ','), '1234567'.replace(/\\B(?=(\\d{3})+$)/g, ','), '000120'.replace(/^0+/, ''), 'a1b22'.split(/\\d+/), 'a1b2'.split(/(\\d)/), 'abc'.split(/(?:)/)]",
    "[/(-?)(\\d*)\\.?(\\d*)/.exec('-12.50'), /^(?:Key|Digit)(.)$/.exec('KeyA')?.[1], /x/.exec('y'), 'v1 v22'.match(/v(\\d+)/g), 'a=1;b=2'.match(/(\\w)=(\\w)/).index, /^\\p{White_Space}/u.test('\\u00a0')]",
    "'yyyy-MM \\'of\\' d'.replace(/'([^']*)'|([A-Za-z])\\2*/g, (all, quoted, letter) => quoted ?? letter + all.length)",
    "[3, 1, 10, 2].sort().concat([3, 1, 10, 2].sort((a, b) => a - b), [1, 2, 3].reverse())",
    "[[1, [2, [3]]].flat(), [1, 2].flatMap(x => [x, x * 2]), [1, 2, 3, 4].filter(x => x % 2), [1, 2, 3].reduce((a, b) => a + b, 10), [5, 6].findIndex(x => x > 5), [1, 2, 3].includes(2)]",
    "(() => { const a = [1, 2, 3, 4, 5], b = a.splice(1, 2, 'x', 'y', 'z'); a.push(6); a.unshift(0); return [a, b, a.pop(), a.shift(), a.slice(-2), a.length] })()",
    "[Array.from({ length: 3 }, (_, i) => i * i), Array(3).fill(7), Array.from(new Set([1, 1, 2])), [, 1].length, Object.keys({ b: 1, 2: 1, a: 1, 1: 1 })]",
    "(() => { const m = new Map([['a', 1], ['b', 2]]); m.set('a', 3); m.delete('b'); m.set('c', 4); return [m.size, m.get('a'), m.has('b'), m, [...m.keys()]] })()",
    "(() => { const { a, b: { x = 5, y: d } = {}, rest = 3 } = { a: 1, b: { y: 2 } }; const [e, , f = 9, ...g] = [1, 2, undefined, 4, 5]; return [a, x, d, rest, e, f, g] })()",
    "(() => { let a = 1, b = 2; [a, b] = [b, a]; const o = { n: 1 }; o.n += 2; o.n++; o['m'] ??= 7; o.m ||= 8; o.n &&= o.n * 2; return [a, b, o, delete o.n, 'n' in o] })()",
    "(() => { const base = { get twice() { return this.n * 2 }, n: 1 }, o = { __proto__: base, n: 21 }; return [o.twice, o.n, base.twice, Object.keys(o)] })()",
    "(() => { let out = ''; outer: for (let i = 0; i < 4; i++) { for (const j of [0, 1, 2]) { if (j === i) continue outer; if (i === 3) break outer; out += i + '' + j + ' ' } } return out })()",
    "(() => { const all = []; const f = x => { try { if (x) throw new Error('e' + x); return 'ok' } catch (e) { all.push(e.message); return 'caught' } finally { all.push('end') } }; return [f(0), f(1), all] })()",
    "(() => { const fs = []; for (let i = 0; i < 3; i++) fs.push(() => i); let n = 0; do n++; while (n < 5); while (n) if (--n === 2) break; return [fs.map(f => f()), n] })()",
    "(() => { const log = []; const inner = function* (x) { log.push(x); return x + 1 }, outer = function* () { const a = yield* inner(1); log.push(a); yield a; log.push('later') }; const r = outer().next(); return [r.done, r.value, log] })()",
    "((a, b = a + 1, ...c) => [a, b, c])(1, undefined, 3, 4).concat((x => x?.y?.z)(null), (x => x?.y.z)({ y: { z: 3 } }), (x => x.f?.())({}))",
    "[JSON.parse('{\"a\": [1, -2.5e3, \"x\\\\u0041\", true, null], \"b\": {}}'), JSON.stringify('a\"\\n\\u2028'), (() => { try { JSON.parse('{') } catch (e) { return e instanceof SyntaxError } })()]",
    "[null.x, 1]",
    "[Array.from(new Intl.Segmenter('en').segment('a\u{e9}!'), part => part.segment), [...new TextEncoder().encode('\u{e9}')], [[195, 169], [255]].map(bytes => { try { return new TextDecoder('utf-8', { fatal: true }).decode(new Uint8Array(bytes)) } catch { return 'no text' } })]",
    "(() => { const a = new Uint8Array([1, 2, 300, -1]), b = new Uint8Array(4); b.set(a), b[1] = 7, b[9] = 1; const c = b.subarray(0, 2); c[0] = 5; const d = new Uint8Array(b.buffer, 0, 3); d.copyWithin(1, 0); return [[...a], [...b], [...c], [...d], b.buffer.byteLength, a.slice(1, -1).length, a[4], a[0.5], a.length] })()",
    "[new Uint8Array([3, 4]).join(), [...new Uint8Array(3).fill(258)], new Uint8Array([1, 2]).every(x => x > 0), new Uint8Array([1, 2]).reduce((a, b) => a + b, ''), new Uint8Array([5]) + '', Array.isArray(new Uint8Array), new Uint8Array() instanceof Uint8Array, [...new Uint8Array([1, 2, 3, 4, 5]).copyWithin(3, 0)]]",
    "undefined()",
    "`a${1 + 1}b${[1, 2]}c${null}`",
    "[encodeURIComponent('crème/a b%'), decodeURIComponent('cr%C3%A8me%2Fa%20b%25'), (() => { try { return decodeURIComponent('%zz') } catch { return 'no address' } })()]",
    "[String.fromCodePoint(128512), 'z'.charCodeAt(0), encodeURIComponent('a_b-c'), decodeURIComponent('abc'), Object.assign({ a: 1 }, { b: 2 }), Object.entries({ x: 1 }), Object.is(-0, 0)]",
];

#[test]
fn calculates_what_node_calculates() {
    let functions = CASES.iter().map(|case| {
        format!("() => {{ try {{ return show({case}) }} catch (e) {{ return 'throws' }} }},\n")
    });
    let functions = functions.collect::<String>();
    let text = format!("(() => {{ {SHOW} return [{functions}] }})()");
    let mut script = Script::default();
    let all = read::own_expression(&text, &mut script.vars).expect("it can be read");
    let browser = Browser::new(&script, "/");
    let Ok(all) = browser.value(&all) else {
        panic!("a list of functions")
    };
    let one = |i: usize| {
        let f = browser.get_at(&all, &V::int(i))?;
        browser.text(&browser.call(&f, Vec::new())?)
    };
    let found: Vec<String> = (0..CASES.len())
        .map(|i| match one(i) {
            Ok(text) => text.to_string(),
            Err(Stop::Asks(what)) => format!("asks for {what}"),
            Err(Stop::Unknown(what, _)) => format!("asks for {what}"),
            Err(Stop::Throws(_) | Stop::Waits(_)) => "stops".to_owned(),
        })
        .collect();
    let print = format!("for (const f of {text}) console.log(JSON.stringify(f()));");
    let node = Command::new("node")
        .args(["--input-type=module", "-e", &print])
        .output();
    let node = node.expect("Node runs");
    let wanted = String::from_utf8(node.stdout).expect("text");
    assert!(
        node.status.success(),
        "{}",
        String::from_utf8_lossy(&node.stderr)
    );
    let mut wrong = String::new();
    for ((case, found), wanted) in CASES.iter().zip(found).zip(wanted.lines()) {
        let found = Json::Str(found);
        let wanted = Json::parse(wanted).expect("a text");
        if found != wanted {
            wrong += &format!("{case}\n  found  {found}\n  wanted {wanted}\n");
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}
