//! From styles to CSS.
//!
//! [`Css`] is given all views of a page: what kind each is, its style, and what is in what. [`Css::finish`] writes the style sheet, and says for each view
//! which classes its elements have, and what the program has to do for each slot of the style while it runs: switch a class, set a property of the element, or
//! set a custom property.
//!
//! # Views
//!
//! [`Css::view`] is a node of the program, with the layer that [`Styles::node`] gives. The root of a component that is called with attributes is one more view,
//! made of the first by [`Css::call`] with the layer of [`Styles::outer`]. Its element has the classes and values of both.
//! [`Css::put`] says that a view can be directly in another one, whatever blocks and slots are between them, and [`Css::put_in_window`] that it is outermost.
//! What the views around and in a view are decides which classes it gets, so all of them have to be known before anything can be written.
//! A component that is used in several places has one view for each node, and is in all of these places.
//! The window is `<body>`, which needs the class [`WINDOW_CLASS`]: what is in it is placed as in a `Column`. In a shadow root it is an element of its own: see
//! [`Options::is_part`].
//!
//! # Elements
//!
//! Most views are one element. [`Form`] says which are more: [`ViewCss::classes`] has the classes of each, the outermost first, and children go into the
//! last one, [`Form::content`]. All classes that change, inline styles and custom properties belong to the outermost one, also those that a call adds.
//! With [`ViewCss::has_gradient`] the first child in it is `<i class=g></i>`. With [`ViewCss::around`] the view is in one more element.
//! In an `Image`, `Icon` or `Canvas` of two elements, the inner one is only the picture: `src` and `alt`, `viewBox` and the path, or what is drawn.
//!
//! # Values
//!
//! A [`Value`] says how what is in a slot becomes text, and where that goes. Where the expression of the slot is an `if` or a `match` (see [`each_result`]), the
//! text for each constant and token in it is known already.
//! [`Toggle`]s are the same for classes. One whose `what` is [`What::SelfWidth`] asks for the width of the component instead of a slot.
//!
//! # Limits
//!
//! - `animate` for a new place among siblings, and an `enter` that runs once, don't follow `hovered` and its like in the conditions around them.
//! - The distance of `enter` and `exit` is exact if the view's own `scale` and `rotate` are the same in all states, and it isn't an icon that is
//!   turned and mirrored.
//! - If themes have different `motion.enter` or `motion.exit`, transitions without a motion of their own have that of the first theme.
//! - A style can have so many conditions that depend on each other and on nothing else that no rules can be written for it. [`Sheet::too_much`] says for
//!   which views that is so.
//! - A style can depend on whether each of several views, as a `for` makes them, has another one in it that may not be there. That would be `:has` in
//!   `:has`, which CSS doesn't have. [`Sheet::unsaid`] says for which views that is so.
//! - A view can be given very many views at different places in a program. A sheet that people read leaves out some rules for it then, and names it at the start:
//!   it would have many megabytes otherwise.
//! - Where themes set with `theme:` are in each other, tokens are always those of the nearest one. But if each of two can be in the other one, a rule for
//!   `dark`, or for a token whose *kind* of value differs between themes, asks only whether such a theme is anywhere around.
//!
//! [`Styles::node`]: mosaic_ir::style::Styles::node
//! [`Styles::outer`]: mosaic_ir::style::Styles::outer

mod cascade;
mod cases;
mod finish;
mod form;
mod height;
mod hug;
mod layout;
mod length;
mod look;
mod motion;
mod names;
mod page;
mod print;
mod rules;
mod selector;
mod setting;
mod sheet;
mod shortest;
mod slot;
mod state;
mod symbol;
mod text;
mod theme;
mod value;
mod view;
mod web;
mod when;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use mosaic_abi::NodeKind;
use mosaic_base::IndexVec;
use mosaic_ir::style::{Slot, Style};
use mosaic_ir::{CompId, Expr, Program};

pub use form::Form;
pub use motion::may_go_with_parent;
pub use page::{Static, page};
pub use slot::{Format, Part, Reading, Test, each_result};
pub use value::Longer;
pub use view::{Meaning, ViewId};
pub use web::{Choice, Count};
pub use when::What;

pub(crate) use motion::{can_spring, is_animation, motion_script};
pub(crate) use text::number;
pub use theme::Pair;
pub(crate) use theme::named_token;

use state::Reader;
use theme::Themes;
use view::{Own, View};
use web::Child;

/// The class of `<body>`.
pub const WINDOW_CLASS: &str = "C";

/// The class of the element that has the place of `<html>` and `<body>` in a shadow root. It is as strong as `:root`.
pub(crate) const PART_CLASS: &str = "root";

