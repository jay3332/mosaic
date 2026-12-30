//! What SVG drawings may cost, and how parts of them look that other programs write.
#![cfg(feature = "svg")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use mosaic_image::{Error, Format, Options, Pixels, decode};

/// Counts what each thread has allocated.
struct Counting;

thread_local! {
    static CURRENT: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

fn count(change: isize) {
    CURRENT.set(CURRENT.get() + change);
    PEAK.set(PEAK.get().max(CURRENT.get()));
}

// SAFETY: Everything is passed on to the allocator of the system. Counting does not allocate, as the thread-local
// numbers are constants at the start and need no destructor.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        // SAFETY: The caller promises what `System` needs.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        // SAFETY: The caller promises what `System` needs, and `at` came from it.
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The most memory that decoding has at once.
fn peak(file: &str, options: Options) -> (Result<Pixels, Error>, usize) {
    let before = CURRENT.get();
    PEAK.set(before);
    let result = decode(file.as_bytes(), options);
    (result, (PEAK.get() - before) as usize)
}

fn svg(size: usize, content: &str) -> String {
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}'>{content}</svg>"
    )
}

fn at(target: (u32, u32)) -> Options {
    Options {
        target: Some(target),
        ..Options::default()
    }
}

/// Groups with the numbers up to `levels`, of which each draws the one before it ten times.
fn nested(levels: usize, inside: &str) -> String {
    let mut text = format!("<defs><g id='g0'>{inside}</g>");
    for i in 1..=levels {
        let uses = format!("<use href='#g{}'/>", i - 1).repeat(10);
        text += &format!("<g id='g{i}'>{uses}</g>");
    }
    text + "</defs>"
}

#[test]
fn everything_that_takes_time_is_counted() {
    let uses = "<use href='#a'/>".repeat(5000);
    for (what, size, content) in [
        (
            "bounds of groups that are empty",
            100,
            nested(8, "")
                + "<clipPath id='c' clipPathUnits='objectBoundingBox'/><use clip-path='url(#c)' href='#g8'/>",
        ),
        (
            "rules that share many properties",
            100,
            format!(
                "<style>{}*{{{}}}</style><g/>",
                "*,".repeat(20_000),
                "x:y;".repeat(10_000)
            ),
        ),
        (
            "many classes",
            100,
            format!(
                "<style>{}{{}}</style><g class='{}a'/>",
                ".a".repeat(20_000),
                "b ".repeat(20_000)
            ),
        ),
        (
            "a long style",
            100,
            format!("<g id='a' style='{}'/>{uses}", "x:y;".repeat(20_000)),
        ),
        (
            "colors without a value",
            100,
            format!("<g id='a' style='{}'/>{uses}", "fill:x;".repeat(4_000)),
        ),
        (
            "path data without lines",
            100,
            format!("<path id='a' d='{}'/>{uses}", "M0 0".repeat(20_000)),
        ),
        (
            "unknown elements",
            100,
            format!("<g id='a'>{}</g>{uses}", "<b/>".repeat(20_000)),
        ),
        (
            "layers with two pixels",
            1000,
            nested(
                3,
                "<g opacity='.5'><path d='M0 0h1v1z'/><path d='M999 999h1v1z'/></g>",
            ) + "<use href='#g3'/>",
        ),
        (
            "dashes that nobody sees",
            10,
            format!("<path id='a' d='M0 0H400' stroke='red' stroke-dasharray='0 .01'/>{uses}"),
        ),
        (
            "flat lines",
            2000,
            format!(
                "<path id='a' d='M0 0{}'/>{uses}",
                "l2000 1-2000-1".repeat(100)
            ),
        ),
    ] {
        let result = decode(svg(size, &content).as_bytes(), Options::default());
        assert!(matches!(result, Err(Error::Unsupported(_))), "{what}");
    }
}

