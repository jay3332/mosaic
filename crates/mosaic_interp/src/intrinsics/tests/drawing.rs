//! `draw` and `layout` with values of programs, on a real scene.

use std::rc::Rc;
use std::slice::from_ref;

use mosaic_abi::{Extent, NodeKind, PropId};
use mosaic_paint::{Cap, Join, Path, Pixmap, Point as PathPoint, Renderer};
use mosaic_scene::{
    ArrangeCx, Canvas, EventData, FillRule, Font, Host, Input, NodeId, Paint, Point, Rect, Scene,
    Size, Stop, Str, Stroke, StyleDef, StyleValue,
};

use super::*;
use crate::value::{ChildHandle, Handle, Image};

fn no_library() -> Library {
    Library::new(Builder::new().finish())
}

/// Calls a function that the scene lends something to.
fn call_with<'a>(
    library: &'a mut Library,
    outside: Outside<'a>,
    name: &str,
    args: Vec<Value>,
) -> Result<Value, Trap> {
    let Some(Intrinsic::Now(run)) = find(name) else {
        panic!("no function {name}")
    };
    let runtime = &mut library.runtime;
    let mut args = args;
    run(
        &mut Cx {
            runtime,
            outside,
            scope: None,
            func: FuncId(0),
            span: Span::default(),
        },
        &mut args,
    )
}

type Drawing<'f> = &'f mut dyn FnMut(&mut Canvas<'_>);
type Arranging<'f> = &'f mut dyn FnMut(&mut ArrangeCx<'_>, &mut Library) -> Size;

struct World<'f> {
    library: Library,
    draw: Option<Drawing<'f>>,
    arrange: Option<Arranging<'f>>,
}

impl Host for World<'_> {
    fn event(&mut self, _: &mut Scene, _: NodeId, _: mosaic_abi::EventId, _: &EventData) -> bool {
        false
    }
    fn arrange(&mut self, cx: &mut ArrangeCx<'_>, _: NodeId, _: Size) -> Size {
        self.arrange.as_mut().unwrap()(cx, &mut self.library)
    }
    fn draw(&mut self, _: NodeId, canvas: &mut Canvas<'_>, _: Size) {
        self.draw.as_mut().unwrap()(canvas);
    }
    fn resized(&mut self, _: &mut Scene, _: NodeId, _: usize, _: Size) {}
    fn items(&mut self, _: &mut Scene, _: NodeId, _: &[std::ops::Range<u32>]) {}
    fn settle(&mut self, _: &mut Scene, _: f64) {}
    fn mounted(&mut self, _: &mut Scene, _: f64) {}
    fn wake_at(&self) -> Option<f64> {
        None
    }
}

fn window(host: &mut dyn Host) -> Scene {
    let mut scene = Scene::new(mosaic_text::FontDb::bundled());
    scene.input(
        Input::Resize {
            size: Size::new(120.0, 80.0),
            scale: 1.0,
            insets: [0.0; 4],
        },
        host,
    );
    scene
}

fn add(scene: &mut Scene, parent: NodeId, kind: NodeKind, size: Option<[f32; 2]>) -> NodeId {
    let sides = [PropId::Width, PropId::Height]
        .into_iter()
        .zip(size.into_iter().flatten());
    let base = sides
        .map(|(prop, px)| {
            (
                prop,
                StyleValue::Const(mosaic_scene::Value::Extent(Extent::Px(px))),
            )
        })
        .collect();
    let style = scene.define_style(StyleDef {
        base,
        rules: Vec::new(),
    });
    let node = scene.create(kind, style);
    scene.insert(parent, node, None);
    node
}

/// What a `draw` paints.
fn picture(draw: Drawing<'_>) -> Pixmap {
    let mut host = World {
        library: no_library(),
        draw: Some(draw),
        arrange: None,
    };
    let mut scene = window(&mut host);
    let root = scene.root();
    add(&mut scene, root, NodeKind::Canvas, Some([120.0, 80.0]));
    scene.frame(0.0, &mut host);
    let mut pixels = Pixmap::new(120, 80);
    let area = pixels.bounds();
    scene.paint(&mut Renderer::new().paint(&mut pixels, area), area);
    pixels
}

const INK: u32 = 0x2040_c0ff;

