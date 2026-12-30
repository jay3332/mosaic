//! What the WebAssembly module exports. All numbers that come in are written into one room, and all answers with several numbers are at one place.
//!
//! The memory can grow in each of these calls, so a view of it has to be made again after every one.

use std::cell::RefCell;

use mosaic_abi::{Met, Shot};

use crate::Stage;
use crate::paint::Painter;

#[derive(Default)]
struct Page {
    stage: Stage,
    painter: Option<Painter>,
    /// What the page writes into.
    room: Vec<u32>,
    answer: [f32; 16],
    #[cfg(feature = "models")]
    text: String,
}

thread_local! {
    static PAGE: RefCell<Page> = RefCell::default();
}

fn with<T>(work: impl FnOnce(&mut Page) -> T) -> T {
    PAGE.with_borrow_mut(work)
}

/// Declares exports. Names are only unsafe because others could have them, and nobody else is here.
macro_rules! exports {
    ($($(#[$doc:meta])* fn $name:ident($page:ident $(, $arg:ident: $ty:ty)*) $(-> $out:ty)? $body:block)*) => {
        $(
            $(#[$doc])*
            #[allow(unsafe_code)]
            #[unsafe(no_mangle)]
            extern "C" fn $name($($arg: $ty),*) $(-> $out)? { with(|$page| $body) }
        )*
    };
}

impl Page {
    /// Writes an answer. False if there is none.
    fn say(&mut self, numbers: Option<&[f32]>) -> bool {
        if let Some(numbers) = numbers {
            self.answer[..numbers.len()].copy_from_slice(numbers);
        }
        numbers.is_some()
    }
}

/// Where a surface is and where it looks to.
fn surface(met: &Met) -> [f32; 6] {
    let ([a, b, c], [d, e, f]) = (met.at, met.normal);
    [a, b, c, d, e, f]
}

exports! {
    /// The address of the room, which has at least so many words from then on.
    fn room(page, words: usize) -> *mut u32 {
        page.room.clear();
        page.room.resize(words, 0);
        page.room.as_mut_ptr()
    }

    /// The address of the answers.
    fn answer(page) -> *const f32 {
        page.answer.as_ptr()
    }

    /// See [`Stage::load`]. The room has the file, or the pixels.
    fn load(page, name: u32, width: u32, height: u32, length: usize) {
        page.stage.load(name, [width, height], std::mem::take(&mut page.room), length);
    }

    /// See [`Stage::frame`]. All words of the room are what the page says.
    fn frame(page, now: f64, again: bool) -> f64 {
        let said: Vec<f32> = page.room.iter().map(|word| f32::from_bits(*word)).collect();
        page.stage.frame(now, again, &said)
    }

    /// See [`Stage::is_moving`].
    fn moves(page) -> bool {
        page.stage.is_moving()
    }

    /// Begins to paint, also again after the context was lost. False if that isn't possible.
    fn open(page) -> bool {
        // The one from before frees what it had, and that has other names afterwards.
        page.painter = None;
        page.painter = Painter::open();
        page.painter.is_some()
    }

    /// Whether the picture of a scene isn't right anymore, which it is asked for only once.
    fn changed(page, scene: u32) -> bool {
        page.stage.has_changed(scene)
    }

    /// Paints a scene: how large the picture is, the part of it that the camera looks at, and how many pixels a px has. The answer is
    /// where it begins on the canvas. False if the context is lost.
    fn paint(page, scene: u32, width: u32, height: u32, x: u32, y: u32, w: u32, h: u32, scale: f32) -> bool {
        let shot = Shot { width, height, room: [x, y, w, h], scale };
        let Some(painter) = &mut page.painter else {
            return false;
        };
        let from = painter.paint(&mut page.stage, scene, &shot);
        let from = from.map(|from| from.map(|v| if v == usize::MAX { -1.0 } else { v as f32 }));
        page.say(from.as_ref().map(|from| &from[..]))
    }

    /// See [`Stage::look`]: for tests, where nobody sees a picture.
    fn look(page, scene: u32, width: u32, height: u32, x: u32, y: u32, w: u32, h: u32, scale: f32) {
        page.stage.look(scene, &Shot { width, height, room: [x, y, w, h], scale });
    }

    /// See [`Stage::around`].
    fn around(page, scene: u32) -> bool {
        let around = page.stage.around(scene);
        page.say(around.as_ref().map(|around| &around[..]))
    }

    /// See [`Stage::meet`]. Gives the thing, or 0, and the answer is the place and the direction of its surface.
    fn meet(page, scene: u32, x: f32, y: f32, but: u32) -> u32 {
        let Some((thing, met)) = page.stage.meet(scene, [x, y], but) else {
            return 0;
        };
        page.say(Some(&surface(&met)));
        thing
    }

    /// See [`Stage::press_point`]. The answer is as from `meet`, and then the point.
    fn press(page, thing: u32) -> bool {
        let Some(([x, y], met)) = page.stage.press_point(thing) else {
            return false;
        };
        let [a, b, c, d, e, f] = surface(&met);
        page.say(Some(&[a, b, c, d, e, f, x, y]))
    }

    /// See [`Stage::ray`].
    fn ray(page, scene: u32, x: f32, y: f32, within: u32) -> bool {
        let ray = page.stage.ray(scene, [x, y], within);
        page.say(ray.as_ref().map(|ray| ray.as_flattened()))
    }

    /// See [`Stage::within`].
    fn within(page, one: u32, x: f32, y: f32, z: f32, nx: f32, ny: f32, nz: f32) -> bool {
        let found = page.stage.within(one, [x, y, z], [nx, ny, nz]);
        page.say(found.as_ref().map(|found| found.as_flattened()))
    }

    /// See [`Stage::area`].
    fn area(page, thing: u32) -> bool {
        let area = page.stage.area(thing);
        page.say(area.as_ref().map(|area| &area[..]))
    }

    /// See [`Stage::spot`]. The answer is the place, the direction to the camera, where it is in the picture and how far away, whether nothing is before it,
    /// and the opacity of everything that it is in. It is -1 away if it is behind the camera.
    fn spot(page, thing: u32) -> bool {
        let Some(spot) = page.stage.spot(thing) else {
            return false;
        };
        let ([a, b, c], [d, e, f]) = (spot.place, spot.toward);
        let [x, y, far] = spot.seen.unwrap_or([0.0, 0.0, -1.0]);
        let fade = page.stage.fade(thing);
        page.say(Some(&[a, b, c, d, e, f, x, y, far, f32::from(u8::from(spot.is_free)), fade]))
    }
}

#[cfg(feature = "models")]
exports! {
    /// What is in the file of a model, which is in the room and has so many bytes. Gives how long the text is, which begins at `text`.
    fn about(page, length: usize) -> usize {
        let bytes: Vec<u8> = page.room.iter().flat_map(|word| word.to_le_bytes()).take(length).collect();
        page.text = mosaic_space::about(&bytes);
        page.text.len()
    }

    /// The address of a text.
    fn text(page) -> *const u8 {
        page.text.as_ptr()
    }
}

/// The address of the picture that was painted last.
#[cfg(not(feature = "card"))]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn pixels() -> *const u32 {
    with(|page| (page.painter.as_ref()).map_or(std::ptr::null(), |painter| painter.pixels.as_ptr()))
}
