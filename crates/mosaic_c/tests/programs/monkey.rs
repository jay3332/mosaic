//! Makes up what somebody does with a program: clicks on what can be clicked, types into fields, presses keys, changes the window and waits.

use mosaic_abi::Role;
use mosaic_interp::testing::items;
use mosaic_scene::Scene;

/// Numbers that look random and are always the same.
pub struct Monkey(u64);

const KEYS: &[&str] = &[
    "tab",
    "tab",
    "shift+tab",
    "enter",
    "space",
    "escape",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "backspace",
    "delete",
    "control+a",
    "control+z",
    "x",
];
const TEXTS: &[&str] = &["a", "Milk", "12", "ann@example.com", "\u{e9}\u{1f642}", " "];
const TIMES: &[&str] = &["16", "50", "120", "400", "1000", "4000"];
const SIZES: &[&str] = &["800x600", "390x700", "1200x800", "600x320"];

impl Monkey {
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15)
    }

    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit.max(1) as u64) as usize
    }

    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }

    /// The next line of the script.
    pub fn next(&mut self, scene: &mut Scene) -> String {
        let size = scene.window_size();
        let is_inside = |x: f32, y: f32| x > 0.0 && y > 0.0 && x < size.width && y < size.height;
        let mut places = Vec::new();
        for item in items(scene) {
            let Some((at, size)) = scene.rect(item.node) else {
                continue;
            };
            let (x, y) = (at.x + size.width / 2.0, at.y + size.height / 2.0);
            if !is_inside(x, y) {
                continue;
            }
            // Something that does nothing is less interesting.
            let is_plain = matches!(item.role, Role::Text | Role::Heading | Role::Image);
            let many = if is_plain { 1 } else { 5 };
            places.extend(std::iter::repeat_n(
                format!("{},{}", x.round(), y.round()),
                many,
            ));
        }
        let anywhere = format!(
            "{},{}",
            self.below(size.width as usize),
            self.below(size.height as usize)
        );
        let place = match self.below(12) {
            0 => anywhere,
            _ if places.is_empty() => anywhere,
            _ => places[self.below(places.len())].clone(),
        };
        let is_typing = scene
            .focused()
            .is_some_and(|node| scene.kind(node) == Some(mosaic_abi::NodeKind::TextInput));
        match self.below(20) {
            0..=7 => format!("click {place}"),
            8 | 9 if is_typing => format!("type {}", self.one(TEXTS)),
            8..=10 => format!("hover {place}"),
            11 => format!("press {place}"),
            12 => format!("release {place}"),
            13 | 14 => format!("key {}", self.one(KEYS)),
            15 => format!("scroll {place} {}", self.below(9) as i32 * 50 - 100),
            16 => format!("resize {}", self.one(SIZES)),
            17 if self.below(3) == 0 => {
                format!("dark {}", if self.below(2) == 0 { "on" } else { "off" })
            }
            _ => format!("wait {}", self.one(TIMES)),
        }
    }
}
