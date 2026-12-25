//! Selecting in texts that aren't fields.

use super::*;
use crate::EventData;
use crate::tests::{Fake, block, column, row, text};

fn label(words: &str) -> Spec {
    text(words).p(PropId::Selectable, Value::Bool(true))
}

struct Page {
    world: World,
    nodes: Vec<NodeId>,
}

impl Page {
    fn new(spec: Spec) -> Self {
        let mut world = World::new(300.0, 300.0);
        world.add(spec);
        world.check();
        let mut nodes = Vec::new();
        let mut work = vec![world.scene.root()];
        while let Some(node) = work.pop() {
            if world.scene.kind(node) == Some(NodeKind::Text) {
                nodes.push(node);
            }
            let children: Vec<NodeId> = world.scene.children(node).collect();
            work.extend(children.into_iter().rev());
        }
        Self { world, nodes }
    }

    fn ix(&self, node: usize) -> u32 {
        self.world.scene.nodes.find(self.nodes[node]).unwrap()
    }

    /// A place in a text, relative to the text and in the window.
    fn place(&self, node: usize, index: usize) -> (Point, Point) {
        let scene = &self.world.scene;
        let ix = self.ix(node);
        let block = crate::edit::field::block_of(&scene.nodes[ix]).unwrap();
        let caret = block.paragraph.borrow().caret(index.into());
        let own = Point::new(caret.x + 0.5, caret.y + caret.height / 2.0);
        let r = self.world.at(self.nodes[node]);
        (own, Point::new(own.x + r[0], own.y + r[1]))
    }

    fn press(&mut self, node: usize, index: usize, pointer: Pointer) -> bool {
        let (at, _) = self.place(node, index);
        let ix = self.ix(node);
        crate::edit::press(&mut self.world.scene, ix, at, &pointer)
    }

    /// Moves a pointer that was pressed in one text to a place in another.
    fn drag(&mut self, from: usize, to: usize, index: usize) {
        let (_, at) = self.place(to, index);
        let own = self.world.at(self.nodes[from]);
        let ix = self.ix(from);
        let at = Point::new(at.x - own[0], at.y - own[1]);
        crate::edit::drag(&mut self.world.scene, ix, at);
    }

    fn key(&mut self, name: &str) -> bool {
        let key = parse_key(name, self.world.scene.system);
        crate::edit::key(&mut self.world.scene, None, &key, &mut Fake::default())
    }

    fn copied(&mut self) -> Option<String> {
        self.world.scene.take_asks();
        self.key("Control-c");
        match self.world.scene.take_asks().pop() {
            Some(Ask::Copy(text)) => Some(text.to_string()),
            _ => None,
        }
    }
}

fn click(clicks: i32) -> Pointer {
    Pointer {
        clicks,
        ..Pointer::default()
    }
}

fn page() -> Page {
    Page::new(
        column().pad(10.0).with([
            label("first line"),
            text("not this"),
            row()
                .f(PropId::Gap, 10.0)
                .with([label("name"), label("value")]),
            column().with([label("the last one")]),
        ]),
    )
}

#[test]
fn one_text() {
    let mut page = page();
    assert!(!page.key("Control-a"), "nothing is selected yet");
    assert!(page.press(0, 6, click(1)));
    assert_eq!(page.copied(), None);
    page.drag(0, 0, 2);
    assert_eq!(page.copied().as_deref(), Some("rst "));
    page.world.check();
    page.press(0, 7, click(2));
    assert_eq!(page.copied().as_deref(), Some("line"));
    page.world.check();
    page.press(0, 7, click(3));
    assert_eq!(page.copied().as_deref(), Some("first line"));
    page.world.check();
    crate::edit::deselect(&mut page.world.scene);
    assert_eq!(page.copied(), None);
    let clean = Page::new(Spec::clone(&column())).world.whole();
    drop(clean);
    page.world.check();
}

#[test]
fn several_texts() {
    let mut page = page();
    page.press(0, 6, click(1));
    page.drag(0, 4, 3);
    page.world.check();
    // What can't be selected isn't copied. Texts in a row are divided by a space.
    assert_eq!(page.copied().as_deref(), Some("line\nname value\nthe"));
    page.drag(0, 3, 2);
    page.world.check();
    assert_eq!(page.copied().as_deref(), Some("line\nname va"));
    // Over something else it is the closest one.
    page.drag(0, 1, 7);
    page.world.check();
    assert_eq!(page.copied().as_deref(), Some("lin"));
    // Back beyond the start.
    page.press(3, 2, click(1));
    page.drag(3, 0, 6);
    assert_eq!(page.copied().as_deref(), Some("line\nname va"));
    page.world.check();
    // By words.
    page.press(2, 1, click(2));
    page.drag(2, 4, 5);
    assert_eq!(page.copied().as_deref(), Some("name value\nthe last"));
    page.drag(2, 0, 8);
    assert_eq!(page.copied().as_deref(), Some("line\nname"));
    page.world.check();
    // Shift and a press go on from where it started.
    page.press(0, 6, click(1));
    page.press(4, 3, with_shift());
    assert_eq!(page.copied().as_deref(), Some("line\nname value\nthe"));
    page.drag(0, 2, 2);
    assert_eq!(page.copied().as_deref(), Some("line\nna"));
    page.world.check();
}

