//! Random edits, compared with a model that is as simple as possible.

use super::*;
use crate::test_util::Random;

/// Characters as people see them, which never join each other.
const PIECES: [&str; 12] = [
    "a",
    "b",
    "Z",
    " ",
    " ",
    "!",
    "e\u{301}",
    "👍🏽",
    "漢",
    "ß",
    "7",
    "👨‍👩‍👧",
];

/// A text as a list of characters.
#[derive(Clone, Debug, PartialEq)]
struct Model {
    text: Vec<String>,
    anchor: usize,
    caret: usize,
    multiline: bool,
    most: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Letter,
    Alone,
    Other,
}

fn kind(piece: &str) -> Kind {
    match piece {
        "漢" | "👍🏽" | "👨‍👩‍👧" => Kind::Alone,
        "a" | "b" | "Z" | "e\u{301}" | "ß" | "7" | "A" | "B" | "E\u{301}" => Kind::Letter,
        _ => Kind::Other,
    }
}

impl Model {
    fn joined(&self) -> String {
        self.text.concat()
    }

    /// In characters of the text.
    fn index(&self, piece: usize) -> usize {
        self.text[..piece].iter().map(|p| p.chars().count()).sum()
    }

    fn marked(&self) -> String {
        with_marks(
            &self.joined(),
            self.index(self.anchor),
            self.index(self.caret),
        )
    }

    fn range(&self) -> std::ops::Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    fn put(&mut self, range: std::ops::Range<usize>, new: &[&str]) {
        let size = |p: &str| p.chars().count();
        let kept: usize = self.text.iter().map(|p| size(p)).sum::<usize>()
            - self.text[range.clone()]
                .iter()
                .map(|p| size(p))
                .sum::<usize>();
        let mut room = self.most.saturating_sub(kept);
        let mut taken: Vec<String> = Vec::new();
        for &piece in new {
            if piece == "\n" && !self.multiline {
                continue;
            }
            if size(piece) > room {
                break;
            }
            room -= size(piece);
            taken.push(piece.into());
        }
        let caret = range.start + taken.len();
        self.text.splice(range, taken);
        (self.anchor, self.caret) = (caret, caret);
    }

    fn line_start(&self) -> usize {
        let before = self.text[..self.caret].iter().rposition(|p| p == "\n");
        before.map_or(0, |at| at + 1)
    }

    fn line_end(&self) -> usize {
        let after = self.text[self.caret..].iter().position(|p| p == "\n");
        after.map_or(self.text.len(), |at| self.caret + at)
    }

    fn word_end(&self) -> usize {
        let mut at = self.caret;
        while at < self.text.len() && kind(&self.text[at]) == Kind::Other {
            at += 1;
        }
        if at < self.text.len() && kind(&self.text[at]) == Kind::Alone {
            return at + 1;
        }
        while at < self.text.len() && kind(&self.text[at]) == Kind::Letter {
            at += 1;
        }
        at
    }

    fn word_start(&self) -> usize {
        let mut at = self.caret;
        while at > 0 && kind(&self.text[at - 1]) == Kind::Other {
            at -= 1;
        }
        if at > 0 && kind(&self.text[at - 1]) == Kind::Alone {
            return at - 1;
        }
        while at > 0 && kind(&self.text[at - 1]) == Kind::Letter {
            at -= 1;
        }
        at
    }

    /// Where a key goes, or nothing for those that depend on where things are on the screen.
    fn target(&self, key: &str) -> usize {
        let last = self.text.len();
        match key {
            "Left" | "Backspace" => self.caret.saturating_sub(1),
            "Right" | "Delete" => (self.caret + 1).min(last),
            "Home" => self.line_start(),
            "End" => self.line_end(),
            "Control-Home" => 0,
            "Control-End" => last,
            "Control-Left" | "Control-Backspace" => self.word_start(),
            "Control-Right" | "Control-Delete" => self.word_end(),
            _ => panic!("what is {key}?"),
        }
    }

    fn go(&mut self, key: &str, extend: bool) {
        let range = self.range();
        self.caret = match key {
            "Left" if !extend && !range.is_empty() => range.start,
            "Right" if !extend && !range.is_empty() => range.end,
            _ => self.target(key),
        };
        if !extend {
            self.anchor = self.caret;
        }
    }

