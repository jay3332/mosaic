# What is typed goes to the field first
Status: working
Updated: 2026-12-31
Paths: `mosaic_abi`, `mosaic_ir/src/field_keys.rs`, `mosaic_scene/src/input/keys.rs`, `mosaic_js` (runtime `focus.js`, `view/meaning.rs`), `mosaic_fuzz`, the texts about keys

## Done
**The rule.** While a text field that can be changed has the focus, a key that types goes to handlers on the field, and if none uses it, into the field. No view around it hears of it. A key types if it stands for a character or is Space, without the shortcut key, Control, Meta, and Alt (on Apple systems Alt types signs). AltGr counts as typing, dead keys and what an input method takes don't. All other keys go outward as before, and all keys do in a field that is `read_only`.

**On the field** are handlers of the `TextInput` itself, and those that a *call* gives of a component that is a field: `TextField(on key(k) if k.types(",") => add())`. Such a handler stands on the outermost view of `TextField`, around the `TextInput`. Without this it would never run, and nobody would be told. A component is a field if it has an event `change` and exactly one field among the views that it writes. So `SearchField`, `TextArea`, `NumberField`, `Combobox` and a field that a program wraps itself are, and a form or a page isn't. The compiler finds them (`mosaic_ir/src/field_keys.rs`) and marks the calls with `field_keys`, a new property at the end of the list of `mosaic_abi`. `MOS_INTERFACE` stays.

**Programs.** Nothing in `std` had to change: what stands around a field there takes arrows, Enter, Escape, Tab and Backspace, and what takes letters (lists, calendars, menus) has no field in it. One example did: `sqlime`, whose editor heard of letters to know whether Tab leaves. The search of `site`, which opened with "/" also from inside of a field, is right now without a change.

**Texts.** Chapters 12 and 13 of the specification, `on key` in `std/ui/views.mos`, the guide (chapter 9), the skill and its copy in `editors`, `docs/design/additions.md`, `language.md` and `typing.md`.