#[test]
fn keys_select_texts() {
    let mut page = page();
    page.press(0, 6, click(1));
    assert!(page.key("Control-a"));
    page.world.check();
    let all = "first line\nname value\nthe last one";
    assert_eq!(page.copied().as_deref(), Some(all));
    page.press(0, 9, click(1));
    for (key, copied) in [
        ("Shift-Right", "e"),
        ("Shift-Right", "e"),
        ("Shift-Right", "e\nn"),
        ("Shift-End", "e\nname"),
        ("Shift-Control-Right", "e\nname"),
        ("Shift-Control-Right", "e\nname value"),
        ("Shift-Left", "e\nname valu"),
        ("Shift-Control-Home", "e\nname"),
        ("Shift-Left", "e\nname"),
        ("Shift-Left", "e\nnam"),
    ] {
        assert!(page.key(key));
        page.world.check();
        assert_eq!(page.copied().as_deref(), Some(copied), "after {key}");
    }
    assert!(!page.key("Control-x"));
    assert!(!page.key("Left"));
}

#[test]
fn texts_that_change_or_go() {
    let mut page = Page::new(
        column().with([
            label("one"),
            view(NodeKind::Text)
                .slot(PropId::Text, 0)
                .p(PropId::Selectable, Value::Bool(true)),
            label("three"),
        ]),
    );
    let middle = page.nodes[1];
    page.world.set(middle, 0, string("two"));
    page.world.check();
    page.press(0, 1, click(1));
    page.drag(0, 2, 2);
    assert_eq!(page.copied().as_deref(), Some("ne\ntwo\nth"));
    page.world.set(middle, 0, string("two and a half"));
    page.world.check();
    assert_eq!(page.copied().as_deref(), Some("ne\ntwo and a half\nth"));
    page.world.scene.remove(middle);
    page.world.check();
    assert_eq!(page.copied().as_deref(), Some("ne\nth"));
    let first = page.nodes[0];
    page.world.scene.remove(first);
    page.world.check();
    assert_eq!(page.copied(), None);
}

/// Only what is shown can be selected.
#[test]
fn a_text_that_is_cut() {
    let cut = label("a rather long text that doesn't fit")
        .p(
            PropId::Overflow,
            Value::Enum(mosaic_abi::Overflow::Ellipsis as u8),
        )
        .p(PropId::MaxLines, Value::I32(1))
        .size(100.0, 20.0);
    let mut page = Page::new(column().with([cut, label("next")]));
    page.press(0, 0, click(1));
    page.key("Control-a");
    page.world.check();
    let copied = page.copied().unwrap();
    let (first, second) = copied.split_once('\n').unwrap();
    assert!(first.len() < 30 && "a rather long text that doesn't fit".starts_with(first));
    assert_eq!(second, "next");
}

#[test]
fn spans_are_parts_of_their_text() {
    let span = |words: &str| view(NodeKind::Span).p(PropId::Text, string(words));
    let mut page = Page::new(
        column().with([view(NodeKind::Text)
            .p(PropId::Selectable, Value::Bool(true))
            .with([
                span("some "),
                span("bold").font(14.0, 20.0, 700),
                span(" words"),
            ])]),
    );
    page.press(0, 6, click(2));
    page.world.check();
    assert_eq!(page.copied().as_deref(), Some("bold"));
    page.key("Control-a");
    page.world.check();
    assert_eq!(page.copied().as_deref(), Some("some bold words"));
}

#[test]
fn a_program_selects() {
    let mut page = page();
    let node = page.nodes[0];
    page.world.scene.select(node, 9, 3);
    page.world.check();
    assert_eq!(page.world.scene.selection(node), Some((3, 9)));
    assert_eq!(page.copied().as_deref(), Some("st lin"));
    page.world.scene.select(node, 3, 900);
    page.world.check();
    assert_eq!(page.copied().as_deref(), Some("st line"));
    // This one can't be selected.
    page.world.scene.select(page.nodes[1], 0, 3);
    assert_eq!(page.copied().as_deref(), Some("st line"));
}

