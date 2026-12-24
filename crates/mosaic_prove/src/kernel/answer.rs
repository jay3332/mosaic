//! Answers about kernels, as data.

use std::fmt;

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, Span, Symbol, obj};
use mosaic_ir::{FuncId, KernelId};

use crate::answer::{Reason, span_json};

/// Whether one version of a kernel does the same as its `reference`.
#[derive(Clone, Debug)]
pub struct KernelAnswer {
    /// The kernel.
    pub kernel: KernelId,
    /// Which version: `simd`, `portable`.
    pub version: Symbol,
    /// Its code.
    pub func: FuncId,
    /// Where that is.
    pub span: Span,
    /// What was found out.
    pub outcome: Outcome,
}

/// See [`KernelAnswer`].
#[derive(Clone, Debug)]
pub enum Outcome {
    /// It does the same for every input.
    Proved {
        /// How many inputs there are, if that is known.
        inputs: Option<u128>,
        /// What shows it.
        how: How,
    },
    /// It does the same for every input that was tried: `verify sampled(n)`.
    Tested {
        /// How many that were.
        inputs: u64,
    },
    /// It does something else for an input. Both were run.
    Refuted(Box<Difference>),
    /// `verify exhaustive` of a kernel with too many inputs, all of which would have to be tried.
    TooMany {
        /// How many there are. `None` for infinitely many, or if there are too many to count.
        inputs: Option<u128>,
    },
    /// Neither was found.
    Unknown(Vec<Reason>),
}

/// What shows that two pieces of code do the same.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    /// They are the same computation, written in another way.
    Form,
    /// All inputs were tried. If different parts of the result depend on different parts of the input, each was tried on its own.
    Tried {
        /// How many runs that took.
        runs: u128,
    },
    /// Turned into circuits, no input makes a difference. The proof of that was checked.
    Circuits,
    /// Linear arithmetic, for code with texts and lists.
    Arithmetic,
}

/// An input for which two pieces of code do something else.
#[derive(Clone, PartialEq, Debug)]
pub struct Difference {
    /// The arguments: names, and values as they are written in source.
    pub inputs: Vec<(String, String)>,
    /// What the `reference` does.
    pub expected: Ran,
    /// What the other version does.
    pub found: Ran,
}

/// What came out of a run.
#[derive(Clone, PartialEq, Debug)]
pub enum Ran {
    /// This value.
    Gives(String),
    /// The program stops.
    Stops {
        /// Why: `a division by zero`.
        why: String,
        /// Where.
        span: Span,
    },
}

impl KernelAnswer {
    /// The error that belongs to it, if it is one.
    pub fn diagnostic(&self) -> Option<Diagnostic> {
        let version = self.version;
        let error = |code, message: String| {
            let json = self.outcome.to_json().to_string();
            Diagnostic::error(code, self.span, message).with_data("proof", json)
        };
        Some(match &self.outcome {
            Outcome::Proved { .. } | Outcome::Tested { .. } => return None,
            Outcome::Refuted(difference) => {
                let of = |ran: &Ran| match ran {
                    Ran::Gives(value) => format!("gives {value}"),
                    Ran::Stops { why, .. } => format!("stops with {why}"),
                };
                let (found, expected) = (of(&difference.found), of(&difference.expected));
                let inputs = difference.inputs.iter();
                let inputs: Vec<String> = inputs.map(|(n, v)| format!("`{n}` is {v}")).collect();
                let when = if inputs.is_empty() {
                    String::new()
                } else {
                    format!(" when {}", inputs.join(" and "))
                };
                let message = format!("`{version}` {found}{when}, where the reference {expected}");
                let mut diagnostic = error("kernel.refuted", message);
                for (ran, what) in [
                    (&difference.expected, "the reference stops here"),
                    (&difference.found, "it stops here"),
                ] {
                    if let Ran::Stops { span, .. } = ran {
                        diagnostic = diagnostic.label(*span, what);
                    }
                }
                diagnostic
            }
            Outcome::TooMany { inputs } => {
                let count = match inputs {
                    Some(inputs) => format!("{inputs} inputs are too many"),
                    None => "there are too many inputs".into(),
                };
                error("kernel.too_many_inputs", format!("{count} to try them all"))
            }
            Outcome::Unknown(reasons) => {
                let message =
                    format!("nothing shows that `{version}` gives the same as the reference");
                let diagnostic = error("kernel.unknown", message);
                let notes = reasons.iter().map(Reason::to_string);
                notes.fold(diagnostic, Diagnostic::note)
            }
        })
    }
}

