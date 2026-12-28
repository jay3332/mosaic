//! Chinese and Japanese punctuation, line by line against Chromium, which has the same rule for it.
//!
//! The path of the browser is in the variable `CHROMIUM`; without it nothing is tested. The browser shows no window,
//! and has a profile of its own, which is deleted afterwards.
//!
//! ```sh
//! CHROMIUM=/usr/bin/chromium cargo test -p mosaic_text --test chromium -- --nocapture
//! ```

mod common;
#[path = "../../../ci/left_out.rs"]
mod left_out;

use left_out::left_out;
use mosaic_text::{Cursor, Family, FontDb, Paragraph, ParagraphStyle, Span, TextStyle};
use std::{
    fmt::Write,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// No Latin letters and no U+00B7: what comes after the first, and the second itself, can have the form of another
/// language, because browsers find out the script of a sign in another way.
const PIECES: &[&str] = &[
    "東", "京", "水", "国", "あ", "い", "ア", "東京", "「", "」", "『", "』", "（", "）", "〔",
    "〕", "【", "】", "《", "》", "［", "］", "｛", "｝", "〝", "〟", "、", "。", "，", "．", "：",
    "；", "・", "！", "？", "\u{3000}", " ", "“", "”", "‘", "’", "(", ")", "[", "]", "19",
];

/// A text in one or two sizes, and the width it is laid out in.
struct Case {
    parts: Vec<(String, f32)>,
    language: &'static str,
    width: f32,
    tracking: f32,
}

/// Where every character is.
#[derive(Default, Debug)]
struct Shown {
    natural: f32,
    least: f32,
    /// Line and left edge.
    chars: Vec<(usize, f32)>,
    /// The same without any width, which shows where lines may be broken.
    broken: Vec<usize>,
    /// A line ends with half of a sign where Chromium doesn't do what CSS says: a dot, or a sign with a space after it.
    beyond: bool,
}

const SIZE: f32 = 20.0;
const OPENING: &[char] = &[
    '「', '『', '（', '〔', '【', '《', '［', '｛', '〝', '“', '‘',
];
const CLOSING: &[char] = &[
    '」', '』', '）', '〕', '】', '》', '］', '｝', '〟', '”', '’', '、', '。', '，', '．', '：',
    '；',
];

fn cases() -> Vec<Case> {
    // Numbers that don't repeat for a long time.
    let mut state = 7u64;
    let mut below = |n: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % n
    };
    let mut out = Vec::new();
    for n in 0..20_000 {
        // For the same reason they start with an ideograph.
        let mut parts = vec![("東".to_owned(), SIZE)];
        for _ in 0..1 + usize::from(below(4) == 0) {
            // Half of the pieces are signs next to each other often enough.
            let text: String = (0..1 + below(9))
                .map(|_| PIECES[below(PIECES.len())])
                .collect();
            // Where a span ends with spaces, Chromium allows a break that there otherwise isn't.
            let text = text.trim_end().to_owned();
            if !text.is_empty() {
                parts.push((text, [SIZE, SIZE, SIZE * 2.0][below(3)]));
            }
        }
        out.push(Case {
            parts,
            language: ["ja", "zh-Hans", "zh-Hant"][n % 3],
            // Lines that fit exactly, and those that don't by a little.
            width: 10.0 * (1 + below(24)) as f32 - [0.0, 0.5][below(2)],
            tracking: [0.0, 0.0, 0.0, 3.0, -2.0][below(5)],
        });
    }
    out
}

