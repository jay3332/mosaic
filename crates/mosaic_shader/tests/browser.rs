//! Runs functions with WebGL 2 and WebGPU in a browser, and compares them with the interpreter.
//!
//! It needs Chrome or Chromium, so it only runs when asked to:
//! `cargo test -p mosaic_shader --test browser -- --ignored --nocapture`. `MOSAIC_CHROME` is the program if it isn't where it usually is.
//! The browser gets an empty profile of its own, shows no window and loads nothing but the page of this test.

mod common;

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use common::entries;
use common::pictures::{HEIGHT, WIDTH, picture};
use common::random::{random_cases, seeds};
use common::{Case, Judge};
use mosaic_ir::Program;
use mosaic_shader::{Language, translate};

const PAGE: &str = include_str!("browser.html");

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

struct Browser {
    child: Child,
    profile: PathBuf,
}

impl Drop for Browser {
    fn drop(&mut self) {
        // It may have ended by itself.
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

fn browser(address: &str) -> Browser {
    let usual = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
    ];
    let program = std::env::var("MOSAIC_CHROME").ok().or_else(|| {
        let mut usual = usual
            .iter()
            .filter(|path| std::path::Path::new(path).exists());
        usual.next().map(|path| (*path).to_owned())
    });
    let program = program.expect("there is no Chrome; MOSAIC_CHROME can say where it is");
    let profile =
        std::env::temp_dir().join(format!("mosaic-shader-browser-{}", std::process::id()));
    std::fs::create_dir_all(&profile).expect("a folder for the profile");
    let child = Command::new(program)
        .arg("--headless=new")
        .arg(format!("--user-data-dir={}", profile.display()))
        .args([
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-networking",
            "--disable-component-update",
            "--disable-extensions",
            "--disable-sync",
            "--use-mock-keychain",
            "--enable-unsafe-webgpu",
        ])
        .arg(address)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the browser starts");
    Browser { child, profile }
}

struct Request {
    path: String,
    body: Vec<u8>,
}

fn receive(stream: &mut BufReader<TcpStream>) -> Option<Request> {
    let mut line = String::new();
    stream.read_line(&mut line).ok()?;
    let path = line.split(' ').nth(1)?.to_owned();
    let mut length = 0;
    loop {
        line.clear();
        stream.read_line(&mut line).ok()?;
        if line.trim().is_empty() {
            break;
        }
        let (name, value) = line.split_once(':')?;
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).ok()?;
    Some(Request { path, body })
}

fn answer(stream: &mut TcpStream, kind: &str, body: &str) {
    // If the browser is gone, waiting for the next request says so.
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// One browser at a time.
static BROWSER: Mutex<()> = Mutex::new(());

/// Has the browser do all jobs, and gives the bytes or the error for each.
fn run(jobs: &[String]) -> Vec<Result<Vec<u8>, String>> {
    let _alone = BROWSER.lock().unwrap_or_else(PoisonError::into_inner);
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    listener.set_nonblocking(true).expect("it can");
    let _browser = browser(&format!(
        "http://{}/",
        listener.local_addr().expect("it has one")
    ));
    let mut results: Vec<_> = jobs.iter().map(|_| Err("no answer".to_owned())).collect();
    let mut last = Instant::now();
    loop {
        let stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(_) => {
                assert!(
                    last.elapsed() < Duration::from_secs(90),
                    "the browser says nothing any more"
                );
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
        };
        stream.set_nonblocking(false).expect("it can");
        // Browsers open connections that they don't use yet.
        stream
            .set_read_timeout(Some(Duration::from_millis(500)))
            .expect("it can");
        let mut stream = BufReader::new(stream);
        let Some(request) = receive(&mut stream) else {
            continue;
        };
        last = Instant::now();
        let stream = stream.get_mut();
        let text = || String::from_utf8_lossy(&request.body).into_owned();
        let (what, number) = request.path[1..]
            .split_once('/')
            .unwrap_or((&request.path[1..], "0"));
        let number: usize = number.parse().unwrap_or(0);
        match what {
            "" => answer(stream, "text/html", PAGE),
            "count" => answer(stream, "text/plain", &jobs.len().to_string()),
            "job" => answer(stream, "application/json", &jobs[number]),
            _ => {
                answer(stream, "text/plain", "");
                match what {
                    "devices" => println!("{}", text()),
                    "result" => results[number] = Ok(request.body),
                    "error" => results[number] = Err(text()),
                    "failed" => panic!("{}", text()),
                    "done" => return results,
                    _ => {}
                }
            }
        }
    }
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

fn compare(program: &Program, cases: &[Case]) {
    let picture = picture();
    let mut jobs = Vec::new();
    let modules = |language| {
        let of = |case: &Case| translate(program, &[case.func], language).expect("it could be");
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
    for draw in &picture.draws {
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
            &format!("\"width\":{WIDTH},\"height\":{HEIGHT}"),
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
    for (i, (draw, result)) in picture
        .draws
        .iter()
        .zip(&results[2 * cases.len()..])
        .enumerate()
    {
        match result {
            Ok(bytes) => draw.compare(&format!("WebGL 2, picture {i}"), bytes),
            Err(error) => panic!("picture {i}: {error}"),
        }
    }
    let failed: Vec<_> = judges
        .into_iter()
        .filter_map(|(judge, _)| std::panic::catch_unwind(|| judge.finish()).err())
        .collect();
    assert!(failed.is_empty(), "see above");
}