#[test]
fn ordinary_drawings_can_be_large() {
    let hills: String = (0..16)
        .map(|i| {
            let (a, b) = (20 + 7 * i, 60 + 8 * i);
            format!("<path d='M0 {a}C96 {i} 288 {b} 384 {a}V216H0z' fill='#4{i:x}8'/>")
        })
        .collect();
    let hills = format!("<svg viewBox='0 0 384 216'>{hills}</svg>");
    assert!(decode(hills.as_bytes(), at((3840, 2160))).is_ok());

    let roads: String = (0..60)
        .map(|i| {
            format!(
                "<path d='M0 {i}C100 {} 300 {} 400 {}'/>",
                400 - i,
                9 * i,
                390 - 6 * i
            )
        })
        .collect();
    let roads =
        format!("<svg viewBox='0 0 400 400'><g fill='none' stroke='#888'>{roads}</g></svg>");
    assert!(decode(roads.as_bytes(), at((3000, 3000))).is_ok());
}

#[test]
fn small_pictures_take_little_memory() {
    let dots = "stroke='red' stroke-width='90000' stroke-linecap='round'";
    let clips: String = (0..40)
        .map(|i| {
            let area = "d='M0 0h999v999h-999z'";
            format!(
                "<clipPath id='c{i}'><path {area}/><path clip-path='url(#c{})' {area}/></clipPath>",
                i + 1
            )
        })
        .collect();
    // Each with the size of the picture, and how many bytes the largest canvas and the file can explain.
    for (what, size, content) in [
        (
            "dots",
            10,
            format!("<path d='M0 0{}' {dots}/>", "z".repeat(100_000)),
        ),
        (
            "dots from dashes",
            10,
            format!("<path d='M0 0H400' {dots} stroke-dasharray='0 .01'/>"),
        ),
        (
            "curves",
            10,
            format!("<path d='M0 0T{}'/>", "1e9 1 ".repeat(20_000)),
        ),
        (
            "nested dashes",
            10,
            format!(
                "<g stroke-dasharray='{}'>{}{}</g>",
                "1 ".repeat(50_000),
                "<g>".repeat(100),
                "</g>".repeat(100)
            ),
        ),
        (
            "nested clips",
            1000,
            clips + "<path clip-path='url(#c0)' d='M0 0h1v1z'/>",
        ),
    ] {
        let file = svg(size, &content);
        let options = Options {
            max_pixels: 1_000_000,
            ..Options::default()
        };
        let (_, memory) = peak(&file, options);
        let limit = 16 * 1_000_000 + 60 * file.len() + 2_000_000;
        assert!(memory < limit, "{what}: {memory} and not {limit}");
    }
}

#[test]
fn long_strokes_look_like_short_ones() {
    // So many round ends that they don't fit into memory at once.
    let line = |dashes: &str| {
        let content = format!(
            "<path d='M20 50H80' stroke='red' stroke-width='20' stroke-linecap='round' {dashes}/>"
        );
        decode(svg(100, &content).as_bytes(), Options::default()).unwrap()
    };
    let (whole, dashed) = (line(""), line("stroke-dasharray='0 .01'"));
    let covered =
        |pixels: &Pixels| -> Vec<u8> { pixels.data.iter().skip(3).step_by(4).copied().collect() };
    for (i, (a, b)) in covered(&whole)
        .into_iter()
        .zip(covered(&dashed))
        .enumerate()
    {
        // Pixels at the edge are covered a bit by many ends, which adds up.
        assert!(a.abs_diff(b) < 8 || (1..255).contains(&a), "{i}: {a} {b}");
    }
}

/// Checks the colors at some places of a drawing with 100 x 100 pixels.
fn check(file: &str, places: &[((usize, usize), [u8; 4])]) {
    let pixels = decode(file.as_bytes(), Options::default()).unwrap();
    for ((x, y), color) in places {
        let pixel = pixels.data.as_chunks().0[y * 100 + x];
        assert_eq!(pixel, *color, "at {x} {y} in {file}");
    }
}

const NONE: [u8; 4] = [0; 4];
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

