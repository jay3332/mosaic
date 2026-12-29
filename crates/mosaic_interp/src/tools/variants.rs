//! Showing a component in many ways: `explore C { vary … across … judge … }`.

use std::collections::HashMap;
use std::rc::Rc;

use mosaic_base::Symbol;
use mosaic_ir::DimensionKind;
use mosaic_ir::{CompId, Explore, Program, Ty, TyId};
use mosaic_paint::Pixmap;
use mosaic_scene::{Problem, ProblemKind};

use super::measure::Measures;
use super::session::{Given, Session, Setup, Wrong};
use crate::data::Data;
use crate::platform::Platform;
use crate::{Options, Runtime, Trap, Value};

/// The most variants of one exploration, counted with [`across`](Exploration::across).
const MOST: usize = 256;

/// What to show, and in which ways.
#[derive(Clone, Debug, Default)]
pub struct Exploration {
    /// What makes a variant. All combinations are shown, and the last changes fastest.
    pub vary: Vec<Dimension>,
    /// What every variant is shown with.
    pub across: Vec<Dimension>,
    /// The names of the [`Measures`] that variants are ranked by.
    pub judge: Vec<String>,
}

/// Something that changes, and its values.
#[derive(Clone, Debug)]
pub struct Dimension {
    /// What changes.
    pub what: Changes,
    /// The values, in order.
    pub values: Vec<Data>,
}

/// Something that can be changed from outside of a component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Changes {
    /// A property.
    Property(String),
    /// A token, a group of tokens, or an input of the look, as `color.accent` or `look.hue`.
    Token(String),
    /// The whole theme.
    Theme,
    /// `self.width`
    Width,
    /// `self.height`
    Height,
    /// `dark`
    Dark,
    /// `direction`
    Direction,
    /// `reduced_motion`
    ReducedMotion,
    /// `can_hover`
    CanHover,
}

/// What came of it.
#[derive(Clone, Debug)]
pub struct Variants {
    /// The variants worth looking at, the best first. Without `judge` they are in the order in which they were made.
    pub variants: Vec<Variant>,
    /// Those that were left out, each with its number and why.
    pub left_out: Vec<(usize, String)>,
}

/// One way to show the component.
#[derive(Clone, Debug)]
pub struct Variant {
    /// Its number, from 1, in the order in which they were made.
    pub number: usize,
    /// What is different, one value for each `vary`.
    pub changes: Vec<(Changes, Data)>,
    /// The pictures, one for each combination of the values of `across`.
    pub shown: Vec<Shown>,
    /// The means over all pictures.
    pub measures: Measures,
    /// The mean of what it is ranked by, or nothing without `judge`.
    pub score: Option<f64>,
}

/// One picture of a variant.
#[derive(Clone, Debug)]
pub struct Shown {
    /// What is different from the other pictures of the variant.
    pub with: Vec<(Changes, Data)>,
    /// The picture.
    pub picture: Pixmap,
    /// The tree.
    pub tree: String,
    /// What was measured.
    pub measures: Measures,
}

impl Exploration {
    /// What an `explore` block of a program says. The lists are evaluated.
    ///
    /// # Errors
    /// When evaluating a list stops, or its values have no form outside of the program.
    pub fn of(runtime: &mut Runtime, explore: &Explore) -> Result<Self, Trap> {
        let mut dimensions = |all: &[mosaic_ir::Dimension]| {
            let one = |d: &mosaic_ir::Dimension| dimension(runtime, explore.comp, d);
            all.iter().map(one).collect::<Result<Vec<_>, _>>()
        };
        Ok(Self {
            vary: dimensions(&explore.vary)?,
            across: dimensions(&explore.across)?,
            judge: explore.judge.iter().map(Symbol::to_string).collect(),
        })
    }
}

