//! Motions as easings of CSS, transitions, and animations that repeat.

use mosaic_abi::Part;
use mosaic_ir::{Const, Expr, ExprKind};

use super::look::distance;
use super::slot::{each_result, icon_degrees};
use super::text::{number, percent, px, seconds};
use super::value::{bare, boolean, case, float, int, parts};

/// Whether a transition that a program computes can run together with what is around the view.
pub fn may_go_with_parent(e: &Expr) -> bool {
    let is_alone = |e: &Expr| {
        let with_parent = parts(e).last().map(|part| &bare(part).kind);
        matches!(with_parent, Some(ExprKind::Const(Const::Bool(false))))
    };
    let mut may = false;
    each_result(e, &mut |e| may |= !is_alone(e));
    may
}

/// Whether an `animate` that a program computes can be a spring. Unknown for everything but motions that are written there.
pub(crate) fn can_spring(e: &Expr) -> bool {
    let mut can = false;
    each_result(e, &mut |e| {
        can |= match &e.kind {
            ExprKind::None => false,
            ExprKind::Variant(case, _) => *case == 2,
            ExprKind::Struct(parts) => parts.iter().any(can_spring),
            _ => true,
        }
    });
    can
}

/// Whether the style sheet plays an `enter` that is always the same, because it repeats or runs together with what is around the view.
pub(crate) fn is_animation(e: &Expr) -> bool {
    Transition::new(e, None).is_some_and(|transition| transition.is_animation())
}

/// A `Motion` in the terms of CSS and of the runtime, which has the same calculation for those that a program computes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Motion {
    pub easing: String,
    /// In ms.
    pub time: f64,
    pub delay: f64,
    /// Stiffness, damping and mass.
    pub spring: Option<[f64; 3]>,
}

impl Motion {
    pub fn new(e: &Expr) -> Self {
        let (case, parts) = case(e).unwrap_or((0, &[]));
        let part = |i: usize| parts.get(i).map_or(0.0, float);
        let delay = part(if case == 2 { 3 } else { 5 });
        let delay = if delay > 0.0 { delay } else { 0.0 };
        let usable = |x: f64| x > 0.0 && x < f64::INFINITY;
        let spring = [0, 1, 2].map(part);
        let points = [1, 2, 3, 4].map(part);
        if case == 2 && spring.into_iter().all(usable) {
            let (easing, time) = easing_of_spring(spring);
            return Self {
                easing,
                time,
                delay,
                spring: Some(spring),
            };
        }
        if case == 3 {
            let count = parts.first().map_or(0, int);
            let is_usable = count > 0 && usable(part(1));
            return Self {
                easing: if is_usable {
                    format!("steps({count})")
                } else {
                    "linear".into()
                },
                time: if is_usable { part(1) } else { 0.0 },
                delay: part(2).max(0.0),
                spring: None,
            };
        }
        let is_curve = case == 1 && usable(part(0)) && points.into_iter().all(f64::is_finite);
        Self {
            easing: if is_curve {
                curve(points)
            } else {
                "linear".into()
            },
            time: if is_curve { part(0) } else { 0.0 },
            delay,
            spring: None,
        }
    }

    /// Time, easing and delay, as in `transition: all …`.
    pub fn text(&self) -> String {
        let mut text = seconds(self.time);
        if self.easing != "ease" && self.time > 0.0 {
            text += &format!(" {}", self.easing);
        }
        if self.delay > 0.0 {
            text += &format!(" {}", seconds(self.delay));
        }
        text
    }

    /// As the runtime has it.
    pub fn script(&self) -> String {
        let spring = match self.spring {
            Some(parts) => format!("[{}]", parts.map(number).join(",")),
            None => "void 0".into(),
        };
        format!(
            "{{_ease:'{}',_ms:{},_wait:{},_spring:{spring}}}",
            self.easing,
            number(self.time),
            number(self.delay),
        )
    }
}

/// The motion of each part, in the order of [`Part::ALL`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Motions(pub [Motion; Part::ALL.len()]);

impl Motions {
    /// From `Motions`, or from a `Motion` for all parts. `usual` is for the parts without any. If there is none, they change at once.
    pub fn new(e: &Expr, usual: Option<&Expr>) -> Self {
        let (all, own) = parts(e).split_first().unwrap_or((e, &[]));
        Self(std::array::from_fn(|i| {
            let mut given = own.get(i).into_iter().chain([all]);
            match given.find(|e| is_some(e)).or(usual) {
                Some(e) => Motion::new(e),
                None => Motion {
                    easing: "linear".into(),
                    time: 0.0,
                    delay: 0.0,
                    spring: None,
                },
            }
        }))
    }