const PAGE: &str = r#"<!DOCTYPE html><meta charset=utf-8><style>
@font-face { font-family: cjk; src: url("data:font/otf;base64,FONT"); }
body { font-family: cjk; } div { position: absolute; white-space: pre-wrap; overflow-wrap: break-word; }
</style><pre id=out></pre><script>
const cases = [CASES];
const measure = () => cases.map(([language, width, tracking, ...parts]) => {
    const div = document.createElement("div");
    div.lang = language;
    div.style.letterSpacing = tracking + "px";
    for (const [text, size] of parts) {
        const span = document.createElement("span");
        span.textContent = text;
        span.style.fontSize = size + "px";
        div.append(span);
    }
    document.body.append(div);
    const chars = () => {
        const range = document.createRange(), out = [];
        for (const span of div.children)
            for (let n = 0; n < span.firstChild.length; n++) {
                range.setStart(span.firstChild, n);
                range.setEnd(span.firstChild, n + 1);
                const rect = range.getBoundingClientRect();
                const { left } = div.getBoundingClientRect(), space = /\s/.test(span.firstChild.data[n]);
                out.push([rect.bottom, rect.left - left, space ? 0 : rect.right - left]);
            }
        // A character starts a line when it is further down and not further to the right.
        let line = 0;
        return out.map(([bottom, left, right], n) => {
            const before = out[n - 1];
            if (before && bottom > before[0] + 1 && left < 1) line++;
            return [line, left, right];
        });
    };
    div.style.width = "max-content";
    // Here, spaces at the end don't count.
    const widest = chars => Math.max(...chars.map(c => c[2]));
    const natural = widest(chars());
    div.style.overflowWrap = "normal";
    div.style.width = "0";
    // `min-content` is the same but for signs that get wider when the text is broken before them.
    const broken = chars(), least = widest(broken);
    div.style.overflowWrap = "";
    div.style.width = width + "px";
    const shown = chars();
    div.remove();
    return [natural, least, ...shown.flatMap(c => c.slice(0, 2)), ...broken.map(c => c[0])].join(" ");
}).join("\n");
document.fonts.load("20px cjk", "東").then(() => {
    const supported = CSS.supports("text-spacing-trim", "normal");
    document.getElementById("out").textContent = "SHOWN " + supported + "\n" + measure() + "\nEND";
});
</script>"#;

fn base64(data: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for bytes in data.chunks(3) {
        let mut all = [0; 3];
        all[..bytes.len()].copy_from_slice(bytes);
        let bits = u32::from(all[0]) << 16 | u32::from(all[1]) << 8 | u32::from(all[2]);
        for n in 0..4 {
            let digit = DIGITS[(bits >> (18 - 6 * n) & 63) as usize];
            out.push(if n <= bytes.len() { digit.into() } else { '=' });
        }
    }
    out
}

