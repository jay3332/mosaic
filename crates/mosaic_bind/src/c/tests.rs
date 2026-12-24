//! Real headers, as far as the system has them: what this reader understands is written as C again, and the compilers say
//! whether it is the same.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::Write as _;
use std::process::{Command, Stdio};

use super::comments::Sources;
use super::lexer::Tokens;
use super::spell::spell;
use super::tree::{Header, Kind, Ty};
use super::value::Value;
use super::{compiler, constants, family, include, parse, placed, with_marks};
use crate::args::Args;

/// Headers, with the options that they need.
const HEADERS: &[&str] = &[
    "sqlite3.h",
    "zlib.h",
    "curl/curl.h",
    "SDL2/SDL.h --include /usr/include/SDL2",
    "lua5.4/lauxlib.h",
    "math.h",
    "stdio.h",
    "stdlib.h",
    "string.h",
    "time.h",
    "signal.h",
    "pthread.h",
    "sys/socket.h",
    "sys/stat.h",
    "sys/mman.h",
    "netdb.h",
    "unistd.h",
    "fcntl.h",
    "complex.h",
    "wchar.h",
    "tgmath.h",
    "stdatomic.h",
    "immintrin.h",
    "linux/input.h",
    "linux/bpf.h",
    "png.h",
    "libxml/parser.h --include /usr/include/libxml2",
    "libxml/xpath.h --include /usr/include/libxml2",
    "openssl/ssl.h",
    "openssl/evp.h",
    "openssl/bio.h",
    "X11/Xlib.h",
    "X11/Xutil.h",
    "xcb/xcb.h",
    "glib.h --include /usr/include/glib-2.0 --include /usr/lib/x86_64-linux-gnu/glib-2.0/include",
    "glib-object.h --include /usr/include/glib-2.0 --include /usr/lib/x86_64-linux-gnu/glib-2.0/include",
    "freetype/freetype.h --include /usr/include/freetype2",
    "fontconfig/fontconfig.h",
    "cairo/cairo.h",
    "uv.h",
    "vulkan/vulkan.h",
    "wayland-client.h",
    "xkbcommon/xkbcommon.h",
    "ncurses.h",
    "readline/readline.h --include /usr/include",
    "expat.h",
    "lzma.h",
    "bzlib.h",
    "brotli/decode.h",
    "zstd.h",
    "archive.h",
    "archive_entry.h",
    "libssh2.h",
    "git2.h",
    "hiredis/hiredis.h",
    "event2/event.h",
    "sodium.h",
    "magic.h",
    "postgresql/libpq-fe.h",
    "jpeglib.h --define FILE=void --define size_t=__SIZE_TYPE__",
    "tiffio.h",
    "webp/decode.h",
    "gmp.h",
    "mpfr.h",
    "libusb-1.0/libusb.h",
    "GLFW/glfw3.h",
    "AL/al.h",
    "ogg/ogg.h",
    "vorbis/vorbisfile.h",
    "FLAC/stream_decoder.h",
    "opus/opus.h",
    "mosquitto.h",
    "microhttpd.h",
    "nghttp2/nghttp2.h",
    "cjson/cJSON.h",
    "jansson.h",
    "pcap/pcap.h",
    "seccomp.h",
    "yaml.h",
    "lmdb.h",
    "leveldb/c.h",
    "zip.h",
    "libavcodec/avcodec.h",
    "libavformat/avformat.h",
    "EGL/egl.h",
    "GL/gl.h",
    "GLES3/gl3.h",
    "alsa/asoundlib.h",
    "pulse/pulseaudio.h",
    "dbus/dbus.h --include /usr/include/dbus-1.0 --include /usr/lib/x86_64-linux-gnu/dbus-1.0/include",
    "systemd/sd-bus.h",
    "pcre2.h --define PCRE2_CODE_UNIT_WIDTH=8",
    "ffi.h",
    "gbm.h",
    "xf86drm.h --include /usr/include/libdrm",
    "pixman-1/pixman.h",
    "python3.12/Python.h --include /usr/include/python3.12",
    "gtk/gtk.h --include /usr/include/gtk-3.0 --include /usr/include/glib-2.0 --include /usr/lib/x86_64-linux-gnu/glib-2.0/include --include /usr/include/pango-1.0 --include /usr/include/harfbuzz --include /usr/include/cairo --include /usr/include/gdk-pixbuf-2.0 --include /usr/include/atk-1.0",
];

/// Whether C can spell a type that this reader has read.
fn is_known(header: &Header<'_>, ty: &Ty<'_>) -> bool {
    match &ty.kind {
        Kind::Pointer(of) | Kind::Array(of, _) => is_known(header, of),
        Kind::Func(sig) => {
            is_known(header, &sig.result)
                && sig.params.iter().all(|param| is_known(header, &param.ty))
        }
        Kind::Other(name) => {
            name.starts_with("__") || name.starts_with("_Float") || *name == "long double"
        }
        Kind::Record(id) => {
            !header.records[*id].tag.is_empty() || !spell(header, ty, "").contains('?')
        }
        Kind::Enum(id) => !header.enums[*id].tag.is_empty() || !spell(header, ty, "").contains('?'),
        _ => true,
    }
}

