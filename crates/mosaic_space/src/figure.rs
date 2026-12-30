//! Models from files: what they are made of, what they wear, and how they move.

use std::sync::Arc;

#[cfg(feature = "models")]
use mosaic_3d::About;
use mosaic_3d::{Cover, Material, Model, Part, Playing, Vec3};
use mosaic_abi::PropId;
#[cfg(feature = "models")]
use mosaic_base::{json::Json, obj};

use crate::made::{self, Kept};
use crate::numbers::Numbers;

/// The largest file of a model, in bytes.
#[cfg(feature = "models")]
const LARGEST: usize = 256_000_000;

/// Reads a file. Nothing if it isn't a model: the checker says so for those that come with a program, and `ModelData.read` for others.
#[cfg(feature = "models")]
pub(crate) fn read(file: &[u8]) -> Option<Model> {
    Model::from_glb(file, LARGEST).ok()
}

/// Nothing can be read.
#[cfg(not(feature = "models"))]
pub(crate) fn read(_: &[u8]) -> Option<Model> {
    None
}

/// What `ModelData.read` needs of a file, as JSON: an `AboutModel` of `scene3d`.
#[cfg(feature = "models")]
pub fn about(file: &[u8]) -> String {
    let about = match About::of(file, LARGEST) {
        Ok(about) => about,
        Err(why) => return obj! { "problem" => why.to_string() }.to_string(),
    };
    // The shortest number that means the same, as in the constants that the checker makes.
    let exact = |v: f32| v.to_string().parse().unwrap_or(f64::from(v));
    let clips = about.clips.into_iter().map(|(name, seconds)| {
        let ms = (f64::from(seconds) * 1e6).round() / 1e3;
        obj! { "name" => name, "ms" => ms }
    });
    let is_there = about.bounds.min.is_finite() && about.bounds.max.is_finite();
    let corner = |place: Vec3| -> Json {
        let place = if is_there { place.array() } else { [0.0; 3] };
        place.map(exact).to_vec().into()
    };
    obj! {
        "clips" => clips.collect::<Vec<_>>(),
        "materials" => about.materials,
        "parts" => about.parts,
        "triangles" => about.triangles as f64,
        "low" => corner(about.bounds.min),
        "high" => corner(about.bounds.max),
    }
    .to_string()
}

/// A clip that runs again and again.
#[derive(Clone, Debug)]
struct Run {
    name: String,
    /// When it began. Nothing until time passes.
    since: Option<f64>,
    /// How much of the model's movement it was when the next one came.
    share: f32,
}

/// What stands in the place of the materials of a file, by name.
type Dress = Vec<(Arc<Material>, Arc<Material>)>;

/// A thing that shows a model.
#[derive(Default)]
pub(crate) struct Figure {
    /// The number of its file.
    pub file: Option<u64>,
    /// Nothing until it is loaded.
    pub model: Option<Arc<Model>>,
    /// The box around it at rest, which is known before it is loaded.
    pub room: [Vec3; 2],
    /// The clip that runs now, or fades in, with how much there is of it.
    run: Option<Run>,
    /// Those that go away meanwhile.
    before: Vec<Run>,
    now: Option<f64>,
    poses: Vec<(String, f32)>,
    /// The numbers that `dress` was made of.
    worn: [Vec<f32>; 2],
    dress: Dress,
    /// What the renderer has of it besides.
    pub parts: Vec<Part>,
}

