//! The other tests in a browser, with WebGPU and with WebGL 2.
//!
//! It needs Chrome or Chromium and the target `wasm32-unknown-unknown`, so it only runs when asked to:
//! `cargo test -p mosaic_compute --test browser -- --ignored --nocapture`. `MOSAIC_CHROME` is the program if it isn't where it usually is, and
//! `MOSAIC_SOFTWARE` says that the browser has no real graphics card.

mod common;
#[path = "../../../ci/left_out.rs"]
mod left_out;

use left_out::left_out;
use std::process::{Command, Stdio};

use common::orders::{Tasks, shaders};
use common::shader::chrome::{Reply, serve};
use common::shader::random::{random_cases, seeds};
use common::shader::rounds::random_loops;
use common::shader::{Judge, cases};
use common::{Letter, Mail};

/// Builds the program for the page.
fn program() -> Vec<u8> {
    let built = Command::new(env!("CARGO"))
        .args(["build", "--release", "--package", "mosaic_compute"])
        .args(["--example", "web", "--target", "wasm32-unknown-unknown"])
        .arg("--message-format=json")
        .stderr(Stdio::inherit())
        .output()
        .expect("cargo");
    assert!(built.status.success(), "the program can't be built");
    let messages = String::from_utf8_lossy(&built.stdout);
    let mut texts = messages.split('"');
    let path = texts.rfind(|text| text.ends_with("web.wasm"));
    std::fs::read(path.expect("the program")).expect("it was just built")
}

fn run(only: &str) {
    let web = program();
    println!("{only}: the program has {} bytes", web.len());
    let mut all = vec![cases()];
    all.extend(seeds().map(|seed| random_cases(seed, 60, false)));
    all.extend(seeds().map(|seed| random_loops(seed, 60)));
    let tasks: Vec<_> = all
        .iter()
        .map(|(program, cases)| Tasks::new(program, cases))
        .collect();
    let mut mail = Mail::default();
    let shaders = shaders();
    mail.number(shaders.len());
    shaders.iter().for_each(|shader| mail.shader(shader));
    mail.number(tasks.iter().map(|tasks| tasks.orders.len()).sum());
    let orders = tasks.iter().flat_map(|tasks| &tasks.orders);
    orders.for_each(|order| mail.order(order));
    let is_card = u32::from(std::env::var_os("MOSAIC_SOFTWARE").is_none());
    serve(&format!("?{only}&{is_card}"), |path, body| {
        match path.split('?').next().unwrap_or_default() {
            "" => return Reply::Page("text/html", include_bytes!("browser.html").into()),
            "compute.js" => {
                return Reply::Page(
                    "text/javascript",
                    include_bytes!("../web/compute.js").into(),
                );
            }
            "web.wasm" => return Reply::Page("application/wasm", web.clone()),
            "orders" => return Reply::Page("application/octet-stream", mail.0.clone()),
            "outcomes" => {
                let mut letter = Letter(&body);
                for tasks in &tasks {
                    let mut judge = Judge::new("the browser", false);
                    let outcomes: Vec<_> = tasks.orders.iter().map(|_| letter.outcome()).collect();
                    tasks.compare(&mut judge, &outcomes);
                    judge.finish();
                }
            }
            "say" => println!("{}", String::from_utf8_lossy(&body)),
            "failed" => panic!("{only}: {}", String::from_utf8_lossy(&body)),
            "done" => return Reply::End,
            _ => {}
        }
        Reply::Page("text/plain", Vec::new())
    });
}

#[test]
#[ignore = "needs a browser"]
fn webgpu() {
    run("webgpu");
}

#[test]
#[ignore = "needs a browser"]
fn webgl2() {
    run("webgl2");
}

/// What `web/compute.js` does if there is no memory left. No browser says that when a test wants it, so this needs none: a script for Node pretends to
/// be WebGL 2.
#[test]
fn no_memory_in_webgl2() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/memory.mjs");
    match Command::new("node").arg(script).status() {
        Ok(status) => assert!(status.success()),
        Err(reason) => left_out(format_args!("there is no Node: {reason}")),
    }
}
