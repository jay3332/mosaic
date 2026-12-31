//! `Url` of the library says the same about random addresses as `URL` in Node, except where one of them is known to be different.
//!
//! `SEEDS=100 FIRST_SEED=10 cargo test -p mosaic_js --test urls` tries more of them.

mod common;

use std::fmt::Write as _;

use common::module::from_env;
use mosaic_base::json::Json;
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_js::{Entry, Options, generate};

const STARTS: &[&str] = &[
    "http:", "https:", "HTTPS:", "ws:", "wss:", "ftp:", "file:", "notes:", "mailto:", "tel:",
    "data:", "x:", " http:", "ht\ntp:", "h-t:", "1:", ":", "",
];
const SLASHES: &[&str] = &["//", "//", "//", "/", "", "///", "\\\\", "\\/"];
const HOSTS: &[&str] = &[
    "ada.dev",
    "A.b",
    "127.0.0.1",
    "[::1]",
    "x",
    "a_b.c",
    "1.2",
    "0x1.2",
    "a%41.dev",
    "a.1",
    "[1::2]",
    "a..b",
    "a.",
    "-a",
    "ada.dev:8080",
    "u@h",
    "u:p@h:1",
    "",
    ".",
    "[1:2:3:4:5:6:7:8]",
    "[1:0:0:4:0:0:0:8]",
    "0x",
    "4294967295",
    "4294967296",
    "1.65536",
    "1.2.65535",
    "08.1",
    "a.0x",
    "a.09",
    "%31",
    "%2e",
    "a%2fb",
    "[1:2:3:4:5:6:1.2.3.4]",
    "[::1.2.3.256]",
    "[::01.2.3.4]",
    "[0001::]",
    "[::1%25a]",
];
const PATHS: &[&str] = &[
    "/",
    "/a",
    "/..",
    "/.",
    "/%2e%2E",
    "/b c",
    "//",
    "/ä",
    "\\",
    "/%",
    "/a:b",
    "/'",
    "/\"<>`{}|^",
    "/~!$&()*+,;=@[]",
    "..",
    "b.",
    "/%2F",
    "/ ",
    " ",
];
const TAILS: &[&str] = &[
    "a=1", "&", "b=x+y", "=", "%20", "ä", " ", "'", "\"", "<", "`", "?", "%", "/", "^", "{", "|",
    "%C3%A4", "%FF", "#",
];
/// What stands between them in the addresses that follow no plan.
const SIGNS: &[&str] = &[
    ":", "@", ":80", ":443", ":21", ":65536", ":0", ":008", "::", "[", "]", ".", "\t", "\n", "\0",
    "\u{1}", "\u{7f}", "\u{a0}", "🌱", "ß", "*", "c:", "C|", "9", "%zz", "%00",
];

const DRIVER: &str = include_str!("urls.mjs");

struct Random(u64);

impl Random {
    /// 0 up to but not including `end`.
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 8) as usize % end
    }
}

fn pick<'a>(random: &mut Random, from: &[&'a str]) -> &'a str {
    from[random.below(from.len())]
}

fn some(random: &mut Random, most: usize, from: &[&str]) -> String {
    (0..random.below(most + 1))
        .map(|_| pick(random, from))
        .collect()
}

fn address(random: &mut Random) -> String {
    if random.below(10) < 3 {
        let all = [STARTS, SLASHES, HOSTS, PATHS, TAILS, SIGNS].concat();
        return some(random, 8, &all);
    }
    let mut out = [STARTS, SLASHES, HOSTS]
        .map(|from| pick(random, from))
        .concat();
    out += &some(random, 5, PATHS);
    for sign in ["?", "#"] {
        if random.below(2) == 0 {
            out += sign;
            out += &some(random, 4, TAILS);
        }
    }
    out
}

/// A text as it is written in Mosaic.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        if c.is_ascii_graphic() && !matches!(c, '"' | '\\' | '$') || c == ' ' {
            out.push(c);
        } else {
            let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
        }
    }
    out + "\""
}

/// A program that prints what `Url` says about each address, one in a line.
fn program(addresses: &[String]) -> String {
    let mut out = String::from(
        "struct Found { url: Url, text: string, again: bool, pairs: List<(string, string)> }\n\
         func show(text: string) {\n  \
           let found = Url.parse(text).map(u => Found(u, u.text(), Url.parse(u.text()) == u, u.query.pairs))\n  \
           print(json.encode(found))\n\
         }\nimport std.json\nimport std.url.{Url}\n",
    );
    for (i, part) in addresses.chunks(200).enumerate() {
        let texts: Vec<String> = part.iter().map(|text| quoted(text)).collect();
        let texts = texts.join(",\n");
        let _ = writeln!(
            out,
            "test \"{i}\" {{ for text in [\n{texts}\n] {{ show(text) }} }}"
        );
    }
    out
}

#[test]
fn addresses_are_read_as_in_node() {
    let first = from_env("FIRST_SEED", 1);
    let addresses: Vec<String> = (first..first + from_env("SEEDS", 1))
        .flat_map(|seed| {
            let mut random = Random((seed + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
            (0..2000).map(move |_| address(&mut random))
        })
        .collect();
    let project = Project::single("urls.mos", program(&addresses));
    let checked = mosaic_check::check(&project);
    assert!(checked.is_ok(), "{:?}", checked.diagnostics);
    let program = mono_with(checked.program, &MonoOptions::default()).expect("a program that ends");
    let program = opt(program, &OptOptions::default());
    let output =
        generate(&program, None, &Options::release(Entry::Tests)).expect("it is all there");
    let folder = common::folder("urls");
    let put = |name: &str, text: &str| std::fs::write(folder.join(name), text).expect("a file");
    put("app.mjs", output.text("app.js").expect("a script"));
    put("run.mjs", DRIVER);
    put("addresses.json", &Json::from(addresses).to_string());
    let said = common::node(&folder, "run.mjs", &[]);
    assert!(said.starts_with("the same: "), "{said}");
}
