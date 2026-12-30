use super::*;

fn json(text: &str) -> Json {
    Json::parse(text).unwrap_or_else(|why| panic!("{why}: {text}"))
}

fn read_back(moment: &Moment) -> Moment {
    let (text, pixels) = moment.text();
    Moment::read(&text, pixels.to_vec()).expect("it is a moment")
}

fn ask_back(question: &Question) -> Question {
    Question::read(&question.text()).expect("it is a question")
}

fn view(number: u64) -> View {
    View {
        number,
        depth: 0,
        kind: NodeKind::Column,
        name: NodeKind::Column.name().into(),
        is_own: false,
        place: None,
        role: Role::None,
        id: String::new(),
        label: String::new(),
        label_is_inside: false,
        text: String::new(),
        value: String::new(),
        placeholder: String::new(),
        hint: String::new(),
        spot: Spot::At([0.0, 0.0, 390.0, 844.0]),
        pad: [0.0; 4],
        gap: 0.0,
        states: Vec::new(),
        opacity: 1.0,
        scroll: None,
        items: None,
        events: Vec::new(),
        item: None,
    }
}

fn place(line: u32) -> Place {
    Place {
        file: "src/a-b:1/main.mos".into(),
        from: (line, 3),
        to: (line + 1, 4),
    }
}

fn differs(at: &str, kind: Difference) -> Differs {
    Differs {
        at: at.into(),
        kind,
    }
}

#[test]
fn an_empty_question_is_short() {
    assert_eq!(Question::default().text(), "{}");
    assert_eq!(ask_back(&Question::default()), Question::default());
}

#[test]
fn questions_come_back() {
    let acts = [
        Act::Click { view: 7, times: 1 },
        Act::Click { view: 7, times: 2 },
        Act::ContextMenu(7),
        Act::Hover(1),
        Act::Focus(u64::MAX),
        Act::Type {
            view: None,
            text: "a \"b\"\n".into(),
        },
        Act::Type {
            view: Some(3 << 60 | 5),
            text: String::new(),
        },
        Act::Press(Keys {
            key: "enter".into(),
            shift: true,
            ..Keys::default()
        }),
        Act::Drag {
            view: 1,
            by: [-1.5, 0.1],
        },
        Act::Scroll {
            view: 1,
            by: [0.0, 400.0],
        },
        Act::Pinch {
            view: 1,
            times: 0.5,
        },
        Act::Paste {
            view: None,
            what: Handed::Text("a".into()),
        },
        Act::Paste {
            view: Some(7),
            what: Handed::Picture("/a b.png".into()),
        },
        Act::Drop {
            view: 7,
            what: Handed::Files(vec!["/a".into(), "/b".into()]),
        },
        Act::Select {
            view: None,
            part: [0, u32::MAX],
        },
        Act::Select {
            view: Some(7),
            part: [3, 1],
        },
        Act::Resize([390.0, 844.0]),
        Act::Back,
        Act::Pad("south".into()),
        Act::Hold(Held::Pad("south".into())),
        Act::Release(Held::Pad("south".into())),
        Act::Hold(Held::Key(Keys {
            key: "right".into(),
            alt: true,
            ..Keys::default()
        })),
        Act::Release(Held::Key(Keys::default())),
        Act::Set {
            cell: "Board.filter".into(),
            value: Json::parse("{\"a\": [1, null, \"b\"]}").expect("JSON"),
        },
    ];
    let waits = [
        Until::Over,
        Until::Idle,
        Until::Text("Saved \"a\"".into()),
        Until::Gone(String::new()),
    ];
    for (act, until) in acts.into_iter().zip(waits.into_iter().cycle()) {
        let question = Question {
            window: Some(1),
            act: Some(act),
            wait: Some(Wait {
                until,
                within: 500.0,
                gives_up: true,
            }),
            find: vec![
                Named::Role(Role::Button, "Save".into()),
                Named::Role(Role::Button, String::new()),
                Named::Id("save".into()),
                Named::Text("Save".into()),
                Named::Field("Name".into()),
            ],
            look: Some(Look {
                inside: Some(12),
                most: u32::MAX,
                named: true,
            }),
            state: Some("Row[2]".into()),
            notes: true,
            paint: Some(Paint {
                scale: Some(1.1),
                down_to: None,
            }),
            since: Some(0),
            log: Some(30_000.0),
        };
        assert_eq!(ask_back(&question), question);
    }
}