/// C that is only right if everything was read as the compiler reads it.
fn judge(line: &str, compiler: &str) -> Option<Result<String, String>> {
    let args = Args::read(
        format!("{line} --compiler {compiler}")
            .split_whitespace()
            .map(str::to_owned),
    )
    .unwrap();
    let (header, options) = (args.library.as_str(), &args.c);
    let head = include(header);
    let (compiler, text) = match compiler::include(header, &head, options) {
        Ok(found) => found,
        Err(problem) if problem.message.contains("there") => return None,
        Err(problem) => panic!("{line}: {problem}"),
    };
    let read = Tokens::read(&text);
    let tree = parse::parse(&read);
    let own = family::own_files(
        &tree,
        &read.within,
        &mut Sources::new(options.folder.clone()),
    );
    let mut out = head.clone();
    let mut count = 0;
    let mut same = |out: &mut String, ty: String, wanted: String, name: &str| {
        count += 1;
        _ = writeln!(
            out,
            "_Static_assert(__builtin_types_compatible_p({ty}, {wanted}), \"{name}\");"
        );
    };
    // A name that is a macro too means something else here.
    let hidden: HashSet<&str> = tree
        .macros
        .iter()
        .filter(|it| !it.is_function)
        .map(|it| it.name)
        .collect();
    for func in tree
        .funcs
        .iter()
        .filter(|it| !it.name.starts_with('_') && !hidden.contains(it.name))
    {
        let ty = Kind::Func(Box::new(func.sig.clone())).plain();
        if is_known(&tree, &ty) {
            same(
                &mut out,
                format!("__typeof__({})", func.name),
                spell(&tree, &ty, ""),
                func.name,
            );
        }
    }
    for (name, (ty, _)) in tree
        .typedefs
        .iter()
        .filter(|(name, _)| !hidden.contains(**name))
    {
        if is_known(&tree, ty) {
            same(&mut out, (*name).into(), spell(&tree, ty, ""), name);
        }
    }
    for it in tree.variables.iter().filter(|it| !hidden.contains(it.name)) {
        if is_known(&tree, &it.ty) {
            same(
                &mut out,
                format!("__typeof__({})", it.name),
                spell(&tree, &it.ty, ""),
                it.name,
            );
        }
    }
    for (id, record) in tree.records.iter().enumerate() {
        let ty = Kind::Record(id).plain();
        if !is_known(&tree, &ty) {
            continue;
        }
        let ty = spell(&tree, &ty, "");
        // One without a tag can be anonymous in another one, and then there is no way to say it.
        for field in record.fields.iter().flatten().filter(|field| {
            !field.is_bits && !field.name.is_empty() && !hidden.contains(field.name)
        }) {
            if is_known(&tree, &field.ty) {
                let given = format!("__typeof__((({ty} *)0)->{})", field.name);
                same(&mut out, given, spell(&tree, &field.ty, ""), field.name);
            }
        }
    }
    let mut unknown = Vec::new();
    for constant in tree.enums.iter().flat_map(|it| &it.constants) {
        match constant.value {
            Some(value) => {
                _ = writeln!(
                    out,
                    "_Static_assert({} == {}, \"{}\");",
                    constant.name,
                    number(value),
                    constant.name
                )
            }
            None => unknown.push(constant.name),
        }
    }
    let placed = placed(&tree.macros);
    let is_plain = |it: &&super::lexer::Macro<'_>| {
        !it.is_function
            && !it.value.is_empty()
            && own.contains(&it.at.file)
            && !placed.contains(it.name)
    };
    let names: Vec<&str> = tree
        .macros
        .iter()
        .filter(is_plain)
        .map(|it| it.name)
        .collect();
    let expanded = compiler.preprocess_macros(&with_marks(&head, names.iter().copied()), options);
    let expanded = Tokens::read(&expanded);
    let values = constants(&expanded, &tree, names.len());
    let mut computed = 0;
    for (name, value) in names.iter().zip(values) {
        let Some(value) = value else { continue };
        computed += 1;
        match value {
            Value::Int {
                value,
                is_unsigned,
                bits,
            } => {
                let ty = match (bits, is_unsigned) {
                    (32, false) => "int",
                    (32, true) => "unsigned",
                    (_, false) => "long long",
                    _ => "unsigned long long",
                };
                _ = writeln!(
                    out,
                    "_Static_assert(({name}) == {} && sizeof(+({name})) == sizeof({ty}), \"{name}\");",
                    number(value)
                );
                if value != 0 {
                    _ = writeln!(
                        out,
                        "_Static_assert((0 * ({name}) - 1 > 0) == {}, \"{name} has a sign\");",
                        u8::from(is_unsigned)
                    );
                }
            }
            Value::Float(value) => {
                _ = writeln!(
                    out,
                    "_Static_assert((double)({name}) == {value:e}, \"{name}\");"
                )
            }
            Value::Text(text) => {
                _ = writeln!(
                    out,
                    "_Static_assert(sizeof({name}) == sizeof(\"{text}\"), \"{name}\");"
                )
            }
            Value::Pointer { ty, value } => {
                _ = writeln!(
                    out,
                    "_Static_assert(__builtin_types_compatible_p(__typeof__({name}), {}), \"{name}\"); int is_{name}(void) {{ return ({name}) == (void *){value}; }}",
                    spell(&tree, &ty, "")
                )
            }
        }
    }
    let said = run(
        compiler.words(),
        &options
            .include
            .iter()
            .map(|it| it.display().to_string())
            .collect::<Vec<_>>(),
        &options.defines,
        &out,
    );
    let strange: Vec<String> = tree
        .unread
        .iter()
        .map(|it| {
            format!(
                "{}:{} {}",
                tree.files[it.at.file as usize], it.at.line, it.name
            )
        })
        .collect();
    let broken = tree.records.iter().filter(|it| it.is_broken).map(|it| {
        format!(
            "{}:{} {}",
            tree.files[it.at.file as usize], it.at.line, it.tag
        )
    });
    let strange: Vec<String> = strange.into_iter().chain(broken).collect();
    let summary = format!(
        "{line}: {} files of {}, {} functions, {count} types, {computed} of {} macros, unknown {unknown:?}, unread {strange:?}",
        own.len(),
        tree.files.len(),
        tree.funcs.len(),
        names.len()
    );
    Some(match said {
        Some(said) => Err(format!("{summary}\n{said}")),
        None if !strange.is_empty() => Err(summary),
        None => Ok(summary),
    })
}