fn dimension(
    runtime: &mut Runtime,
    comp: CompId,
    dimension: &mosaic_ir::Dimension,
) -> Result<Dimension, Trap> {
    let program = runtime.program.clone();
    let list = runtime.evaluate_code(&dimension.values)?;
    let none = || Trap::new(crate::Code::Unsupported, "these values can't be explored");
    let Ty::List(item) = program.types.get(dimension.values.expr.ty) else {
        return Err(none());
    };
    let of = |value: &Value| Data::of(&program, *item, value);
    let Value::List(items) = &list else {
        return Err(none());
    };
    let values: Option<Vec<_>> = items.iter().map(|value| of(&value)).collect();
    Ok(Dimension {
        what: match &dimension.what {
            DimensionKind::Theme => Changes::Theme,
            DimensionKind::Token(name) => Changes::Token(name.to_string()),
            DimensionKind::Width => Changes::Width,
            DimensionKind::Height => Changes::Height,
            DimensionKind::Dark => Changes::Dark,
            DimensionKind::Direction => Changes::Direction,
            DimensionKind::ReducedMotion => Changes::ReducedMotion,
            DimensionKind::CanHover => Changes::CanHover,
            DimensionKind::Property(cell) => {
                Changes::Property(program.comps[comp].cells[*cell].name.to_string())
            }
        },
        values: values.ok_or_else(none)?,
    })
}

impl Changes {
    /// The type that its values have, for reading them from text. Nothing for a name that the program doesn't have.
    pub fn ty(&self, program: &Program, comp: CompId) -> Option<TyId> {
        let comp = &program.comps[comp];
        match self {
            Self::Property(name) => {
                let mut props = comp.props.iter().map(|prop| &comp.cells[prop.cell]);
                props
                    .find(|cell| cell.name.as_str() == name)
                    .map(|cell| cell.ty)
            }
            Self::Token(name) => {
                let mut tokens = program.tokens.iter();
                let is_it = |token: &&mosaic_ir::Token| token.name.as_str() == name;
                tokens.find(is_it).map(|token| token.ty)
            }
            _ => None,
        }
    }

    /// Puts a value into a setup.
    fn apply(&self, value: &Data, setup: &mut Setup) -> Result<(), Wrong> {
        let wrong = |what: &str| Err(Wrong(format!("{value} isn't {what}")));
        match (self, value) {
            (Self::Property(name), value) => {
                setup.props.retain(|(other, _)| other != name);
                setup.props.push((name.clone(), Given::Data(value.clone())));
            }
            (Self::Token(name), value) => {
                setup.tokens.retain(|(other, _)| other != name);
                setup.tokens.push((name.clone(), value.clone()));
            }
            (Self::Theme, Data::Theme(name, dark)) => {
                setup.theme = Some(name.to_string());
                setup.look.dark = dark.unwrap_or(setup.look.dark);
            }
            (Self::Width, Data::Float(width)) => setup.size.width = *width as f32,
            (Self::Height, Data::Float(height)) => setup.size.height = *height as f32,
            (Self::Dark, Data::Bool(dark)) => setup.look.dark = *dark,
            (Self::ReducedMotion, Data::Bool(reduced)) => setup.look.reduced_motion = *reduced,
            (Self::CanHover, Data::Bool(can)) => setup.look.can_hover = *can,
            (Self::Direction, Data::Enum(_, case, _)) => {
                setup.look.rtl = Some(matches!(case.as_str(), "right_to_left" | "rtl"));
            }
            (Self::Theme, _) => return wrong("a theme"),
            (Self::Width | Self::Height, _) => return wrong("a length"),
            (Self::Dark | Self::ReducedMotion | Self::CanHover, _) => {
                return wrong("`true` or `false`");
            }
            (Self::Direction, _) => return wrong("a direction"),
        }
        Ok(())
    }
}

/// All combinations, where the last dimension changes fastest.
fn combinations(dimensions: &[Dimension]) -> Vec<Vec<(Changes, Data)>> {
    let mut all = vec![Vec::new()];
    for dimension in dimensions {
        all = all
            .iter()
            .flat_map(|before: &Vec<(Changes, Data)>| {
                dimension.values.iter().map(move |value| {
                    let mut with = before.clone();
                    with.push((dimension.what.clone(), value.clone()));
                    with
                })
            })
            .collect();
    }
    all
}