    pub fn of(&self, part: Part) -> &Motion {
        &self.0[part as usize]
    }

    /// As the runtime has it: that for the place, which has those of all parts if they aren't the same.
    pub fn script(&self) -> String {
        let place = self.of(Part::Place).script();
        if self.0.iter().all(|motion| motion == self.of(Part::Place)) {
            return place;
        }
        let each = self.0.each_ref().map(Motion::script);
        format!(
            "{},_parts:[{}]}}",
            &place[..place.len() - 1],
            each.join(",")
        )
    }
}

fn is_some(e: &Expr) -> bool {
    !matches!(bare(e).kind, ExprKind::None)
}

fn curve([x1, y1, x2, y2]: [f64; 4]) -> String {
    let points = [x1.clamp(0.0, 1.0), y1, x2.clamp(0.0, 1.0), y2];
    let texts = points.map(number);
    match texts.each_ref().map(String::as_str) {
        ["0", "0", "1", "1"] => "linear".into(),
        [".25", ".1", ".25", "1"] => "ease".into(),
        [".42", "0", "1", "1"] => "ease-in".into(),
        ["0", "0", ".58", "1"] => "ease-out".into(),
        [".42", "0", ".58", "1"] => "ease-in-out".into(),
        _ => format!("cubic-bezier({})", texts.join(",")),
    }
}

/// Where a spring that starts at rest is after so many seconds, on its way from 0 to 1.
fn spring_at([stiffness, damping, mass]: [f64; 3], t: f64) -> f64 {
    let w = (stiffness / mass).sqrt();
    let decay = damping / (2.0 * mass);
    let swing = (w * w - decay * decay).abs().sqrt();
    let part = if swing < 0.001 {
        1.0 + w * t
    } else if decay < w {
        (swing * t).cos() + decay / swing * (swing * t).sin()
    } else {
        (swing * t).cosh() + decay / swing * (swing * t).sinh()
    };
    1.0 - (-decay * t).exp() * part
}

/// The same points as `easingOf` in `runtime/src/motion.js`, so that a spring that is interrupted goes on along the same curve. And its time in ms.
fn easing_of_spring(spring: [f64; 3]) -> (String, f64) {
    let at = |t| spring_at(spring, t);
    let mut end = 10.0;
    while end > 0.02 && (at(end) - 1.0).abs() < 0.001 {
        end -= 0.01;
    }
    let count = f64::min((end * 60.0_f64).ceil(), 100.0);
    let points: Vec<String> = (0..count as u32)
        .map(|i| number((at(end * f64::from(i) / count) * 1e4).round() / 1e4))
        .collect();
    let time = (end * 1000.0_f64).round();
    (format!("linear({},1)", points.join(",")), time)
}

/// A constant `Motion` for the runtime.
pub(crate) fn motion_script(e: &Expr) -> String {
    Motion::new(e).script()
}

/// The opacity that a view has by itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Opacity {
    /// This one in every state.
    Always(f64),
    /// The custom property `--fade` has it.
    Varies,
}

/// What a view looks like by itself, as far as a transition adds to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Normal {
    pub opacity: Opacity,
    pub scale: f64,
    /// In degrees.
    pub rotate: f64,
    /// It is an icon that may be mirrored.
    pub flips: bool,
}

impl Default for Normal {
    fn default() -> Self {
        Self {
            opacity: Opacity::Always(1.0),
            scale: 1.0,
            rotate: 0.0,
            flips: false,
        }
    }
}

/// A `Transition`: what a view looks like before it comes or after it is gone, and how it gets there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Transition {
    pub opacity: f64,
    /// To the end and down, in px.
    pub offset: [f64; 2],
    /// The same as parts of its own width and height, which are added.
    pub share: [f64; 2],
    pub scale: f64,
    pub rotate: f64,
    pub collapse: bool,
    pub motion: Motions,
    /// 0 for once, 1 forever, 2 back and forth.
    pub repeats: u32,
    pub with_parent: bool,
}

impl Transition {
    /// `usual` is the motion of the theme, for one that doesn't say its own.
    pub fn new(e: &Expr, usual: Option<&Expr>) -> Option<Self> {
        let [
            opacity,
            x,
            y,
            scale,
            rotate,
            collapse,
            motion,
            delay,
            repeats,
            with_parent,
        ] = parts(e)
        else {
            return None;
        };
        let mut motion = Motions::new(motion, usual);
        let delay = float(delay);
        for part in &mut motion.0 {
            part.delay += if delay > 0.0 { delay } else { 0.0 };
        }
        let number = |e: &Expr, usual: f64| {
            let v = float(e);
            if v.is_finite() { v } else { usual }
        };
        // An `Offset` is a length and a part.
        let offset =
            |of: usize| [x, y].map(|e| parts(e).get(of).map_or(0.0, |part| number(part, 0.0)));
        Some(Self {
            opacity: number(opacity, 1.0).clamp(0.0, 1.0),
            offset: offset(0),
            share: offset(1),
            scale: number(scale, 1.0),
            rotate: number(rotate, 0.0),
            collapse: boolean(collapse),
            motion,
            repeats: case(repeats).map_or(0, |(case, _)| case),
            with_parent: boolean(with_parent),
        })
    }