#[test]
fn every_step_of_a_canvas() {
    let floats = |parts: &[f64]| -> Value {
        match *parts {
            [a, b] => Value::structure([a.into(), b.into()]),
            [a, b, c, d] => Value::structure([a, b, c, d].map(Value::Float)),
            _ => unreachable!(),
        }
    };
    let pen = Value::structure([
        4.0.into(),
        Value::Color(INK),
        Value::Enum(1, Fields::default()),
        Value::Enum(2, Fields::default()),
        vec![6.0.into(), 5.0.into()].into(),
        3.0.into(),
    ]);
    let scene_pen = || Stroke {
        width: 4.0,
        color: INK,
        cap: Cap::Round,
        join: Join::Bevel,
        dash: vec![6.0, 5.0],
        dash_offset: 3.0,
    };
    let stops = || {
        Value::list(vec![
            Value::structure([Value::Color(0xff00_00ff), 0.25.into()]),
            Value::structure([Value::Color(INK), 1.0.into()]),
        ])
    };
    let scene_stops = || {
        vec![
            Stop {
                color: 0xff00_00ff,
                at: 0.25,
            },
            Stop {
                color: INK,
                at: 1.0,
            },
        ]
    };
    let case = |n: u32, parts: Vec<Value>| Value::Enum(n, parts.into());
    let font = Value::structure([
        "sans".into(),
        20.0.into(),
        24.0.into(),
        Value::Int(700),
        1.0.into(),
        true.into(),
        false.into(),
        false.into(),
    ]);
    let scene_font = || Font {
        family: Str::new("sans"),
        size: 20.0,
        line: 24.0,
        weight: 700,
        tracking: 1.0,
        words: 0.0,
        italic: true,
        tabular: false,
        ligatures: false,
    };
    let commands = vec![
        case(0, vec![floats(&[10.0, 10.0])]),
        case(1, vec![floats(&[60.0, 15.0])]),
        case(2, vec![floats(&[90.0, 20.0]), floats(&[70.0, 60.0])]),
        case(
            3,
            vec![
                floats(&[60.0, 90.0]),
                floats(&[20.0, 70.0]),
                floats(&[15.0, 40.0]),
            ],
        ),
        case(4, vec![]),
    ];
    let shape = Value::structure([commands.into()]);
    let scene_shape = || {
        let p = PathPoint::new;
        let mut path = Path::new();
        path.move_to(p(10.0, 10.0));
        path.line_to(p(60.0, 15.0));
        path.quad_to(p(90.0, 20.0), p(70.0, 60.0));
        path.cubic_to(p(60.0, 90.0), p(20.0, 70.0), p(15.0, 40.0));
        path.close();
        path
    };
    let at = floats(&[50.0, 40.0]);
    let area = floats(&[10.0, 20.0, 60.0, 30.0]);
    let (center, rect) = (Point::new(50.0, 40.0), Rect::new(10.0, 20.0, 60.0, 30.0));
    let solid = |color: u32| case(0, vec![Value::Color(color)]);
    let whole = floats(&[0.0, 0.0, 120.0, 80.0]);
    let fill_all =
        |c: &mut Canvas<'_>| c.fill_rect(Rect::new(0.0, 0.0, 120.0, 80.0), &Paint::Solid(INK), 0.0);

    type Steps = Vec<(&'static str, Vec<Value>)>;
    type Direct<'f> = Box<dyn Fn(&mut Canvas<'_>) + 'f>;
    let painted = || ("fill_rect", vec![whole.clone(), solid(INK), 0.0.into()]);
    let cases: Vec<(Steps, Direct<'_>)> = vec![
        (
            vec![(
                "fill_rect",
                vec![
                    area.clone(),
                    case(1, vec![30.0.into(), stops()]),
                    8.0.into(),
                ],
            )],
            Box::new(|c| {
                c.fill_rect(
                    rect,
                    &Paint::Linear {
                        angle: 30.0,
                        stops: scene_stops(),
                    },
                    8.0,
                )
            }),
        ),
        (
            vec![("stroke_rect", vec![area.clone(), pen.clone(), 8.0.into()])],
            Box::new(|c| c.stroke_rect(rect, scene_pen(), 8.0)),
        ),
        (
            vec![(
                "fill_circle",
                vec![
                    at.clone(),
                    25.0.into(),
                    case(2, vec![0.5.into(), 0.25.into(), 0.75.into(), stops()]),
                ],
            )],
            Box::new(|c| {
                c.fill_circle(
                    center,
                    25.0,
                    &Paint::Radial {
                        x: 0.5,
                        y: 0.25,
                        radius: 0.75,
                        stops: scene_stops(),
                    },
                )
            }),
        ),
        (
            vec![("stroke_circle", vec![at.clone(), 25.0.into(), pen.clone()])],
            Box::new(|c| c.stroke_circle(center, 25.0, scene_pen())),
        ),
        (
            vec![(
                "line",
                vec![at.clone(), floats(&[100.0, 10.0]), pen.clone()],
            )],
            Box::new(|c| c.line(center, Point::new(100.0, 10.0), scene_pen())),
        ),
        (
            vec![(
                "arc",
                vec![
                    at.clone(),
                    25.0.into(),
                    30.0.into(),
                    200.0.into(),
                    pen.clone(),
                ],
            )],
            Box::new(|c| c.arc(center, 25.0, 30.0, 200.0, scene_pen())),
        ),
        (
            vec![(
                "fill_path",
                vec![
                    shape.clone(),
                    case(3, vec![0.5.into(), 0.25.into(), 90.0.into(), stops()]),
                    case(1, vec![]),
                ],
            )],
            Box::new(|c| {
                c.fill_path(
                    scene_shape(),
                    &Paint::Conic {
                        x: 0.5,
                        y: 0.25,
                        angle: 90.0,
                        stops: scene_stops(),
                    },
                    FillRule::EvenOdd,
                )
            }),
        ),
        (
            vec![
                ("clip_path", vec![shape.clone(), case(1, vec![])]),
                painted(),
            ],
            Box::new(|c| {
                c.clip_path(scene_shape(), FillRule::EvenOdd);
                fill_all(c);
            }),
        ),
        (
            vec![("stroke_path", vec![shape.clone(), pen.clone()])],
            Box::new(|c| c.stroke_path(scene_shape(), scene_pen())),
        ),
        (
            vec![(
                "text",
                vec![
                    "Ag".into(),
                    at.clone(),
                    font.clone(),
                    Value::Color(INK),
                    case(1, vec![]),
                ],
            )],
            Box::new(|c| {
                let align = mosaic_abi::TextAlign::from_u8(1).unwrap();
                c.text(&Str::new("Ag"), center, &Rc::new(scene_font()), INK, align);
            }),
        ),
        (
            vec![("clip_rect", vec![area.clone(), 8.0.into()]), painted()],
            Box::new(|c| {
                c.clip(rect, 8.0);
                fill_all(c);
            }),
        ),
        (
            vec![
                ("save", vec![]),
                ("translate", vec![at.clone()]),
                ("rotate", vec![30.0.into()]),
                ("scale", vec![0.25.into()]),
                painted(),
                ("restore", vec![]),
                ("line", vec![at.clone(), floats(&[0.0, 0.0]), pen.clone()]),
            ],
            Box::new(|c| {
                c.save();
                c.translate(center);
                c.rotate(30.0);
                c.scale(0.25);
                fill_all(c);
                c.restore();
                c.line(center, Point::new(0.0, 0.0), scene_pen());
            }),
        ),
    ];
    let nothing = picture(&mut |_| {});
    for (steps, direct) in &cases {
        let mut library = no_library();
        let found = picture(&mut |canvas| {
            for (name, args) in steps {
                let args = [vec![Value::Handle(Rc::new(Handle::Canvas))], args.clone()].concat();
                let result = call_with(
                    &mut library,
                    Outside::Canvas(canvas),
                    &format!("canvas.{name}"),
                    args,
                );
                assert_eq!(result, Ok(Value::Void));
            }
        });
        assert!(found != nothing, "{} paints nothing", steps[0].0);
        assert!(
            found == picture(&mut |canvas| direct(canvas)),
            "{}",
            steps[0].0
        );
    }
    let covered: Vec<_> = cases
        .iter()
        .flat_map(|(steps, _)| steps)
        .map(|(name, _)| *name)
        .collect();
    let drawing = TABLES
        .iter()
        .copied()
        .flatten()
        .filter_map(|(name, _)| name.strip_prefix("canvas."));
    let missing: Vec<_> = drawing
        .filter(|name| !covered.contains(name) && !["image", "measure", "sprites"].contains(name))
        .collect();
    assert!(missing.is_empty(), "never called: {missing:?}");

    let mut library = no_library();
    picture(&mut |canvas| {
        let args = vec![
            Value::Handle(Rc::new(Handle::Canvas)),
            "Ag".into(),
            font.clone(),
        ];
        let width = call_with(
            &mut library,
            Outside::Canvas(canvas),
            "canvas.measure",
            args,
        );
        assert_eq!(
            width,
            Ok(f64::from(canvas.measure("Ag", &scene_font())).into())
        );
        assert!(canvas.measure("Ag", &scene_font()) > 10.0);
    });
}

