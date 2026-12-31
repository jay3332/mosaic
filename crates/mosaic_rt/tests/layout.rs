//! The structs of `src/abi.rs` are laid out as the C compiler does it for `mosaic.h`, and the numbers mean the same.

mod common;

use std::fmt::Write;
use std::mem::{offset_of, size_of};
use std::process::Command;

use mosaic_rt::abi;
use mosaic_scene::NamedKey;

/// Asserts for a struct: its size, and where its fields are. Fields that have another name in C are written `rust = "c"`.
macro_rules! same {
    ($out:ident, $rust:ty, $c:literal, $($field:ident $(= $name:literal)?),*) => {{
        let _ = writeln!($out, "_Static_assert(sizeof({}) == {}, \"{0}\");", $c, size_of::<$rust>());
        $(
            #[allow(unused_mut, unused_assignments)]
            let mut name = stringify!($field);
            $(name = $name;)?
            let _ = writeln!(
                $out, "_Static_assert(offsetof({}, {name}) == {}, \"{0}.{name}\");", $c, offset_of!($rust, $field)
            );
        )*
    }};
}

fn number(out: &mut String, name: &str, value: u32) {
    let _ = writeln!(out, "_Static_assert({name} == {value}, \"{name}\");");
}

#[test]
fn structs_are_the_same_in_c() {
    let Some(compiler) = common::compiler() else {
        return;
    };
    let mut c = String::from("#include <stddef.h>\n#include \"mosaic/program.h\"\n");
    let out = &mut c;
    same!(out, abi::Text, "mos_text", owners, bytes, chars);
    same!(
        out,
        abi::List<f64>,
        "struct mos_children_data",
        owners = "head.owners",
        count = "head.count",
        room = "head.room"
    );
    same!(
        out,
        abi::Map<abi::DictEntry>,
        "struct mos_dict_data",
        owners = "head.owners",
        count = "head.count",
        used = "head.used",
        room = "head.room",
        mask = "head.mask",
        at
    );
    same!(out, abi::DictEntry, "mos_dict_entry", hash, key, value);
    same!(out, abi::Type, "mos_type", size, keep, drop);
    same!(out, abi::OptF64, "mos_opt_f64", value, has);
    same!(out, abi::Point, "mos_point", x, y);
    same!(out, abi::Size, "mos_size", width, height);
    same!(out, abi::Rect, "mos_rect", x, y, width, height);
    same!(out, abi::Extent, "mos_extent", tag, value);
    same!(
        out,
        abi::Font,
        "mos_font",
        family,
        size,
        line,
        weight,
        tracking,
        italic,
        tabular,
        ligatures
    );
    same!(out, abi::Stop, "mos_stop_at", color, at);
    same!(out, abi::ShaderStop, "mos_shader_stop", file, message, line);
    same!(
        out,
        abi::Shader,
        "mos_shader",
        vertex,
        fragment,
        metal,
        color,
        stops,
        key,
        stop_count,
        numbers,
        pictures,
        is_effect
    );
    same!(out, abi::Paint, "mos_paint", tag, value = "as");
    same!(out, abi::Paint, "mos_paint", value = "as.solid");
    let base = offset_of!(abi::Paint, value);
    for (path, at) in [
        ("as.linear.angle", offset_of!(abi::Linear, angle)),
        ("as.linear.stops", offset_of!(abi::Linear, stops)),
        ("as.radial.x", offset_of!(abi::Round, x)),
        ("as.radial.y", offset_of!(abi::Round, y)),
        ("as.radial.radius", offset_of!(abi::Round, reach)),
        ("as.radial.stops", offset_of!(abi::Round, stops)),
        ("as.conic.angle", offset_of!(abi::Round, reach)),
        ("as.conic.stops", offset_of!(abi::Round, stops)),
        ("as.layers", 0),
        ("as.picture", 0),
    ] {
        number(
            out,
            &format!("offsetof(mos_paint, {path})"),
            (base + at) as u32,
        );
    }
    same!(
        out,
        abi::ShadowLayer,
        "mos_shadow_layer",
        x,
        y,
        blur,
        spread,
        color,
        inset
    );
    same!(out, abi::Shadow, "mos_shadow", layers);
    same!(out, abi::Motion, "mos_motion", tag, value = "as");
    same!(out, abi::Opt<abi::Motion>, "mos_opt_motion", value, has);
    same!(
        out,
        abi::Motions,
        "mos_motions",
        all,
        place,
        size,
        color,
        opacity
    );
    same!(out, abi::Opt<abi::Motions>, "mos_opt_motions", value, has);
    same!(out, abi::Offset, "mos_offset", length, part);
    same!(
        out,
        abi::Transition,
        "mos_transition",
        opacity,
        offset_x,
        offset_y,
        scale,
        rotate,
        collapse,
        motion,
        delay,
        repeats,
        with_parent
    );
    same!(out, abi::Tracks, "mos_tracks", tag, value = "as");
    same!(out, abi::FitTracks, "mos_fit_tracks", min, most);
    same!(
        out,
        abi::Icon,
        "mos_icon",
        name,
        size,
        path,
        stroke,
        fill_rule,
        mirrored
    );
    same!(
        out,
        abi::Modifiers,
        "mos_modifiers",
        shift,
        control,
        alt,
        meta
    );
    same!(
        out,
        abi::Pointer,
        "mos_pointer",
        position,
        window_position,
        view_size,
        kind,
        button,
        pressure,
        modifiers,
        id,
        clicks
    );
    same!(
        out,
        abi::Drag,
        "mos_drag",
        phase,
        start,
        position,
        offset,
        delta,
        velocity,
        size
    );
    same!(out, abi::Wheel, "mos_wheel", delta, modifiers, position);
    same!(
        out,
        abi::Key,
        "mos_key",
        named,
        text,
        modifiers,
        repeated,
        command
    );
    same!(
        out,
        abi::ScrollPosition,
        "mos_scroll_position",
        offset,
        viewport,
        content,
        goal,
        name,
        align
    );
    same!(
        out,
        abi::TextRange,
        "mos_text_range",
        start,
        end,
        caret_first
    );
    same!(
        out,
        abi::File,
        "mos_file",
        path,
        name,
        size,
        changed,
        is_folder
    );
    same!(out, abi::DropItem, "mos_drop_item", tag, value = "as");
    same!(out, abi::Prop, "mos_prop", prop, from, tag, bits = "as");
    same!(out, abi::Cond, "mos_cond", what, which, from, below);
    same!(out, abi::Rule, "mos_rule", cond, props, count);
    same!(
        out,
        abi::Style,
        "mos_style",
        props,
        rules,
        prop_count,
        rule_count,
        slot_count,
        id
    );
    same!(out, abi::Handler, "mos_handler", event, call);
    same!(out, abi::Take, "mos_take", what, before, is_asked, call);
    same!(out, abi::Places, "mos_places", what, before, is_sure);
    same!(
        out,
        abi::Item,
        "mos_item",
        frame,
        list,
        pos,
        hash,
        nodes,
        node
    );
    same!(out, abi::PathCommand, "mos_path_command", tag, points);
    same!(out, abi::Opt<abi::Rect>, "mos_opt_rect", value, has);
    same!(
        out,
        abi::Sprite,
        "mos_sprite",
        rect,
        part,
        mirrored,
        rotate,
        opacity,
        tint
    );
    same!(
        out,
        abi::Stroke,
        "mos_stroke",
        width,
        color,
        cap,
        join,
        dash,
        dash_offset
    );
    same!(
        out,
        abi::Request,
        "mos_request",
        url,
        method,
        headers,
        body,
        timeout,
        redirects,
        most
    );
    same!(
        out,
        abi::Response,
        "mos_response",
        status,
        headers,
        body,
        url,
        took
    );
    same!(out, abi::HttpError, "mos_http_error", tag, value = "as");
    same!(
        out,
        abi::Status,
        "struct { int32_t code; mos_str body; }",
        code
    );
    same!(out, abi::HttpResult, "mos_http_result", tag, value = "as");
    same!(out, abi::HttpPart, "mos_http_part", tag, value = "as");
    same!(
        out,
        abi::SocketNews,
        "mos_socket_news",
        what,
        code,
        text,
        data
    );
    same!(
        out,
        abi::TapeNews,
        "mos_tape_news",
        what,
        number,
        place,
        width,
        height,
        text
    );
    same!(out, abi::Heard, "mos_heard", what, level, place, data, text);
    same!(
        out,
        abi::Located,
        "mos_located",
        what,
        latitude,
        longitude,
        accuracy,
        at
    );
    same!(
        out,
        abi::PadNews,
        "mos_pad_news",
        what,
        pad,
        code,
        name,
        can_rumble
    );
    same!(
        out,
        abi::PadState,
        "mos_pad_state",
        sticks = "left_x",
        triggers = "left_trigger",
        held
    );
    same!(out, abi::SecretTold, "mos_secret_told", what, text);
    same!(out, abi::Converted, "mos_converted", what, width, why, data);
    same!(out, abi::FileError, "mos_file_error", tag, failed);
    same!(
        out,
        abi::FileResult<abi::Text>,
        "mos_file_text",
        tag,
        value = "as"
    );
    same!(
        out,
        abi::FileResult<abi::List<u8>>,
        "mos_file_bytes",
        tag,
        value = "as"
    );
    same!(
        out,
        abi::FileResult<abi::List<abi::File>>,
        "mos_file_entries",
        tag,
        value = "as"
    );
    same!(out, abi::FileEntry, "mos_file_entry", tag, value = "as");
    same!(out, abi::FileDone, "mos_file_done", tag, error = "as.error");
    same!(out, abi::Theme, "mos_theme", name, dark, tokens);
    same!(out, abi::Laid, "mos_laid", around, theme, gives);
    same!(
        out,
        abi::Window,
        "mos_window",
        name,
        open,
        title,
        width,
        height,
        min_width,
        min_height,
        max_width,
        max_height
    );
    same!(
        out,
        abi::App,
        "mos_app",
        interface,
        id,
        name,
        title,
        version,
        files,
        constants,
        themes,
        windows,
        constant_count,
        theme_count,
        token_count,
        window_count,
        light_theme,
        dark_theme,
        terminal_theme,
        terminal_dark_theme,
        fidelity,
        optimize,
        renderer,
        enter_motion,
        exit_motion,
        surface_token,
        settle_token,
        color_token,
        font_token,
        focus_token,
        push,
        travelled,
        right_to_left,
        size_themes,
        contrast_themes,
        step_back,
        films,
        laid,
        laid_count
    );
    same!(
        out,
        abi::Surroundings,
        "mos_surroundings",
        window_width,
        window_height,
        dark,
        reduced_motion,
        right_to_left,
        theme,
        can_hover,
        fonts,
        storage_problem,
        visible,
        active,
        typing,
        full_screen
    );
    numbers(out);

    let folder = common::folder();
    let source = folder.join("layout.c");
    std::fs::write(&source, &c).expect("the folder of the build can be written");
    let built = Command::new(compiler)
        .args(["-std=c11", "-fsyntax-only"])
        .arg(format!("-I{}", common::core().join("include").display()))
        .arg(&source)
        .output()
        .expect("the compiler runs");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
}