/// Something else than what was asked for must never happen because a program is older than the tool.
#[test]
fn what_is_not_known_is_an_error() {
    for text in [
        "[]",
        "{\"undo\": true}",
        "{\"act\": {\"click\": 1, \"with\": \"alt\"}}",
        "{\"act\": {\"click\": 1, \"times\": 2, \"with\": \"alt\"}}",
        "{\"act\": {\"swipe\": 1}}",
        "{\"act\": {\"set\": \"count\"}}",
        "{\"act\": {\"press\": {\"key\": \"a\", \"hyper\": true}}}",
        "{\"act\": {\"click\": -1}}",
        "{\"act\": {\"click\": 1.5}}",
        "{\"wait\": {\"within\": -1}}",
        "{\"wait\": {\"within\": 10, \"until\": \"soon\"}}",
        "{\"wait\": {\"within\": 10, \"text\": \"Saved\"}}",
        "{\"wait\": {\"within\": 10, \"until\": {\"text\": \"a\", \"gone\": \"b\"}}}",
        "{\"wait\": {\"within\": 10, \"until\": {\"view\": 7}}}",
        "{\"look\": {\"most\": 10, \"deep\": true}}",
        "{\"find\": [{\"role\": \"buton\", \"label\": \"\"}]}",
        "{\"find\": [{\"text\": \"a\", \"nth\": 2}]}",
    ] {
        assert!(Question::read(text).is_err(), "{text}");
    }
}

#[test]
fn what_is_left_out_is_as_usual() {
    let words = "{\"look\": {}, \"wait\": {\"within\": 10}}";
    let question = Question::read(words).expect("it is a question");
    assert_eq!(question.look, Some(Look::default()));
    let wait = Wait {
        until: Until::Over,
        within: 10.0,
        gives_up: false,
    };
    assert_eq!(question.wait, Some(wait));
    // No number has more digits than it needs.
    for (scale, text) in [(1.1, "1.1"), (2.0, "2"), (16_777_216.0, "16777216")] {
        let paint = Paint {
            scale: Some(scale),
            down_to: None,
        };
        let question = Question {
            paint: Some(paint),
            ..Question::default()
        };
        let expected = format!("{{\"paint\":{{\"scale\":{text}}}}}");
        assert_eq!(question.text(), expected);
    }
}

#[test]
fn moments_come_back() {
    let button = View {
        number: 1 << 63 | 9,
        depth: 2,
        kind: NodeKind::Box,
        name: "Save Button".into(),
        is_own: true,
        place: Some(place(7)),
        role: Role::Button,
        id: "save".into(),
        label: "Save".into(),
        label_is_inside: true,
        text: "a".into(),
        value: "b".into(),
        placeholder: "c".into(),
        hint: "d".into(),
        spot: Spot::At([0.1, 1.0 / 3.0, 1e-7, 16_777_216.0]),
        pad: [1.0, 2.0, 3.0, 4.5],
        gap: 2.0,
        states: STATES.to_vec(),
        opacity: 0.5,
        scroll: Some(Scrolled {
            at: [0.0, 5.0],
            most: [0.0, 10.0],
        }),
        items: Some((vec![0..3, 9..10], 1000)),
        events: EventId::ALL.to_vec(),
        item: Some(Item {
            role: Role::Button,
            label: "Save".into(),
            is_disabled: true,
        }),
    };
    let spots = [
        Spot::Inline,
        Spot::Away,
        Spot::Closed,
        Spot::None,
        Spot::Space,
    ];
    let mut views = vec![view(0), button];
    views.extend(spots.map(|spot| View {
        spot,
        place: Some(place(7)),
        ..view(2)
    }));
    views.push(View {
        place: Some(place(8)),
        ..view(3)
    });
    let moment = Moment {
        name: "Mail /message/1".into(),
        window: 2,
        windows: vec![Window {
            number: 2,
            name: "Main".into(),
            title: "Mail".into(),
            size: [390.0, 844.0],
            scale: 2.0,
            bottom: Some(12.5),
        }],
        around: vec![("locale".into(), "de".into())],
        now: 12.25,
        next: Some(500.0),
        is_still: true,
        is_old: true,
        is_secret: true,
        refused: Some(Refused {
            why: "it is covered".into(),
            hit: vec![4, 1, 0],
            is_gone: false,
        }),
        waited: Some(Waited {
            time: 340.5,
            came: true,
            view: Some(1 << 63 | 9),
            open: vec![
                Open {
                    kind: "request".into(),
                    what: "GET https://example.com".into(),
                    place: Some(place(4)),
                    view: None,
                    due: None,
                    every: None,
                    times: 0,
                    is_endless: false,
                    more: 0,
                },
                Open {
                    kind: "timer".into(),
                    what: String::new(),
                    place: None,
                    view: Some(3),
                    due: Some(0.5),
                    every: Some(1000.0),
                    times: 3,
                    is_endless: true,
                    more: 7,
                },
            ],
            open_left_out: 12,
        }),
        found: vec![vec![1], Vec::new(), vec![2, 3]],
        views,
        left_out: 7,
        focus: vec![1, 0],
        state: vec![Instance {
            name: "Row[2]".into(),
            path: "App/[2]/Row".into(),
            cells: CellKind::ALL
                .map(|kind| Cell {
                    name: "drafts".into(),
                    kind,
                    ty: "[string]".into(),
                    value: "[\"a\"]".into(),
                    count: Some(1),
                })
                .into(),
        }],
        state_left_out: 3,
        problems: vec![Problem {
            kind: "too small".into(),
            message: "make it larger".into(),
            view: 1,
            place: Some(place(9)),
        }],
        made_up: vec![("name".into(), "\"Ana\"".into())],
        waits_for: vec!["GET https://example.com".into()],
        printed: vec!["a".into(), String::new()],
        left_out_files: vec!["b.mos".into()],
        picture: Some(Pixels {
            width: 2,
            height: 1,
            scale: 1.5,
            data: vec![1, 2, 3, 255, 0, 0, 0, 0],
        }),
        log: vec![
            Logged {
                ago: 1500.5,
                what: "change text_field \"Name\"".into(),
                data: "\"Ada\"".into(),
                by_tool: true,
                again: 2,
                lasted: 300.0,
                took: 0.25,
                updated: 3,
                changed: vec![Changed::default()],
                sent: vec![Sent::default()],
                why: Some("31ms to paint".into()),
            },
            Logged::default(),
        ],
        log_left_out: 5,
        log_noted: 60_000.0,
        entry: 99,
        changed: vec![Changed {
            name: "Row[2].draft".into(),
            path: "App/[2]/Row".into(),
            parts: vec![
                differs(
                    "",
                    Difference::Other {
                        from: "1".into(),
                        to: "2".into(),
                    },
                ),
                differs(
                    "[1]",
                    Difference::New {
                        items: vec!["a".into()],
                        count: 5,
                    },
                ),
                differs(
                    ".x",
                    Difference::Gone {
                        items: Vec::new(),
                        count: 1,
                    },
                ),
            ],
        }],
        sent: vec![Sent {
            name: "Row[2]".into(),
            path: "App/[2]/Row".into(),
            event: "rename(\"Milk\")".into(),
            before: 2,
        }],
        happened: vec![Happened {
            kind: "printed".into(),
            what: "hello".into(),
        }],
        stop: Some(Stop {
            code: "int.overflow".into(),
            message: "too large".into(),
            hint: Some("take a `float`".into()),
            place: Some(place(3)),
            line: "  let a = 1".into(),
        }),
    };
    let back = read_back(&moment);
    assert_eq!(back, moment);
    // The same place in the source is there only once.
    let words = json(&moment.text().0);
    let places = words.get("places").and_then(Json::as_arr);
    assert_eq!(places.map(<[_]>::len), Some(2));
    assert_eq!(read_back(&Moment::default()), Moment::default());
}