/// What the sheet depends on besides the views.
#[derive(Clone)]
pub struct Options<'p> {
    /// Line breaks and names that say what they are for, instead of short ones.
    pub is_readable: bool,
    /// The page can be shown from right to left.
    pub can_mirror: bool,
    /// The program calls `setDark`.
    pub sets_dark: bool,
    /// Themes that parts of the page can have, or all of it if the program sets that.
    pub themes: Vec<Pair>,
    /// Which of them can be somewhere in which other one: the outer one first.
    pub inside: BTreeSet<(Pair, Pair)>,
    /// The program has gestures that claim a press.
    pub can_claim: bool,
    /// It is for shadow roots in pages of others. In each is an `<m-body class="root C">` in place of the page, with an attribute `data-dark` that is always
    /// there.
    pub is_part: bool,
    /// The address of an image, by its path.
    pub address: Rc<dyn Fn(&str) -> String + 'p>,
}

impl Options<'_> {
    /// The element that windows are in.
    pub(crate) const fn window(&self) -> &'static str {
        if self.is_part { "m-body" } else { "body" }
    }

    /// The selector for what is around everything.
    pub(crate) const fn root(&self) -> &'static str {
        if self.is_part { ".root" } else { ":root" }
    }
}

impl Default for Options<'_> {
    fn default() -> Self {
        Self {
            is_readable: false,
            can_mirror: false,
            sets_dark: false,
            themes: Vec::new(),
            inside: BTreeSet::new(),
            can_claim: false,
            is_part: false,
            address: Rc::new(str::to_string),
        }
    }
}

/// All views of a page, on their way to a style sheet.
pub struct Css<'p> {
    program: &'p Program,
    options: Options<'p>,
    read: Reader<'p>,
    views: IndexVec<ViewId, View>,
    children: HashMap<ViewId, Vec<Child>>,
    /// Where a view is among those in a node. A slot can have thousands.
    places: HashMap<(ViewId, ViewId), usize>,
    window: HashSet<ViewId>,
    /// The nodes that can be the root of each component.
    roots: BTreeSet<(CompId, ViewId)>,
    elements: BTreeSet<String>,
}

/// Of a view that is in another one in more cases than this, nothing is known about them.
const MOST_WAYS: usize = 256;

impl<'p> Css<'p> {
    /// A page without views.
    pub fn new(program: &'p Program, options: Options<'p>) -> Self {
        let themes = Themes::new(program, &options);
        Self {
            program,
            read: Reader::new(themes, options.address.clone(), options.can_mirror),
            options,
            views: IndexVec::new(),
            children: HashMap::new(),
            places: HashMap::new(),
            window: HashSet::new(),
            roots: BTreeSet::new(),
            elements: BTreeSet::new(),
        }
    }