    /// Whether the style sheet plays it: as `enter` it does, if it repeats or runs together with what is around it.
    pub fn is_animation(&self) -> bool {
        self.repeats != 0 || self.with_parent
    }

    /// Whether its opacity depends on that of the view. Nothing is nothing for each.
    pub fn asks_opacity(&self) -> bool {
        self.opacity != 1.0 && self.opacity != 0.0
    }

    /// `opacity`, if there is anything to it. It is multiplied with the view's own.
    pub fn opacity(&self, normal: &Normal) -> Option<String> {
        let text = match normal.opacity {
            Opacity::Varies if self.asks_opacity() => {
                format!("calc(var(--fade)*{})", number(self.opacity))
            }
            Opacity::Varies => number(self.opacity),
            Opacity::Always(own) => number(own * self.opacity),
        };
        (self.opacity != 1.0).then_some(text)
    }

    /// The movement by lengths and parts. In a view that is turned, a part of the width would become one of the height too, so the turn is taken
    /// back around the movement. Halfway this isn't quite the straight line of a length alone, but both ends are where they belong.
    fn movement(&self, normal: &Normal, scale: f64, mirrored: bool) -> Vec<String> {
        let axis = |n: usize, mirrored| {
            let short = |v: f64| (v / scale * 1e4).round() / 1e4;
            let (length, part) = (short(self.offset[n]), short(self.share[n]));
            distance(&px(length), &percent(part), mirrored)
        };
        let moved = match (axis(0, mirrored), axis(1, false)) {
            (x, y) if x == "0" => format!("translateY({y})"),
            (x, y) => format!("translate({x},{y})"),
        };
        if normal.rotate == 0.0 {
            return vec![moved];
        }
        let turn = |angle: f64| format!("rotate({}deg)", number(angle));
        vec![turn(-normal.rotate), moved, turn(normal.rotate)]
    }

    /// `transform`, if there is anything to it. The browser applies it before `scale` and `rotate` of the view, but its distance is one after these.
    pub fn transform(&self, normal: &Normal, mirrored: bool) -> Option<String> {
        let mut text = Vec::new();
        let [x, y] = self.offset;
        let (sin, cos) = match normal.rotate {
            0.0 => (0.0, 1.0),
            angle => angle.to_radians().sin_cos(),
        };
        let scale = if normal.scale == 0.0 {
            1.0
        } else {
            normal.scale
        };
        // What changes with the direction of text, and what doesn't.
        let sum = |turned: f64, other: f64| {
            let short = |v: f64| (v / scale * 1e4).round() / 1e4;
            let (turned, other) = (short(turned), short(other));
            if !mirrored || turned == 0.0 {
                return px(turned + other);
            }
            let plus = if other == 0.0 {
                String::new()
            } else {
                format!(" + {}", px(other))
            };
            format!("calc({}*var(--dir,1){plus})", px(turned))
        };
        let (x, y) = (sum(x * cos, y * sin), sum(-x * sin, y * cos));
        match (x.as_str(), y.as_str()) {
            _ if self.share != [0.0, 0.0] => text.extend(self.movement(normal, scale, mirrored)),
            ("0", "0") => {}
            ("0", y) => text.push(format!("translateY({y})")),
            (x, y) => text.push(format!("translate({x},{y})")),
        }
        if self.scale != 1.0 {
            text.push(format!("scale({})", number(self.scale)));
        }
        if self.rotate != 0.0 {
            let angle = number(self.rotate);
            text.push(match normal.flips {
                true => format!("rotate({})", icon_degrees(&angle)),
                false => format!("rotate({angle}deg)"),
            });
        }
        (!text.is_empty()).then(|| text.join(" "))
    }

    /// As the runtime has it.
    pub fn script(&self, normal: &Normal, mirrored: bool) -> String {
        let mut look = Vec::new();
        if let Some(opacity) = self.opacity(normal) {
            let is_number = !opacity.contains('(');
            look.push(if is_number {
                format!("opacity:{opacity}")
            } else {
                format!("opacity:'{opacity}'")
            });
        }
        if let Some(transform) = self.transform(normal, mirrored) {
            look.push(format!("transform:'{transform}'"));
        }
        format!(
            "{{_look:{{{}}},_motion:{},_collapse:{}}}",
            look.join(","),
            self.motion.script(),
            self.collapse
        )
    }

