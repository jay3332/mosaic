//! The functions of a frame: making it, bringing it up to date, and taking it away.

use std::collections::{BTreeMap, BTreeSet};

use mosaic_base::Idx;
use mosaic_ir::{CellId, FuncId};

use super::Views;
use super::nodes::ROOT;
use super::plan::{Frame, FrameKind, Piece, Plan, Source, Yield};
use super::reads::Reads;
use super::text::Text;
use crate::code::Problem;
use crate::code::function::mentions;
use crate::items::{Item, Needs};

/// Everything that was written for a frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct Written {
    /// Its functions, in the order in which they have to stand in the file.
    pub text: String,
    /// Nodes that have a field.
    pub nodes: BTreeSet<String>,
    pub needs: Needs,
    pub problems: Vec<Problem>,
}

/// Writes the functions of one frame.
pub(super) struct Writer<'v, 'c, 'p> {
    pub views: &'v Views<'c, 'p>,
    pub plan: &'v Plan<'p>,
    /// The number of the frame.
    pub at: usize,
    /// The view with a theme that the code which is written now is in.
    pub spot: Option<usize>,
    /// Functions and tables that the others need.
    pub before: String,
    /// The functions for what layers carry, by the names of the layers.
    pub brings: BTreeMap<String, String>,
    pub needs: Needs,
    pub problems: Vec<Problem>,
}

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    pub fn new(views: &'v Views<'c, 'p>, plan: &'v Plan<'p>, at: usize) -> Self {
        Self {
            views,
            plan,
            at,
            spot: plan.frames[at].block.and_then(|block| plan.spot_of[block]),
            before: String::new(),
            brings: BTreeMap::new(),
            needs: Needs::default(),
            problems: Vec::new(),
        }
    }

    pub fn frame(&self) -> &'v Frame<'p> {
        &self.plan.frames[self.at]
    }

    pub fn is_instance(&self) -> bool {
        self.at == 0
    }

    /// A name that starts with that of the frame.
    pub fn named(&self, part: &str) -> String {
        format!("{}_{part}", self.frame().name)
    }

    /// The bits of what some code reads.
    pub fn bits(&self, reads: &Reads) -> u32 {
        self.plan.bits(reads)
    }

    /// The bits of the size.
    pub fn size_bits(&self) -> u32 {
        (self.plan.dirty.iter())
            .filter(|(source, _)| match source {
                Source::Width => true,
                Source::Cell(cell) => matches!(
                    self.plan.comp.cells[*cell].kind,
                    mosaic_ir::CellKind::SelfHeight
                ),
                _ => false,
            })
            .fold(0, |all, (_, bit)| all | bit)
    }

    /// `dirty & (APP_ROWS | APP_CHOSEN)`. What never changes is only looked at when the frame is new.
    pub fn changed(&self, bits: u32) -> String {
        if bits == 0 {
            return "dirty == UINT32_MAX".into();
        }
        format!("dirty & {}", self.plan.bit_set(bits))
    }

    /// The pointer to the frame that a function of the component runs in.
    pub fn pointer_for(&self, func: FuncId) -> Option<String> {
        let (_, block) = self.views.cx.program.funcs[func].owner?;
        let frame = self.plan.frame_with(block);
        Some(self.plan.frames[frame].var().to_owned())
    }

    /// The first lines of a function that gets this frame as `from`: `App *self = cx;` and so on, as far as the body names them. Parameters in
    /// `others` that it doesn't name are marked as unused.
    pub fn start(&self, t: &mut Text<'v, 'c, 'p>, from: &str, others: &[&str]) -> String {
        let frame = self.frame();
        let around = self.plan.frames_around(&mut t.needs, self.at, &t.out);
        let names_frame = mentions(&t.out, "f") && from != "f";
        let mut text = String::new();
        let is_used = mentions(&t.out, frame.var())
            || mentions(&around, frame.var())
            // A node that has a field. See `node_ref`.
            || t.out.contains('\u{2}');
        if is_used || names_frame {
            t.needs.add(Item::Inst(self.plan.id));
            let cast = if from == "f" {
                format!("({} *)f", frame.name)
            } else {
                from.to_owned()
            };
            text.push_str(&format!("  {} *{} = {cast};\n", frame.name, frame.var()));
        } else if from != "f" || !mentions(&t.out, "f") {
            text.push_str(&format!("  MOS_UNUSED({from});\n"));
        }
        text.push_str(&around);
        if names_frame {
            text.push_str(&format!("  mos_frame *f = {};\n", frame.as_frame()));
        }
        for name in others {
            if !mentions(&t.out, name) {
                text.push_str(&format!("  MOS_UNUSED({name});\n"));
            }
        }
        text
    }

    /// Adds a function that gets the frame as `X *self`, and maybe other parameters.
    pub fn function(&mut self, head: &str, mut t: Text<'v, 'c, 'p>, others: &[&str]) {
        let frame = self.frame();
        let around = self.plan.frames_around(&mut t.needs, self.at, &t.out);
        let mut start = String::new();
        start.push_str(&around);
        if mentions(&t.out, "f") {
            start.push_str(&format!("  mos_frame *f = {};\n", frame.as_frame()));
        }
        for name in others.iter().chain([&frame.var()]) {
            if !mentions(&t.out, name) && !mentions(&start, name) {
                start.push_str(&format!("  MOS_UNUSED({name});\n"));
            }
        }
        t.needs.add(Item::Inst(self.plan.id));
        self.add(&format!("static {head}"), &start, t);
    }

    /// Adds a function.
    pub fn add(&mut self, head: &str, start: &str, t: Text<'v, 'c, 'p>) {
        self.needs.extend(&t.needs);
        self.problems.extend(t.problems);
        self.before
            .push_str(&format!("{head} {{\n{start}{}}}\n", t.out));
    }

    /// Adds a function of the kind of the frame, which gets a `mos_frame *f`. Its name, or `None` when there is nothing in it.
    pub fn of_kind(
        &mut self,
        part: &str,
        rest: &str,
        others: &[&str],
        mut t: Text<'v, 'c, 'p>,
    ) -> Option<(String, String)> {
        if t.out.is_empty() {
            return None;
        }
        let name = self.named(part);
        let start = self.start(&mut t, "f", others);
        self.add(
            &format!("static void {name}(mos_frame *f{rest})"),
            &start,
            t,
        );
        Some((part.to_owned(), name))
    }

    /// Writes everything for the frame.
    pub fn write(mut self) -> Written {
        let frame = self.frame();
        self.needs.add(Item::Inst(self.plan.id));
        let mut entries: Vec<(String, String)> = Vec::new();
        if self.is_instance() {
            self.given_functions();
        }
        // What brings it up to date.
        let show = self.show();
        let has_show = !show.out.is_empty();
        let rest = ", uint32_t dirty";
        let update = self.of_kind("show", rest, &["dirty"], show);
        entries.extend(update.map(|(_, name)| ("update".to_owned(), name)));
        // What makes it needs nothing of the functions behind this, except the kind.
        let make = self.make();
        let has_changes = self.has_changes(&frame.views);
        if has_changes || frame.yields != Yield::One && frame.block.is_some() {
            entries.extend(self.places());
        }
        // Without this function the library takes `root`, which is always the right one where there is at most one node.
        if !self.has_root() && frame.block.is_some() {
            let t = self.outermost();
            let rest = ", void (*each)(mos_node node)";
            entries.extend(self.of_kind("nodes", rest, &["each"], t));
        }
        let t = self.leave();
        entries.extend(self.of_kind("leave", "", &[], t));
        let t = self.remove();
        entries.extend(self.of_kind("remove", "", &[], t));
        let t = self.disappears();
        entries.extend(self.of_kind("disappear", "", &[], t));
        let t = self.undressed();
        entries.extend(self.of_kind("undress", "", &[], t));
        if self.is_instance() {
            entries.extend(self.instance_functions());
        }
        entries.extend(self.provided());
        let t = self.drop_cells();
        entries.extend(self.of_kind("drop", "", &[], t));
        let mut t = self.see_cells();
        // An item leads to the frame around it, even when it has nothing of its own.
        let is_item = frame.kind == FrameKind::Item && self.views.cx.circles.has_comp(self.plan.id);
        if is_item || !t.out.is_empty() {
            let name = self.named("visit");
            let start = self.start(&mut t, "(void *)(uintptr_t)frame", &["v"]);
            self.add(
                &format!("static void {name}(const void *frame, mos_visitor *v)"),
                &start,
                t,
            );
            entries.push(("visit".to_owned(), name));
        }
        self.kind(&entries);
        self.new_function(make, has_show);
        self.finish()
    }

    /// `static const mos_kind App_kind = {…};`
    fn kind(&mut self, entries: &[(String, String)]) {
        let frame = self.frame();
        let name = match frame.kind {
            FrameKind::Inst => self.plan.comp.name.as_str().to_owned(),
            FrameKind::Item => format!("{}.for", self.plan.comp.name),
            FrameKind::Shown => format!("{}.view", self.plan.comp.name),
        };
        let mut parts = vec![
            format!(".name = {}", crate::code::quoted(&name)),
            format!(".size = sizeof({})", frame.name),
        ];
        parts.extend(
            entries
                .iter()
                .map(|(part, name)| format!(".{part} = {name}")),
        );
        if self.views.cx.services.looks_around() {
            parts.push(".looks_around = true".to_owned());
        }
        self.before.push_str(&format!(
            "static const mos_kind {}_kind = {{{}}};\n",
            frame.name,
            parts.join(", ")
        ));
    }

    /// Decides which nodes get a field.
    fn finish(self) -> Written {
        let mut nodes = BTreeSet::new();
        let mut rest = self.before.as_str();
        while let Some((_, after)) = rest.split_once('\u{2}') {
            let (name, after) = after.split_once('\u{3}').unwrap_or((after, ""));
            nodes.insert(name.to_owned());
            rest = after;
        }
        let made_here: BTreeSet<&str> = (self.before.split('\u{5}').skip(1))
            .filter_map(|part| part.split_once('\u{3}').map(|(name, _)| name))
            .collect();
        let var = self.frame().var();
        let mut text = String::with_capacity(self.before.len());
        let mut rest = self.before.as_str();
        while let Some(at) = rest.find(['\u{2}', '\u{4}', '\u{5}']) {
            text.push_str(&rest[..at]);
            let mark = rest.as_bytes()[at];
            let (name, after) = rest[at + 1..].split_once('\u{3}').unwrap_or(("", ""));
            let has_field = nodes.contains(name);
            match mark {
                2 => text.push_str(&format!("{var}->{name}")),
                5 if has_field => text.push_str(&format!("{var}->{name}")),
                5 => text.push_str(name),
                _ if has_field => text.push_str(&format!("{var}->{name} = ")),
                _ if made_here.contains(name) => text.push_str(&format!("mos_node {name} = ")),
                _ => {}
            }
            rest = after;
        }
        text.push_str(rest);
        Written {
            text,
            nodes,
            needs: self.needs,
            problems: self.problems,
        }
    }

    // Making -------------------------------------------------------------------------------------------------------------

    /// The nodes that are always there.
    fn make(&mut self) -> Text<'v, 'c, 'p> {
        let mut t = Text::new(self.views);
        let frame = self.frame();
        if frame.block.is_some() {
            let is_one = frame.yields == Yield::One;
            self.make_list(&mut t, &frame.views, "parent", "before", is_one);
            self.watch_node(&mut t);
        }
        t
    }

    /// Makes the nodes in a list of views, but nothing that can come and go. `is_root` says that the only one is the root of the frame.
    pub(super) fn make_list(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        views: &'v [Piece<'p>],
        parent: &str,
        before: &str,
        is_root: bool,
    ) {
        for piece in views {
            match piece {
                Piece::Node(node) => self.make_node(t, node, parent, before, is_root),
                Piece::Provide(provide) => {
                    self.make_list(t, &provide.views, parent, before, is_root);
                }
                _ => {}
            }
        }
    }

    // Making the frame ---------------------------------------------------------------------------------------------------

    /// The function that makes the frame.
    fn new_function(&mut self, make: Text<'v, 'c, 'p>, has_show: bool) {
        match self.frame().kind {
            FrameKind::Inst => self.new_instance(make, has_show),
            FrameKind::Item => self.new_item(make, has_show),
            FrameKind::Shown => self.new_shown(make, has_show),
        }
    }

    /// Whether something can be made at the end of the frame's own list while the frame itself is new, which has to find its place then.
    pub(super) fn ends_open(&self) -> bool {
        /// What the last piece says that makes anything. A `provide` can have nothing in it.
        fn is_open(views: &[Piece]) -> Option<bool> {
            views.iter().rev().find_map(|piece| match piece {
                Piece::Node(_) => Some(false),
                Piece::Provide(p) => is_open(&p.views),
                _ => Some(true),
            })
        }
        self.frame().block.is_some() && is_open(&self.frame().views) == Some(true)
    }

    /// Lines that fill a new frame with views: `make` for the nodes, and then the rest in the order of the source.
    pub(super) fn fill(&self, t: &mut Text<'v, 'c, 'p>, make: &str, has_show: bool) {
        let is_open = self.ends_open();
        let is_one = self.frame().yields == Yield::One;
        if is_open {
            // Until it is complete, `root` is the node that comes behind it.
            t.line(&format!("{ROOT} = before;"));
            if !is_one {
                t.line("f->flags |= MOS_FRAME_NEW;");
            }
        }
        t.out.push_str(make);
        if has_show && self.frame().block.is_some() {
            t.line(&format!("{}(f, UINT32_MAX);", self.named("show")));
        }
        if is_open && !is_one {
            t.line("f->flags &= (uint8_t)~MOS_FRAME_NEW;");
            t.line(if self.has_root() {
                // Nothing has taken its place.
                "if (f->root == before) f->root = 0;"
            } else {
                "f->root = 0;"
            });
        }
    }

    /// Whether anything in these views comes and goes, so that new nodes have to find their place.
    pub(super) fn has_changes(&self, views: &[Piece<'p>]) -> bool {
        views.iter().any(|piece| match piece {
            Piece::Node(node) => self.has_changes(&node.children),
            Piece::Provide(provide) => self.has_changes(&provide.views),
            Piece::Comp(usage) => {
                super::plan::yield_of(self.views.cx, usage.usage.comp, &mut Vec::new())
                    != Yield::One
            }
            _ => true,
        })
    }

    /// The cells that the frame has itself, in the order in which they are declared.
    pub(super) fn own_cells(&self) -> impl Iterator<Item = CellId> + 'v {
        let (plan, at) = (self.plan, self.at);
        (0..plan.comp.cells.len())
            .map(CellId::new)
            .filter(move |cell| {
                plan.cells[*cell].frame == at && !plan.cells[*cell].field.is_empty()
            })
    }
}