impl Outcome {
    /// The code of the error that belongs to it, if it is one.
    pub fn code(&self) -> Option<&'static str> {
        match self {
            Self::Proved { .. } | Self::Tested { .. } => None,
            Self::Refuted(_) => Some("kernel.refuted"),
            Self::TooMany { .. } => Some("kernel.too_many_inputs"),
            Self::Unknown(_) => Some("kernel.unknown"),
        }
    }

    /// `proved`, `tested`, `refuted`, `too_many_inputs` or `unknown`.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Proved { .. } => "proved",
            Self::Tested { .. } => "tested",
            Self::Refuted(_) => "refuted",
            Self::TooMany { .. } => "too_many_inputs",
            Self::Unknown(_) => "unknown",
        }
    }

    /// The input that shows a difference.
    pub fn difference(&self) -> Option<&Difference> {
        match self {
            Self::Refuted(difference) => Some(difference),
            _ => None,
        }
    }

    /// For tools.
    pub fn to_json(&self) -> Json {
        // Counts can be larger than what JSON numbers hold.
        let count = |inputs: &Option<u128>| match inputs {
            Some(inputs) => Json::from(inputs.to_string()),
            None => Json::Null,
        };
        match self {
            Self::Proved { inputs, how } => obj! {
                "answer" => self.name(),
                "inputs" => count(inputs),
                "how" => match how {
                    How::Form => "form",
                    How::Tried { .. } => "tried",
                    How::Circuits => "circuits",
                    How::Arithmetic => "arithmetic",
                },
            },
            Self::Tested { inputs } => obj! {
                "answer" => self.name(),
                "inputs" => count(&Some((*inputs).into())),
            },
            Self::Refuted(difference) => obj! {
                "answer" => self.name(),
                "inputs" => difference
                    .inputs
                    .iter()
                    .map(|(name, value)| obj! { "name" => name.as_str(), "value" => value.as_str() })
                    .collect::<Vec<_>>(),
                "expected" => difference.expected.to_json(),
                "found" => difference.found.to_json(),
            },
            Self::TooMany { inputs } => obj! {
                "answer" => self.name(),
                "inputs" => count(inputs),
            },
            Self::Unknown(reasons) => obj! {
                "answer" => self.name(),
                "reasons" => reasons.iter().map(Reason::to_json).collect::<Vec<_>>(),
            },
        }
    }
}

impl Ran {
    fn to_json(&self) -> Json {
        match self {
            Self::Gives(value) => obj! { "gives" => value.as_str() },
            Self::Stops { why, span } => {
                obj! { "stops" => why.as_str(), "span" => span_json(*span) }
            }
        }
    }
}

impl fmt::Display for Ran {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gives(value) => write!(f, "gives {value}"),
            Self::Stops { why, .. } => write!(f, "stops: {why}"),
        }
    }
}

impl fmt::Display for Difference {
    /// `a = 0, b = 1, t = 128: the reference gives 1, this gives 0`
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, (name, value)) in self.inputs.iter().enumerate() {
            let comma = if i == 0 { "" } else { ", " };
            write!(f, "{comma}{name} = {value}")?;
        }
        write!(f, ": the reference {}, this {}", self.expected, self.found)
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Proved {
                inputs: Some(inputs),
                ..
            } => write!(f, "proved for all {inputs} inputs"),
            Self::Proved { .. } => f.write_str("proved for all inputs"),
            Self::Tested { inputs } => write!(f, "tested with {inputs} inputs"),
            Self::Refuted(difference) => write!(f, "wrong for {difference}"),
            Self::TooMany {
                inputs: Some(inputs),
            } => write!(f, "{inputs} inputs are too many to try them all"),
            Self::TooMany { .. } => f.write_str("there are too many inputs to try them all"),
            Self::Unknown(reasons) => {
                f.write_str("unknown")?;
                for (i, reason) in reasons.iter().enumerate() {
                    write!(f, "{}{reason}", if i == 0 { ": " } else { "; " })?;
                }
                Ok(())
            }
        }
    }
}