/// What the browser writes into the page, or None if it doesn't know the rule.
fn browser(path: &str, cases: &[Case]) -> Option<Vec<Shown>> {
    let folder = std::env::temp_dir().join(format!("mosaic-text-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut list = String::new();
    for case in cases {
        let Case {
            language,
            width,
            tracking,
            ..
        } = case;
        write!(list, "[\"{language}\", {width}, {tracking}").unwrap();
        for (text, size) in &case.parts {
            write!(list, ", [\"{text}\", {size}]").unwrap();
        }
        list.push_str("],\n");
    }
    let font = base64(include_bytes!("fonts/cjk.otf"));
    let page = PAGE.replace("FONT", &font).replace("CASES", &list);
    std::fs::write(folder.join("page.html"), page).unwrap();
    let written = run(path, &folder);
    std::fs::remove_dir_all(&folder).ok();

    let start = written.find("SHOWN ").expect("no result") + 6;
    let (supported, rest) = written[start..].split_once('\n').unwrap();
    if supported != "true" {
        return None;
    }
    let lines = rest.lines().take_while(|l| !l.starts_with("END"));
    let shown = lines.zip(cases).map(|(line, case)| {
        let numbers: Vec<f32> = line.split(' ').map(|n| n.parse().unwrap()).collect();
        let count: usize = case.parts.iter().map(|p| p.0.chars().count()).sum();
        let (chars, broken) = numbers[2..].split_at(count * 2);
        Shown {
            natural: numbers[0],
            least: numbers[1],
            chars: chars.chunks(2).map(|c| (c[0] as usize, c[1])).collect(),
            broken: broken.iter().map(|n| *n as usize).collect(),
            beyond: false,
        }
    });
    Some(shown.collect())
}

fn run(path: &str, folder: &Path) -> String {
    let out = folder.join("out.html");
    let mut child = Command::new(path)
        .args([
            "--headless=new",
            "--no-first-run",
            "--disable-extensions",
            "--disable-sync",
            "--disable-background-networking",
            "--use-mock-keychain",
            "--virtual-time-budget=60000",
            "--dump-dom",
        ])
        .arg(format!(
            "--user-data-dir={}",
            folder.join("profile").display()
        ))
        .arg(format!("file://{}", folder.join("page.html").display()))
        .stdout(std::fs::File::create(&out).unwrap())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // Some versions write everything and then stay.
    let start = Instant::now();
    let mut written = String::new();
    while start.elapsed() < Duration::from_secs(180) {
        std::thread::sleep(Duration::from_millis(200));
        let over = child.try_wait().unwrap().is_some();
        written = std::fs::read_to_string(&out).unwrap_or_default();
        if over || written.contains("</html>") {
            break;
        }
    }
    child.kill().ok();
    child.wait().ok();
    written
}

fn ours(db: &mut FontDb, family: Family, case: &Case, wider: f32) -> Shown {
    db.set_locale(case.language);
    let style = |size| TextStyle {
        family,
        size,
        line: size,
        tracking: case.tracking,
        ..TextStyle::default()
    };
    let spans: Vec<Span<'_>> = case
        .parts
        .iter()
        .map(|(text, size)| Span {
            text,
            style: style(*size),
        })
        .collect();
    let text: Vec<char> = case.parts.iter().flat_map(|p| p.0.chars()).collect();
    let mut p = Paragraph::new(
        &spans,
        ParagraphStyle {
            text: style(SIZE),
            ..ParagraphStyle::default()
        },
    );
    let mut shown = Shown {
        natural: p.natural_width(db),
        least: p.least_width(db),
        ..Shown::default()
    };
    p.layout(db, case.width + wider);
    for (n, line) in p.lines().iter().enumerate() {
        for at in line.range() {
            shown.chars.push((n, p.caret(Cursor::from(at)).x));
        }
        let spaces = line
            .range()
            .rev()
            .take_while(|at| text[*at].is_whitespace());
        let spaces = spaces.count();
        if let Some(last) = line.range().nth_back(spaces)
            && text.get(last + 1) != Some(&'\u{3000}')
            && ("、。，．：；".contains(text[last]) || spaces > 0)
        {
            let end = p.caret(Cursor::after(last + 1)).x - p.caret(Cursor::from(last)).x;
            shown.beyond |= "、。，．：；」』）〕】》］｝〟”’".contains(text[last])
                && end < size_of(case, last) * 0.75 + case.tracking;
        }
    }
    shown
}

fn size_of(case: &Case, at: usize) -> f32 {
    let mut sizes = (case.parts.iter()).flat_map(|p| p.0.chars().map(|_| p.1));
    sizes.nth(at).unwrap()
}

/// True if a sign that opens is larger than one before it. CSS leaves out the smaller half, Chromium always the second.
fn other_sizes(case: &Case) -> bool {
    case.parts
        .windows(2)
        .any(|p| p[0].1 < p[1].1 && p[1].0.starts_with(OPENING) && p[0].0.ends_with(CLOSING))
}

/// True if Chromium took the end of a span for the end of the line and then went on, so that a sign which closes is
/// half as wide with one that opens after it.
fn cut_short(case: &Case, theirs: &Shown) -> bool {
    let mut at = 0;
    case.parts.windows(2).any(|p| {
        at += p[0].0.chars().count();
        let [before, after] = [theirs.chars[at - 1], theirs.chars[at]];
        p[0].0.ends_with(CLOSING)
            && p[1].0.starts_with(OPENING)
            && before.0 == after.0
            && after.1 - before.1 < p[0].1 * 0.75 + case.tracking
    })
}

/// Where lines may be broken by the rules of this crate, as the number of the segment of each character.
fn segments(case: &Case) -> Vec<usize> {
    let text: String = case.parts.iter().map(|p| p.0.as_str()).collect();
    let mut starts = vec![false; text.chars().count()];
    let props = text.chars().map(mosaic_text::unicode::Props::of);
    mosaic_text::unicode::LineBreaker::default().run(props, |at, _| {
        if at < starts.len() {
            starts[at] = true;
        }
    });
    let mut n = 0;
    let numbers = starts.iter().enumerate().map(|(at, starts)| {
        n += usize::from(*starts && at > 0);
        n
    });
    numbers.collect()
}

#[test]
fn punctuation_is_as_in_chromium() {
    let Some(path) = std::env::var_os("CHROMIUM") else {
        return left_out("CHROMIUM names no browser");
    };
    let cases = cases();
    let Some(theirs) = browser(path.to_str().unwrap(), &cases) else {
        panic!("this browser doesn't have `text-spacing-trim`");
    };
    assert_eq!(theirs.len(), cases.len());
    let mut db = FontDb::new();
    let family = db.register(common::cjk()).unwrap();
    let (mut same, mut breaks, mut beyond, mut different) = (0, 0, 0, Vec::new());
    for (case, theirs) in cases.iter().zip(&theirs) {
        // Browsers have rules of their own for where a line may be broken, which isn't what this is about.
        let segments = segments(case);
        if segments != theirs.broken {
            breaks += 1;
            continue;
        }
        let text: String = case.parts.iter().map(|p| p.0.as_str()).collect();
        // Chromium counts in 1/64 px.
        let near = |a: f32, b: f32| (a - b).abs() < 0.1;
        let is_same = |ours: &Shown| {
            near(ours.natural, theirs.natural)
                && near(ours.least, theirs.least)
                && ours.chars.len() == theirs.chars.len()
                && (ours.chars.iter().zip(&theirs.chars).zip(text.chars()))
                    // A caret stays in the box when spaces hang out of it.
                    .all(|((a, b), c)| a.0 == b.0 && (c.is_whitespace() || near(a.1, b.1)))
        };
        let exact = ours(&mut db, family, case, 0.0);
        // The rest of a segment that was too wide for a line, and then a segment that is too wide again: here that
        // starts on a line of its own, in Chromium only sometimes.
        let starts = |n: usize| n == 0 || segments[n] != segments[n - 1];
        let line = |n: usize| exact.chars[n].0;
        if (1..segments.len()).any(|n| {
            line(n) != line(n - 1) && !starts(n) && {
                let end = (n..segments.len()).find(|i| segments[*i] != segments[n]);
                end.is_some_and(|end| line(end) == line(n) + 1 && line(end - 1) == line(n))
            }
        }) {
            breaks += 1;
            continue;
        }
        if exact.beyond || other_sizes(case) || cut_short(case, theirs) {
            beyond += 1;
            continue;
        }
        // The widths of these aren't whole numbers, so whether a line fits can depend on how they are rounded.
        let fractions = text.contains(['“', '”', '‘', '’', '(', ')', '[', ']', '1']);
        if is_same(&exact)
            || fractions
                && [-0.03, 0.03]
                    .iter()
                    .any(|by| is_same(&ours(&mut db, family, case, *by)))
        {
            same += 1;
        } else {
            different.push(format!(
                "{:?} {} at {} tracking {}\n  ours   {} {} {:?}\n  theirs {} {} {:?}",
                case.parts,
                case.language,
                case.width,
                case.tracking,
                exact.natural,
                exact.least,
                exact.chars,
                theirs.natural,
                theirs.least,
                theirs.chars
            ));
        }
    }
    println!(
        "{same} texts are as in Chromium, {breaks} may be broken elsewhere, {beyond} are beyond it"
    );
    for text in different.iter().take(12) {
        println!("{text}");
    }
    assert!(different.is_empty(), "{} differ", different.len());
}