/// What the scene counts the same way as the header.
fn numbers(out: &mut String) {
    use NamedKey as K;
    let keys = [
        ("CHARACTER", K::Character),
        ("ENTER", K::Enter),
        ("TAB", K::Tab),
        ("SPACE", K::Space),
        ("ESCAPE", K::Escape),
        ("BACKSPACE", K::Backspace),
        ("DELETE", K::Delete),
        ("UP", K::Up),
        ("DOWN", K::Down),
        ("LEFT", K::Left),
        ("RIGHT", K::Right),
        ("HOME", K::Home),
        ("END", K::End),
        ("PAGE_UP", K::PageUp),
        ("PAGE_DOWN", K::PageDown),
        ("INSERT", K::Insert),
        ("MENU", K::Menu),
        ("F1", K::F1),
        ("OTHER", K::Other),
    ];
    for (name, key) in keys {
        number(out, &format!("MOS_KEY_{name}"), key as u32);
    }
    number(out, "MOS_CONST", abi::CONST.into());
    number(out, "MOS_LARGE", abi::LARGE.into());
    number(out, "MOS_TOKEN", abi::TOKEN.into());
    number(out, "MOS_SLOT", abi::SLOT.into());
}

/// The page calls what the program has, and the linker keeps it.
#[test]
fn the_page_knows_the_program() {
    let read = |path: &str| {
        let path = std::path::Path::new(common::CRATE).join(path);
        std::fs::read_to_string(path).expect("it is a part of this crate")
    };
    let names = |text: &str, start: &str| -> std::collections::BTreeSet<String> {
        let found = text.split(start).skip(1);
        let name = |rest: &str| {
            let end = rest.find(|c: char| !c.is_ascii_lowercase() && c != '_');
            rest[..end.unwrap_or(rest.len())].to_owned()
        };
        found.map(name).collect()
    };
    let there = names(&read("src/front/web.rs"), "extern \"C\" fn mos_page_");
    assert!(there.len() > 15);
    assert_eq!(there, names(&read("web/link.txt"), "--export=mos_page_"));
    assert_eq!(there, names(&read("web/mosaic.js"), "wasm.mos_page_"));
}