    /// The inside of `@keyframes`, with the value of `animation` for it but for the name: several, if parts have motions of their own. None
    /// where nothing changes. `sideways` says that the views next to it are beside it, which make room when it grows.
    pub fn keyframes(
        &self,
        normal: &Normal,
        mirrored: bool,
        sideways: bool,
    ) -> Vec<(String, String)> {
        let mut out: Vec<(Vec<String>, String)> = Vec::new();
        let mut add = |part: Part, look: String| {
            let animation = self.animation(part);
            match out.iter_mut().find(|(_, other)| *other == animation) {
                Some((looks, _)) => looks.push(look),
                None => out.push((vec![look], animation)),
            }
        };
        if self.collapse {
            let sides = if sideways {
                ["width", "inline"]
            } else {
                ["height", "block"]
            };
            let [size, axis] = sides;
            add(
                Part::Size,
                format!(
                    "{size}:0;min-{size}:0;padding-{axis}:0;border-{axis}-width:0;overflow:clip"
                ),
            );
        }
        if let Some(opacity) = self.opacity(normal) {
            add(Part::Opacity, format!("opacity:{opacity}"));
        }
        if let Some(transform) = self.transform(normal, mirrored) {
            add(Part::Place, format!("transform:{transform}"));
        }
        out.into_iter()
            .map(|(looks, animation)| (format!("0%{{{}}}", looks.join(";")), animation))
            .collect()
    }

