//! Reads what `ValueKind::Numbers` says.

use mosaic_3d::{Vec3, vec3};

/// The rest of a list. What is missing in it counts as 0, so reading can't fail.
#[derive(Clone, Copy)]
pub(crate) struct Numbers<'a>(pub &'a [f32]);

impl<'n> Numbers<'n> {
    pub fn next(&mut self) -> f32 {
        let Some((&first, rest)) = self.0.split_first() else {
            return 0.0;
        };
        self.0 = rest;
        first
    }

    /// `bool`, or whether there is a value.
    pub fn flag(&mut self) -> bool {
        self.next() != 0.0
    }

    /// The name of a case, from the list of all cases.
    pub fn case(&mut self, all: &[&'static str]) -> &'static str {
        all.get(self.next() as usize).copied().unwrap_or("")
    }

    /// How many items a list has that comes next. There are never more than numbers.
    pub fn count(&mut self) -> usize {
        (self.next().max(0.0) as usize).min(self.0.len())
    }

    /// The next ones, as many as there are of so many.
    pub fn part(&mut self, count: usize) -> &'n [f32] {
        let (part, rest) = self.0.split_at(count.min(self.0.len()));
        self.0 = rest;
        part
    }

    /// A name: how many letters it has, and the code of each.
    pub fn name(&mut self) -> String {
        let count = self.count();
        let letters = self.part(count).iter();
        letters
            .map(|code| char::from_u32(*code as u32).unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    }

    /// A length. There is nothing smaller than nothing.
    pub fn length(&mut self) -> f32 {
        self.next().max(0.0)
    }

    pub fn place(&mut self) -> Vec3 {
        vec3(self.next(), self.next(), self.next())
    }

    /// A color as people write it, in linear light, and its opacity.
    pub fn color(&mut self) -> (Vec3, f32) {
        let part = |v: f32| mosaic_3d::math::to_linear(v.clamp(0.0, 1.0));
        let color = vec3(part(self.next()), part(self.next()), part(self.next()));
        (color, self.next().clamp(0.0, 1.0))
    }
}
