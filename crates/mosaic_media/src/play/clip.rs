//! Short sounds in memory.

use std::sync::Arc;

use super::Frame;
use super::mix::Clip;
use super::resample::Resampler;
use crate::decode::{Decoder, Error};
use crate::source::Source;

/// What is longer than this many seconds is cut: such things are for a player.
const LONGEST: u64 = 120;
/// How many bytes are kept, so that sounds needn't be loaded each time.
const ROOM: usize = 16 << 20;

/// Decodes a sound for a device with this rate.
pub(super) fn load(source: &Source, rate: u32) -> Result<Clip, Error> {
    let mut decoder = Decoder::open(source.open()?)?;
    let info = decoder.info();
    let channels = usize::from(info.channels);
    let mut resampler = Resampler::new(info.rate, rate);
    let mut samples = Vec::new();
    let mut part = vec![0.0; 4096 * channels];
    let mut frames: Vec<Frame> = Vec::new();
    let mut out: Vec<Frame> = Vec::new();
    loop {
        let is_short = decoder.position() < LONGEST * u64::from(info.rate);
        let count = match decoder.read(&mut part) {
            Ok(count) if is_short => count,
            Err(error) if decoder.position() == 0 => return Err(error),
            // What came before an error can be heard.
            _ => 0,
        };
        frames.clear();
        let new = part[..count].chunks_exact(channels);
        frames.extend(new.map(|frame| [frame[0], frame[channels - 1]]));
        if let Some(resampler) = &mut resampler {
            out.clear();
            resampler.push(&frames, &mut out);
            if count == 0 {
                resampler.finish(&mut out);
            }
            std::mem::swap(&mut frames, &mut out);
        }
        for frame in &frames {
            let sides = frame[..channels].iter();
            samples.extend(sides.map(|sample| (sample * 32767.0).round() as i16));
        }
        if count == 0 {
            break;
        }
    }
    samples.shrink_to_fit();
    Ok(Clip {
        samples,
        channels,
        rate,
    })
}

/// Sounds that were loaded, the ones that were used last at the end.
#[derive(Default)]
pub(super) struct Clips(Vec<(Source, Arc<Clip>)>);

impl Clips {
    pub fn get(&mut self, source: &Source) -> Option<Arc<Clip>> {
        let at = self.0.iter().position(|(known, _)| known == source)?;
        let found = self.0.remove(at);
        let clip = Arc::clone(&found.1);
        self.0.push(found);
        Some(clip)
    }

    pub fn add(&mut self, source: Source, clip: Arc<Clip>) {
        self.0.retain(|(known, _)| *known != source);
        self.0.push((source, clip));
        let size = |clip: &Clip| clip.samples.len() * 2;
        let mut all: usize = self.0.iter().map(|(_, clip)| size(clip)).sum();
        while all > ROOM && self.0.len() > 1 {
            all -= size(&self.0.remove(0).1);
        }
    }
}
