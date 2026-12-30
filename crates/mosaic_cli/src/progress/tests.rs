use super::*;

const PLAIN: Style = Style {
    color: false,
    width: None,
};

fn ms(time: u64) -> Duration {
    Duration::from_millis(time)
}

fn step(what: What, time: u64) -> Taken {
    Taken {
        what,
        is_running: false,
        time: ms(time),
        done: 0,
        total: 0,
        kept: 0,
        lines: 0,
        detail: "".into(),
    }
}

fn part(name: &'static str, state: State, time: u64, steps: Vec<Taken>) -> Part {
    Part {
        name,
        state,
        time: ms(time),
        steps,
    }
}

fn checked() -> Part {
    let checking = Taken {
        done: 214,
        lines: 61_240,
        ..step(What::Checking, 312)
    };
    let steps = vec![step(What::Reading, 2), checking];
    part("", State::Running, 312, steps)
}

/// A page is there, a program is being compiled, and one waits.
fn building() -> Vec<Part> {
    let web = vec![step(What::Optimizing, 210), step(What::Generating, 121)];
    let compiling = Taken {
        is_running: true,
        done: 31,
        total: 52,
        kept: 20,
        ..step(What::Compiling, 1500)
    };
    vec![
        checked(),
        part("web", State::Done, 340, web),
        part(
            "linux",
            State::Running,
            2199,
            vec![step(What::Optimizing, 400), compiling],
        ),
        part("terminal", State::Waiting, 0, Vec::new()),
    ]
}

fn built() -> Vec<Part> {
    let compiling = Taken {
        done: 52,
        total: 52,
        kept: 20,
        ..step(What::Compiling, 2104)
    };
    let packing = Taken {
        done: 2,
        detail: "AppImage".into(),
        ..step(What::Packing, 90)
    };
    let linking = step(What::Linking, 612);
    let steps = vec![step(What::Optimizing, 400), compiling, linking, packing];
    vec![checked(), part("linux", State::Done, 3250, steps)]
}

#[test]
fn what_is_being_done() {
    let lines = live(&building(), (100, 24), PLAIN);
    assert_eq!(
        lines,
        [
            "  checking  0.31 s  214 files, 61,240 lines, 200,000 lines a second",
            "  web       0.34 s  optimizing 0.21 s, generating 0.12 s",
            "  linux      2.1 s  ━━━━━━━━━───────  compiling C, 31 of 52 files",
            "  terminal          waiting",
        ]
    );
}

#[test]
fn narrow_windows_have_the_beginning_of_each_line() {
    for columns in 1..120 {
        let color = Style {
            color: true,
            width: None,
        };
        for style in [PLAIN, color] {
            for line in live(&building(), (columns, 24), style) {
                assert!(width(&line) < columns, "{columns} columns: {line}");
            }
        }
    }
    // There is no room for a bar.
    let lines = live(&building(), (40, 24), PLAIN);
    assert_eq!(lines[2], "  linux      2.1 s  compiling C, 31 of…");
    // The cursor stands below them.
    let lines = live(&building(), (100, 3), PLAIN);
    assert_eq!(lines.len(), 2);
    assert!(lines[0].starts_with("  linux"));
    assert!(live(&building(), (100, 1), PLAIN).is_empty());
}

#[test]
fn each_step_says_what_it_can() {
    let running = |step: Taken| {
        let step = Taken {
            is_running: true,
            ..step
        };
        let lines = live(
            &[part("linux", State::Running, 900, vec![step])],
            (100, 24),
            PLAIN,
        );
        lines[0].clone()
    };
    assert_eq!(
        running(step(What::Runtime, 900)),
        "  linux  0.9 s  compiling the runtime, which takes some minutes the first time"
    );
    let packing = Taken {
        detail: "AppImage".into(),
        done: 1,
        ..step(What::Packing, 5)
    };
    assert_eq!(running(packing), "  linux  0.9 s  packing AppImage");
    let testing = Taken {
        is_running: true,
        done: 8,
        total: 16,
        ..step(What::Testing, 61_900)
    };
    let lines = live(
        &[part("", State::Running, 0, vec![testing])],
        (100, 24),
        PLAIN,
    );
    assert_eq!(
        lines,
        ["  testing  1 min 01 s  ━━━━━━━━────────  8 of 16 tests"]
    );
}

fn trying(done: usize) -> Vec<Part> {
    let trying = Taken {
        is_running: true,
        done,
        total: 34,
        detail: "the test \"adds a snack\"".into(),
        ..step(What::Trying, 7_100)
    };
    let steps = vec![step(What::Checking, 1_400), trying];
    vec![part("", State::Running, 8_500, steps)]
}

#[test]
fn what_is_tried_has_a_name() {
    let lines = live(&trying(12), (100, 24), PLAIN);
    assert_eq!(
        lines[1],
        "  trying     7.1 s  ━━━━━───────────  12 of 34 states, the test \"adds a snack\""
    );
}

