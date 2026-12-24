//! Texts for a parser.

use super::{Grammar, Writer, damaged, examples};
use crate::make::{Settings, any};
use crate::rng::Rng;

/// Writes texts that are programs, nearly programs, or neither.
pub struct Texts<'g> {
    writer: Writer<'g>,
    sources: Vec<String>,
    size: usize,
}

impl<'g> Texts<'g> {
    /// Texts from a grammar, the examples of the specification and random programs with these
    /// settings.
    pub fn new(grammar: &'g Grammar, set: Settings) -> Self {
        let mut sources = examples();
        let small = Settings {
            size: 1,
            depth: 2,
            ..set
        };
        sources.extend((0..60).map(|seed| any(seed, small).source()));
        Self {
            writer: Writer::new(grammar),
            sources,
            size: set.size as usize,
        }
    }

    /// The text of a seed: one from the productions or a program, nearly always with a little
    /// damage.
    pub fn text(&self, seed: u64) -> String {
        let mut rng = Rng::new(seed);
        let text = match rng.below(4) {
            0 => self.writer.text("Module", self.size * 20, &mut rng),
            _ => rng.pick(&self.sources).clone(),
        };
        if rng.chance(90) {
            damaged(&text, &mut rng)
        } else {
            text
        }
    }
}
