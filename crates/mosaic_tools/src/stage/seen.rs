//! The answer of `mosaic tree`.

use mosaic_base::json::Json;
use mosaic_scene::Size;

use super::{Notes, Play, Refusal, Stage, Subject, Surroundings, Tree};
use crate::answer::{Answer, Exit};
use crate::style::{Style, printable};
use crate::workspace::Workspace;

/// What somebody would see, once for each of the surroundings and each window.
///
/// ```
/// use mosaic_tools::stage::{Seen, Subject, Surroundings};
/// use mosaic_tools::{Answer, Workspace};
///
/// let mut workspace = Workspace::in_memory("app");
/// workspace.set_modules(&[("a.mos", "component Save {\n  Button(\"Save\", on click {})\n}\n")]);
/// let subject = Subject::find(&workspace, "Save")?;
/// let seen = Seen::look(&workspace, &subject, &Surroundings::read([("size", "200x60")])?)?;
/// let text = seen.text(Default::default());
/// assert!(text.starts_with("Save 200x60\n  Button button \"Save\" 0,0 "), "{text}");
/// assert!(text.ends_with("  on click\nproblems: none\n"), "{text}");
/// # Ok::<_, mosaic_tools::stage::Refusal>(())
/// ```
#[derive(Clone, Debug)]
pub struct Seen {
    /// What was looked at.
    pub subject: Subject,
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
            sights.extend(Sight::all(&mut Stage::of(play)?));
        }
        Ok(Self {
            subject: subject.clone(),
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
        let windows = stage.session().windows();
        let first = windows.first().copied();
        let sights = windows.iter().map(|window| {
            stage.session().use_window(*window);
            Self::of(stage)
        });
        let sights = sights.collect();
        if let Some(first) = first {
            stage.session().use_window(first);
        }
        sights
    }

    /// The window that a stage is about now.
    pub fn of(stage: &mut Stage) -> Self {
        Self {
            name: stage.name(),
            size: stage.session().scene().window_size(),
            tree: stage.tree(),
            notes: stage.notes(),
            around: stage.play().around.clone(),
        }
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
            true => sight.tree.with_places(&sight.notes.sources),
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
            let same = trees[..at]
                .iter()
                .position(|tree| *tree == trees[at] && !tree.is_empty());
            match same {
                Some(same) => {
                    out.push_str(&format!(": the same as {}\n", heading(same)))
                }
                None => {
                    out.push('\n');
                    out.push_str(&trees[at]);
                    if trees[at].is_empty() && sight.notes.stop.is_none() {
                        out.push_str("  nothing is shown\n");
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
                ("tree".into(), sight.tree.json(&sight.notes.sources)),
            ];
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
