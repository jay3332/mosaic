//! How long a tool waits for a program. The tool says it in its first words, and the threads of the program keep to it.

use std::time::Duration;

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::words::{Question, WORDS};

/// The variable that says how many seconds a tool waits for a program that is busy, in place of [`USUAL`]: for a program in a debugger, and
/// for a computer that has much else to do.
pub const PATIENCE: &str = "MOSAIC_PATIENCE";

/// Nobody notices how long a program is busy below this, and one that takes longer hangs in most cases.
const USUAL: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Patience {
    /// Until the program begins with a question. After that nobody waits any more, and it is never asked.
    pub begin: Duration,
    /// From then on until there is an answer, besides what the question itself waits for.
    pub answer: Duration,
}

impl Patience {
    /// Whatever has begun will probably end, so that has more time.
    pub const fn of(begin: Duration) -> Self {
        Self {
            begin,
            answer: begin.saturating_mul(5),
        }
    }

    /// What [`PATIENCE`] says.
    pub fn usual() -> Self {
        let seconds = std::env::var(PATIENCE).ok();
        let seconds = seconds.and_then(|text| text.trim().parse().ok());
        let time = seconds.and_then(|seconds| Duration::try_from_secs_f64(seconds).ok());
        Self::of(time.unwrap_or(USUAL))
    }

    /// The first words of a tool.
    pub fn text(self) -> String {
        let seconds = |time: Duration| time.as_secs_f64();
        let words = obj! {
            "words" => WORDS,
            "begin" => seconds(self.begin),
            "answer" => seconds(self.answer),
        };
        words.to_string()
    }

    /// Reads what [`text`](Self::text) made. `None` for the words of somebody else.
    pub fn read(text: &str) -> Option<Self> {
        let json = Json::parse(text).ok()?;
        json.get("words")?;
        let time = |name: &str| match json.get(name) {
            Some(Json::Num(seconds)) => Duration::try_from_secs_f64(*seconds).ok(),
            _ => None,
        };
        let usual = Self::of(USUAL);
        Some(Self {
            begin: time("begin").unwrap_or(usual.begin),
            answer: time("answer").unwrap_or(usual.answer),
        })
    }

    /// Until there is an answer to a question that the program has begun with.
    pub fn until_answer(self, question: &Question) -> Duration {
        let ms = question.wait.as_ref().map_or(0.0, |wait| wait.within);
        let own = Duration::try_from_secs_f64(ms / 1000.0);
        self.answer.saturating_add(own.unwrap_or(self.answer))
    }

    /// The most that a tool waits, with some time for the way. The program says before that when it is too late.
    pub fn longest(self, question: &Question) -> Duration {
        let both = self.begin.saturating_add(self.until_answer(question));
        both.saturating_add(Duration::from_secs(2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_words_say_how_long() {
        let patience = Patience::of(Duration::from_millis(1500));
        assert_eq!(Patience::read(&patience.text()), Some(patience));
        let usual = Some(Patience::of(USUAL));
        assert_eq!(Patience::read("{\"words\": 1}"), usual);
        let nonsense = "{\"words\": 1, \"begin\": -1, \"answer\": \"long\"}";
        assert_eq!(Patience::read(nonsense), usual);
        for other in ["{\"GET\": \"/\"}", "GET / HTTP/1.1"] {
            assert_eq!(Patience::read(other), None);
        }
    }
}