#[test]
fn definitions_take_over_what_is_around_them() {
    let ring = "M10 10H90V90H10zM30 30H70V70H30z";
    let all = "d='M0 0h100v100H0z'";
    let hole = [((20, 20), RED), ((50, 50), NONE)];
    // Some programs set the rule for the whole file.
    check(
        &format!(
            "<svg width='100' height='100' style='clip-rule:evenodd'>\
             <clipPath id='c'><path d='{ring}'/></clipPath><path fill='red' clip-path='url(#c)' {all}/></svg>"
        ),
        &hole,
    );
    // Others set it for the group around a mask.
    check(
        &svg(
            100,
            &format!(
                "<defs><path id='a' d='{ring}'/></defs><g fill-rule='evenodd'>\
                 <mask id='m' fill='#fff'><use href='#a'/></mask><path fill='red' mask='url(#m)' {all}/></g>"
            ),
        ),
        &hole,
    );
    check(
        &svg(
            100,
            &format!(
                "<linearGradient id='g' color='red'><stop stop-color='currentColor'/></linearGradient>\
                 <path color='blue' fill='url(#g)' {all}/>"
            ),
        ),
        &[((50, 50), RED)],
    );
}

#[test]
fn inherit_means_the_parent() {
    check(
        &svg(
            100,
            "<g fill='red'><path fill='blue' style='fill:inherit' d='M0 0h50v99H0z'/>\
             <path style='fill:blue!important' d='M50 0h50v99H50z'/></g>",
        ),
        &[((20, 20), RED), ((70, 20), BLUE)],
    );
}

#[test]
fn the_first_element_applies_to_the_whole_picture() {
    let draw = |attributes: &str, places: &[((usize, usize), [u8; 4])]| {
        let start = "<svg width='100' height='100' viewBox='0 0 10 10'";
        let inside = "<clipPath id='c'><path d='M0 0h50v100H0z'/></clipPath><path fill='red' d='M1 1h3v8H1z'/>";
        check(&format!("{start} {attributes}>{inside}</svg>"), places);
    };
    draw("opacity='.2'", &[((20, 50), [51, 0, 0, 51])]);
    // Around the middle, in units of the picture and not of the view box.
    draw(
        "transform='rotate(180)'",
        &[((20, 50), NONE), ((80, 50), RED)],
    );
    draw(
        "style='transform:translate(50px, 0)'",
        &[((20, 50), NONE), ((65, 50), RED)],
    );
    draw(
        "style='transform:scale(.5);transform-origin:left 0'",
        &[((10, 20), RED), ((20, 70), NONE)],
    );
    draw(
        "clip-path='url(#c)' transform='translate(20)'",
        &[((45, 50), RED), ((65, 50), NONE)],
    );
    // The background fills the picture, whatever happens to the rest.
    draw(
        "style='background: blue none; opacity:0'",
        &[((20, 50), BLUE), ((99, 99), BLUE)],
    );
    draw(
        "style='background-color:blue;transform:scale(0)'",
        &[((20, 50), BLUE), ((0, 0), BLUE)],
    );
    draw("background='blue'", &[((80, 50), NONE)]);
}

#[test]
fn transforms_have_an_origin() {
    check(
        &svg(
            100,
            "<path fill='red' style='transform:scale(-1,1);transform-origin:center' d='M0 0h20v100H0z'/>\
             <path fill='blue' transform-origin='30 100%' transform='scale(1 .5)' d='M30 0h20v100H30z'/>",
        ),
        &[
            ((10, 50), NONE),
            ((90, 50), RED),
            ((40, 20), NONE),
            ((40, 80), BLUE),
        ],
    );
}

