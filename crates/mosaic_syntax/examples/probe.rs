//! Not for the repository: looks at single sources.
#[path = "../tests/common/mod.rs"]
mod common;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
struct Count;
static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let now = NOW.fetch_add(l.size(), Relaxed) + l.size();
        PEAK.fetch_max(now, Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        NOW.fetch_sub(l.size(), Relaxed);
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static A: Count = Count;
use common::*;
use mosaic_syntax::tree::Tree;
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args[0].as_str();
    if mode == "count" {
        let mut files = mos_files("std");
        files.extend(mos_files("examples"));
        for (_, text) in &files {
            match args[1].as_str() {
                "read" => {}
                "lex" => {
                    std::hint::black_box(mosaic_syntax::lex(mosaic_base::FileId(0), text));
                }
                "parse" => {
                    std::hint::black_box(parse_text(text));
                }
                _ => {
                    let _ = std::hint::black_box(mosaic_syntax::format(text));
                }
            }
        }
        return;
    }
    let text = if args.len() > 1 {
        std::fs::read_to_string(&args[1]).unwrap()
    } else {
        std::io::read_to_string(std::io::stdin()).unwrap()
    };
    let before = NOW.load(Relaxed);
    PEAK.store(before, Relaxed);
    let start = thread_time();
    let parsed = parse_text(&text);
    let time = thread_time() - start;
    let peak = PEAK.load(Relaxed) - before;
    if mode == "time" {
        let edits: usize = parsed
            .diagnostics
            .iter()
            .flat_map(|d| &d.fixes)
            .flat_map(|f| &f.edits)
            .map(|e| e.text.len())
            .sum();
        println!(
            "{} bytes: {time:?}, peak {:.1} MB, {} diagnostics, {} bytes of edits",
            text.len(),
            peak as f64 / 1e6,
            parsed.diagnostics.len(),
            edits
        );
        return;
    }
    if mode == "tree" {
        println!("{}", Tree::from(&parsed.module));
    }
    print!("{}", show_diagnostics(&text, &parsed.diagnostics));
    if let Err(e) = check_invariants(&text, &parsed) {
        println!("BROKEN: {e}");
    }
    if mode == "certain" || mode == "fix" {
        let mut now = text.clone();
        for round in 0..6 {
            let parsed = parse_text(&now);
            let mut ds = parsed.diagnostics;
            if mode == "certain" {
                for d in &mut ds {
                    d.fixes
                        .retain(|f| f.status == mosaic_base::FixStatus::Certain);
                }
            }
            let next = apply_fixes(&now, &ds);
            if next == now {
                break;
            }
            println!("--- after round {round}\n{next}");
            print!(
                "{}",
                show_diagnostics(&next, &parse_text(&next).diagnostics)
            );
            now = next;
        }
    }
    if mode == "write" {
        let ds = parse_text(&text).diagnostics;
        print!("{}", apply_fixes(&text, &ds));
    }
    if mode == "format" {
        println!(
            "--- formatted\n{:?}",
            mosaic_syntax::format(&text).map(|s| println!("{s}"))
        );
    }
}