#[test]
fn broken_answers_are_errors() {
    for text in [
        "[]",
        "{\"views\": [{}, 3]}",
        "{\"views\": [{\"view\": 1, \"place\": 0}]}",
        "{\"views\": [{\"view\": 1, \"kind\": \"Row\", \"color\": 1}]}",
        "{\"now\": 1} {}",
        "{\"places\": [\"a.mos:1\"]}",
        "{\"places\": [\"a.mos:1:2-3\"]}",
        "{\"places\": [\"a.mos:1:2-3:x\"]}",
        // There are no pixels for it.
        "{\"picture\": {\"width\": 1, \"height\": 1, \"scale\": 1}}",
        "{\"picture\": {\"width\": 4000000000, \"height\": 4000000000, \"scale\": 1}}",
    ] {
        assert!(Moment::read(text, Vec::new()).is_err(), "{text}");
    }
}

#[test]
fn why_there_is_no_answer_comes_back() {
    let all = [
        Lost::Nobody,
        Lost::Closed("a sandbox".into()),
        Lost::Busy {
            ms: 3000,
            has_begun: true,
        },
        Lost::Mistakes("there is no name `Txt`".into()),
        Lost::Ended,
        Lost::ByPerson,
        Lost::NotYours,
        Lost::Full,
        Lost::Newer,
        Lost::Broken("no".into()),
    ];
    for lost in all {
        assert_eq!(Lost::read(&lost.text()), Some(lost));
    }
    assert_eq!(Lost::read(&Moment::default().text().0), None);
}

#[test]
fn a_newer_program_is_not_misunderstood() {
    let hello = Hello {
        words: WORDS,
        number: 3,
        name: "Shop".into(),
        folder: "/code/shop".into(),
        what: "src/main.mos".into(),
        target: "window".into(),
        since: 1_700_000_000,
    };
    assert_eq!(Hello::read(&hello.text()), Ok(hello));
    let newer = format!("{{\"words\": {}, \"color\": 1}}", WORDS + 1);
    assert_eq!(Hello::read(&newer), Err(Lost::Newer));
    for other in ["{\"words\": 1, \"color\": 1}", "{\"words\": 1"] {
        assert!(
            matches!(Hello::read(other), Err(Lost::Broken(_))),
            "{other}"
        );
    }
}