    fn delete(&mut self, key: &str) {
        let mut range = self.range();
        if range.is_empty() {
            let to = self.target(key);
            range = to.min(self.caret)..to.max(self.caret);
        }
        if !range.is_empty() {
            self.put(range, &[]);
        }
    }
}

const MOVES: [&str; 8] = [
    "Left",
    "Right",
    "Home",
    "End",
    "Control-Home",
    "Control-End",
    "Control-Left",
    "Control-Right",
];
const DELETES: [&str; 4] = ["Backspace", "Delete", "Control-Backspace", "Control-Delete"];

fn pieces(random: &mut Random, multiline: bool, most: u32) -> Vec<&'static str> {
    (0..random.below(most) + 1)
        .map(|_| match random.below(14) {
            n if (n as usize) < PIECES.len() => PIECES[n as usize],
            _ if multiline => "\n",
            _ => " ",
        })
        .collect()
}

fn thorough() -> u64 {
    std::env::var("MOSAIC_THOROUGH")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
}

/// A program that takes everything: the field does what the model does.
#[test]
fn random_edits_are_those_of_a_simple_model() {
    for seed in 0..60 * thorough() {
        let mut random = Random::new(seed);
        let multiline = random.below(2) == 0;
        let most = [usize::MAX, 12][random.below(2) as usize];
        let mut spec = if multiline { area() } else { field() };
        if most != usize::MAX {
            spec = spec.p(PropId::MaxLength, Value::I32(most as i32));
        }
        // Wide, because the model knows nothing of wrapped lines.
        let spec = spec.size(4000.0, 100.0);
        let mut model = Model {
            text: Vec::new(),
            anchor: 0,
            caret: 0,
            multiline,
            most,
        };
        model.put(0..0, &pieces(&mut random, multiline, 8));
        let mut desk = Desk::new(&model.marked(), spec);
        let start = model.joined();
        let mut log = vec![model.marked()];
        for step in 0..60 {
            let before = model.clone();
            let what;
            match random.below(10) {
                0..=3 => {
                    let key = MOVES[random.below(8) as usize];
                    let extend = random.below(2) == 0;
                    what = if extend {
                        format!("Shift-{key}")
                    } else {
                        key.into()
                    };
                    desk.key(&what);
                    model.go(key, extend);
                }
                4..=5 => {
                    let key = DELETES[random.below(4) as usize];
                    what = key.into();
                    desk.key(key);
                    model.delete(key);
                }
                6 => {
                    let new = pieces(&mut random, true, 5);
                    what = format!("paste {new:?}");
                    desk.insert(&new.concat());
                    model.put(model.range(), &new);
                }
                7 => {
                    // Composing in some steps is the same as inserting at once.
                    let new = pieces(&mut random, multiline, 4);
                    what = format!("compose {new:?}");
                    for count in 1..=new.len() {
                        desk.compose(&new[..count].concat(), None);
                    }
                    if random.below(4) == 0 {
                        desk.compose("", None);
                    } else {
                        desk.insert(&new.concat());
                        model.put(model.range(), &new);
                    }
                }
                _ => {
                    let new = pieces(&mut random, multiline, 1);
                    what = format!("type {new:?}");
                    desk.insert(new[0]);
                    model.put(model.range(), &new);
                }
            }
            log.push(what);
            log.push(model.marked());
            assert_eq!(
                desk.state(),
                model.marked(),
                "seed {seed}, step {step}: {before:?} {log:#?}"
            );
            assert_eq!(desk.value(), model.joined());
            if step % 16 == 0 {
                desk.world.check();
            }
        }
        // Back to the start, and forward again.
        let end = desk.value();
        for (keys, text) in [("Control-z", &start), ("Control-y", &end)] {
            for _ in 0..100 {
                desk.key(keys);
            }
            assert_eq!(desk.value(), *text, "seed {seed} {log:#?}");
        }
        desk.world.check();
    }
}

