// The same as examples/compute.mos in ordinary Rust. Compile with `-C overflow-checks=on` for the same checks.
use std::collections::HashMap;

extern "C" { fn clock() -> std::ffi::c_long; } // time of this process, in microseconds
fn now() -> f64 { (unsafe { clock() }) as f64 / 1e3 }

fn next(state: i32) -> i32 { state * 2141 % 1000003 }

fn text(count: i32) -> String {
    const SYLLABLES: [&str; 8] = ["ka", "to", "mi", "re", "su", "né", "lo", "vi"];
    let mut seed = 7;
    let mut out = String::new();
    for i in 0..count {
        if i > 0 { out += " " }
        seed = next(seed);
        for _ in 0..=seed % 3 {
            seed = next(seed);
            out += SYLLABLES[(seed % 8) as usize];
        }
    }
    out
}
struct Word { text: String, count: i32 }
fn counted(words: &[String]) -> Vec<Word> {
    let mut counts: HashMap<String, i32> = HashMap::new();
    for word in words {
        match counts.get_mut(word) {
            Some(n) => *n += 1,
            None => { counts.insert(word.clone(), 1); }
        }
    }
    let mut out: Vec<Word> = counts.into_iter().map(|(text, count)| Word { text, count }).collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.text.cmp(&b.text)));
    out
}
fn primes(limit: i32) -> i32 {
    let mut crossed = vec![false; limit as usize + 1];
    let mut found = 0;
    for i in 2..=limit {
        if crossed[i as usize] { continue }
        found += 1;
        let mut k = i + i;
        while k <= limit {
            crossed[k as usize] = true;
            k += i;
        }
    }
    found
}
fn distance(a: &str, b: &str) -> i32 {
    let from: Vec<char> = a.chars().collect();
    let to: Vec<char> = b.chars().collect();
    let mut row: Vec<i32> = (0..=to.len() as i32).collect();
    for i in 0..from.len() {
        let mut corner = row[0];
        row[0] = i as i32 + 1;
        for j in 0..to.len() {
            let change = corner + if from[i] == to[j] { 0 } else { 1 };
            corner = row[j + 1];
            row[j + 1] = change.min(corner.min(row[j]) + 1);
        }
    }
    row[to.len()]
}
struct Body { x: f64, y: f64, vx: f64, vy: f64, mass: f64 }
fn energy(count: i32, steps: i32) -> f64 {
    let mut b: Vec<Body> = (0..count).map(|i| Body { x: (i * 7 % 11) as f64, y: (i * 5 % 13) as f64, vx: 0.0, vy: 0.0, mass: 1.0 + (i % 3) as f64 }).collect();
    for _ in 0..steps {
        for i in 0..b.len() {
            for j in 0..b.len() {
                if i == j { continue }
                let dx = b[j].x - b[i].x;
                let dy = b[j].y - b[i].y;
                let square = dx * dx + dy * dy + 0.01;
                let pull = b[j].mass / (square * square.sqrt());
                b[i].vx += dx * pull * 0.01;
                b[i].vy += dy * pull * 0.01;
            }
        }
        for b in &mut b {
            b.x += b.vx * 0.01;
            b.y += b.vy * 0.01;
        }
    }
    b.iter().fold(0.0, |sum, b| sum + 0.5 * b.mass * (b.vx * b.vx + b.vy * b.vy))
}
enum Expr { Number(i32), Add(Box<Expr>, Box<Expr>), Multiply(Box<Expr>, Box<Expr>) }
fn tree(depth: i32, seed: i32) -> Expr {
    if depth == 0 { return Expr::Number(seed % 10) }
    let left = Box::new(tree(depth - 1, next(seed)));
    let right = Box::new(tree(depth - 1, next(seed + depth)));
    if seed % 2 == 0 { Expr::Add(left, right) } else { Expr::Multiply(left, right) }
}
fn value(e: &Expr) -> i32 {
    match e {
        Expr::Number(n) => *n,
        Expr::Add(a, b) => (value(a) + value(b)) % 10007,
        Expr::Multiply(a, b) => value(a) * value(b) % 10007,
    }
}
fn functions() -> i32 {
    let fs: Vec<Box<dyn Fn(i32) -> i32>> = (1..=1000).map(|i| Box::new(move |x: i32| (x * 31 + i) % 1000003) as Box<dyn Fn(i32) -> i32>).collect();
    (0..10000).fold(1, |x, _| fs.iter().fold(x, |x, f| f(x)))
}
fn phase(name: &str, decimals: usize, f: impl Fn() -> f64) {
    let mut best = f64::MAX;
    let mut result = 0.0;
    for _ in 0..25 {
        let start = now();
        result = f();
        best = best.min(now() - start);
    }
    println!("{name} {result:.decimals$} {best:.2}");
}
fn main() {
    phase("text", 0, || text(200000).chars().count() as f64);
    phase("words", 0, || {
        let all: Vec<String> = text(200000).split(' ').map(String::from).collect();
        let best = counted(&all);
        (best[0].count + best.len() as i32) as f64
    });
    phase("primes", 0, || primes(5000000) as f64);
    phase("distance", 0, || distance(&text(500), &text(507)) as f64);
    phase("energy", 9, || energy(100, 200));
    phase("tree", 0, || value(&tree(16, 5)) as f64);
    phase("functions", 0, || functions() as f64);
}
