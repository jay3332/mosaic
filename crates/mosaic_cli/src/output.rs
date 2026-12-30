//! Writing answers.

use std::io::{self, ErrorKind, Write};

use mosaic_base::progress::Part;
use mosaic_tools::{Answer, Color, Exit, Failure, Style};

use crate::progress::{self, Shown};

/// Where answers go.
#[derive(Debug)]
pub struct Output {
    /// Whether answers are for programs.
    pub json: bool,
    /// How text looks on standard output.
    pub style: Style,
    /// Whether whoever has read standard output is gone, as `head` is after a few lines. Then the rest isn't written, and the
    /// program ends as it would have.
    pub closed: bool,
    /// Whether nothing but answers is wanted.
    pub quiet: bool,
    color: Color,
    /// What is being done, until there is something else to write.
    progress: Option<Shown>,
}

impl Output {
    /// Output in the form that was asked for.
    pub fn new(json: bool, color: Color) -> Self {
        Self {
            json,
            style: Style::for_stdout(color),
            closed: false,
            quiet: false,
            color,
            progress: None,
        }
    }

    /// Shows what is being done from now on, if that takes a while and somebody sees it. It goes as soon as something is written. Gives
    /// whether it is shown.
    pub fn show_progress(&mut self) -> bool {
        if self.progress.is_none() && !self.json && !self.quiet {
            self.progress = Shown::begin(Style::for_stderr(self.color));
        }
        self.progress.is_some()
    }

    /// The same for what may take minutes. Where nothing can be written again there is a line now and then.
    pub fn tell_progress(&mut self) {
        if !self.show_progress() && !self.json && !self.quiet {
            let style = Style::for_stderr(self.color);
            self.progress = Some(Shown::begin_in_lines(style));
        }
    }

    /// Ends that, before somebody else writes.
    pub fn hide_progress(&mut self) {
        self.progress = None;
    }

    /// Says how long each step has taken, for people. Standard output is only for the answer, which scripts read.
    pub fn summary(&mut self, parts: &[Part]) {
        self.hide_progress();
        if !self.json && !self.quiet && progress::is_seen() {
            let text = progress::summary(parts, Style::for_stderr(self.color));
            let _ = io::stderr().write_all(text.as_bytes());
        }
    }

    /// Writes an answer in one piece, and gives how the program should end.
    pub fn answer(&mut self, answer: &dyn Answer) -> Result<Exit, Failure> {
        let text = if self.json {
            format!("{}\n", answer.json())
        } else {
            answer.text(self.style)
        };
        self.write(&text)?;
        Ok(answer.exit())
    }

    /// Writes a text.
    pub fn write(&mut self, text: &str) -> Result<(), Failure> {
        self.hide_progress();
        if self.closed || text.is_empty() {
            return Ok(());
        }
        let mut output = io::stdout().lock();
        let result = output
            .write_all(text.as_bytes())
            .and_then(|()| output.flush());
        match result {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::BrokenPipe => {
                self.closed = true;
                Ok(())
            }
            Err(error) => {
                self.closed = true;
                let reason = mosaic_tools::files::describe(&error);
                Err(Failure::tool(format!(
                    "the answer can't be written: {reason}"
                )))
            }
        }
    }

    /// Tells whoever sits at the keyboard what happens, where the answer isn't for people.
    pub fn note(&self, text: &str) {
        let style = Style::for_stderr(self.color);
        // It isn't worth more than that when nobody can read it.
        let _ = writeln!(io::stderr(), "{}", style.dim(text));
    }

    /// Writes why there is no answer: for people on standard error, so that it isn't lost in a file, and for programs where
    /// they look for the answer.
    pub fn failure(&mut self, failure: &Failure) -> Exit {
        self.hide_progress();
        if self.json {
            let _ = self.write(&format!("{}\n", failure.json()));
        }
        if !self.json || self.closed {
            let style = Style::for_stderr(self.color);
            // If nobody can read this either, there is nothing left to do.
            let _ = io::stderr().write_all(failure.text(style).as_bytes());
        }
        failure.exit
    }
}