/// Programs that change what is typed: the caret is as far from the end as in what was typed.
#[test]
fn random_programs() {
    let programs: [fn(&str) -> Option<String>; 5] = [
        |text| Some(text.to_uppercase()),
        |text| (!text.contains('b')).then(|| text.into()),
        |text| Some(text.replace(' ', "")),
        |text| Some(text.replace('a', "a.")),
        |text| Some(text.chars().take(5).collect()),
    ];
    for seed in 0..60 * thorough() {
        let mut random = Random::new(seed);
        let program = programs[seed as usize % programs.len()];
        let mut desk = Desk::with("|", field().size(120.0, 30.0), program);
        for step in 0..40 {
            let (before, anchor, caret) = marks(&desk.state());
            assert_eq!(before, desk.value());
            let heard = desk.changes.borrow().len();
            if random.below(4) == 0 {
                desk.key(MOVES[random.below(8) as usize]);
                assert_eq!(desk.value(), before);
                continue;
            }
            // In characters this time, as the specification says it.
            let piece = PIECES[random.below(PIECES.len() as u32) as usize];
            desk.insert(piece);
            let chars: Vec<char> = before.chars().collect();
            let mut typed: Vec<char> = chars[..anchor.min(caret)].to_vec();
            typed.extend(piece.chars());
            let after = &chars[anchor.max(caret)..];
            typed.extend(after);
            let typed: String = typed.into_iter().collect();
            let wanted = program(&typed).unwrap_or(before);
            let all = desk.changes.borrow().clone();
            assert_eq!(all[heard..], [typed]);
            assert_eq!(desk.value(), wanted);
            let count = wanted.chars().count();
            let (_, _, now) = marks(&desk.state());
            let least = count.saturating_sub(after.len());
            // Never inside of a character.
            assert!(now >= least && now <= least + 5, "seed {seed} step {step}");
            if wanted.is_ascii() {
                assert_eq!(now, least, "seed {seed} step {step}");
            }
        }
        desk.world.check();
    }
}

