use super::answers::*;
use super::*;

/// Written, read and written again: the same.
#[track_caller]
fn same<T>(one: &T, write: fn(&T) -> Json, read: fn(&Json) -> Option<T>) {
    let text = write(one).to_string();
    let again = read(&Json::parse(&text).expect("this is JSON"));
    let again = again.unwrap_or_else(|| panic!("{text} can't be read"));
    assert_eq!(write(&again).to_string(), text);
}

#[test]
fn numbers_are_exact() {
    for number in [
        0.1,
        -0.0,
        1e300,
        f64::NAN,
        f64::INFINITY,
        123_456_789.123_456_78,
    ] {
        let text = num(number).to_string();
        let again = read_num(&Json::parse(&text).unwrap()).unwrap();
        assert_eq!(again.to_bits(), number.to_bits(), "{text}");
    }
    assert_eq!(read_small(&num(0.1f32.into())), Some(0.1));
}

#[test]
fn input_can_be_read_again() {
    let held = Modifiers {
        shift: true,
        meta: true,
        ..Modifiers::default()
    };
    let (position, name) = (Point::new(1.5, 0.1), Str::new("ä \"b\""));
    let assist = |action| Input::Assist {
        node: u64::MAX,
        action,
    };
    let all = [
        Input::Pointer {
            time: 16.7,
            action: PointerAction::Leave,
            position,
            kind: PointerKind::Pen,
            id: -3,
            button: Button::Middle,
            pressure: 0.3,
            modifiers: held,
        },
        Input::Wheel {
            time: 1.0,
            position,
            delta: position,
            precise: true,
            modifiers: held,
        },
        Input::Key {
            time: 0.0,
            key: Key {
                named: mosaic_scene::NamedKey::F12,
                text: name.clone(),
                base: "x".into(),
                modifiers: held,
                repeated: true,
                command: false,
            },
        },
        Input::KeyUp {
            time: 2.0,
            key: Key {
                named: mosaic_scene::NamedKey::Character,
                base: "x".into(),
                ..Key::default()
            },
        },
        Input::HeldKey {
            is_alt: true,
            pressed: false,
            modifiers: held,
        },
        Input::Text(name.clone()),
        Input::Compose {
            text: name.clone(),
            over: Some((0, 5)),
            selection: Some((1, 2)),
        },
        Input::Compose {
            text: Str::new(""),
            over: None,
            selection: None,
        },
        Input::Replace {
            from: 1,
            to: 2,
            text: name.clone(),
        },
        Input::Select(3, 4),
        Input::WindowFocus(false),
        Input::LeaveFocus,
        Input::WindowShown(false),
        Input::WindowFull(true),
        Input::Resize {
            size: Size::new(3.0, 4.5),
            scale: 1.25,
            insets: [1.0, 2.0, 3.0, 4.0],
        },
        Input::DragOver(None),
        Input::DragOver(Some(position)),
        Input::Drop {
            position,
            items: vec![DropItem::Text(name.clone()), DropItem::File(file())],
        },
        Input::Paste(name.clone()),
        Input::PasteItems(vec![
            DropItem::Picture([0, 200].into()),
            DropItem::File(file()),
            DropItem::Text(name.clone()),
        ]),
        assist(AssistAction::Press),
        assist(AssistAction::SetText(name)),
    ];
    for one in &all {
        same(one, input, read_input);
    }
}

fn file() -> FileEntry {
    FileEntry {
        path: Str::new("a/b.txt"),
        name: Str::new("b.txt"),
        size: 5_000_000_000,
        changed: Some(1.7e12 + 0.25),
        is_folder: false,
    }
}

