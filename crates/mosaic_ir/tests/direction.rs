//! What code in a view with a direction of its own reads.

use mosaic_abi::{NodeKind, PropId};
use mosaic_ir::{
    builder::*,
    mono::mono,
    opt::{OptOptions, opt},
    print,
    validate::{Stage, assert_valid},
    *,
};

type T = TypeTable;

const ROOT: BlockId = BlockId(0);

/// A program that is being made, with components that read `direction`.
struct Made {
    b: Builder,
    /// `TextDirection`
    way: TyId,
    /// `TextDirection?`
    optional: TyId,
}

impl Made {
    fn new() -> Self {
        let mut b = Builder::new();
        let id = b.enumeration(
            "TextDirection",
            &[],
            &[("left_to_right", &[]), ("right_to_left", &[])],
        );
        let way = b.enum_ty(id);
        let optional = b.optional(way);
        Self { b, way, optional }
    }

    fn component(&mut self, name: &str) -> (CompId, CellId) {
        let comp = self.b.component(name);
        let kind = CellKind::Environment("direction".into());
        (comp, self.b.cell(comp, "direction", self.way, kind))
    }

    /// `Text(if direction is .right_to_left { "left" } else { "right" })`
    fn text(&self, direction: CellId) -> View {
        let arms = vec![
            (Pattern::Variant(1, vec![]), string("left")),
            (Pattern::Any, string("right")),
        ];
        let side = match_on(cell(direction, self.way), arms);
        node(NodeKind::Text, vec![(PropId::Text, side)], vec![])
    }

    /// `.left_to_right` or `.right_to_left`, for a property.
    fn case(&self, case: u32) -> Expr {
        let way = make(ExprKind::Variant(case, vec![]), self.way);
        make(ExprKind::Some(Box::new(way)), self.optional)
    }

    fn mono(self) -> Program {
        let p = mono(self.b.finish()).unwrap();
        assert_valid(&p, Stage::Mono);
        p
    }

    fn release(self) -> Program {
        let p = opt(self.mono(), &OptOptions::release(Optimize::Balanced));
        assert_valid(&p, Stage::Mono);
        p
    }
}

fn view_of(comp: CompId, direction: Option<Expr>) -> View {
    let mut usage = instance(comp, vec![]);
    usage.outer.extend(direction.map(|value| Attr {
        prop: PropId::Direction,
        value: Code::constant(value),
    }));
    View::Comp(Box::new(usage))
}

fn directions(p: &Program) -> usize {
    print::program(p).matches("  direction = ").count()
}

#[test]
fn what_is_inside_reads_it() {
    let mut m = Made::new();
    let (page, direction) = m.component("Page");
    let way = m.b.prop(page, "way", m.optional, None);
    let inside = m.text(direction);
    let given = vec![(PropId::Direction, cell(way, m.optional))];
    m.b.view(page, ROOT, m.text(direction));
    m.b.view(page, ROOT, node(NodeKind::Row, given, vec![inside]));
    let p = m.mono();
    let page = &p.comps[page];
    let read = |block: BlockId, view: usize| {
        let mut view = &page.blocks[block].views[view];
        if let View::Node(row) = view
            && let [text] = &*row.children
        {
            view = text;
        }
        let View::Node(text) = view else {
            panic!("{view:?}")
        };
        let ExprKind::Match(value, _) = &text.attrs[0].value.expr.kind else {
            panic!("{text:?}")
        };
        let ExprKind::Cell(id) = value.kind else {
            panic!("{value:?}")
        };
        &page.cells[id].kind
    };
    let View::ProvideContext { body, .. } = &page.blocks[ROOT].views[1] else {
        panic!("nobody gives it")
    };
    assert!(matches!(read(ROOT, 0), CellKind::Computed(_)));
    assert!(matches!(read(*body, 0), CellKind::Let(_)));
}

#[test]
fn programs_from_left_to_right_have_none_of_it() {
    let mut m = Made::new();
    let (code, direction) = m.component("Code");
    let given = vec![(PropId::Direction, m.case(0))];
    let text = m.text(direction);
    m.b.view(code, ROOT, node(NodeKind::Row, given, vec![text]));
    let (page, direction) = m.component("Page");
    let text = m.text(direction);
    let column = node(NodeKind::Column, vec![], vec![text, view_of(code, None)]);
    m.b.view(page, ROOT, column);
    let p = m.release();
    let text = print::program(&p);
    assert!(p.is_left_to_right());
    assert_eq!(directions(&p), 0, "{text}");
    assert!(!text.contains("view_direction"), "{text}");
    assert!(!text.contains("\"left\""), "{text}");
}

#[test]
fn a_view_from_the_right_is_enough_to_need_it() {
    let mut m = Made::new();
    let (page, direction) = m.component("Page");
    let given = vec![(PropId::Direction, m.case(1))];
    let text = m.text(direction);
    let row = node(NodeKind::Row, given, vec![text]);
    let outside = m.text(direction);
    let column = node(NodeKind::Column, vec![], vec![outside, row]);
    m.b.view(page, ROOT, column);
    let p = m.release();
    let text = print::program(&p);
    assert!(!p.is_left_to_right());
    assert_eq!(directions(&p), 1, "{text}");
}

/// What a call gives is set over what the component gives itself, so the nearer one would be lost.
#[test]
fn the_nearest_one_counts() {
    let mut m = Made::new();
    let (quote, _) = m.component("Quote");
    let given = vec![(PropId::Direction, m.case(0))];
    m.b.view(quote, ROOT, node(NodeKind::Row, given, vec![]));
    let around = m.b.component("Around");
    m.b.view(around, ROOT, view_of(quote, None));
    let (page, _) = m.component("Page");
    let call = view_of(around, Some(m.case(1)));
    m.b.view(page, ROOT, node(NodeKind::Column, vec![], vec![call]));
    let p = m.mono();
    // The call gives it to what reads it, and only the row has it as a property.
    struct Calls(usize);
    impl visit::read::Visitor for Calls {
        fn comp_use(&mut self, usage: &CompUse) {
            self.0 += usage.outer.len();
        }
    }
    let mut calls = Calls(0);
    (p.comps.iter()).for_each(|comp| visit::read::Visitor::component(&mut calls, comp));
    assert_eq!(calls.0, 0, "{}", print::program(&p));
    let has_row = p.comps[quote].blocks.iter().any(|block| {
        block.views.iter().any(|view| match view {
            View::Node(row) => row.attrs.iter().any(|a| a.prop == PropId::Direction),
            _ => false,
        })
    });
    assert!(has_row, "{}", print::program(&p));
}
