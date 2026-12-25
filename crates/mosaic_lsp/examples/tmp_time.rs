use mosaic_base::Span;
use mosaic_check::*;
use std::time::Instant;
fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap();
    let what = args.next().unwrap();
    let times: usize = args.next().unwrap().parse().unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    std::thread::Builder::new()
        .stack_size(LOOK_STACK)
        .spawn(move || {
            let mut project = Project::new();
            let app = project.add_package("app", "");
            let file = project.add_file(app, "main.mos", text.as_str());
            let mut best = f64::MAX;
            let middle = text.len() / 2;
            for i in 0..times {
                project.set_file(file, format!("{text}// {i}\n"));
                let begin = Instant::now();
                project.parse_all();
                let parsed = begin.elapsed().as_secs_f64() * 1000.0;
                match &*what {
                    "diagnose" => {
                        std::hint::black_box(diagnose(&project));
                    }
                    "file" => {
                        std::hint::black_box(look_on_this_thread(
                            &project,
                            &Look {
                                files: Some(&[file]),
                                ..Look::default()
                            },
                        ));
                    }
                    "none" => {
                        std::hint::black_box(look_on_this_thread(
                            &project,
                            &Look {
                                files: Some(&[]),
                                ..Look::default()
                            },
                        ));
                    }
                    "item" => {
                        let at = Span::new(file, middle as u32, middle as u32);
                        std::hint::black_box(look_on_this_thread(
                            &project,
                            &Look {
                                files: Some(&[file]),
                                code: Some(at),
                                at: Some(at),
                                ..Look::default()
                            },
                        ));
                    }
                    _ => {
                        std::hint::black_box(look_on_this_thread(
                            &project,
                            &Look {
                                files: Some(&[file]),
                                at: Some(Span::new(file, middle as u32, middle as u32)),
                                ..Look::default()
                            },
                        ));
                    }
                }
                let took = begin.elapsed().as_secs_f64() * 1000.0;
                if took < best {
                    best = took;
                    if i > 5 {
                        eprintln!("parse {parsed:.2} all {took:.2}");
                    }
                }
            }
            println!("{path} {what} best {best:.2} ms");
        })
        .unwrap()
        .join()
        .unwrap();
}