/// Either a field or texts have something selected.
#[test]
fn fields_and_texts() {
    let mut page = Page::new(column().with([label("words"), field().size(100.0, 30.0)]));
    page.press(0, 1, click(2));
    assert_eq!(page.copied().as_deref(), Some("words"));
    let root = page.world.scene.root();
    let column = page.world.child(root, 0);
    let input = page.world.child(column, 1);
    let ix = page.world.scene.nodes.find(input).unwrap();
    crate::edit::press(&mut page.world.scene, ix, Point::new(5.0, 5.0), &click(1));
    assert_eq!(page.copied(), None);
    page.world.check();
}

/// What is `inert` is only there to be seen, such as a page that goes out.
#[test]
fn inert_texts() {
    let inert = column()
        .p(PropId::Inert, Value::Bool(true))
        .with([label("second"), block(10.0, 40.0, 0)]);
    let mut page = Page::new(column().with([label("first"), inert, label("third")]));
    page.press(0, 1, click(1));
    page.key("Control-a");
    page.world.check();
    assert_eq!(page.copied().as_deref(), Some("first\nthird"));
    // The text that is closest to the pointer, of those that can be selected.
    page.press(0, 1, click(1));
    page.drag(0, 1, 6);
    page.world.check();
    assert_eq!(page.copied().as_deref(), Some("irst"));
}

/// Neither a word nor several texts stay selected when they get `inert`, or a view around their layer does.
#[test]
fn texts_that_get_inert() {
    let texts = || [label("first"), label("second")];
    let layer = view(NodeKind::Layer).with([column().with(texts())]);
    for inside in [column().with(texts()), row().with([layer])] {
        let mut page = Page::new(column().slot(PropId::Inert, 0).with([inside]));
        let around = page.world.child(page.world.scene.root(), 0);
        for (key, copied) in [("Shift-Left", "firs"), ("Control-a", "first\nsecond")] {
            page.press(0, 1, click(2));
            page.key(key);
            page.world.check();
            assert_eq!(page.copied().as_deref(), Some(copied));
            page.world.set(around, 0, Value::Bool(true));
            page.world.check();
            assert_eq!(page.copied(), None, "{copied}");
            page.world.set(around, 0, Value::Bool(false));
            page.world.check();
            assert_eq!(page.copied(), None, "{copied}");
        }
    }
}

/// While the pointer is held below a page, more of it comes and is selected.
#[test]
fn a_page_scrolls_while_selecting() {
    let lines = (0..30).map(|n| label(&format!("line {n}")));
    let mut page = Page::new(
        view(NodeKind::Scroll)
            .size(200.0, 100.0)
            .with([column().with(lines)]),
    );
    page.press(0, 2, click(1));
    let ix = page.ix(0);
    crate::edit::drag(&mut page.world.scene, ix, Point::new(20.0, 130.0));
    for _ in 0..1000 {
        page.world.check();
    }
    let copied = page.copied().unwrap();
    assert!(
        copied.starts_with("ne 0\nline 1\n") && copied.ends_with("\nline 28\nlin"),
        "{copied}"
    );
    crate::edit::release(&mut page.world.scene, ix);
    // Handles for a finger, at two texts.
    page.world.scene.scroll_to(
        page.world.child(page.world.scene.root(), 0),
        Point::default(),
    );
    page.press(1, 6, finger(2));
    crate::edit::release(&mut page.world.scene, ix);
    page.world.check();
    let (_, at) = page.place(1, 6);
    let grabbed = crate::edit::grab(&mut page.world.scene, Point::new(at.x + 10.0, at.y + 18.0));
    assert_eq!(grabbed, Some(page.ix(1)));
    let (_, to) = page.place(3, 4);
    let own = page.world.at(page.nodes[1]);
    let ix = page.ix(1);
    let to = Point::new(to.x + 10.0 - own[0], to.y + 18.0 - own[1]);
    crate::edit::drag(&mut page.world.scene, ix, to);
    page.world.check();
    let copied = page.copied().unwrap();
    assert!(copied.ends_with("\nline 2\nline"), "{copied}");
}

/// The program hears nothing of any of this.
#[test]
fn nobody_is_told() {
    let mut page = page();
    page.world.host.event = Some(Box::new(|_, _, _, data: &EventData| panic!("{data:?}")));
    page.press(0, 3, click(1));
    page.drag(0, 4, 3);
    page.key("Control-c");
    page.world.check();
}
