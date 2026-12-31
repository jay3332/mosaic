//! The answer of `mosaic tree`.

use mosaic_base::json::Json;
use mosaic_live::{Look, Lost, Moment, Paint, Program, Question};
use mosaic_scene::Size;

use super::{Notes, Play, Refusal, Stage, Subject, Surroundings, Tree};
use crate::answer::{Answer, Exit};
use crate::report::count;
use crate::style::{Style, printable};
use crate::workspace::Workspace;

/// Asks about the window that a question names, or about each that is open.
fn ask_each(program: &mut dyn Program, mut question: Question) -> Result<Vec<Moment>, Lost> {
    let is_one = question.window.is_some();
    let mut moments = vec![program.ask(&question)?];
    let numbers = moments[0].windows.iter().map(|window| window.number);
    let others = numbers.filter(|number| !is_one && *number != moments[0].window);
    for number in others.collect::<Vec<_>>() {
        question.window = Some(number);
        moments.push(program.ask(&question)?);
    }
    Ok(moments)
}

/// What there is to know about one window of a program or about each, without its views, and maybe with a picture.
pub(super) fn each_window(
    program: &mut dyn Program,
    window: Option<u32>,
    paint: Option<Paint>,
) -> Result<Vec<Moment>, Lost> {
    let question = Question {
        window,
        notes: true,
        paint,
        ..Question::default()
    };
    ask_each(program, question)
}

/// Said below the heading of a program that is older than its files.
pub(super) const OLD: &str = "The files have mistakes since they were changed, so this is the program before that. `mosaic check` says them.";

/// Every view of a window, however many there are.
pub(super) const ALL: Look = Look {
    inside: None,
    most: u32::MAX,
    named: false,
};

/// What somebody would see, once for each of the surroundings and each window.
///
/// ```
/// use mosaic_tools::stage::{Seen, Subject, Surroundings};
/// use mosaic_tools::{Answer, Workspace};
///
/// let mut workspace = Workspace::in_memory("app");
/// workspace.set_modules(&[("a.mos", "component Save {\n  Button(\"Save\", on click {})\n}\nimport std.ui.{Button}\n")]);
/// let subject = Subject::find(&workspace, "Save")?;
/// let seen = Seen::look(&workspace, &subject, &Surroundings::read([("size", "200x60")])?)?;
/// let text = seen.text(Default::default());
/// assert!(text.starts_with("Save 200x60\n  Button button \"Save\" 0,0 "), "{text}");
/// assert!(text.ends_with("  on click\nproblems: none\n"), "{text}");
/// # Ok::<_, mosaic_tools::stage::Refusal>(())
/// ```
#[derive(Clone, Debug)]
pub struct Seen {
    /// All of them, in the order in which they were asked for.
    pub sights: Vec<Sight>,
    /// Whether text also says where each view is in the source. Programs always get that.
    pub with_places: bool,
}

/// One window with some surroundings.
#[derive(Clone, Debug)]
pub struct Sight {
    /// What it is called: the component, or the app with its address and the title of the window.
    pub name: String,
    /// What is around it.
    pub around: Surroundings,
    /// The size of the window.
    pub size: Size,
    /// Everything on it.
    pub tree: Tree,
    /// What is wrong, and what is made up.
    pub notes: Notes,
    /// How many views were too far from the window to be told.
    pub left_out: u32,
    /// The files have been changed since, but have mistakes now, so this is a program that runs on as it was before.
    pub is_old: bool,
}

impl Seen {
    /// Shows something with each of the surroundings.
    pub fn look(
        workspace: &Workspace,
        subject: &Subject,
        all: &[Surroundings],
    ) -> Result<Self, Refusal> {
        let mut sights = Vec::new();
        let mut last: Option<Play> = None;
        for around in all {
            let play = match &last {
                Some(play) => play.with(workspace, around)?,
                None => Play::new(workspace, subject, around)?,
            };
            last = Some(play.clone());
            let mut stage = Stage::to_look_at(play)?;
            sights.extend(Sight::all(&mut stage));
            if stage.has_failed_test() {
                // With something else around it, it would only fail again.
                break;
            }
        }
        Ok(Self {
            sights,
            with_places: false,
        })
    }

    /// Looks at a program that is running: at one of its windows, or at all.
    pub fn running(program: &mut dyn Program, window: Option<u32>) -> Result<Self, Lost> {
        let sights = Sight::every(program, window, &Look::default(), None)?;
        Ok(Self {
            sights,
            with_places: false,
        })
    }

    /// For each the properties that are different from those of the others.
    fn props(&self) -> Vec<String> {
        Surroundings::different_props(self.sights.iter().map(|sight| &sight.around))
    }
}

