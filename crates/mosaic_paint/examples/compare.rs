//! Compares the scenes of the tests with what a browser paints; `tests/compare.sh` runs all steps.
//!
//! `compare export DIR` writes the scenes as pictures (`NAME.png`) and pages (`NAME.html`). After the pages have been
//! photographed as `NAME.browser.png`, `compare report DIR` prints how much they differ, and writes sheets that show
//! ours, theirs, and the difference made eight times stronger, side by side.

#[path = "../tests/scenes/mod.rs"]
mod scenes;

use std::path::Path;
use std::process::ExitCode;

use mosaic_paint::{Pixmap, Renderer, png};
use scenes::{HEIGHT, Scene, WIDTH};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const STYLE: &str = "*{margin:0;box-sizing:border-box}\
    body{width:160px;height:120px;position:relative;overflow:hidden;background:#fff}\
    b,img,svg{position:absolute;display:block}";
/// Scenes per sheet.
const ROWS: usize = 6;

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for part in bytes.chunks(3) {
        let mut all = [0; 3];
        all[..part.len()].copy_from_slice(part);
        let v = u32::from_be_bytes([0, all[0], all[1], all[2]]);
        for i in 0..4 {
            let digit = DIGITS[(v >> (18 - 6 * i)) as usize & 63];
            out.push(if i <= part.len() { digit.into() } else { '=' });
        }
    }
    out
}

fn render(scene: &Scene) -> Pixmap {
    let mut pixmap = Pixmap::new(WIDTH, HEIGHT);
    let area = pixmap.bounds();
    scenes::paint(scene, &mut Renderer::new().paint(&mut pixmap, area));
    pixmap
}

fn export(dir: &Path) -> Result {
    let photo = format!(
        "data:image/png;base64,{}",
        base64(&png::encode(&scenes::photo()))
    );
    let svg = "<svg width=\"160\" height=\"120\" style=\"left:0;top:0\">";
    for scene in scenes::all() {
        let body = scene.html.replace("{photo}", &photo).replace("{svg}", svg);
        let page = format!("<!DOCTYPE html><style>{STYLE}</style><body>{body}");
        std::fs::write(dir.join(scene.name).with_extension("html"), page)?;
        let file = png::encode(&render(&scene));
        std::fs::write(dir.join(scene.name).with_extension("png"), file)?;
    }
    Ok(())
}

fn report(dir: &Path) -> Result {
    let scenes = scenes::all();
    let mut total = 0.0;
    let mut sheet = Vec::new();
    println!("{:<18} {:>7} {:>5}  over 16", "scene", "mean", "max");
    for (i, scene) in scenes.iter().enumerate() {
        let ours = render(scene);
        let file = std::fs::read(dir.join(format!("{}.browser.png", scene.name)))?;
        let theirs = png::decode(&file)?;
        if theirs.bounds() != ours.bounds() {
            return Err(format!("{}: the browser's picture has another size", scene.name).into());
        }
        let (mut sum, mut max, mut many) = (0_u32, 0, 0);
        let difference = |(a, b): (&u32, &u32)| {
            let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
            let d: [u8; 3] = std::array::from_fn(|i| a[i].abs_diff(b[i]));
            sum += d.iter().map(|&d| u32::from(d)).sum::<u32>();
            let worst = d.into_iter().max().unwrap_or(0);
            max = max.max(worst);
            many += u32::from(worst > 16);
            let [r, g, b] = d.map(|d| 255 - d.saturating_mul(8));
            u32::from_le_bytes([r, g, b, 255])
        };
        let differences = ours
            .pixels()
            .iter()
            .zip(theirs.pixels())
            .map(difference)
            .collect();
        let differences = Pixmap::from_pixels(WIDTH, HEIGHT, differences).ok_or("size")?;
        let mean = f64::from(sum) / f64::from(WIDTH * HEIGHT * 3);
        total += mean;
        println!("{:<18} {mean:>7.3} {max:>5} {many:>5}", scene.name);
        sheet.push([ours, theirs, differences]);
        if sheet.len() == ROWS || i + 1 == scenes.len() {
            let file = png::encode(&join(&sheet)?);
            std::fs::write(dir.join(format!("sheet{}.png", i / ROWS)), file)?;
            sheet.clear();
        }
    }
    println!("{:<18} {:>7.3}", "average", total / scenes.len() as f64);
    Ok(())
}

/// Puts pictures next to each other, twice as large, with gray lines between them.
fn join(rows: &[[Pixmap; 3]]) -> Result<Pixmap> {
    let (width, height) = (WIDTH as usize * 2 + 4, HEIGHT as usize * 2 + 4);
    let mut out = vec![0xff80_8080; width * 3 * height * rows.len()];
    for (i, row) in rows.iter().enumerate() {
        for (j, picture) in row.iter().enumerate() {
            for y in 0..height - 4 {
                let from = &picture.pixels()[y / 2 * WIDTH as usize..];
                let to = &mut out[(i * height + y) * width * 3 + j * width..];
                for (x, to) in to[..width - 4].iter_mut().enumerate() {
                    *to = from[x / 2];
                }
            }
        }
    }
    let pixmap = Pixmap::from_pixels((width * 3) as u32, (height * rows.len()) as u32, out);
    Ok(pixmap.ok_or("size")?)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match &args[..] {
        [what, dir] if what == "export" => export(Path::new(dir)),
        [what, dir] if what == "report" => report(Path::new(dir)),
        _ => Err("usage: compare export|report DIR".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