#[test]
fn files_can_start_in_many_ways() {
    let namespace = "http://www.w3.org/2000/svg";
    let shape = "<path fill='red' d='M0 0h50v99H0z'/>";
    let plain = format!("<svg xmlns='{namespace}' width='100' height='100'>{shape}</svg>");
    let places = [((20, 50), RED), ((70, 50), NONE)];
    let comment = format!("<!-- {} -->", "Made with care. ".repeat(500));
    check(&format!("{comment}\n{plain}"), &places);
    check(
        &format!(
            "\u{feff}<?xml version='1.0'?>{comment}<!DOCTYPE svg [\n{comment}<!ELEMENT a ANY> ] >{plain}"
        ),
        &places,
    );
    check(
        &format!(
            "<ns0:svg xmlns:ns0='{namespace}' xmlns:ns1='http://www.w3.org/1999/xlink' width='100' height='100'>\
             <ns0:defs><ns0:path id='a' fill='red' d='M0 0h50v99H0z'/><other:path d='M0 0h99v99H0z'/></ns0:defs>\
             <ns0:use ns1:href='#a'/></ns0:svg>"
        ),
        &places,
    );

    let text = format!("\u{feff}<?xml version='1.0' encoding='UTF-16'?><!-- \u{1f58c} -->{plain}");
    for to_bytes in [u16::to_le_bytes, u16::to_be_bytes] {
        let mut file: Vec<u8> = text.encode_utf16().flat_map(to_bytes).collect();
        // Half a character at the end does no harm.
        file.push(0);
        assert_eq!(mosaic_image::probe(&file).unwrap().width, 100);
        let pixels = decode(&file, Options::default()).unwrap();
        assert_eq!(
            pixels,
            decode(plain.as_bytes(), Options::default()).unwrap()
        );
    }

    for text in [
        "<html><svg/></html>",
        "<svgx/>",
        "<!-- <svg/>",
        "<!DOCTYPE svg [ <svg/>",
        "svg",
        "<",
        "\u{feff}",
    ] {
        assert_eq!(Format::detect(text.as_bytes()), None, "{text}");
    }
}

#[test]
fn declared_entities_are_replaced() {
    // Like design programs write it.
    let file = "<?xml version='1.0'?><!DOCTYPE svg PUBLIC '-//W3C//DTD SVG 1.1//EN' 'svg11.dtd' [\n\
                <!ENTITY ns_svg 'http://www.w3.org/2000/svg'>\n<!ENTITY st0 'fill:#f00;'>\n]>\
                <svg xmlns='&ns_svg;' width='100' height='100'><style>.a{&st0;}</style>\
                <path style='&st0;' d='M0 0h30v99H0z'/><path class='a' d='M50 0h30v99H50z'/></svg>";
    check(file, &[((20, 50), RED), ((40, 50), NONE), ((60, 50), RED)]);
}

#[test]
fn declarations_stay_small() {
    let start = std::time::Instant::now();
    // A billion laughs: what looks like an entity in the value of another one stays as it is.
    let laughs: String = (1..10)
        .map(|i| {
            let ten = format!("&a{};", i - 1).repeat(10);
            format!("<!ENTITY a{i} '{ten}'>")
        })
        .collect();
    let empty: String = (0..100_000).map(|i| format!("<!ENTITY a{i} ''>")).collect();
    for (what, types) in [
        (
            "laughs",
            format!("<!DOCTYPE svg [<!ENTITY a0 'ha'>{laughs}]>"),
        ),
        (
            "many types",
            format!("<!DOCTYPE svg [{empty}]>{}", "<!x[]>".repeat(100_000)),
        ),
    ] {
        let shape = "<g class='&a9;'><path fill='red' d='M0 0h9v9H0z'/></g>";
        let file = types + &svg(9, shape);
        let (made, memory) = peak(&file, Options::default());
        assert_eq!(made.unwrap().data[..4], RED, "{what}");
        let limit = 60 * file.len() + 2_000_000;
        assert!(memory < limit, "{what}: {memory} and not {limit}");
    }
    let time = start.elapsed();
    assert!(time.as_secs() < 10, "{time:?}");
}

#[test]
fn corners_are_round_only_with_two_radii() {
    let corner = (12, 12);
    for (radii, color) in [
        ("rx='20' ry='0'", RED),
        ("rx='0' ry='20'", RED),
        ("rx='-5' ry='-5'", RED),
        ("rx='20'", NONE),
        ("rx='20' ry='-5'", NONE),
        ("rx='-5' ry='20'", NONE),
    ] {
        let rect = format!("<rect x='10' y='10' width='80' height='80' fill='red' {radii}/>");
        check(&svg(100, &rect), &[(corner, color), ((50, 11), RED)]);
    }
}