impl Sight {
    /// Every window that a stage has now.
    pub fn all(stage: &mut Stage) -> Vec<Self> {
        let around = stage.play().around.clone();
        let sights = Self::every(stage, None, &ALL, Some(&around));
        sights.expect("a stage always answers")
    }

    /// Every window of a program, or only this one. `around` is what is around it, if that isn't up to the program to say.
    fn every(
        program: &mut dyn Program,
        window: Option<u32>,
        look: &Look,
        around: Option<&Surroundings>,
    ) -> Result<Vec<Self>, Lost> {
        let question = Question {
            window,
            look: Some(look.clone()),
            notes: true,
            ..Question::default()
        };
        let moments = ask_each(program, question)?.into_iter();
        Ok(moments
            .filter_map(|moment| Self::of(moment, around))
            .collect())
    }

    /// The window that an answer is about, if it is still open.
    fn of(mut moment: Moment, around: Option<&Surroundings>) -> Option<Self> {
        let window = moment.windows.iter();
        let window = window.clone().find(|one| one.number == moment.window)?;
        let [width, height] = window.size;
        Some(Self {
            name: super::heading(&moment),
            size: Size::new(width, height),
            around: around.cloned().unwrap_or_else(|| super::around(&moment)),
            tree: Tree::of(&moment.views),
            left_out: moment.left_out,
            is_old: moment.is_old,
            notes: Notes::of(&mut moment),
        })
    }

    /// `InviteRow 390x64, dark`. `props` are those that are different from the others.
    fn heading(&self, props: &str) -> String {
        let around = Surroundings {
            size: None,
            ..self.around.clone()
        };
        let mut out = format!("{} {}x{}", self.name, self.size.width, self.size.height);
        for more in [&around.describe(), props] {
            if !more.is_empty() {
                out.push_str(&format!(", {}", printable(more)));
            }
        }
        out
    }
}

impl Answer for Seen {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        let trees = self.sights.iter().map(|sight| match self.with_places {
            true => sight.tree.with_places(),
            false => sight.tree.to_string(),
        });
        let trees: Vec<String> = trees.collect();
        let rests: Vec<String> = self
            .sights
            .iter()
            .map(|sight| sight.notes.rest_text(style))
            .collect();
        let props = self.props();
        let heading = |at: usize| self.sights[at].heading(&props[at]);
        let is_same_rest = rests.windows(2).all(|two| two[0] == two[1]);
        for (at, sight) in self.sights.iter().enumerate() {
            if at > 0 {
                out.push('\n');
            }
            out.push_str(&style.bold(&heading(at)));
            if sight.is_old {
                out.push_str(&format!("\n{OLD}"));
            }
            let same = trees[..at]
                .iter()
                .position(|tree| *tree == trees[at] && !tree.is_empty());
            match same {
                Some(same) => out.push_str(&format!(": the same as {}\n", heading(same))),
                None => {
                    out.push('\n');
                    out.push_str(&trees[at]);
                    if trees[at].is_empty() && sight.notes.stop.is_none() {
                        out.push_str("  nothing is shown\n");
                    }
                    if sight.left_out > 0 {
                        let views = count(sight.left_out as usize, "view");
                        out.push_str(&format!("  {views} far from the window not shown\n"));
                    }
                }
            }
            out.push_str(&sight.notes.problems_text(style));
            if !is_same_rest {
                out.push_str(&rests[at]);
            }
        }
        if is_same_rest && let Some(rest) = rests.first() {
            out.push_str(rest);
        }
        out
    }

    fn json(&self) -> Json {
        let sights = self.sights.iter().zip(self.props()).map(|(sight, props)| {
            let around = [sight.around.describe(), props];
            let around: Vec<_> = around.into_iter().filter(|text| !text.is_empty()).collect();
            let mut fields = vec![
                ("name".into(), sight.name.as_str().into()),
                ("around".into(), around.join(", ").into()),
                ("width".into(), f64::from(sight.size.width).into()),
                ("height".into(), f64::from(sight.size.height).into()),
                ("tree".into(), sight.tree.json()),
            ];
            if sight.left_out > 0 {
                fields.push(("views_left_out".into(), sight.left_out.into()));
            }
            if sight.is_old {
                fields.push(("is_old".into(), true.into()));
            }
            fields.extend(sight.notes.json());
            Json::Obj(fields)
        });
        Json::Obj(vec![
            ("ok".into(), (self.exit() == Exit::Fine).into()),
            ("views".into(), Json::Arr(sights.collect())),
        ])
    }

    fn exit(&self) -> Exit {
        let all = self.sights.iter().map(|sight| sight.notes.exit());
        all.max().unwrap_or(Exit::Fine)
    }
}
