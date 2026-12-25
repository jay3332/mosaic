//! The answer of `mosaic render`.

use std::path::PathBuf;

use mosaic_base::json::Json;
use mosaic_paint::IRect;

use super::{Picture, Shot, Shots};
use crate::answer::{Answer, Exit};
use crate::files::shown;
use crate::report::count;
use crate::style::{Style, printable};

/// Pictures that were made, and what somebody has to know about them.
#[derive(Clone, Debug)]
pub struct Rendered {
    /// What was shown.
    pub shots: Vec<Shot>,
    /// What was made.
    pub files: Vec<File>,
}

/// A picture that was made.
#[derive(Clone, Debug)]
pub struct File {
    /// Where it is. `None` if it was only shown, or went to standard output.
    pub path: Option<PathBuf>,
    /// Pixels from side to side.
    pub width: u32,
    /// Pixels from top to bottom.
    pub height: u32,
    /// Pixels for each px.
    pub scale: f32,
    /// Whether it would be larger if there were room.
    pub is_smaller: bool,
    /// What is on it, by its number, and where.
    pub shots: Vec<(usize, IRect)>,
}

impl File {
    /// What to say about a picture of these shots.
    pub fn new(path: Option<PathBuf>, picture: &Picture, first: usize) -> Self {
        Self {
            path,
            width: picture.pixels.width(),
            height: picture.pixels.height(),
            scale: picture.scale,
            is_smaller: picture.is_smaller,
            shots: (first..).zip(picture.places.iter().copied()).collect(),
        }
    }

    /// `out.png  780x128, 2 pixels for each px`
    fn text(&self, style: Style) -> String {
        let path = self.path.as_ref().map(|path| shown(path));
        let mut out = match path {
            Some(path) => format!("{}  ", style.bold(&printable(&path))),
            None => String::new(),
        };
        out.push_str(&format!("{}x{}", self.width, self.height));
        if self.is_smaller {
            let percent = (self.scale * 100.0).floor();
            out.push_str(&format!(
                ", made smaller to {percent}%. `--scale 1` keeps every pixel"
            ));
        } else if self.scale != 1.0 {
            out.push_str(&format!(", {} pixels for each px", self.scale));
        }
        out.push('\n');
        out
    }
}

impl Rendered {
    /// What was made of these.
    pub fn new(shots: &Shots, files: Vec<File>) -> Self {
        Self {
            shots: shots.all.clone(),
            files,
        }
    }

    /// Problems, once for all shots that have the same.
    fn problems(&self, style: Style) -> String {
        let mut kinds: Vec<(String, Vec<&Shot>)> = Vec::new();
        for shot in &self.shots {
            let text = shot.notes.problems_text(style);
            match kinds.iter_mut().find(|(known, _)| *known == text) {
                Some((_, shots)) => shots.push(shot),
                None => kinds.push((text, vec![shot])),
            }
        }
        if let [(text, _)] = &kinds[..] {
            return text.clone();
        }
        let mut out = String::new();
        for (text, shots) in kinds {
            let names: Vec<String> = shots.iter().map(|shot| shot.label.join(" ")).collect();
            out.push_str(&style.bold(&names.join(", ")));
            out.push_str(" has ");
            out.push_str(&text);
        }
        out
    }
}

impl Answer for Rendered {
    fn text(&self, style: Style) -> String {
        let mut out: String = self.files.iter().map(|file| file.text(style)).collect();
        if self.files.len() == 1 && self.shots.len() > 1 {
            out.push_str(&format!("{} in it\n", count(self.shots.len(), "picture")));
        }
        out.push_str(&self.problems(style));
        let mut rests: Vec<String> = Vec::new();
        for shot in &self.shots {
            let rest = shot.notes.rest_text(style);
            if !rests.contains(&rest) {
                rests.push(rest);
            }
        }
        out.extend(rests);
        out
    }

    fn json(&self) -> Json {
        let number = |number: f32| Json::from((f64::from(number) * 1000.0).round() / 1000.0);
        let views = |file: &File| {
            let views = file.shots.iter().map(|(shot, place)| {
                let shot = &self.shots[*shot];
                let sides = [
                    place.left,
                    place.top,
                    place.right - place.left,
                    place.bottom - place.top,
                ];
                let sides = sides.map(|side| Json::from(f64::from(side)));
                let mut fields = vec![
                    ("name".into(), shot.name.as_str().into()),
                    ("label".into(), shot.label.join(", ").into()),
                    ("around".into(), shot.around.describe().into()),
                    ("width".into(), number(shot.size.width)),
                    ("height".into(), number(shot.size.height)),
                    ("place".into(), Json::Arr(sides.to_vec())),
                ];
                fields.extend(shot.notes.json());
                Json::Obj(fields)
            });
            Json::Arr(views.collect())
        };
        let files = self.files.iter().map(|file| {
            let path = file.path.as_ref().map(|path| shown(path));
            Json::Obj(vec![
                ("path".into(), path.map_or(Json::Null, Json::from)),
                ("width".into(), number(file.width as f32)),
                ("height".into(), number(file.height as f32)),
                ("scale".into(), number(file.scale)),
                ("smaller".into(), file.is_smaller.into()),
                ("views".into(), views(file)),
            ])
        });
        Json::Obj(vec![
            ("ok".into(), (self.exit() == Exit::Fine).into()),
            ("pictures".into(), Json::Arr(files.collect())),
        ])
    }

    fn exit(&self) -> Exit {
        let all = self.shots.iter().map(|shot| shot.notes.exit());
        all.max().unwrap_or(Exit::Fine)
    }
}
