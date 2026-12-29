//! A session by itself: what was done to a program, and what the world around it answered.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_scene::{Input, Size};

use super::action::Action;
use super::codec;
use super::outside::Outside;
use super::session::Setup;
use crate::Look;
use crate::runtime::Snapshot;

/// Everything that a program needs to do exactly the same again: see [`Session::replay`](super::Session::replay).
#[derive(Clone, Debug)]
pub struct Recording {
    /// What was run.
    pub setup: Setup,
    /// What was done, in order.
    pub steps: Vec<Step>,
    /// What the platform answered, in order.
    pub(super) outside: Vec<Outside>,
}

/// One thing that was done to a session.
#[derive(Clone, Debug)]
pub enum Step {
    /// Raw input for a window.
    Input(u32, Input),
    /// Time that passed, in ms.
    Pass(f64),
    /// What a person did in a window.
    Act(u32, Action),
    /// The person prefers something else.
    Look(Look),
    /// This place has other clocks.
    Travelled,
    /// Somebody wants to close a window, which something in it may hold open: the window, and whether that is the program.
    Close(u32, bool),
    /// Somebody has followed a link from outside.
    Open(String),
    /// The windows have another size.
    Size(Size),
    /// The program went back to a state.
    Restore(Box<Snapshot>),
}

/// Goes up when old recordings can't be read any more.
const VERSION: u32 = 1;

impl Recording {
    /// As text for a file.
    pub fn to_text(&self) -> String {
        let steps: Vec<_> = self.steps.iter().map(codec::step).collect();
        let outside: Vec<_> = self.outside.iter().map(codec::outside).collect();
        let all = obj! {
            "mosaic_recording" => VERSION,
            "setup" => codec::setup(&self.setup),
            "steps" => steps,
            "outside" => outside,
        };
        all.to_string()
    }

    /// Reads what [`to_text`](Self::to_text) has written.
    ///
    /// # Errors
    /// Says what is wrong with the file.
    pub fn from_text(text: &str) -> Result<Self, String> {
        let all = Json::parse(text)?;
        let version = all.get("mosaic_recording").and_then(Json::as_i64);
        if version != Some(i64::from(VERSION)) {
            return Err("this isn't a recording of this version of Mosaic".to_owned());
        }
        let list = |key: &str| all.get(key).and_then(Json::as_arr).unwrap_or_default();
        let bad = |what: &str, at: usize| format!("{what} {} can't be read", at + 1);
        let setup = all.get("setup").and_then(codec::read_setup);
        Ok(Self {
            setup: setup.ok_or("the setup can't be read")?,
            steps: (list("steps").iter().enumerate())
                .map(|(at, json)| codec::read_step(json).ok_or_else(|| bad("step", at)))
                .collect::<Result<_, _>>()?,
            outside: (list("outside").iter().enumerate())
                .map(|(at, json)| codec::read_outside(json).ok_or_else(|| bad("answer", at)))
                .collect::<Result<_, _>>()?,
        })
    }
}
