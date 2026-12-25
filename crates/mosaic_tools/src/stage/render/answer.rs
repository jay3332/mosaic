//! The answer of `mosaic render`.

use std::path::PathBuf;

use mosaic_base::json::Json;

use super::super::notes::{problem_text, stop_text};
use super::{Picture, Place, Shot, Shots};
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
    pub shots: Vec<(usize, Place)>,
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
            shots: (first..).zip(picture.places.iter().cloned()).collect(),
        }
    }

    /// `out.png  780x128, 2 pixels for each px`
    pub(in crate::stage) fn text(&self, style: Style) -> String {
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

    /// Each problem once, and which of the pictures have it if not all do.
    fn problems(&self, style: Style) -> String {
        if let [shot] = &self.shots[..] {
            return shot.notes.problems_text(style);
        }
        let mut found = Vec::new();
        for (at, shot) in self.shots.iter().enumerate() {
            if let Some(stop) = &shot.notes.stop {
                let text = stop_text(stop, style);
                Found::add(&mut found, &text, text.clone(), 0, at);
            }
        }
        let mut out: String = found
            .iter()
            .map(|one| one.text(&self.shots, style))
            .collect();
        let has_stopped = !found.is_empty();
        let mut found = Vec::new();
        for (at, shot) in self.shots.iter().enumerate() {
            let mut names: Vec<String> = Vec::new();
            for problem in &shot.notes.problems {
                // Another size makes other numbers of the same problem.
                let text = problem_text(problem, style);
                let name = problem.message.replace(|c: char| c.is_ascii_digit(), "");
                let name = format!("{} {name} {:?}", problem.kind, problem.place);
                let before = names.iter().filter(|known| **known == name).count();
                Found::add(&mut found, &name, text, before, at);
                names.push(name);
            }
        }
        match (&found[..], has_stopped) {
            ([], true) => {}
            ([], false) => out.push_str("problems: none\n"),
            (found, _) => {
                out.push_str("problems:\n");
                out.extend(found.iter().map(|one| one.text(&self.shots, style)));
            }
        }
        out
    }
}

/// A problem that one picture has, or several.
struct Found {
    /// What it is about, and how many of the same come before it in a picture.
    name: (String, usize),
    /// Lines for the first picture that has it.
    text: String,
    /// The numbers of the pictures that have it in the same words, and of those where only numbers are different.
    same: Vec<usize>,
    similar: Vec<usize>,
}

impl Found {
    fn add(all: &mut Vec<Self>, name: &str, text: String, before: usize, shot: usize) {
        let known = all
            .iter_mut()
            .find(|one| one.name.0 == name && one.name.1 == before);
        match known {
            Some(one) if one.text == text => one.same.push(shot),
            Some(one) => one.similar.push(shot),
            None => all.push(Self {
                name: (name.into(), before),
                text,
                same: vec![shot],
                similar: Vec::new(),
            }),
        }
    }

    fn text(&self, shots: &[Shot], style: Style) -> String {
        if self.same.len() == shots.len() {
            return self.text.clone();
        }
        let mut place = format!("in {}", names(&self.same, shots));
        if !self.similar.is_empty() {
            let similar = names(&self.similar, shots);
            place.push_str(&format!(", and with other numbers in {similar}"));
        }
        format!("{}    {}\n", self.text, style.dim(&place))
    }
}

/// `390x844 light and 390x844 dark`, or how many it are if there are more than anybody wants to read.
fn names(some: &[usize], shots: &[Shot]) -> String {
    const MOST: usize = 3;
    let label = |shot: &usize| printable(&shots[*shot].label.join(" ")).into_owned();
    let names: Vec<String> = some.iter().take(MOST).map(label).collect();
    let rest = some.len() - names.len();
    match (&names[..], rest) {
        ([before @ .., last], 0) if !before.is_empty() => {
            format!("{} and {last}", before.join(", "))
        }
        (names, 0) => names.concat(),
        (names, rest) => format!("{} and {rest} more", names.join(", ")),
    }
}

impl Answer for Rendered {
    fn text(&self, style: Style) -> String {
        let mut out: String = self.files.iter().map(|file| file.text(style)).collect();
        if self.files.len() == 1 && self.shots.len() > 1 {
            let mut places = self.files[0].shots.iter().map(|(_, place)| place);
            let empty = match places.any(|place| place.empty_below.is_some()) {
                true => {
                    ". What is empty below the last view is left out, unless there is a `--scale`"
                }
                false => "",
            };
            let pictures = count(self.shots.len(), "picture");
            out.push_str(&format!("{pictures} in it{empty}\n"));
        }
        let shots = || self.files.iter().flat_map(|file| &file.shots);
        let has_columns = |(_, place): &&(usize, Place)| place.columns > 1;
        if shots().any(|shot| has_columns(&shot)) {
            out.push_str(
                "What is too high to be read in one piece goes on in the next column, unless there is a `--scale`\n",
            );
        }
        // A program that has stopped says more about it below.
        let blank = shots()
            .filter(|(shot, place)| place.is_blank && self.shots[*shot].notes.stop.is_none());
        let blank: Vec<usize> = blank.map(|(shot, _)| *shot).collect();
        if !blank.is_empty() {
            let place = match blank.len() == self.shots.len() {
                true => String::new(),
                false => format!(" in {}", names(&blank, &self.shots)),
            };
            out.push_str(&format!(
                "Nothing is to be seen{place}: all of it has one color\n"
            ));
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
                let (area, columns) = (place.area, place.columns);
                let sides = [
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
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
                let empty_below = place.empty_below;
                fields.extend(empty_below.map(|from| ("empty_below".into(), number(from))));
                fields.extend((columns > 1).then(|| ("columns".into(), number(columns as f32))));
                fields.extend(place.is_blank.then(|| ("blank".into(), true.into())));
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
