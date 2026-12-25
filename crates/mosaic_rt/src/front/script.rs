//! Plays a user who does what a script says, one command in each line, and writes what comes of it to the standard output.

use std::io::BufRead;

use mosaic_abi::{NodeKind, PropId};
use mosaic_scene::{
    Button, Input, Key, Modifiers, NamedKey, NodeId, Point, PointerAction, PointerKind, Scene, Str,
    Value,
};

use super::headless::{Headless, size_of};
use crate::runtime::at_work;

/// What a view is called after.
const TEXTS: [PropId; 4] = [
    PropId::Text,
    PropId::Label,
    PropId::Placeholder,
    PropId::Value,
];

const HELP: &str = "\
tree                    writes the views with their texts and places; tree seen only those in the window
dump                    writes what the scene knows about each view, as the tools of the interpreter do
click WHERE             WHERE is #id, or a text, label or value, 2.TEXT for the second one that has it, or 40,260 in px
press WHERE             only the first half of a click; release WHERE is the second
hover WHERE
scroll WHERE DOWN       moves the content under the pointer by so many px
type TEXT               into what has the focus
choose FILE FILE        what the user takes the next time that the program asks for files
key NAME                such as enter, escape, tab, shift+tab, control+a, x
wait MS                 lets time pass
finish                  waits for files, pictures and servers
resize 800x600@2        px and the pixels in each of them
dark on|off
picture FILE            writes the window as a PNG file
done                    writes what the program asked of the system since the last time
";

/// Runs the script in a file, or that on the standard input.
pub(super) fn run(window: &mut Headless, script: &str) -> Result<(), String> {
    if script == "-" {
        for line in std::io::stdin().lock().lines() {
            step(window, &line.map_err(|why| why.to_string())?)?;
        }
    } else {
        let text = std::fs::read_to_string(script).map_err(|why| format!("{script}: {why}"))?;
        text.lines().try_for_each(|line| step(window, line))?;
    }
    Ok(())
}

fn step(window: &mut Headless, line: &str) -> Result<(), String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('/') {
        return Ok(());
    }
    println!("> {line}");
    if window.is_closed() {
        return Err("the window is closed".to_owned());
    }
    let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
    let rest = rest.trim();
    match what {
        "help" => print!("{HELP}"),
        "tree" => match rest {
            "" | "seen" => at_work(0, |scene| print!("{}", tree(scene, rest == "seen"))),
            _ => return Err("tree, or tree seen".to_owned()),
        },
        "dump" => at_work(0, |scene| print!("{}", scene.dump(scene.root()))),
        "click" => {
            pointer(window, rest, PointerAction::Down)?;
            pointer(window, rest, PointerAction::Up)?;
        }
        "press" => pointer(window, rest, PointerAction::Down)?,
        "release" => pointer(window, rest, PointerAction::Up)?,
        "hover" => pointer(window, rest, PointerAction::Move)?,
        "scroll" => {
            let (place, down) = rest.rsplit_once(' ').ok_or("scroll WHERE DOWN")?;
            let position = middle_of(place)?;
            let down = down.parse().map_err(|_| "how far?")?;
            window.input(Input::Wheel {
                time: window.now,
                position,
                delta: Point::new(0.0, down),
                precise: true,
                modifiers: Modifiers::default(),
            });
        }
        "type" => {
            if !window.input(Input::Text(Str::new(unquoted(rest)))) {
                return Err("nothing takes the text".to_owned());
            }
        }
        "choose" => {
            window.files = rest
                .split_whitespace()
                .map(file)
                .collect::<Result<_, _>>()?;
        }
        "key" => key(window, rest)?,
        "wait" => window.wait(rest.parse().map_err(|_| "how long?")?),
        "finish" => window.wait_for_others(),
        "resize" => window.resize(size_of(rest).ok_or("resize 800x600@2")?),
        "dark" => window.change_appearance(|appearance| appearance.dark = rest != "off"),
        "picture" => {
            std::fs::write(rest, window.picture()).map_err(|why| format!("{rest}: {why}"))?;
        }
        "done" => {
            for line in window.done.drain(..) {
                println!("  {line}");
            }
        }
        _ => return Err(format!("there is no command \"{what}\"; `help` lists them")),
    }
    Ok(())
}

fn file(path: &str) -> Result<(String, Vec<u8>), String> {
    let data = std::fs::read(path).map_err(|why| format!("{path}: {why}"))?;
    let name = std::path::Path::new(path).file_name().unwrap_or_default();
    Ok((name.to_string_lossy().into_owned(), data))
}

fn unquoted(text: &str) -> &str {
    let inside = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
    inside.unwrap_or(text)
}