/// The page writes as many numbers about what is around the program as the program has room for, in the same order.
#[test]
fn the_page_tells_what_is_around_the_program() {
    let read = |path: &str| {
        let path = std::path::Path::new(common::CRATE).join(path);
        std::fs::read_to_string(path).expect("it is a part of this crate")
    };
    let between = |text: &str, start: &str, end: &str| -> String {
        let (_, rest) = text.split_once(start).expect(start);
        rest.split_once(end).expect(end).0.to_owned()
    };
    let program = read("src/front/web.rs");
    let page = read("web/mosaic.js");
    let room = between(&program, "let mut all = [0.0; ", "]");
    assert_eq!(
        room,
        between(
            &page,
            "surroundings: (to) => new Float64Array(wasm.memory.buffer, to, ",
            ")"
        )
    );
    let names = between(
        &program,
        "page!(surroundings(all.as_mut_ptr()));\n    let [",
        "] = all",
    );
    // Each has a line of its own when there are many, with a comma after the last one.
    let names = names.split(',').filter(|name| !name.trim().is_empty());
    assert_eq!(room, names.count().to_string());
    let list = between(&page, "return [box.width, box.height", "];");
    // One comma for each value after the first two: there are none in the questions themselves.
    assert_eq!(room, (list.matches(',').count() + 2).to_string());
}