#[test]
fn a_switch_draws_what_fits() {
    let shape = |color| format!("<path fill='{color}' d='M0 0h99v99H0z'/>");
    let (red, blue) = (shape("red"), shape("blue"));
    for content in [
        format!("<defs><g id='r'>{red}</g></defs><switch><use href='#r'/><g>{blue}</g></switch>"),
        format!("<switch><title/><svg>{red}</svg><g>{blue}</g></switch>"),
        format!("<switch><a>{red}</a><g>{blue}</g></switch>"),
        format!("<switch><g systemLanguage='de'>{blue}</g><g>{red}</g></switch>"),
        format!("<switch><g systemLanguage=''>{blue}</g><g systemLanguage='de'>{red}</g></switch>"),
        format!("<switch><g requiredExtensions='x'>{blue}</g><text/><g>{red}</g></switch>"),
        format!("<switch><foreignObject requiredExtensions='x'/><g>{red}</g></switch>"),
    ] {
        check(&svg(100, &content), &[((50, 50), RED)]);
    }
}

#[test]
fn bounds_are_those_of_what_is_drawn() {
    // The left half of the bounds stays.
    let start = "<clipPath id='c' clipPathUnits='objectBoundingBox'><path d='M0 0h.5v1H0z'/></clipPath>\
                 <symbol id='s' viewBox='0 0 10 10'><path fill='red' d='M0 0h10v10H0z'/></symbol>\
                 <g fill='red' clip-path='url(#c)'>";
    let shape = "<path d='M20 20h40v40H20z'/>";
    let large = "<path d='M0 0h500v500H0z'/>";
    let half = [((30, 50), RED), ((50, 50), NONE), ((15, 50), NONE)];
    for content in [
        shape.to_string(),
        format!("{shape}<defs>{large}</defs><symbol>{large}</symbol>"),
        format!("{shape}<clipPath>{large}</clipPath><mask>{large}</mask>"),
        format!("{shape}<g display='none'>{large}</g><g style='display:none'>{large}</g>"),
        format!("<switch>{shape}{large}</switch>"),
        "<path style='transform:translate(10px,10px)' d='M10 10h40v40H10z'/>".to_string(),
        "<use href='#s' x='20' y='20' width='40' height='40'/>".to_string(),
        "<svg x='20' y='20' width='40' height='40' viewBox='0 0 4 4'><path d='M0 0h4v4H0z'/></svg>"
            .to_string(),
    ] {
        check(&svg(100, &format!("{start}{content}</g>")), &half);
    }
}

#[test]
fn strokes_can_have_their_own_units() {
    let line = "<path stroke='red' d='M0 50h100'";
    check(
        &svg(
            100,
            &format!(
                "{line} stroke-width='20' pathLength='4' stroke-dasharray='1' stroke-dashoffset='1'/>"
            ),
        ),
        &[
            ((10, 50), NONE),
            ((40, 50), RED),
            ((60, 50), NONE),
            ((90, 50), RED),
        ],
    );
    // A path without a length has a dash without an end.
    check(
        &svg(
            100,
            &format!("{line} stroke-width='20' pathLength='0' stroke-dasharray='5'/>"),
        ),
        &[((7, 50), RED), ((50, 50), RED)],
    );
    let file = "<svg width='100' height='100' viewBox='0 0 1 1'>\
                <path vector-effect='non-scaling-stroke' stroke='red' stroke-width='20' stroke-dasharray='50' d='M0 .5h1'/></svg>";
    let places = [((25, 42), RED), ((25, 38), NONE), ((75, 50), NONE)];
    check(file, &places);
    // Larger pictures of it look the same.
    let options = Options {
        target: Some((200, 200)),
        ..Options::default()
    };
    let large = decode(file.as_bytes(), options).unwrap();
    for ((x, y), color) in places {
        assert_eq!(large.data.as_chunks().0[2 * y * 200 + 2 * x], color);
    }
}

#[test]
fn paints_have_fallbacks() {
    let gradient = "<linearGradient id='g'><stop stop-color='blue'/></linearGradient>";
    check(
        &svg(
            100,
            &format!(
                "{gradient}<path stroke='url(#g) red' stroke-width='20' d='M0 20h100'/>\
                 <path stroke='url(#g)' stroke-width='20' d='M0 50h100'/>\
                 <path fill='var(--a, var(--b , rgb(255, 0, 0)))' d='M0 70h100v30H0z'/>"
            ),
        ),
        &[((50, 20), RED), ((50, 50), NONE), ((50, 80), RED)],
    );
}