/// A file or a program that reads this gets a line now and then.
#[test]
fn without_a_terminal_it_is_a_line() {
    let line = in_a_line(&trying(12));
    let wanted = "still trying: 12 of 34 states, the test \"adds a snack\"";
    assert_eq!(line.as_deref(), Some(wanted));
    assert_eq!(in_a_line(&built()), None);
}

#[test]
fn how_long_each_step_took() {
    assert_eq!(
        summary(&built(), PLAIN),
        "  checking  0.31 s  214 files, 61,240 lines, 200,000 lines a second\n  \
           linux     3.25 s  optimizing 0.40 s, compiling C 2.10 s (52 files, 20 from the cache), linking\n                    \
                             0.61 s, packing 0.09 s (2 packages)\n"
    );
    // Nothing has changed since the last build.
    let mut all = built();
    let [_, compiling, linking, _] = &mut all[1].steps[..] else {
        panic!("{all:?}");
    };
    (compiling.kept, compiling.time) = (52, ms(1));
    (linking.kept, linking.done, linking.time) = (1, 1, ms(70));
    let text = summary(&all, PLAIN);
    let words = "compiling C (52 files, all from the cache), linking 0.07 s (from the cache)";
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(one_line.contains(words), "{text}");
}

#[test]
fn colors_only_where_they_are_wanted() {
    assert!(
        !live(&building(), (100, 24), PLAIN)
            .concat()
            .contains('\x1b')
    );
    assert!(!summary(&built(), PLAIN).contains('\x1b'));
    let style = Style {
        color: true,
        width: None,
    };
    let lines = live(&building(), (100, 24), style);
    let codes = |line: &str| {
        (
            line.matches("\x1b[").count(),
            line.matches("\x1b[0m").count(),
        )
    };
    for line in lines {
        let (all, ends) = codes(&line);
        assert_eq!(all, ends * 2, "what begins ends in the same line: {line:?}");
    }
}

#[test]
fn numbers_and_times() {
    for (number, text) in [
        (0, "0"),
        (999, "999"),
        (1000, "1,000"),
        (1_234_567, "1,234,567"),
    ] {
        assert_eq!(thousands(number), text);
    }
    for (number, about) in [(0.2, 0), (7.0, 7), (196_282.0, 200_000), (1_949.0, 1_900)] {
        assert_eq!(rounded(number), about);
    }
    for (time, now, after) in [
        (0, "0.0 s", "0.00 s"),
        (999, "0.9 s", "1.00 s"),
        (9_996, "9.9 s", "10.0 s"),
        (59_960, "59.9 s", "1 min 00 s"),
        (72_400, "1 min 12 s", "1 min 12 s"),
    ] {
        assert_eq!((&*short(ms(time)), &*exact(ms(time))), (now, after));
    }
}

#[test]
fn lines_are_written_over_the_last_ones() {
    let lines = |all: &[&str]| {
        all.iter()
            .map(|line| (*line).to_owned())
            .collect::<Vec<_>>()
    };
    let drawn = |all: &[&str], columns| Drawn {
        lines: lines(all),
        columns,
        is_over: false,
    };
    let screen = |cuts| Screen {
        style: PLAIN,
        cuts,
        drawn: Mutex::default(),
    };
    let none = drawn(&[], 0);
    assert_eq!(
        screen(false).again(&none, &lines(&["a", "b"]), 80),
        "a\x1b[K\nb\x1b[K\n"
    );
    let two = drawn(&["a", "b"], 80);
    assert_eq!(
        screen(false).again(&two, &lines(&["c", "d"]), 80),
        "\r\x1b[2Ac\x1b[K\nd\x1b[K\n"
    );
    assert_eq!(
        screen(false).again(&two, &lines(&["c"]), 80),
        "\r\x1b[2Ac\x1b[K\n\x1b[J"
    );
    // Nothing is left at the end, and nothing is written where nothing was.
    assert_eq!(screen(false).again(&two, &[], 80), "\r\x1b[2A\x1b[J");
    assert_eq!(screen(false).again(&none, &[], 80), "");
    // The window has become narrower, and the terminal has broken the lines.
    let wide = drawn(&["\x1b[2maaaaaaaaaa\x1b[0m", "大大"], 80);
    assert_eq!(screen(false).again(&wide, &[], 4), "\r\x1b[4A\x1b[J");
    assert_eq!(screen(true).again(&wide, &[], 4), "\r\x1b[2A\x1b[J");
}

/// What a panic says comes from another thread, and nothing may be written after it.
#[test]
fn nothing_comes_after_the_end() {
    let screen = Arc::new(Screen {
        style: PLAIN,
        cuts: false,
        drawn: Mutex::default(),
    });
    *lock(&SCREEN) = Some(screen.clone());
    {
        // It doesn't wait for a thread that writes at the moment, which may be the one with the panic.
        let _busy = lock(&screen.drawn);
        clear();
    }
    assert!(!lock(&screen.drawn).is_over);
    clear();
    assert!(lock(&screen.drawn).is_over);
    screen.draw(&["a line".to_owned()], 80);
    assert!(lock(&screen.drawn).lines.is_empty());
    *lock(&SCREEN) = None;
}
