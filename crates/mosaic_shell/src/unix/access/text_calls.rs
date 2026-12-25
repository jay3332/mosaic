//! Answers questions about the text of an element, and requests to change it.

use accesskit::{Action, ActionData};

use super::calls::{Answer, Element, Origin, request};
use super::text::{self, Unit};
use crate::platform::Item;
use crate::platform::bus::{Reader, Writer};

impl Element<'_> {
    pub(super) fn text(
        &self,
        member: &str,
        body: &mut Reader<'_>,
        w: &mut Writer,
        requests: &mut Vec<Item>,
    ) -> Answer {
        let node = self.node;
        if !node.supports_text_ranges() {
            return None;
        }
        let mut select = |range: accesskit_consumer::TextRange<'_>| {
            let data = ActionData::SetTextSelection(range.to_text_selection());
            requests.push(request(
                self.window,
                node,
                Action::SetTextSelection,
                Some(data),
            ));
        };
        let selection = || node.text_selection().filter(|s| !s.is_degenerate());
        Some(match member {
            "GetText" => {
                let range = text::range(node, body.i32()?, body.i32()?);
                w.string(&range.map(|r| r.text()).unwrap_or_default());
                "s"
            }
            "SetCaretOffset" => {
                let at = text::position(node, body.i32()?);
                w.bool(at.is_some());
                if let Some(at) = at {
                    select(at.to_degenerate_range());
                }
                "b"
            }
            "GetStringAtOffset"
            | "GetTextAtOffset"
            | "GetTextBeforeOffset"
            | "GetTextAfterOffset" => {
                let at = text::position(node, body.i32()?);
                let number = body.u32()?;
                let range = if member == "GetStringAtOffset" {
                    at.map(|at| text::around(at, Unit::from_granularity(number)))
                } else {
                    let unit = Unit::from_boundary(number);
                    match member {
                        "GetTextAtOffset" => at.map(|at| text::around(at, unit)),
                        _ => at.and_then(|at| {
                            text::neighbor(at, unit, member == "GetTextAfterOffset")
                        }),
                    }
                };
                let (start, end) = range.as_ref().map_or((-1, -1), text::offsets);
                w.string(&range.map(|r| r.text()).unwrap_or_default());
                w.i32(start);
                w.i32(end);
                "sii"
            }
            "GetCharacterAtOffset" => {
                let at = body.i32()?;
                let range = text::range(node, at, at.checked_add(1)?);
                let character = range.and_then(|r| r.text().chars().next());
                w.i32(character.map_or(0, |c| c as i32));
                "i"
            }
            "GetAttributeValue" => {
                w.string("");
                "s"
            }
            "GetAttributes" | "GetAttributeRun" => {
                w.array(8, |_| {});
                w.i32(0);
                w.i32(node.document_end().to_global_usv_index() as i32);
                "a{ss}ii"
            }
            "GetDefaultAttributes" | "GetDefaultAttributeSet" => {
                w.array(8, |_| {});
                "a{ss}"
            }
            "GetCharacterExtents" => {
                let at = body.i32()?;
                // After the last character there still is a caret, which magnifiers follow.
                let range =
                    text::range(node, at, at.checked_add(1)?).or_else(|| text::range(node, at, at));
                self.write_area(w, range.and_then(|r| text::bounds(&r)), Origin::read(body)?);
                "iiii"
            }
            "GetRangeExtents" => {
                let range = text::range(node, body.i32()?, body.i32()?);
                self.write_area(w, range.and_then(|r| text::bounds(&r)), Origin::read(body)?);
                "iiii"
            }
            "GetOffsetAtPoint" => {
                let at = (body.i32()?, body.i32()?);
                let at = self.place(at, Origin::read(body)?);
                let at = node.transform().inverse() * at;
                w.i32(node.text_position_at_point(at).to_global_usv_index() as i32);
                "i"
            }
            "GetNSelections" => {
                w.i32(i32::from(selection().is_some()));
                "i"
            }
            "GetSelection" => {
                let first = body.i32()? == 0;
                let (start, end) = selection()
                    .filter(|_| first)
                    .as_ref()
                    .map_or((0, 0), text::offsets);
                w.i32(start);
                w.i32(end);
                "ii"
            }
            "AddSelection" | "SetSelection" => {
                let possible = if member == "SetSelection" {
                    body.i32()? == 0
                } else {
                    // There can be only one.
                    selection().is_none()
                };
                let range = text::range(node, body.i32()?, body.i32()?).filter(|_| possible);
                w.bool(range.is_some());
                if let Some(range) = range {
                    select(range);
                }
                "b"
            }
            "RemoveSelection" => {
                let caret = node
                    .text_selection_focus()
                    .filter(|_| selection().is_some());
                w.bool(caret.is_some());
                if let Some(caret) = caret {
                    select(caret.to_degenerate_range());
                }
                "b"
            }
            "ScrollSubstringTo" => {
                requests.push(request(self.window, node, Action::ScrollIntoView, None));
                w.bool(true);
                "b"
            }
            _ => return None,
        })
    }

    pub(super) fn editable_text(
        &self,
        member: &str,
        body: &mut Reader<'_>,
        w: &mut Writer,
        requests: &mut Vec<Item>,
    ) -> Answer {
        let node = self.node;
        if !node.supports_text_ranges() || !node.is_text_input() {
            return None;
        }
        // Text can be replaced where the selection is, so that is moved first.
        let mut replace = |start: i32, end: i32, new: &str| {
            let range = text::range(node, start, end).filter(|_| !node.is_read_only_or_disabled());
            if let Some(range) = &range {
                let selection = ActionData::SetTextSelection(range.to_text_selection());
                let text = ActionData::Value(new.into());
                requests.push(request(
                    self.window,
                    node,
                    Action::SetTextSelection,
                    Some(selection),
                ));
                requests.push(request(
                    self.window,
                    node,
                    Action::ReplaceSelectedText,
                    Some(text),
                ));
            }
            range.is_some()
        };
        match member {
            "SetTextContents" => {
                let possible = !node.is_read_only_or_disabled();
                if possible {
                    let text = ActionData::Value(body.string()?.into());
                    requests.push(request(self.window, node, Action::SetValue, Some(text)));
                }
                w.bool(possible);
            }
            "InsertText" => {
                let (at, text, _) = (body.i32()?, body.string()?, body.i32()?);
                w.bool(replace(at, at, text));
            }
            "DeleteText" => {
                let (start, end) = (body.i32()?, body.i32()?);
                w.bool(replace(start, end, ""));
            }
            _ => return None,
        }
        Some("b")
    }
}
