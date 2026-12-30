//! Which keys do what on which system.

use crate::{Key, NamedKey, System};

use super::moves::Move;

/// What a key asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Command {
    /// Move the caret.
    Go(Move),
    /// Move the end of the selection that has the caret.
    Select(Move),
    SelectAll,
    /// Delete what is selected, or everything up to where moving goes.
    Delete(Move),
    /// A line break.
    Break,
    Submit,
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
    /// Show another part of the field, and leave the caret where it is.
    Show(Move),
}

/// How many lines a field has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Lines {
    One,
    /// Enter begins a new one.
    Many,
    /// Only Shift with Enter does.
    WithShift,
}

/// What a key asks for in a field, if it is a key for editing.
pub(crate) fn command(key: &Key, system: System, lines: Lines) -> Option<Command> {
    let m = key.modifiers;
    if key.named == NamedKey::Enter {
        let submits = match lines {
            Lines::One => true,
            _ if key.command || m.control => true,
            Lines::Many => false,
            Lines::WithShift => !(m.shift || m.alt || m.meta),
        };
        return Some(if submits {
            Command::Submit
        } else {
            Command::Break
        });
    }
    let apple = system == System::Apple;
    if key.named == NamedKey::Character {
        // On other systems, Control and Alt together type characters on many keyboards.
        if key.command && !m.alt && !(apple && m.control) {
            return shortcut(letter(key), m.shift, apple);
        }
        if apple && m.control && !m.alt && !key.command {
            return apple_control(letter(key), m.shift);
        }
        return None;
    }
    let how = if apple {
        apple_move(key)
    } else {
        other_move(key)
    };
    let command = match (key.named, how) {
        (NamedKey::Backspace | NamedKey::Delete, Some(how)) => Command::Delete(how),
        (_, Some(how)) if m.shift => Command::Select(how),
        (NamedKey::Home | NamedKey::End | NamedKey::PageUp | NamedKey::PageDown, Some(how))
            if apple && !m.alt && !key.command =>
        {
            Command::Show(how)
        }
        (_, Some(how)) => Command::Go(how),
        (NamedKey::Insert, None) if !apple && !m.alt && !m.meta => match (m.control, m.shift) {
            (true, false) => Command::Copy,
            (false, true) => Command::Paste,
            _ => return None,
        },
        _ => return None,
    };
    // An old way to cut.
    let cuts = !apple && key.named == NamedKey::Delete && m.shift && !m.control;
    Some(if cuts { Command::Cut } else { command })
}

/// Whether a key pastes.
pub(crate) fn pastes(key: &Key, system: System) -> bool {
    command(key, system, Lines::Many) == Some(Command::Paste)
}

/// The letter of a key, whatever else is held.
fn letter(key: &Key) -> &str {
    if key.base.is_empty() {
        &key.text
    } else {
        &key.base
    }
}

/// The shortcut key with a letter.
fn shortcut(text: &str, shift: bool, apple: bool) -> Option<Command> {
    let is = |letter: &str| text.eq_ignore_ascii_case(letter);
    Some(match shift {
        false if is("a") => Command::SelectAll,
        false if is("c") => Command::Copy,
        false if is("x") => Command::Cut,
        // With Shift it stands for pasting without styles, which is all there is here.
        _ if is("v") => Command::Paste,
        false if is("z") => Command::Undo,
        true if is("z") => Command::Redo,
        false if is("y") && !apple => Command::Redo,
        _ => return None,
    })
}

/// Control with a letter, as in every text field of Apple systems.
fn apple_control(text: &str, shift: bool) -> Option<Command> {
    let how = match text.as_bytes() {
        [letter] => match letter.to_ascii_lowercase() {
            b'a' => Move::ParagraphStart,
            b'e' => Move::ParagraphEnd,
            b'b' => Move::Before,
            b'f' => Move::After,
            b'p' => Move::Up,
            b'n' => Move::Down,
            b'h' => return Some(Command::Delete(Move::Before)),
            b'd' => return Some(Command::Delete(Move::After)),
            b'k' => return Some(Command::Delete(Move::ParagraphEnd)),
            _ => return None,
        },
        _ => return None,
    };
    Some(if shift {
        Command::Select(how)
    } else {
        Command::Go(how)
    })
}

fn apple_move(key: &Key) -> Option<Move> {
    use NamedKey as K;
    let m = key.modifiers;
    if m.control {
        return None;
    }
    Some(match (key.named, key.command, m.alt) {
        (K::Left, false, false) => Move::Left,
        (K::Right, false, false) => Move::Right,
        (K::Left, false, true) => Move::WordLeft,
        (K::Right, false, true) => Move::WordRight,
        (K::Left, true, false) => Move::LineLeft,
        (K::Right, true, false) => Move::LineRight,
        (K::Up, false, false) => Move::Up,
        (K::Down, false, false) => Move::Down,
        (K::Up, false, true) => Move::ParagraphStart,
        (K::Down, false, true) => Move::ParagraphEnd,
        (K::Up, true, false) => Move::Start,
        (K::Down, true, false) => Move::End,
        (K::Backspace, false, false) => Move::Before,
        (K::Delete, false, false) => Move::After,
        (K::Backspace, false, true) => Move::WordBefore,
        (K::Delete, false, true) => Move::WordAfter,
        (K::Backspace, true, false) => Move::LineStart,
        (K::Delete, true, false) => Move::LineEnd,
        (K::Home, false, false) => Move::Start,
        (K::End, false, false) => Move::End,
        (K::PageUp, false, _) => Move::PageUp,
        (K::PageDown, false, _) => Move::PageDown,
        _ => return None,
    })
}

fn other_move(key: &Key) -> Option<Move> {
    use NamedKey as K;
    let m = key.modifiers;
    if m.alt || m.meta {
        return None;
    }
    Some(match (key.named, m.control) {
        (K::Left, false) => Move::Left,
        (K::Right, false) => Move::Right,
        (K::Left, true) => Move::WordLeft,
        (K::Right, true) => Move::WordRight,
        (K::Home, false) => Move::LineStart,
        (K::End, false) => Move::LineEnd,
        (K::Home, true) => Move::Start,
        (K::End, true) => Move::End,
        (K::Up, false) => Move::Up,
        (K::Down, false) => Move::Down,
        (K::Up, true) => Move::ParagraphStart,
        (K::Down, true) => Move::ParagraphEnd,
        (K::PageUp, false) => Move::PageUp,
        (K::PageDown, false) => Move::PageDown,
        (K::Backspace, false) => Move::Before,
        (K::Delete, false) => Move::After,
        (K::Backspace, true) if m.shift => Move::LineStart,
        (K::Delete, true) if m.shift => Move::LineEnd,
        (K::Backspace, true) => Move::WordBefore,
        (K::Delete, true) => Move::WordAfter,
        _ => return None,
    })
}