fn number(value: i128) -> String {
    if value > i128::from(i64::MAX) {
        format!("{value}ull")
    } else if value == i128::from(i64::MIN) {
        format!("(-{}ll - 1)", i64::MAX)
    } else {
        format!("{value}ll")
    }
}

/// What a compiler says about a file, if it doesn't accept it.
fn run(compiler: &[String], include: &[String], defines: &[String], text: &str) -> Option<String> {
    let mut child = Command::new(&compiler[0])
        .args(&compiler[1..])
        .args(
            ["-fsyntax-only", "-w", "-ferror-limit=0", "-x", "c"]
                .iter()
                .filter(|it| !it.contains("limit") || compiler[0].contains("clang")),
        )
        .args(include.iter().map(|it| format!("-I{it}")))
        .args(defines.iter().map(|it| format!("-D{it}")))
        .arg("-")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (!output.status.success()).then(|| String::from_utf8_lossy(&output.stderr).into_owned())
}

/// Headers of the C library, which every system has in its own way.
const LIBRARY: &[&str] = &[
    "stdio.h",
    "stdlib.h",
    "string.h",
    "math.h",
    "time.h",
    "signal.h",
    "wchar.h",
    "locale.h",
    "inttypes.h",
    // Only for Windows.
    "windows.h",
    "winsock2.h",
    "d3d11.h",
    "shlobj.h",
];

#[test]
fn real_headers() {
    all(HEADERS, &["gcc", "clang"]);
}

/// Other sizes of `long`, of addresses and of `wchar_t`, and `char` without a sign.
#[test]
fn other_systems() {
    all(
        LIBRARY,
        &[
            "aarch64-linux-gnu-gcc",
            "arm-linux-gnueabihf-gcc",
            "x86_64-w64-mingw32-gcc",
        ],
    );
}

/// Judging all headers takes a minute, so this does it only for some of them. With `MOSAIC_BIND_HEADER=all` it takes all,
/// and with a part of a name in it those that have it.
fn all(headers: &[&str], compilers: &[&str]) {
    const USUAL: &[&str] = &[
        "sqlite3.h",
        "zlib.h",
        "SDL2/SDL.h",
        "stdlib.h",
        "math.h",
        "inttypes.h",
        "winsock2.h",
    ];
    let only = std::env::var("MOSAIC_BIND_HEADER").ok();
    let is_wanted = |line: &&&str| match only.as_deref() {
        None => USUAL
            .iter()
            .any(|name| line.split(' ').next() == Some(name)),
        Some(only) => only == "all" || line.contains(only),
    };
    let mut wrong = Vec::new();
    for line in headers.iter().filter(is_wanted) {
        for compiler in compilers {
            match judge(line, compiler) {
                None => eprintln!("{line} with {compiler}: skipped"),
                Some(Ok(summary)) => eprintln!("{compiler} {summary}"),
                Some(Err(said)) => wrong.push(format!("{compiler} {said}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