/// Whatever happens in small fields where lines wrap and scroll, each picture is as if it had been painted at once, the
/// caret stays inside, and the text is right.
#[test]
fn random_pictures() {
    let words = [
        "one",
        "two ",
        " and",
        "שלום",
        "שלום עולם ",
        "3.5",
        "漢字",
        "\n",
        "👍🏽",
    ];
    for seed in 0..40 * thorough() {
        let mut random = Random::new(seed);
        let multiline = random.below(3) > 0;
        let base = if multiline { area() } else { field() };
        let (width, height) = (
            60.0 + random.below(80) as f32,
            40.0 + random.below(40) as f32,
        );
        let mut spec = base
            .size(width, height)
            .pad(random.below(3) as f32 * 3.5)
            .p(PropId::Placeholder, string("Nothing yet, and that is long"));
        spec = match random.below(5) {
            0 => spec.p(PropId::Secure, Value::Bool(true)),
            1 => spec.p(
                PropId::TextAlign,
                Value::Enum(mosaic_abi::TextAlign::Center as u8),
            ),
            2 => spec.p(
                PropId::TextAlign,
                Value::Enum(mosaic_abi::TextAlign::End as u8),
            ),
            3 => spec.fill(0xeeee_ddff).border(1.0, 0x0000_00ff),
            _ => spec,
        };
        let mut desk = Desk::new("|", spec.clone());
        let scale = [1.0, 1.25, 2.0][random.below(3) as usize];
        desk.world.resize(300.0, 200.0, scale);
        let rtl = random.below(3) == 0;
        desk.world.scene.set_rtl(rtl);
        desk.world.scene.system =
            [System::Apple, System::Windows, System::Other][random.below(3) as usize];
        let keys = [
            "Left",
            "Right",
            "Up",
            "Down",
            "Home",
            "End",
            "Control-Home",
            "Control-End",
            "PageUp",
            "PageDown",
            "Control-Up",
            "Control-Down",
            "Control-Left",
            "Control-Right",
            "Control-Backspace",
            "Backspace",
            "Delete",
            "Control-z",
            "Control-y",
            "Command-z",
            "Command-Left",
            "Alt-Right",
            "Alt-Backspace",
            "Command-Down",
            "Control-t",
            "Control-k",
        ];
        let mut log = Vec::new();
        for step in 0..60 {
            let mut typed = false;
            match random.below(12) {
                0..=3 => {
                    let word = words[random.below(words.len() as u32) as usize];
                    log.push(word.into());
                    desk.insert(word);
                    typed = multiline || word != "\n";
                }
                4 => {
                    let text = ["", "ni", "に", "日本 語"][random.below(4) as usize];
                    log.push(format!("compose {text}"));
                    desk.compose(text, Some((0, 1)));
                }
                5 => {
                    let clicks = 1 + random.below(3) as i32;
                    let at = (random.below(150) as f32, random.below(80) as f32);
                    let pointer = Pointer {
                        clicks,
                        kind: [PointerKind::Mouse, PointerKind::Touch][random.below(2) as usize],
                        ..Pointer::default()
                    };
                    log.push(format!("press at {at:?} {pointer:?}"));
                    desk.press_with(at.0, at.1, pointer);
                }
                6 => desk.drag(
                    random.below(300) as f32 - 100.0,
                    random.below(200) as f32 - 50.0,
                ),
                7 => desk.world.now += f64::from(random.below(1000)),
                8 => {
                    let ix = desk.ix();
                    let by = Point::new(
                        random.below(40) as f32 - 20.0,
                        random.below(40) as f32 - 20.0,
                    );
                    crate::edit::scroll_by(&mut desk.world.scene, ix, by);
                }
                _ => {
                    let key = keys[random.below(keys.len() as u32) as usize];
                    let shift = ["", "Shift-"][random.below(2) as usize];
                    log.push(format!("{shift}{key}"));
                    desk.key(log.last().unwrap());
                }
            }
            desk.world.check();
            // The caret and the other end are between characters.
            let input = crate::edit::field::field(&desk.world.scene, desk.ix()).unwrap();
            let selection = input.selection();
            for at in [selection.anchor, selection.caret.index] {
                let next = crate::edit::field::after_cluster(input.text(), at);
                assert_eq!(at, next, "seed {seed}, step {step}: {}", desk.state());
            }
            if typed {
                let scene = &desk.world.scene;
                let inner = crate::edit::field::content_box(scene, desk.ix());
                let caret = crate::edit::caret::caret_rect(input, 14.0, inner.width, inner.height);
                assert!(
                    caret.left >= -0.01 && caret.right <= inner.width + 0.01,
                    "seed {seed}, step {step}: {caret:?} in {inner:?}"
                );
                let (top, bottom) = (caret.top.max(0.0), caret.bottom.min(inner.height));
                assert!(
                    bottom - top >= (caret.bottom - caret.top).min(inner.height) - 1.0,
                    "seed {seed}, step {step}: {caret:?} in {inner:?} {:#?}",
                    &log[log.len().saturating_sub(12)..]
                );
            }
        }
        // Lines and positions are those of a field that never had another text.
        desk.compose("", None);
        desk.world.check();
        let mut fresh = Desk::new(&desk.state(), spec);
        fresh.world.resize(300.0, 200.0, scale);
        fresh.world.scene.set_rtl(rtl);
        fresh.world.check();
        assert_eq!(
            places(&desk),
            places(&fresh),
            "seed {seed}: {}",
            desk.state()
        );
        for desk in [&mut desk, &mut fresh] {
            // Where they are scrolled to is history too.
            let ix = desk.ix();
            crate::edit::scroll_by(&mut desk.world.scene, ix, Point::new(-1e6, -1e6));
            desk.focus(false);
            desk.world.check();
        }
        assert_eq!(
            desk.world.whole(),
            fresh.world.whole(),
            "seed {seed}: {}",
            desk.state()
        );
    }
}

/// Where the caret would be at every position.
fn places(desk: &Desk) -> Vec<[f32; 6]> {
    let input = crate::edit::field::field(&desk.world.scene, desk.ix()).unwrap();
    let text = input.block.paragraph.borrow();
    (0..=text.len())
        .map(|at| {
            let (after, before) = (
                text.caret(at.into()),
                text.caret(mosaic_text::Cursor::after(at)),
            );
            [
                after.x,
                after.y,
                after.height,
                before.x,
                before.y,
                before.height,
            ]
        })
        .collect()
}

