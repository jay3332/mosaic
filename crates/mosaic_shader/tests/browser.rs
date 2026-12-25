//! Runs functions with WebGL 2 and WebGPU in a browser, and compares them with the interpreter.
//!
//! It needs Chrome or Chromium, so it only runs when asked to:
//! `cargo test -p mosaic_shader --test browser -- --ignored --nocapture`. `MOSAIC_CHROME` is the program if it isn't where it usually is.
//! The browser gets an empty profile of its own, shows no window and loads nothing but the page of this test.

mod common;

use std::fmt::Write as _;

use common::chrome::{Reply, serve};
use common::entries;
use common::pictures::{HEIGHT, WIDTH, pictures};
use common::random::{random_cases, seeds};
use common::rounds::random_loops;
use common::{Case, Judge, translated};
use mosaic_ir::Program;
use mosaic_shader::{Language, translate};

const PAGE: &str = include_str!("browser.html");

/// Has the browser do all jobs, and gives the bytes or the error for each.
fn run(jobs: &[String]) -> Vec<Result<Vec<u8>, String>> {
    let mut results: Vec<_> = jobs.iter().map(|_| Err("no answer".to_owned())).collect();
    serve("", |path, body| {
        let text = || String::from_utf8_lossy(&body).into_owned();
        let (what, number) = path.split_once('/').unwrap_or((path, "0"));
        let number: usize = number.parse().unwrap_or(0);
        match what {
            "" => return Reply::Page("text/html", PAGE.into()),
            "count" => return Reply::Page("text/plain", jobs.len().to_string().into()),
            "job" => return Reply::Page("application/json", jobs[number].clone().into()),
            "devices" => println!("{}", text()),
            "error" => results[number] = Err(text()),
            "failed" => panic!("{}", text()),
            "done" => return Reply::End,
            "result" => results[number] = Ok(body),
            _ => {}
        }
        Reply::Page("text/plain", Vec::new())
    });
    results
}

/// What `mosaic_gpu` puts before shaders for vertices, and for pixels.
const PLACE: &str = "#version 300 es
precision highp float;precision highp int;precision highp sampler2D;
uniform vec4 target;uniform vec4 u[16];uniform sampler2D t0,t1,t2,t3,t4;
vec4 place(vec2 p){return vec4(p.x*target.x-1.,target.z*(p.y*target.y-1.),0.,1.);}
";
const PIXEL: &str = "#version 300 es
precision highp float;precision highp int;precision highp sampler2D;
uniform vec4 target;uniform vec4 u[16];uniform sampler2D t0,t1,t2,t3,t4;
vec2 pixel(){return vec2(gl_FragCoord.x,target.z<0.?target.w-gl_FragCoord.y:gl_FragCoord.y);}
";

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out += "\\n",
            c => out.push(c),
        }
    }
    out + "\""
}

fn job(kind: &str, vertex: &str, text: &str, words: &[u32], more: &str) -> String {
    let mut out = format!(
        "{{\"kind\":\"{kind}\",\"vertex\":{},\"text\":{},{more},\"words\":[",
        quoted(vertex),
        quoted(text)
    );
    for (i, word) in words.iter().enumerate() {
        let comma = if i == 0 { "" } else { "," };
        write!(out, "{comma}{word}").unwrap();
    }
    out + "]}"
}

fn to_words(bytes: &[u8]) -> Vec<u32> {
    let (words, _) = bytes.as_chunks();
    words.iter().map(|word| u32::from_le_bytes(*word)).collect()
}

#[test]
#[ignore = "needs a browser"]
fn functions_do_the_same_as_in_the_interpreter() {
    let (program, cases) = common::cases();
    compare(&program, &cases);
}

#[test]
#[ignore = "needs a browser"]
fn random_functions_do_the_same() {
    for seed in seeds() {
        println!("seed {seed}");
        let (program, cases) = random_cases(seed, 60, false);
        compare(&program, &cases);
    }
}

#[test]
#[ignore = "needs a browser"]
fn loops_stop_after_so_many_rounds() {
    for seed in seeds() {
        println!("seed {seed}");
        let (program, cases) = random_loops(seed, 60);
        compare(&program, &cases);
    }
}

fn compare(program: &Program, cases: &[Case]) {
    let pictures = pictures();
    let draws = || {
        pictures
            .iter()
            .flat_map(|p| p.draws.iter().map(move |draw| (p, draw)))
    };
    let mut jobs = Vec::new();
    let modules = |language| {
        let of = |case| translated(program, std::slice::from_ref(case), language);
        cases.iter().map(of).collect::<Vec<_>>()
    };
    let (glsl, wgsl) = (modules(Language::Glsl), modules(Language::Wgsl));
    let version = "#version 300 es\n";
    for (case, module) in cases.iter().zip(&glsl) {
        let pixels = case.inputs.len() * entries::results(module, 0).div_ceil(4);
        let (width, height) = (
            entries::TEXTURE_WIDTH,
            pixels.div_ceil(entries::TEXTURE_WIDTH),
        );
        jobs.push(job(
            "glsl",
            &(version.to_owned() + entries::GLSL_VERTEX),
            &(version.to_owned() + &entries::glsl(module, 0, case)),
            &case.inputs.concat(),
            &format!("\"width\":{width},\"height\":{height}"),
        ));
    }
    for (case, module) in cases.iter().zip(&wgsl) {
        let (rows, results) = (case.inputs.len(), entries::results(module, 0));
        jobs.push(job(
            "wgsl",
            "",
            &entries::wgsl(module, 0, case),
            &case.inputs.concat(),
            &format!("\"rows\":{rows},\"results\":{}", rows * results),
        ));
    }
    for (picture, draw) in draws() {
        let behind = match &picture.behind {
            Some(t) => format!("[{},{},{:?}]", t.width, t.height, t.bytes),
            None => "null".into(),
        };
        let [vertex, fragment] = &picture.pixel.glsl;
        let words: Vec<_> = draw
            .numbers
            .as_flattened()
            .iter()
            .map(|x| x.to_bits())
            .collect();
        jobs.push(job(
            "picture",
            &(PLACE.to_owned() + vertex),
            &(PIXEL.to_owned() + fragment),
            &words,
            &format!("\"width\":{WIDTH},\"height\":{HEIGHT},\"behind\":{behind}"),
        ));
    }
    let results = run(&jobs);
    let mut judges = [("WebGL 2", &glsl), ("WebGPU", &wgsl)]
        .map(|(name, modules)| (Judge::new(name, false), modules));
    for (n, result) in results[..2 * cases.len()].iter().enumerate() {
        let (judge, modules) = &mut judges[n / cases.len()];
        let i = n % cases.len();
        match result {
            Err(error) => judge.problems.push(format!("{}: {error}", cases[i].name)),
            Ok(bytes) => {
                let mut words = to_words(bytes);
                if judge.language == "WebGL 2" {
                    words = entries::from_pixels(&modules[i], 0, &cases[i], &words);
                }
                judge.compare(&cases[i], &modules[i], 0, &words);
            }
        }
    }
    // Functions first: when one of them takes the graphics card away, everything after it fails, too.
    let failed: Vec<_> = judges
        .into_iter()
        .filter_map(|(judge, _)| std::panic::catch_unwind(|| judge.finish()).err())
        .collect();
    assert!(failed.is_empty(), "see above");
    for ((picture, draw), result) in draws().zip(&results[2 * cases.len()..]) {
        let name = picture.name;
        match result {
            Ok(bytes) => draw.compare(&format!("WebGL 2, {name}"), bytes),
            Err(error) => panic!("{name}: {error}"),
        }
    }
}
