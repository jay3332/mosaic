//! The space that a font wants between its letters at each size, from the table `trak`. Apple's fonts are tight in large
//! text and loose in small text.

use read_fonts::{TableProvider, model::Font};

pub(super) struct Tracking {
    /// Sizes in px, and what every glyph with a width gets more at them, in font units.
    steps: Box<[(f32, i32)]>,
    per_em: f32,
    /// The shaper knows it too.
    #[cfg_attr(not(feature = "shaping"), allow(dead_code))]
    pub shared: bool,
}

impl Tracking {
    pub fn of(font: &Font) -> Option<Self> {
        let tables = font.tables();
        // Older fonts mean something else with the table, but for the pictures.
        let shared = tables.stat().is_ok();
        if !shared && tables.sbix().is_err() {
            return None;
        }
        let table = tables.trak().ok()?;
        let (data, tracks) = (table.offset_data(), table.horiz()?.ok()?);
        let track = match tracks.track_table() {
            [one] => one,
            // The others are for text that is meant to be looser or tighter than normal.
            all => all.iter().find(|t| t.track().to_f64() == 0.0)?,
        };
        let sizes = tracks.size_table(data)?;
        let values = track.per_size_values(data, sizes.len() as u16)?;
        let steps: Box<_> = (sizes.iter().zip(values))
            .map(|(size, value)| (size.get().to_f64() as f32, i32::from(value.get())))
            .collect();
        if steps.is_empty() || !steps.is_sorted_by(|a, b| a.0 < b.0) {
            return None;
        }
        Some(Self {
            steps,
            per_em: f32::from(font.units_per_em()),
            shared,
        })
    }

    /// What every glyph with a width gets more, as a fraction of the em.
    pub fn at(&self, size: f32) -> f32 {
        let next = self.steps.partition_point(|s| s.0 < size);
        let units = match (next.checked_sub(1), self.steps.get(next)) {
            (Some(n), Some(after)) => {
                let before = self.steps[n];
                let part = (size - before.0) / (after.0 - before.0);
                // Core Text drops the fraction.
                (before.1 as f32 + (after.1 - before.1) as f32 * part).trunc()
            }
            (None, Some(first)) => first.1 as f32,
            _ => self.steps[self.steps.len() - 1].1 as f32,
        };
        units / self.per_em
    }

    /// The size with the least tracking, and how much that is as a fraction of the em. Most fonts have one without any.
    #[cfg_attr(not(feature = "shaping"), allow(dead_code))]
    pub fn least(&self) -> (f32, f32) {
        let crossing = self.steps.windows(2).find_map(|pair| {
            let ((from, a), (to, b)) = (pair[0], pair[1]);
            (a.signum() * b.signum() < 0)
                .then(|| (from + (to - from) * a as f32 / (a - b) as f32, 0.0))
        });
        let least = self.steps.iter().min_by_key(|s| s.1.abs());
        match least {
            Some((size, units)) if *units == 0 || crossing.is_none() => {
                (*size, *units as f32 / self.per_em)
            }
            _ => crossing.unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        let table = |steps: &[(f32, i32)]| Tracking {
            steps: steps.into(),
            per_em: 1000.0,
            shared: true,
        };
        let most = table(&[(6.0, 40), (12.0, 0), (20.0, -9), (40.0, 5)]);
        for (size, units) in [(1.0, 40), (6.0, 40), (9.0, 20), (12.0, 0), (99.0, 5)] {
            assert_eq!(most.at(size), units as f32 / 1000.0, "{size}");
        }
        // Between two steps, without the fraction: -4.5 and -6.75.
        assert_eq!((most.at(16.0), most.at(18.0)), (-0.004, -0.006));
        assert_eq!(most.least(), (12.0, 0.0));
        // Nothing in between has none.
        assert_eq!(table(&[(10.0, 10), (20.0, -30)]).least(), (12.5, 0.0));
        assert_eq!(table(&[(10.0, 10), (20.0, 30)]).least(), (10.0, 0.01));
    }
}
