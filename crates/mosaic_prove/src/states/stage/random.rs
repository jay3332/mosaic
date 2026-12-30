//! Runs a component with whatever comes to mind, and notes what happens.

use mosaic_abi::{EventId, PropId};
use mosaic_interp::value::Value;
use mosaic_ir::{CompId, FuncId, Program, Ty, TyId};
use mosaic_scene::Value as Setting;

use super::super::values::{Fixed, base_of};
use super::{Does, Given, Planned, Run, Stage};

/// Numbers that look random and are the same each time.
#[derive(Clone, Debug)]
pub(in crate::states) struct Random(pub u64);

impl Random {
    /// Less than `count`.
    pub fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % count.max(1) as u64) as usize
    }

    pub fn one_in(&mut self, count: usize) -> bool {
        self.below(count) == 0
    }

    pub fn pick<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.below(all.len())]
    }

    /// Any value of a type, mostly a small one.
    pub fn value(&mut self, program: &Program, ty: TyId, depth: usize) -> Fixed {
        let all = |r: &mut Self, types: Vec<TyId>| {
            let all = types.into_iter().map(|ty| r.value(program, ty, depth - 1));
            all.collect::<Vec<_>>()
        };
        match base_of(program, ty) {
            _ if depth == 0 => Fixed::Other,
            Ty::Void => Fixed::Void,
            Ty::Bool => Fixed::Truth(self.one_in(2)),
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) => {
                Fixed::Number((*self.pick(&[0i64, 1, 2, 3, 4, 5, 7, 100])).into())
            }
            Ty::Str => Fixed::Text((*self.pick(&["", "a", "b", "Some text"])).into()),
            Ty::Optional(item) => {
                let is_some = self.one_in(2);
                let parts = if is_some {
                    all(self, vec![*item])
                } else {
                    Vec::new()
                };
                Fixed::Case(u32::from(is_some), parts)
            }
            Ty::Enum(id, _) => {
                let cases = &program.enums[*id].cases;
                let case = self.below(cases.len());
                let parts = cases[case].payload.iter().map(|(_, ty)| *ty).collect();
                Fixed::Case(case as u32, all(self, parts))
            }
            Ty::Struct(id, _) => {
                let fields = program.structs[*id].fields.iter().map(|f| f.ty);
                Fixed::Parts(all(self, fields.collect()))
            }
            Ty::Tuple(items) => Fixed::Parts(all(self, items.clone())),
            Ty::List(item) => {
                let count = self.below(4);
                Fixed::List(all(self, vec![*item; count]))
            }
            _ => Fixed::Other,
        }
    }
}

/// What the world does in such a run.
pub(super) struct Chance {
    random: Random,
    program: std::rc::Rc<Program>,
    calls: Vec<Called>,
    /// What the cells of the component were each time that they were shown.
    shown: Vec<Vec<Value>>,
    comp: CompId,
}

impl Chance {
    /// The answer to a call, if it is there at once.
    pub fn answer(&mut self, method: FuncId, args: &[Value]) -> Option<Value> {
        let program = self.program.clone();
        let func = &program.funcs[method];
        let is_early = !func.is_async || self.random.one_in(4);
        let answer = is_early.then(|| self.random.value(&program, func.ret, 5));
        let types = func
            .locals
            .iter()
            .skip(func.captures as usize)
            .map(|l| l.ty);
        let args = args.iter().zip(types);
        self.calls.push(Called {
            method,
            args: args
                .map(|(arg, ty)| Fixed::from_interp(&program, ty, arg))
                .collect(),
            answer: answer.clone(),
        });
        answer.map(|answer| answer.to_interp(&program, func.ret).expect("a plain value"))
    }

    pub fn show(&mut self, comp: CompId, instance: i64, cells: &[Value]) {
        if comp == self.comp && instance == 1 {
            self.shown.push(cells.to_vec());
        }
    }
}

/// What brought a step about.
#[derive(Clone, Debug)]
pub(in crate::states) enum By {
    Start,
    Frame,
    /// An event of a view that is written at a place.
    Event(EventId, String, Vec<Fixed>),
    Answer(FuncId, Fixed),
    Time,
}

/// A call of a service, with the answer if it was there at once.
#[derive(Clone, Debug)]
pub(in crate::states) struct Called {
    pub method: FuncId,
    pub args: Vec<Fixed>,
    pub answer: Option<Fixed>,
}

/// A step that happened.
#[derive(Clone, Debug)]
pub(in crate::states) struct Seen {
    pub by: By,
    pub calls: Vec<Called>,
    /// The cells whenever they changed, and at the end.
    pub shown: Vec<Vec<Fixed>>,
    /// The program stopped.
    pub has_stopped: bool,
}