#[test]
fn answers_can_be_read_again() {
    let text = |text: &str| Str::new(text);
    let response = |body: &[u8]| HttpResponse {
        status: 404,
        headers: vec![(text("a"), text("b"))],
        body: body.to_vec(),
        url: text("https://a.example/b"),
        took: std::time::Duration::ZERO,
    };
    let stop = Trap::new(Code::ExternFailed, "why");
    let answers = [
        Answer::Http(Ok(response("nö".as_bytes()))),
        Answer::Http(Ok(response(&[0, 255]))),
        Answer::Http(Err(HttpFailure::Other("x".into()))),
        Answer::HttpPart(Ok(vec![0, 255])),
        Answer::HttpPart(Err(HttpFailure::Offline)),
        Answer::Bytes(Ok(vec![0, 200])),
        Answer::Bytes(Err(FileFailure::NotFound)),
        Answer::Done(Err(FileFailure::AlreadyExists)),
        Answer::Done(Ok(())),
        Answer::Entry(Err(FileFailure::Denied)),
        Answer::Entry(Ok(file())),
        Answer::Entries(Ok(vec![file()])),
        Answer::Files(vec![FileEntry {
            changed: None,
            is_folder: true,
            ..file()
        }]),
        Answer::Agreed(true),
        Answer::Shared(Sharing::Copied),
        Answer::NotAwake(NotAwake::Refused),
        Answer::Spoken(Spoken::NoVoice),
        Answer::Scheduled(Scheduled::WhileRunning),
        Answer::Location(Located::Allowed),
        Answer::Location(Located::Not(NoLocation::Unavailable)),
        Answer::Chosen(Chosen::Opened),
        Answer::Chosen(Chosen::Button(2)),
        Answer::Changed,
        Answer::Pad(PadNews::Came {
            pad: 1,
            kind: 2,
            name: "Pro Controller".into(),
            can_rumble: true,
        }),
        Answer::Pad(PadNews::Up(1, 16)),
        Answer::Pad(PadNews::Refused),
        Answer::Socket(SocketNews::Open),
        Answer::Socket(SocketNews::Refused(403)),
        Answer::Socket(SocketNews::Text(text("a"))),
        Answer::Socket(SocketNews::Bytes(vec![0, 200])),
        Answer::Socket(SocketNews::Closed(1001, "a".into())),
        Answer::Tape(TapeNews {
            what: TapeWhat::Failed,
            number: 3,
            place: 0.5,
            size: (640.0, 360.0),
            text: "a".into(),
        }),
        Answer::Camera(Sight {
            width: 640.0,
            height: 480.0,
            is_front: true,
            has: [false, true],
            ..Sight::new(Seen::Opened)
        }),
        Answer::Photo(Shot {
            text: "a".into(),
            ..Shot::default()
        }),
        Answer::Place(1500.25),
        Answer::Microphone(Heard {
            level: 0.5,
            place: 20.0,
            data: vec![0; 60],
            ..Heard::new(Sense::Done)
        }),
        Answer::Secret(SecretTold::Done),
        Answer::Secret(SecretTold::Text(HIDDEN.into())),
        Answer::Secret(SecretTold::Nothing),
        Answer::Secret(SecretTold::Unsupported),
        Answer::Secret(SecretTold::Locked),
        Answer::Secret(SecretTold::Refused),
        Answer::Secret(SecretTold::Failed("why".into())),
        Answer::Converted(Ok(Converted {
            width: 1,
            data: vec![0, 200, 7, 255],
        })),
        Answer::Converted(Err(PictureFailure::Unknown)),
        Answer::Converted(Err(PictureFailure::TooLarge)),
        Answer::Converted(Err(PictureFailure::Broken("why".into()))),
        Answer::Text(None),
        Answer::Text(Some(text("a"))),
        Answer::Foreign(Ok(Value::some(Value::Int(i64::MIN)))),
        Answer::Foreign(Err(stop.clone())),
    ];
    for one in answers {
        same(&Outside::Finished(7, 9, one), outside, read_outside);
    }
    let picture = outside::picture(1, 2, Size::new(0.5, 1.0), &[1, 2, 3, 4, 5, 6, 7, 8]);
    let mut drawing = picture.clone();
    drawing.as_mut().unwrap().drawing = Some([60, 0, 255].into());
    let numbers = mosaic_paint::Numbers::new(2, vec![0.5, -3.0, f32::INFINITY, 1e-9]);
    let numbers = numbers.map(mosaic_scene::Picture::of_numbers);
    let rest = [
        Outside::Epoch(1.7e12),
        Outside::Random(0.123_456_789),
        Outside::Axes(PadAxes {
            sticks: [0.25, -1.0, 0.0, 1.0],
            triggers: [0.5, 0.0],
            held: 1 << 16,
        }),
        Outside::Started(Err(stop)),
        Outside::Stored(None),
        Outside::Left(i32::MAX),
        Outside::Picture(picture),
        Outside::Picture(drawing),
        Outside::Picture(numbers),
        Outside::Matches(Ok(false)),
        Outside::Lost("why".into()),
    ];
    for one in &rest {
        same(one, outside, read_outside);
    }
}

#[test]
fn actions_can_be_read_again() {
    let text = "press shift+a; press +; pad south; hold control+right; release right; hold pad left_trigger; release pad left_trigger";
    for action in Action::parse_all(text).expect("these are actions") {
        let json = self::action(&action).to_string();
        let again = read_action(&Json::parse(&json).expect("this is JSON"));
        assert_eq!(again.as_ref(), Some(&action), "{json}");
    }
}
