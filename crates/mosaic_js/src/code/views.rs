//! What code needs of views, themes and tests of views. Everything else about views is in modules of their own.
//!
//! Each function here is called by the generator of code when it meets something of theirs. Until views are generated, they note that it is
//! missing, and [`crate::generate`] says so instead of giving a program that doesn't work.

use mosaic_ir::{Expr, TokenId};

use super::{Gen, Missing};
use crate::js;

impl Gen<'_> {
    /// Notes that something can't be generated.
    pub(super) fn missing(&mut self, what: &str) -> js::Expr {
        self.missing.push(Missing {
            what: what.to_owned(),
            at: self.at,
        });
        js::Expr::Undefined
    }

    /// The value of a token in the theme in force.
    pub(super) fn token(&mut self, id: TokenId) -> js::Expr {
        let name = self.program.tokens[id].name;
        self.missing(&format!("the value of the token `{name}`"))
    }

    /// A theme as a value.
    pub(super) fn theme(&mut self, _: u32) -> js::Expr {
        self.missing("a theme as a value")
    }

    /// A text as a view.
    pub(super) fn text_view(&mut self, _: js::Expr) -> js::Expr {
        self.missing("a text as a view")
    }

    /// A block of views, or an instance of a component, as a value.
    pub(super) fn view_value(&mut self, _: &Expr) -> js::Expr {
        self.missing("a view as a value")
    }

    /// `render …`
    pub(super) fn render(&mut self, _: &Expr) -> js::Expr {
        self.missing("`render`")
    }

    /// The function that somebody listens to an event with.
    pub(super) fn event_handler(&mut self, _: u32, name: &str) -> js::Expr {
        self.missing(&format!("the event `{name}`"))
    }

    /// `dark`, `reduced_motion`, `direction` or `theme` after the `with` of a test, for what it renders.
    pub(super) fn setting(&mut self, name: &str, _: js::Expr) -> js::Expr {
        self.missing(&format!("`{name}` for a test"))
    }

    /// A function of the library about views, canvases, layouts, themes or tests of views.
    pub(super) fn view_intrinsic(&mut self, name: &str, _: Vec<js::Expr>) -> js::Expr {
        self.missing(&format!("`{name}`"))
    }
}