#[test]
fn pictures_have_numbers() {
    let mut library = no_library();
    let picture_of = |name: &str| Value::Image(Rc::new(Image::Url(Str::new(name))));
    picture(&mut |canvas| {
        for name in ["a", "b", "a"] {
            let rect = Value::structure([0.0, 0.0, 10.0, 10.0].map(Value::Float));
            let args = vec![
                Value::Handle(Rc::new(Handle::Canvas)),
                picture_of(name),
                rect,
            ];
            call_with(&mut library, Outside::Canvas(canvas), "canvas.image", args).unwrap();
        }
    });
    let images = library.runtime.images();
    let known = |n: u32| images.get(mosaic_scene::ImageRef(n)).cloned();
    assert_eq!(known(1).map(Value::Image), Some(picture_of("a")));
    assert_eq!(known(2).map(Value::Image), Some(picture_of("b")));
    assert_eq!(known(3).map(Value::Image), None);
}

#[test]
fn what_is_behind_only_while_an_effect_paints() {
    let at = Value::structure([0.0, 0.0].map(Value::Float));
    let args = vec![Value::Handle(Rc::new(Handle::Behind)), at];
    let behind = mosaic_paint::Backdrop::NONE;
    let color = call_with(
        &mut no_library(),
        Outside::Pixel(&behind, &[]),
        "layer.at",
        args.clone(),
    );
    assert_eq!(color, Ok(Value::Color(0)));
    let nothing = call_with(&mut no_library(), Outside::Nothing, "layer.at", args);
    assert_eq!(stop(nothing), Code::Unsupported);
}