/// Shows a component in every way that an exploration asks for. `platform` makes a new world for each picture.
///
/// A variant is left out if the program stops, if something is cut, sticks out, overlaps, is too small or can hardly be read in one of its
/// pictures, or if it looks the same as an earlier one in all of them.
///
/// # Errors
/// When there are too many variants, or something doesn't exist or fit.
pub fn variants(
    program: &Rc<Program>,
    platform: &dyn Fn() -> Box<dyn Platform>,
    setup: &Setup,
    options: &Options,
    exploration: &Exploration,
) -> Result<Variants, Wrong> {
    let known = |name: &&String| !Measures::NAMES.contains(&name.as_str());
    if let Some(name) = exploration.judge.iter().find(known) {
        return Err(Wrong(format!(
            "`{name}` can't be judged. These can: {}",
            Measures::NAMES.join(", ")
        )));
    }
    let count = |all: &[Dimension]| all.iter().map(|d| d.values.len()).product::<usize>();
    let all = count(&exploration.vary).saturating_mul(count(&exploration.across));
    if all > MOST {
        return Err(Wrong(format!(
            "these are {all} pictures. At most {MOST} can be explored at once"
        )));
    }
    let across = combinations(&exploration.across);
    let mut found = Variants {
        variants: Vec::new(),
        left_out: Vec::new(),
    };
    let mut looks: HashMap<Vec<Vec<u32>>, usize> = HashMap::new();
    for (at, changes) in combinations(&exploration.vary).into_iter().enumerate() {
        let number = at + 1;
        let mut shown = Vec::new();
        let mut why = None;
        for with in &across {
            let mut setup = setup.clone();
            for (what, value) in changes.iter().chain(with) {
                what.apply(value, &mut setup)?;
            }
            let mut session =
                Session::start(program.clone(), platform(), setup.clone(), options.clone())?;
            if let Some(trap) = session.stopped() {
                why = Some(format!("the program stops: {trap}"));
                break;
            }
            if let Some(problem) = session.problems(false).into_iter().find(is_bad) {
                why = Some(problem.message);
                break;
            }
            let picture = session.picture();
            let measures = Measures::of(session.scene(), &picture, setup.scale);
            shown.push(Shown {
                with: with.clone(),
                tree: session.tree(),
                picture,
                measures,
            });
        }
        if why.is_none() {
            // The sizes are the same for all of them, unless a dimension changes them. Then the pictures have other counts of pixels.
            let look = shown.iter().map(|shown| {
                let mut look = vec![shown.picture.width()];
                look.extend(shown.picture.pixels());
                look
            });
            let first = *looks.entry(look.collect()).or_insert(number);
            if first != number {
                why = Some(format!("it looks the same as number {first}"));
            }
        }
        if let Some(why) = why {
            found.left_out.push((number, why));
            continue;
        }
        let measures = mean(&shown);
        let judged: Vec<f64> = (exploration.judge.iter())
            .filter_map(|name| measures.get(name))
            .collect();
        found.variants.push(Variant {
            number,
            changes,
            shown,
            measures,
            score: (!judged.is_empty()).then(|| judged.iter().sum::<f64>() / judged.len() as f64),
        });
    }
    // Equal ones stay in order.
    found
        .variants
        .sort_by(|a, b| b.score.unwrap_or(0.0).total_cmp(&a.score.unwrap_or(0.0)));
    Ok(found)
}

/// Whether a variant with this problem isn't worth looking at.
fn is_bad(problem: &Problem) -> bool {
    matches!(
        problem.kind,
        ProblemKind::Outside
            | ProblemKind::Overlap
            | ProblemKind::CutText
            | ProblemKind::BrokenWord
            | ProblemKind::Small
            | ProblemKind::Contrast
    )
}

fn mean(shown: &[Shown]) -> Measures {
    let count = shown.len().max(1) as f64;
    let mean = |of: fn(&Measures) -> f64| {
        let all = shown.iter().map(|shown| of(&shown.measures));
        all.sum::<f64>() / count
    };
    Measures {
        contrast: mean(|m| m.contrast),
        alignment: mean(|m| m.alignment),
        rhythm: mean(|m| m.rhythm),
        hierarchy: mean(|m| m.hierarchy),
        balance: mean(|m| m.balance),
        density: mean(|m| m.density),
    }
}