    /// Adds a node. `comp` is the component that it is written in, and `name` a word for readable classes.
    pub fn view(
        &mut self,
        kind: NodeKind,
        (style, slots): (&Style, &[Slot<'_>]),
        comp: Option<CompId>,
        meaning: Meaning,
        name: &str,
    ) -> ViewId {
        let own = Own::new(self.program, &self.read, style, slots, comp);
        self.views.push(View {
            kind,
            base: None,
            node: ViewId(self.views.len() as u32),
            own,
            meaning,
            name: name.into(),
        })
    }

    /// Adds what a call, written in `comp`, makes of the root of a component. `meaning` is that of the element now.
    pub fn call(
        &mut self,
        root: ViewId,
        (style, slots): (&Style, &[Slot<'_>]),
        comp: Option<CompId>,
        meaning: Meaning,
        name: &str,
    ) -> ViewId {
        let own = Own::new(self.program, &self.read, style, slots, comp);
        let (kind, node) = (self.views[root].kind, self.views[root].node);
        self.views.push(View {
            kind,
            base: Some(root),
            node,
            own,
            meaning,
            name: name.into(),
        })
    }

    /// Says that `child` can be directly in `parent`, and how often. The children of a root are those of all that calls make of it.
    pub fn put(&mut self, parent: ViewId, child: ViewId, count: Count) {
        self.put_where(parent, child, count, &[]);
    }

    /// The same for a view that is there only in some cases, such as a branch. Each of `ways` has the cases in which it is there. Two views are never there
    /// together if each two of their ways have other cases of the same choice. The numbers of the choices are up to the parent. Without any way, nothing is
    /// known.
    pub fn put_where(&mut self, parent: ViewId, child: ViewId, count: Count, ways: &[Vec<Choice>]) {
        let node = self.views[parent].node;
        let children = self.children.entry(node).or_default();
        let place = *self.places.entry((node, child)).or_insert(children.len());
        let new = Child {
            view: child,
            count,
            ways: ways.to_vec(),
        };
        let Some(old) = children.get_mut(place) else {
            children.push(new);
            return;
        };
        let is_one = old.is_apart(&new) && old.count != Count::Many && count != Count::Many;
        old.count = if is_one { Count::Maybe } else { Count::Many };
        if ways.is_empty() || old.ways.len() > MOST_WAYS {
            old.ways.clear();
        } else if !old.ways.is_empty() {
            old.ways.extend(new.ways);
        }
    }

    /// Says that a view can be directly in the window.
    pub fn put_in_window(&mut self, view: ViewId) {
        self.window.insert(view);
    }

    /// Says that a view can be the root of a component. Only needed for those that ask for `self.width`.
    pub fn root(&mut self, comp: CompId, view: ViewId) {
        self.roots.insert((comp, self.views[view].node));
    }

    /// Says that the page has elements with this name, for which the browser's own look has to be taken away. Classes of the runtime count too: `away` for text
    /// that is only there for assistive technology, `drag` for what can be dragged, `mirrored` for icons that follow the line, and `e` for text that can be empty.
    /// So do the roles `switch`, `progressbar`, `slider`, `radio` and `separator`, and `chosen` for what can be, which need more where a system forces its own colors on
    /// a page.
    pub fn element(&mut self, name: &str) {
        if !self.elements.contains(name) {
            self.elements.insert(name.into());
        }
    }

    /// The motion of a constant in the form that the runtime has it in, as for `el._motion`.
    pub fn motion(&self, motion: &Expr) -> String {
        motion::Motion::new(motion).script()
    }

    /// Writes the sheet.
    pub fn finish(&self) -> Sheet {
        finish::finish(self)
    }
}

/// The style sheet of a page, and what belongs to each view.
#[derive(Clone, Debug)]
pub struct Sheet {
    /// All rules.
    pub text: String,
    /// By [`ViewId`].
    pub views: IndexVec<ViewId, ViewCss>,
    /// Views whose style has more conditions at once than rules can be written for. The sheet isn't right for these.
    pub too_much: Vec<ViewId>,
    /// Views whose style depends on what no selector can say. The sheet isn't right for these either.
    pub unsaid: Vec<ViewId>,
}

/// What the elements of a view need. For a view that a call makes, only what the call adds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewCss {
    /// Which elements there are.
    pub form: Form,
    /// The classes of each element, with spaces between them.
    pub classes: Vec<String>,
    /// The classes of a `<div>` around the view, which only some pictures and views with `aspect` in a `Scroll` for both axes have. It is what comes and
    /// goes with the view, and has nothing else in it. Values, classes that change, listeners and motion belong to the view.
    pub around: Option<String>,
    /// Classes of the outermost element that the program switches.
    pub toggles: Vec<Toggle>,
    /// What the program sets for the outermost element.
    pub values: Vec<Value>,
    /// There is a gradient that needs an element of its own.
    pub has_gradient: bool,
    /// `enter`, as far as the runtime plays it. This one and the next two aren't there if there are conditions around them: then the program finds out
    /// which one holds.
    pub enter: Option<Played>,
    /// `exit`
    pub exit: Option<Played>,
    /// `animate`, for what moves among its siblings.
    pub animate: Option<Played>,
}

/// A class that the program switches.
#[derive(Clone, Debug, PartialEq)]
pub struct Toggle {
    /// Its name.
    pub class: String,
    /// When it is on. The slot belongs to this view.
    pub what: What,
    /// Whether it is on for each end of the expression in the slot, as [`each_result`] finds them. `None` if the program has to look.
    pub leaves: Vec<Option<bool>>,
}

/// Something that the program sets.
#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    /// The slot of this view that has it.
    pub slot: u8,
    /// How it becomes text.
    pub reading: Reading,
    /// Where the text goes.
    pub target: Target,
    /// The text for each end of the expression in the slot, as [`each_result`] finds them.
    pub leaves: Vec<Leaf>,
    /// It can be `none`. Then [`Value::unset`] is set.
    pub can_be_none: bool,
}

/// Where a value goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A property of the element, by its name in CSS.
    Style(String),
    /// A custom property, with `--`.
    Variable(String),
}

impl Value {
    /// What is set for `none`. A custom property can't be left out, because the element would get that of one around it.
    pub fn unset(&self) -> &'static str {
        match self.target {
            Target::Style(_) => "",
            Target::Variable(_) => self.reading.format.unset(),
        }
    }
}

/// One end of the expression in a slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Leaf {
    /// This text.
    Text(String),
    /// `none`
    Unset,
    /// The program finds the text, by [`Reading::script`].
    Computed,
}

/// A motion or transition that the runtime plays.
#[derive(Clone, Debug, PartialEq)]
pub enum Played {
    /// A constant, as the runtime has it.
    Script {
        /// The object.
        text: String,
        /// It also plays when what is around the view goes.
        with_parent: bool,
    },
    /// What the program has in this slot of the view.
    Slot(u8),
}