#[test]
fn a_canvas_only_while_it_paints() {
    let handle = Value::Handle(Rc::new(Handle::Canvas));
    let result = call_with(
        &mut no_library(),
        Outside::Nothing,
        "canvas.save",
        vec![handle],
    );
    assert_eq!(stop(result), Code::Unsupported);
}

#[test]
fn children_of_a_layout() {
    let child = |index| {
        Value::Handle(Rc::new(Handle::Child(ChildHandle {
            index,
            size: Default::default(),
        })))
    };
    let mut calls = 0;
    let mut arrange = |children: &mut ArrangeCx<'_>, library: &mut Library| {
        calls += 1;
        let mut call = |name: &str, args: &[Value]| {
            call_with(
                library,
                Outside::Children(children),
                &format!("child.{name}"),
                args.to_vec(),
            )
            .unwrap()
        };
        let (a, b) = (child(0), child(1));
        assert_eq!(call("natural_width", from_ref(&a)), 30.0.into());
        assert_eq!(
            call("measure", &[a.clone(), Value::None]),
            Value::structure([30.0.into(), 10.0.into()])
        );
        assert_eq!(
            call("measure", &[b.clone(), 50.0.into()]),
            Value::structure([50.0.into(), 20.0.into()])
        );
        call(
            "place",
            &[a.clone(), 5.0.into(), 6.0.into(), Value::None, Value::None],
        );
        call(
            "place",
            &[b.clone(), 40.0.into(), 8.0.into(), 44.0.into(), 33.0.into()],
        );
        assert_eq!(
            (call("width", from_ref(&a)), call("height", &[a])),
            (30.0.into(), 10.0.into())
        );
        assert_eq!(
            (call("width", from_ref(&b)), call("height", &[b])),
            (44.0.into(), 33.0.into())
        );
        Size::new(100.0, 50.0)
    };
    let mut host = World {
        library: no_library(),
        draw: None,
        arrange: Some(&mut arrange),
    };
    let mut scene = window(&mut host);
    let root = scene.root();
    let layout = add(&mut scene, root, NodeKind::Custom, None);
    let a = add(&mut scene, layout, NodeKind::Box, Some([30.0, 10.0]));
    let b = add(&mut scene, layout, NodeKind::Box, None);
    let inside = add(&mut scene, b, NodeKind::Box, Some([20.0, 20.0]));
    scene.frame(0.0, &mut host);
    let place = |node| {
        scene
            .rect(node)
            .map(|(at, size)| [at.x, at.y, size.width, size.height])
    };
    assert_eq!(place(a), Some([5.0, 6.0, 30.0, 10.0]));
    assert_eq!(place(b), Some([40.0, 8.0, 44.0, 33.0]));
    assert!(place(inside).is_some());
    assert!(calls > 0);
}