/// Selecting in texts that move, change, appear and go: the pictures are right, and what is copied is what is selected.
#[test]
fn random_texts() {
    let words = [
        "one",
        "two and three",
        "שלום עולם",
        "",
        "a longer text that wraps",
        "👍🏽 漢字",
    ];
    let label = |random: &mut Random| {
        let text = words[random.below(words.len() as u32) as usize];
        view(NodeKind::Text)
            .slot(PropId::Text, 0)
            .p(PropId::Text, string(text))
            .p(PropId::Selectable, Value::Bool(random.below(5) > 0))
    };
    for seed in 0..40 * thorough() {
        let mut random = Random::new(seed);
        let mut world = World::new(200.0, 160.0);
        world.resize(200.0, 160.0, [1.0, 1.5][random.below(2) as usize]);
        let page = world.add(
            view(NodeKind::Scroll)
                .size(180.0, 140.0)
                .with([crate::tests::column()]),
        );
        let list = world.child(page, 0);
        let row = world.add_to(list, crate::tests::row().f(PropId::Gap, 5.0));
        for n in 0..8 {
            let spec = label(&mut random);
            world.add_to(if n % 3 == 0 { row } else { list }, spec);
        }
        world.check();
        let mut pressed = None;
        for step in 0..60 {
            let texts: Vec<NodeId> = [list, row]
                .iter()
                .flat_map(|&node| world.scene.children(node).collect::<Vec<_>>())
                .filter(|&node| node != row)
                .collect();
            let any = texts[random.below(texts.len() as u32) as usize];
            let at = Point::new(
                random.below(260) as f32 - 30.0,
                random.below(220) as f32 - 30.0,
            );
            match random.below(12) {
                0..=1 => {
                    let ix = world.scene.nodes.find(any).unwrap();
                    if crate::edit::is_text(&world.scene, ix) {
                        let pointer = Pointer {
                            clicks: 1 + random.below(3) as i32,
                            kind: [PointerKind::Mouse, PointerKind::Touch]
                                [random.below(2) as usize],
                            ..Pointer::default()
                        };
                        crate::edit::press(&mut world.scene, ix, at, &pointer);
                        pressed = Some(any);
                    }
                }
                2..=5 => {
                    if let Some(ix) = pressed.and_then(|node| world.scene.nodes.find(node)) {
                        crate::edit::drag(&mut world.scene, ix, at);
                    }
                }
                6 => {
                    let keys = [
                        "Shift-Left",
                        "Shift-Right",
                        "Shift-Down",
                        "Shift-Up",
                        "Control-a",
                    ];
                    let name = keys[random.below(5) as usize];
                    let key = parse_key(name, System::Other);
                    crate::edit::key(&mut world.scene, None, &key, &mut world.host);
                }
                7 => world.set(any, 0, string(words[random.below(6) as usize])),
                8 if texts.len() > 4 => world.scene.remove(any),
                9 => {
                    let spec = label(&mut random);
                    let new = spec.build(&mut world.scene);
                    let parent = world.scene.parent(any).unwrap();
                    world.scene.insert(parent, new, Some(any));
                }
                10 => {
                    let node = world.scene.nodes.find(any).unwrap();
                    crate::edit::release(&mut world.scene, node);
                    pressed = None;
                }
                _ => {
                    world.scene.scroll_to(page, Point::new(0.0, at.y));
                }
            }
            world.check();
            // Only what can be selected, in one piece, and within the text.
            let mut order: Vec<(f32, NodeId)> = Vec::new();
            let mut work = vec![list];
            while let Some(node) = work.pop() {
                if world.scene.kind(node) == Some(NodeKind::Text) {
                    order.push((0.0, node));
                }
                let children: Vec<_> = world.scene.children(node).collect();
                work.extend(children.into_iter().rev());
            }
            let mut inside = 0;
            let mut wanted = Vec::new();
            for &(_, node) in &order {
                let (from, to) = world.scene.selection(node).unwrap();
                let Value::Str(text) = world.scene.prop(node, PropId::Text) else {
                    panic!("no text");
                };
                let count = text.char_count();
                assert!(from <= to && to <= count, "seed {seed}, step {step}");
                if from == to {
                    continue;
                }
                let ix = world.scene.nodes.find(node).unwrap();
                assert!(crate::edit::is_text(&world.scene, ix));
                assert!(inside == 0 || from == 0, "seed {seed}, step {step}");
                inside += 1;
                wanted.push(crate::edit::history::part(&text, from, to).to_string());
            }
            world.scene.take_asks();
            let key = parse_key("Control-c", System::Other);
            crate::edit::key(&mut world.scene, None, &key, &mut world.host);
            let copied = match world.scene.take_asks().pop() {
                Some(Ask::Copy(text)) => text.replace([' ', '\n'], ""),
                _ => String::new(),
            };
            assert_eq!(
                copied,
                wanted.concat().replace(' ', ""),
                "seed {seed}, step {step}"
            );
        }
    }
}