fn key(window: &mut Headless, name: &str) -> Result<(), String> {
    let mut modifiers = Modifiers::default();
    let mut rest = name;
    while let Some((modifier, after)) = rest.split_once('+').filter(|(_, after)| !after.is_empty())
    {
        match modifier {
            "shift" => modifiers.shift = true,
            "control" => modifiers.control = true,
            "alt" => modifiers.alt = true,
            "meta" => modifiers.meta = true,
            _ => return Err(format!("there is no key {modifier}")),
        }
        rest = after;
    }
    let named = [
        ("enter", NamedKey::Enter),
        ("tab", NamedKey::Tab),
        ("space", NamedKey::Space),
        ("escape", NamedKey::Escape),
        ("backspace", NamedKey::Backspace),
        ("delete", NamedKey::Delete),
        ("up", NamedKey::Up),
        ("down", NamedKey::Down),
        ("left", NamedKey::Left),
        ("right", NamedKey::Right),
        ("home", NamedKey::Home),
        ("end", NamedKey::End),
        ("page_up", NamedKey::PageUp),
        ("page_down", NamedKey::PageDown),
    ];
    let named = named.iter().find(|(name, _)| *name == rest);
    let named = named.map_or(NamedKey::Character, |(_, key)| *key);
    let text = match named {
        NamedKey::Character => rest,
        NamedKey::Space => " ",
        _ => "",
    };
    let command = if cfg!(target_vendor = "apple") {
        modifiers.meta
    } else {
        modifiers.control
    };
    let used = window.input(Input::Key {
        time: window.now,
        key: Key {
            named,
            text: Str::new(text),
            base: Str::new(&text.to_lowercase()),
            modifiers,
            repeated: false,
            command,
        },
    });
    // As on a real keyboard: only a key that nobody used types something.
    if !used && !text.is_empty() && !command && !modifiers.alt {
        window.input(Input::Text(Str::new(text)));
    }
    Ok(())
}

fn pointer(window: &mut Headless, place: &str, action: PointerAction) -> Result<(), String> {
    let position = middle_of(place)?;
    window.input(Input::Pointer {
        time: window.now,
        action,
        position,
        kind: PointerKind::Mouse,
        id: 0,
        button: Button::Primary,
        pressure: 1.0,
        modifiers: Modifiers::default(),
    });
    Ok(())
}

/// Every view in tree order, with how deep it is.
fn all(scene: &Scene) -> Vec<(NodeId, usize)> {
    let mut found = Vec::new();
    let mut work: Vec<_> = scene.children(scene.root()).map(|node| (node, 0)).collect();
    work.reverse();
    while let Some((node, depth)) = work.pop() {
        found.push((node, depth));
        let start = work.len();
        work.extend(scene.children(node).map(|child| (child, depth + 1)));
        work[start..].reverse();
    }
    found
}

fn middle_of(place: &str) -> Result<Point, String> {
    if let Some((x, y)) = place.split_once(',')
        && let (Ok(x), Ok(y)) = (x.trim().parse(), y.trim().parse())
    {
        return Ok(Point::new(x, y));
    }
    let place = unquoted(place);
    let (number, name) = match place.split_once('.') {
        Some((n, name)) if n.len() == 1 && n.as_bytes()[0].is_ascii_digit() => {
            (n.parse().unwrap_or(1), unquoted(name))
        }
        _ => (1, place),
    };
    let (props, name): (&[PropId], &str) = match name.strip_prefix('#') {
        Some(id) => (&[PropId::Id], id),
        None => (&TEXTS, name),
    };
    at_work(0, |scene| {
        let mut views = all(scene).into_iter().map(|(node, _)| node).filter(|node| {
            let is_it =
                |prop| matches!(scene.prop(*node, prop), Value::Str(s) if s.as_str() == name);
            props.iter().any(|prop| is_it(*prop))
        });
        let node = views.nth(usize::max(number, 1) - 1);
        let node = node.ok_or_else(|| format!("nothing has \"{name}\""))?;
        middle_in_window(scene, node)
            .ok_or_else(|| format!("\"{name}\" isn't in the window: scroll first"))
    })
}

/// The middle of the part of a view that is inside the window.
fn middle_in_window(scene: &Scene, node: NodeId) -> Option<Point> {
    let (at, size) = scene.rect(node)?;
    let window = scene.window_size();
    let middle = |from: f32, length: f32, window: f32| {
        let (start, end) = (from.max(0.0), (from + length).min(window));
        (start <= end).then_some((start + end) / 2.0)
    };
    let x = middle(at.x, size.width, window.width)?;
    Some(Point::new(x, middle(at.y, size.height, window.height)?))
}

fn tree(scene: &Scene, only_seen: bool) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for (node, depth) in all(scene) {
        if only_seen && middle_in_window(scene, node).is_none() {
            continue;
        }
        let kind = scene.kind(node).unwrap_or(NodeKind::Box);
        let _ = write!(out, "{:1$}{2:?}", "", depth * 2, kind);
        for prop in [PropId::Id].into_iter().chain(TEXTS) {
            if let Value::Str(text) = scene.prop(node, prop)
                && !text.as_str().is_empty()
            {
                let _ = write!(out, " {}={:?}", prop.name(), text.as_str());
            }
        }
        if let Some((at, size)) = scene.rect(node) {
            let [x, y, w, h] =
                [at.x, at.y, size.width, size.height].map(|x| (x * 10.0).round() / 10.0);
            let _ = write!(out, " at {x} {y} size {w} {h}");
        }
        if scene.focused() == Some(node) {
            out.push_str(" focused");
        }
        out.push('\n');
    }
    out
}
