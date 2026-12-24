//! The smallest program with a window: one color. `tools/measure.py` measures its size, its start and its memory.
//!
//! With `HELLO_ONCE=1` it ends after the first frame.

use mosaic_shell::*;

struct Hello;

impl App for Hello {
    fn start(&mut self, cx: &mut Shell) {
        cx.open_window(WindowOptions {
            title: "Hello".into(),
            ..WindowOptions::default()
        })
        .unwrap();
    }

    fn event(&mut self, cx: &mut Shell, window: WindowId, event: Event) {
        if event == Event::CloseRequested {
            cx.close_window(window);
        }
    }

    fn frame(&mut self, cx: &mut Shell, _: WindowId, target: Target<'_>) -> Damage {
        // The same blue in both orders of the channels.
        target.pixels.fill(match target.format {
            PixelFormat::Bgra => 0xff20_60ff,
            PixelFormat::Rgba => 0xffff_6020,
        });
        if std::env::var_os("HELLO_ONCE").is_some() {
            cx.quit();
        }
        Damage::ALL
    }
}

fn main() {
    run(Options::default(), Hello).unwrap();
}

#[cfg(target_os = "android")]
android_main!(main);