    /// The value of `animation` for a part, without the name of the keyframes.
    pub fn animation(&self, part: Part) -> String {
        let motion = self.motion.of(part);
        let mut text = motion.text();
        match self.repeats {
            0 => {}
            1 => text += " infinite",
            _ => text += " infinite alternate",
        }
        // What waits looks as at the start.
        if motion.delay > 0.0 {
            text += " backwards";
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use mosaic_ir::builder::{boolean, float, make};
    use mosaic_ir::{ExprKind, TypeTable};

    use super::super::value::tests::{structure, variant};
    use super::*;

    fn numbers(values: &[f64]) -> Vec<Expr> {
        values.iter().copied().map(float).collect()
    }

    fn ease_out(ms: f64, delay: f64) -> Expr {
        variant(1, numbers(&[ms, 0.16, 1.0, 0.3, 1.0, delay]))
    }

    #[test]
    fn curves() {
        let text = |e: &Expr| Motion::new(e).text();
        assert_eq!(text(&ease_out(120.0, 0.0)), ".12s cubic-bezier(.16,1,.3,1)");
        assert_eq!(
            text(&ease_out(120.0, 50.0)),
            ".12s cubic-bezier(.16,1,.3,1) .05s"
        );
        assert_eq!(
            text(&variant(1, numbers(&[1000.0, 0.0, 0.0, 1.0, 1.0, 0.0]))),
            "1s linear"
        );
        assert_eq!(text(&variant(0, vec![])), "0s");
        assert_eq!(text(&ease_out(f64::NAN, 0.0)), "0s");
        assert_eq!(text(&variant(2, numbers(&[-1.0, 2.0, 1.0, 0.0]))), "0s");
    }

    #[test]
    fn what_can_spring() {
        let some = |e: Expr| make(ExprKind::Some(Box::new(e)), TypeTable::ERROR);
        let none = || make(ExprKind::None, TypeTable::ERROR);
        let spring = || variant(2, numbers(&[420.0, 38.0, 1.0, 0.0]));
        assert!(can_spring(&spring()));
        assert!(!can_spring(&some(ease_out(120.0, 0.0))));
        assert!(!can_spring(&variant(0, vec![])));
        assert!(!can_spring(&structure(vec![
            some(ease_out(120.0, 0.0)),
            none()
        ])));
        assert!(can_spring(&structure(vec![none(), some(spring())])));
        // Nobody knows what this is.
        assert!(can_spring(&float(1.0)));
    }

    /// The text that the runtime made for the same spring, from `examples/todo/app.js`.
    #[test]
    fn springs_are_those_of_the_runtime() {
        let settle = Motion::new(&variant(2, numbers(&[420.0, 38.0, 1.0, 0.0])));
        assert_eq!(settle.time, 330.0);
        assert_eq!(
            settle.easing,
            "linear(0,.0465,.1515,.279,.4078,.5264,.6297,.716,.786,.8414,.8843,.917,.9414,.9594,.9724,.9817,.9882,.9927,.9957,.9976,1)"
        );
        assert_eq!(settle.spring, Some([420.0, 38.0, 1.0]));
        assert!(
            settle
                .script()
                .ends_with("_ms:330,_wait:0,_spring:[420,38,1]}")
        );
    }

    #[test]
    fn transitions() {
        let of = |x: f64, scale: f64, repeats, motion: Expr| {
            let offset = |length: f64| structure(numbers(&[length, 0.0]));
            let mut parts = vec![float(0.0), offset(x), offset(12.0)];
            parts.extend(numbers(&[scale, 0.0]));
            parts.extend([
                boolean(false),
                motion,
                float(30.0),
                variant(repeats, vec![]),
                boolean(false),
            ]);
            structure(parts)
        };
        let none = || make(ExprKind::None, TypeTable::VOID);
        let usual = ease_out(220.0, 0.0);
        let up = Transition::new(&of(0.0, 1.0, 0, none()), Some(&usual)).expect("a transition");
        let moves = up.motion.of(Part::Place);
        assert_eq!((moves.time, moves.delay), (220.0, 30.0));
        assert!(!up.is_animation());
        assert_eq!(
            up.script(&Normal::default(), true),
            "{_look:{opacity:0,transform:'translateY(12px)'},_motion:{_ease:'cubic-bezier(.16,1,.3,1)',_ms:220,_wait:30,_spring:void 0},_collapse:false}"
        );
        let own = of(4.0, 0.5, 2, ease_out(500.0, 0.0));
        let pulse = Transition::new(&own, Some(&usual)).expect("a transition");
        assert!(pulse.is_animation());
        let text = |look: &str, animation: &str| (look.to_owned(), animation.to_owned());
        assert_eq!(
            pulse.keyframes(&Normal::default(), true, false),
            [text(
                "0%{opacity:0;transform:translate(calc(4px*var(--dir,1)),12px) scale(.5)}",
                ".5s cubic-bezier(.16,1,.3,1) .03s infinite alternate backwards"
            )]
        );
        // A motion for the opacity alone. The theme's is for the rest.
        let parts = [none(), none(), none(), none(), ease_out(100.0, 0.0)];
        let own = of(0.0, 0.5, 1, structure(parts.into()));
        let split = Transition::new(&own, Some(&usual)).expect("a transition");
        assert_eq!(
            split.keyframes(&Normal::default(), true, false),
            [
                text(
                    "0%{opacity:0}",
                    ".1s cubic-bezier(.16,1,.3,1) .03s infinite backwards"
                ),
                text(
                    "0%{transform:translateY(12px) scale(.5)}",
                    ".22s cubic-bezier(.16,1,.3,1) .03s infinite backwards"
                )
            ]
        );
        assert!(
            split
                .motion
                .script()
                .contains("_ms:220,_wait:30,_spring:void 0,_parts:[{")
        );
        // What the view has by itself. The way of a view that is twice as large and turned is half as long and turned back.
        let mut faint = pulse;
        faint.opacity = 0.5;
        let look = |opacity, scale, rotate| {
            let normal = Normal {
                opacity,
                scale,
                rotate,
                flips: false,
            };
            let transform = faint.transform(&normal, true).unwrap_or_default();
            (faint.opacity(&normal).unwrap_or_default(), transform)
        };
        let (opacity, transform) = look(Opacity::Always(0.5), 2.0, 90.0);
        assert_eq!(opacity, ".25");
        assert_eq!(
            transform,
            "translate(6px,calc(-2px*var(--dir,1))) scale(.5)"
        );
        assert_eq!(look(Opacity::Varies, 1.0, 0.0).0, "calc(var(--fade)*.5)");
        // Parts of its own size are written as such.
        let mut parts = up;
        (parts.offset, parts.share) = ([0.0, 0.0], [0.0, 1.0]);
        let upright = Normal::default();
        let shown = |t: &Transition, normal: &Normal| t.transform(normal, true).expect("it moves");
        assert_eq!(shown(&parts, &upright), "translateY(100%)");
        (parts.offset, parts.share) = ([8.0, -4.0], [-0.5, 0.0]);
        assert_eq!(
            shown(&parts, &upright),
            "translate(calc((8px + -50%)*var(--dir,1)),-4px)"
        );
        let turned = Normal {
            scale: 2.0,
            rotate: 90.0,
            ..upright
        };
        assert_eq!(
            shown(&parts, &turned),
            "rotate(-90deg) translate(calc((4px + -25%)*var(--dir,1)),-2px) rotate(90deg)"
        );
    }
}