impl Figure {
    /// Takes what the program says about it.
    pub fn describe<'n>(
        &mut self,
        value: impl Fn(PropId) -> Option<Numbers<'n>>,
        kept: &mut Kept<Material>,
    ) {
        let list = |prop: PropId| value(prop).unwrap_or(Numbers(&[]));
        let mut room = list(PropId::Room);
        self.room = [room.place(), room.place()];
        let mut playing = list(PropId::Playing);
        self.runs(playing.next().clamp(0.0, 1.0), playing.name());
        let mut poses = list(PropId::Poses);
        self.poses = (0..poses.count())
            .map(|_| (poses.name(), poses.next()))
            .collect();
        let new = [list(PropId::Materials), list(PropId::Tints)];
        if self.worn[0] != new[0].0 || self.worn[1] != new[1].0 {
            self.worn = new.map(|numbers| numbers.0.to_vec());
            self.dressed(kept);
        }
    }

    /// Takes the model that was loaded, or none.
    pub fn wear(&mut self, model: Option<Arc<Model>>, kept: &mut Kept<Material>) {
        self.model = model;
        self.dressed(kept);
    }

    /// Lets a clip run, of which there is so much now.
    fn runs(&mut self, share: f32, name: String) {
        match &mut self.run {
            Some(run) if run.name == name => run.share = share,
            other => {
                let mut since = None;
                if let Some(last) = other.take() {
                    // What was there when this one came goes away as a whole.
                    for run in &mut self.before {
                        run.share *= 1.0 - last.share;
                    }
                    self.before.push(last);
                    // It goes on if it was still there.
                    if let Some(at) = self.before.iter().rposition(|run| run.name == name) {
                        since = self.before[at].since;
                    }
                }
                self.run = Some(Run { name, since, share });
            }
        }
        if share >= 1.0 {
            self.before.clear();
        }
        self.before.retain(|run| run.share > 1e-3);
    }

    /// Says what time it is, for the clips.
    pub fn play(&mut self, now: f64) {
        self.now = Some(now);
        for run in self.before.iter_mut().chain(&mut self.run) {
            run.since.get_or_insert(now);
        }
    }

    /// Which clips the model shows now. Those that the file doesn't have move nothing.
    pub fn playing(&self) -> Vec<Playing> {
        let Some(model) = &self.model else {
            return Vec::new();
        };
        let mut all = Vec::new();
        let mut add = |run: &Run, share: f32| {
            let Some(clip) = model.clip(&run.name).filter(|_| share > 0.0) else {
                return;
            };
            // The rest after whole rounds, since later times would be too large to be exact.
            let time = match (self.now, run.since) {
                (Some(now), Some(since)) => now - since,
                _ => 0.0,
            };
            let length = f64::from(model.clips()[clip].length());
            let time = if length > 0.0 {
                time.rem_euclid(length)
            } else {
                0.0
            };
            all.push(Playing::new(clip, time as f32).with_share(share));
        };
        let whole = self.run.as_ref().map_or(1.0, |run| run.share);
        for run in &self.before {
            add(run, run.share * (1.0 - whole));
        }
        if let Some(run) = &self.run {
            add(run, run.share);
        }
        for (name, at) in &self.poses {
            if let Some(clip) = model.clip(name) {
                let time = at.clamp(0.0, 1.0) * model.clips()[clip].length();
                let still = Playing::new(clip, time);
                all.push(Playing {
                    repeat: false,
                    ..still
                });
            }
        }
        all
    }

    /// The materials that it has instead of its own.
    pub fn dress(&self) -> &[(Arc<Material>, Arc<Material>)] {
        &self.dress
    }

    fn dressed(&mut self, kept: &mut Kept<Material>) {
        self.dress.clear();
        let Some(model) = &self.model else { return };
        let [materials, tints] = &self.worn;
        let mut n = Numbers(materials);
        for _ in 0..n.count() {
            let name = n.name();
            let new = n.part(made::WHITE.len());
            let new = kept.get(new, |n| Arc::new(made::material(n)));
            for (_, own) in model.materials().iter().filter(|(own, _)| *own == name) {
                self.dress.push((own.clone(), new.clone()));
            }
        }
        let mut n = Numbers(tints);
        for _ in 0..n.count() {
            let name = n.name();
            let (color, opacity) = n.color();
            for (_, own) in model.materials().iter().filter(|(own, _)| *own == name) {
                let at = self.dress.iter().position(|(old, _)| Arc::ptr_eq(old, own));
                let last = at.map_or(own, |at| &self.dress[at].1);
                let cover = match last.cover {
                    Cover::Whole if opacity < 1.0 => Cover::Partly,
                    cover => cover,
                };
                let new = Arc::new(Material {
                    color: color.with(opacity),
                    cover,
                    ..Material::clone(last)
                });
                match at {
                    Some(at) => self.dress[at].1 = new,
                    None => self.dress.push((own.clone(), new)),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shares(figure: &Figure) -> Vec<(String, f32)> {
        let whole = figure.run.as_ref().map_or(1.0, |run| run.share);
        let before = figure.before.iter();
        let before = before.map(|run| (run.name.clone(), run.share * (1.0 - whole)));
        let now = figure.run.iter().map(|run| (run.name.clone(), run.share));
        before.chain(now).collect()
    }

    #[test]
    fn a_clip_fades_into_the_next_one() {
        let mut figure = Figure::default();
        let mut runs = |share, name: &str| {
            figure.runs(share, name.to_owned());
            shares(&figure)
        };
        let of = |all: &[(&str, f32)]| -> Vec<(String, f32)> {
            all.iter().map(|(n, s)| ((*n).to_owned(), *s)).collect()
        };
        assert_eq!(runs(1.0, "Walk"), of(&[("Walk", 1.0)]));
        assert_eq!(runs(0.0, "Run"), of(&[("Walk", 1.0), ("Run", 0.0)]));
        assert_eq!(runs(0.5, "Run"), of(&[("Walk", 0.5), ("Run", 0.5)]));
        // A third one comes before the second is there. All together are always whole.
        let all = runs(0.5, "Jump");
        assert_eq!(all, of(&[("Walk", 0.25), ("Run", 0.25), ("Jump", 0.5)]));
        assert_eq!(runs(1.0, "Jump"), of(&[("Jump", 1.0)]));
    }

    #[test]
    fn a_clip_that_comes_back_goes_on() {
        let mut figure = Figure::default();
        figure.runs(1.0, "Walk".to_owned());
        figure.play(2.0);
        figure.runs(0.0, "Run".to_owned());
        figure.play(3.0);
        figure.runs(0.25, "Run".to_owned());
        figure.runs(0.0, "Walk".to_owned());
        figure.play(4.0);
        assert_eq!(figure.run.as_ref().unwrap().since, Some(2.0));
        figure.runs(1.0, "Walk".to_owned());
        figure.runs(1.0, "Run".to_owned());
        assert_eq!(figure.run.as_ref().unwrap().since, None);
    }
}