/// Events that a person can bring about here.
const EVENTS: [EventId; 12] = [
    EventId::Change,
    EventId::SelectionChange,
    EventId::Submit,
    EventId::Dismiss,
    EventId::Focus,
    EventId::Blur,
    EventId::Hover,
    EventId::PointerDown,
    EventId::PointerUp,
    EventId::DoubleClick,
    EventId::ContextMenu,
    EventId::Increment,
];

impl Stage {
    /// Does some steps. `likely` are events of views that something listens to.
    pub fn by_chance(
        &self,
        given: &Given,
        steps: usize,
        random: &mut Random,
        likely: &[(EventId, String)],
    ) -> Vec<Seen> {
        let mut run = Run::new(self, given).expect("plain values");
        run.world.borrow_mut().chance = Some(Chance {
            random: random.clone(),
            program: self.program.clone(),
            calls: Vec::new(),
            shown: Vec::new(),
            comp: self.comp,
        });
        random.below(2);
        let mut all = Vec::new();
        for index in 0..steps {
            let by = if index == 0 {
                Some(By::Start)
            } else {
                run.anything(random, likely)
            };
            let Some(by) = by else {
                continue;
            };
            let does = match by.clone() {
                By::Start => Does::Start,
                By::Frame => Does::Frame,
                By::Event(event, view, args) => Does::Event {
                    event,
                    view,
                    which: 0,
                    args,
                },
                By::Answer(method, value) => Does::Answers(vec![(method, value)]),
                By::Time => Does::Time,
            };
            let plan = Planned {
                does,
                calls: Vec::new(),
                cells: Vec::new(),
            };
            // An event that can't be made is no event.
            if run.step(&plan, given).is_err() {
                continue;
            }
            all.push(run.seen(by));
            if all.last().is_some_and(|seen| seen.has_stopped) {
                break;
            }
            run.now += 1.0;
            run.frame();
            all.push(run.seen(By::Frame));
            if all.last().is_some_and(|seen| seen.has_stopped) {
                break;
            }
        }
        all
    }
}

impl Run<'_> {
    /// What has happened since the last time.
    fn seen(&mut self, by: By) -> Seen {
        let now = self.state().cells;
        let mut world = self.world.borrow_mut();
        let chance = world.chance.as_mut().expect("it is random");
        let calls = std::mem::take(&mut chance.calls);
        let shown = std::mem::take(&mut chance.shown);
        drop(world);
        let shown = shown
            .iter()
            .map(|cells| self.fixed(self.stage.comp, &cells[..]));
        let mut shown: Vec<_> = shown.chain([now]).collect();
        shown.dedup();
        Seen {
            by,
            calls,
            shown,
            has_stopped: self.runtime.stopped().is_some(),
        }
    }

    fn anything(&mut self, random: &mut Random, likely: &[(EventId, String)]) -> Option<By> {
        let open: Vec<FuncId> = self.world.borrow().open.iter().map(|(_, f)| *f).collect();
        if !open.is_empty() && random.one_in(3) {
            let method = *random.pick(&open);
            let program = self.stage.program.clone();
            let value = random.value(&program, program.funcs[method].ret, 5);
            return Some(By::Answer(method, value));
        }
        if self.runtime.wake_at().is_some() && random.one_in(3) {
            return Some(By::Time);
        }
        let (event, view) = if likely.is_empty() || random.one_in(8) {
            let views = self.views();
            if views.is_empty() {
                return None;
            }
            let event = if random.one_in(2) {
                EventId::Click
            } else {
                *random.pick(&EVENTS)
            };
            (event, random.pick(&views).clone())
        } else {
            random.pick(likely).clone()
        };
        let args = match event {
            EventId::Change => vec![Fixed::Text((*random.pick(&["", "a", "b", "xyz"])).into())],
            EventId::SelectionChange => {
                let start = random.below(4);
                let end = start + random.below(3);
                let ends = [start, end].map(|place| Fixed::Number((place as i64).into()));
                let mut range = ends.to_vec();
                range.push(Fixed::Truth(start < end && random.one_in(2)));
                vec![Fixed::Parts(range)]
            }
            EventId::Hover => vec![Fixed::Truth(random.one_in(2))],
            _ => Vec::new(),
        };
        Some(By::Event(event, view, args))
    }

    /// Where the views on the screen are written.
    fn views(&mut self) -> Vec<String> {
        let scene = self.scene();
        let mut left = vec![scene.root()];
        let mut found = Vec::new();
        while let Some(node) = left.pop() {
            if let Setting::Str(text) = scene.prop(node, PropId::Hint) {
                found.push(text.as_str().to_owned());
            }
            left.extend(scene.children(node));
        }
        found
    }
}
