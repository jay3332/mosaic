//! Views, prepared for making and updating them.

use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind, PropId, ValueKind};
use mosaic_base::{BitSet, Idx, IndexVec, Span};
use mosaic_ir::{
    BlockId, CellId, CellKind, CompId, CompUse, ContextId, Expr, FuncId, Handler, HandlerEvent,
    Local, LocalId, Node, Pattern, PatternVar, ServiceId, View,
    style::{
        Events, Layer, MAX_SLOTS, Source as SlotSource, Style, StyleId, StyleValue, TooManySlots,
        Widths,
    },
};
use mosaic_scene::Takes;

use super::{Dep, Planner, Quick, Reads};
use crate::code::Chunk;
use crate::compile::{self, Source};
use crate::runtime::wants_motion;
use crate::{Code, Trap};

/// A block of views.
pub(crate) struct BlockPlan {
    /// Its parameters, by place.
    pub params: Vec<u16>,
    /// The `let`s that functions name, in their order. Their code runs before that of the views, and everybody reads what it gave.
    pub kept: Vec<KeptLet>,
    pub views: Vec<ViewPlan>,
    /// Each piece of code in its views, by number.
    pub reactions: Vec<Reaction>,
}

/// A `let` whose value is set when the views of its block are made and updated.
pub(crate) struct KeptLet {
    pub cell: CellId,
    /// Its place in the block.
    pub index: u16,
    pub value: Part,
}

/// When a piece of code in a block has to run again.
#[derive(Default)]
pub(crate) struct Reaction {
    pub deps: Box<[Dep]>,
    /// Every cell that it reads, also through computed ones.
    pub cells: BitSet,
}

/// A piece of code in a view.
pub(crate) struct Part {
    pub code: Quick,
    /// Its number in the block, or [`Part::GIVEN`].
    pub at: u16,
    pub waits: bool,
}

impl Part {
    /// In place of a number: the value came with the view, or never changes.
    pub(crate) const GIVEN: u16 = u16::MAX;

    fn constant(value: crate::Value) -> Self {
        Self {
            code: Quick::Value(value),
            at: Self::GIVEN,
            waits: false,
        }
    }
}

/// One view, or something that gives views.
pub(crate) enum ViewPlan {
    Node(Rc<NodePlan>),
    Comp(Rc<UsePlan>),
    If(IfPlan),
    Match(MatchPlan),
    For(Rc<ForPlan>),
    Slot(SlotPlan),
    Context {
        context: ContextId,
        value: Part,
        body: BlockId,
    },
    Service {
        service: ServiceId,
        plan: Rc<ProvidePlan>,
        body: BlockId,
    },
}

/// `if`
pub(crate) struct IfPlan {
    /// Runs in an instance of `then` if it gives names to something.
    pub cond: Part,
    pub binds: bool,
    pub then: BlockId,
    pub or_else: Option<BlockId>,
}

/// `match`
pub(crate) struct MatchPlan {
    pub value: Part,
    pub guards: Vec<Part>,
    pub arms: Vec<ArmPlan>,
}

pub(crate) struct ArmPlan {
    pub pattern: Matching,
    /// Which of the guards.
    pub guard: Option<usize>,
    pub body: BlockId,
}

/// How a pattern is tested and gives names to parts.
pub(crate) enum Matching {
    /// Matches everything, and gives no names.
    Any,
    /// The whole value goes to this cell.
    Bind(u16),
    /// Runs in an instance of the block that the names belong to.
    Chunk(Rc<Chunk>),
}

/// `for`
pub(crate) struct ForPlan {
    pub items: Part,
    /// The items are a range, and whether it is without its end.
    pub range: Option<bool>,
    pub pattern: Matching,
    pub key: Option<Part>,
    pub body: BlockId,
    pub span: Span,
    /// Set after a warning about equal keys.
    pub warned: std::cell::Cell<bool>,
}

/// A `View` value that is shown.
pub(crate) struct SlotPlan {
    pub value: Part,
}

/// `provide service = Impl(…)`
pub(crate) struct ProvidePlan {
    pub comp: CompId,
    pub props: Vec<(CellId, Part)>,
}

/// A node of the scene.
pub(crate) struct NodePlan {
    pub kind: NodeKind,
    pub layer: LayerPlan,
    pub children: Vec<ViewPlan>,
    /// What draws it or places its children.
    pub inner: Option<Rc<UsePlan>>,
    /// `Column(lazy: …)` with a `for` as its only child that gives one view for each item.
    pub can_be_lazy: bool,
    pub span: Span,
}

/// A style with what the program computes for it, and code for events.
pub(crate) struct LayerPlan {
    pub style: StyleId,
    pub slots: Vec<SlotCode>,
    pub events: Events,
    pub handlers: Vec<(EventId, FuncId)>,
    pub gestures: Vec<Rc<UsePlan>>,
    /// The value of the property `theme`, which isn't part of the style.
    pub theme: Option<Part>,
    /// The value of `carry` with the number of its type, which isn't part of the style either.
    pub carry: Option<(Part, i32)>,
    /// What each of the handlers for `drop` takes.
    pub drops: Vec<Takes>,
}

/// Something computed for a node.
pub(crate) struct SlotCode {
    pub index: u8,
    pub kind: ValueKind,
    /// It says how the view goes away.
    pub leaves: bool,
    /// Another slot says whether there is a value.
    pub some: Option<u8>,
    pub source: SlotValue,
}

pub(crate) enum SlotValue {
    Code(Part),
    /// Whether the width of the instance is in this range. The number is that of the reaction.
    Width(Widths, u16),
}

/// An instance of a component as a view, a gesture, or what draws or places.
pub(crate) struct UsePlan {
    pub comp: CompId,
    pub props: Vec<(CellId, Part)>,
    /// Handlers of its events, by number.
    pub handlers: Vec<(u32, FuncId)>,
    /// What it adds to the root view of the component.
    pub outer: Option<LayerPlan>,
    /// How many values a function gives with it.
    pub given: u16,
    pub span: Span,
}

impl ViewPlan {
    /// Whether an instance shows nothing here until it knows its size.
    pub(crate) fn waits(&self) -> bool {
        let any = |props: &[(CellId, Part)]| props.iter().any(|(_, part)| part.waits);
        match self {
            Self::Node(node) => node.inner.as_ref().is_some_and(|usage| any(&usage.props)),
            Self::Comp(usage) => any(&usage.props),
            Self::If(plan) => plan.cond.waits,
            Self::Match(plan) => plan.value.waits || plan.guards.iter().any(|g| g.waits),
            Self::For(plan) => plan.items.waits || plan.key.as_ref().is_some_and(|key| key.waits),
            Self::Slot(plan) => plan.value.waits,
            Self::Context { value, .. } => value.waits,
            Self::Service { plan, .. } => any(&plan.props),
        }
    }
}

/// Where code of views comes from.
enum Codes<'p, 'a> {
    /// It stands in a block of a component.
    Block {
        planner: Planner<'p>,
        block: BlockId,
        /// What the code in each block reads.
        reads: &'a mut Vec<(BlockId, Reads)>,
        reactions: &'a mut IndexVec<BlockId, Vec<Reaction>>,
    },
    /// It is part of a view that a function makes, which evaluates it then. This collects it.
    Given {
        source: Source<'p>,
        codes: &'a mut Vec<&'p Expr>,
    },
}

impl<'p> Codes<'p, '_> {
    fn source(&self) -> Source<'p> {
        match self {
            Self::Block { planner, .. } => planner.source,
            Self::Given { source, .. } => *source,
        }
    }

    /// Code of a view. `theme` says that it runs again for another theme too, and `waits` that it needs the size of the instance.
    fn part_with(
        &mut self,
        expr: &'p Expr,
        locals: &IndexVec<LocalId, Local>,
        theme: bool,
        waits: bool,
    ) -> Part {
        match self {
            Self::Block { planner, block, .. } => {
                let (planner, block) = (*planner, *block);
                match planner.quick_of(expr, locals, block) {
                    Quick::Value(value) if !waits => Part::constant(value),
                    code => {
                        let mut found = planner.reads_of(expr);
                        found.theme |= theme;
                        found.waits = waits;
                        Part {
                            code,
                            at: self.reaction(found),
                            waits,
                        }
                    }
                }
            }
            Self::Given { source, codes } => match compile::constant::value(source.program, expr) {
                Some(value) => Part::constant(value),
                None => {
                    codes.push(expr);
                    Part {
                        code: Quick::Given(codes.len() as u16 - 1),
                        at: Part::GIVEN,
                        waits: false,
                    }
                }
            },
        }
    }

    /// Gives a number to code with these dependencies.
    fn reaction(&mut self, found: Reads) -> u16 {
        let Self::Block {
            planner,
            block,
            reads,
            reactions,
        } = self
        else {
            return Part::GIVEN;
        };
        let list = &mut reactions[*block];
        list.push(Reaction {
            deps: planner.deps(&found, *block),
            cells: found.all.clone(),
        });
        reads.push((*block, found));
        list.len() as u16 - 1
    }

    fn part(&mut self, code: &'p mosaic_ir::Code) -> Part {
        self.part_with(&code.expr, &code.locals, false, code.needs_size)
    }

    /// What says whether the width of the instance has changed.
    fn width(&mut self) -> u16 {
        self.reaction(Reads {
            width: true,
            ..Reads::default()
        })
    }

    fn layer(
        &mut self,
        layer: Layer<'p>,
        attrs: &'p [mosaic_ir::Attr],
        handlers: &'p [Handler],
        gestures: &'p [CompUse],
    ) -> Result<LayerPlan, Trap> {
        let source = self.source();
        let (exits, themed) = {
            let styles = source.facts.styles.borrow();
            let style = &styles.list()[layer.style];
            (exits(style), themed(source.program, style))
        };
        let mut slots: Vec<SlotCode> = layer
            .slots
            .iter()
            .map(|slot| SlotCode {
                index: slot.index,
                kind: slot.kind,
                leaves: exits.contains(&slot.index),
                some: slot.some,
                source: match slot.source {
                    // Without a motion, a transition has that of the theme.
                    SlotSource::Code { code, expr } => SlotValue::Code(self.part_with(
                        expr,
                        &code.locals,
                        slot.kind == ValueKind::Transition,
                        false,
                    )),
                    SlotSource::SelfWidth(widths) => SlotValue::Width(widths, self.width()),
                },
            })
            .collect();
        for (index, prop, value) in themed {
            let at = self.reaction(Reads {
                theme: true,
                ..Reads::default()
            });
            let part = Part {
                code: Quick::Value(value),
                at,
                waits: false,
            };
            let source = SlotValue::Code(part);
            slots.push(SlotCode {
                index,
                kind: ValueKind::Transition,
                leaves: prop == PropId::Exit,
                some: None,
                source,
            });
        }
        let theme = attrs.iter().find(|a| a.prop == PropId::Theme);
        let theme = theme.map(|a| self.part(&a.value));
        let carry = attrs.iter().find(|a| a.prop == PropId::Carry);
        let carry = carry.map(|a| {
            let number = source.program.carried(a.value.expr.ty);
            (self.part(&a.value), number)
        });
        let drops = handlers
            .iter()
            .filter(|h| h.event == HandlerEvent::Scene(EventId::Drop))
            .map(|h| {
                let (what, before) = source.program.numbers(h.func);
                Takes {
                    what,
                    before,
                    is_asked: source.program.takes(h.func).is_asked,
                }
            })
            .collect();
        Ok(LayerPlan {
            style: layer.style,
            slots,
            events: layer.events,
            handlers: handlers
                .iter()
                .filter_map(|h| match h.event {
                    HandlerEvent::Scene(event) => Some((event, h.func)),
                    HandlerEvent::Comp(_) => None,
                })
                .collect(),
            gestures: gestures
                .iter()
                .map(|g| self.usage(g).map(Rc::new))
                .collect::<Result<_, _>>()?,
            theme,
            carry,
            drops,
        })
    }

    fn usage(&mut self, usage: &'p CompUse) -> Result<UsePlan, Trap> {
        let source = self.source();
        let props = usage
            .props
            .iter()
            .map(|(cell, code)| (*cell, self.part(code)))
            .collect();
        let layer = source
            .facts
            .styles
            .borrow_mut()
            .outer(source.program, usage)
            .map_err(too_many)?;
        let outer = layer
            .map(|layer| {
                self.layer(
                    layer,
                    &usage.outer,
                    &usage.outer_handlers,
                    &usage.outer_gestures,
                )
            })
            .transpose()?;
        Ok(UsePlan {
            comp: usage.comp,
            props,
            handlers: usage
                .handlers
                .iter()
                .filter_map(|h| match h.event {
                    HandlerEvent::Comp(event) => Some((event, h.func)),
                    HandlerEvent::Scene(_) => None,
                })
                .collect(),
            outer,
            given: 0,
            span: usage.span,
        })
    }
}

/// Constant transitions that leave their motion to the theme. The scene gets them through slots after those that the program computes: these are
/// their numbers.
pub(crate) fn themed(
    program: &mosaic_ir::Program,
    style: &Style,
) -> Vec<(u8, PropId, crate::Value)> {
    let values = style
        .base
        .iter()
        .chain(style.rules.iter().flat_map(|rule| &rule.values));
    let transitions = values.filter_map(|(prop, value)| match value {
        StyleValue::Const(constant) if prop.kind() == ValueKind::Transition => {
            let value = compile::constant::value(program, constant.expr())?;
            wants_motion(&value).then_some((*prop, value))
        }
        _ => None,
    });
    transitions
        .zip(style.slots()..MAX_SLOTS)
        .map(|((prop, value), index)| (index as u8, prop, value))
        .collect()
}

/// The slots that are used for the property `exit`.
fn exits(style: &Style) -> Vec<u8> {
    let values = style
        .base
        .iter()
        .chain(style.rules.iter().flat_map(|rule| &rule.values));
    let exits = values.filter_map(|(prop, value)| match value {
        StyleValue::Slot(index) if *prop == PropId::Exit => Some(*index),
        _ => None,
    });
    exits.collect()
}

fn too_many(error: TooManySlots) -> Trap {
    Trap::new(Code::Unsupported, error.to_string()).at(error.span)
}

type BlockPlans = IndexVec<BlockId, BlockPlan>;

/// Prepares every block of a component. Also gives what the code of each block reads.
pub(super) fn blocks(planner: Planner<'_>) -> Result<(BlockPlans, Vec<(BlockId, Reads)>), Trap> {
    let comp = &planner.program().comps[planner.comp];
    let mut builder = Builder {
        planner,
        reads: Vec::new(),
        reactions: comp.blocks.iter().map(|_| Vec::new()).collect(),
    };
    let places = &planner.source.facts.places[planner.comp];
    let mut kept = Vec::with_capacity(comp.blocks.len());
    let mut views = Vec::with_capacity(comp.blocks.len());
    for (id, block) in comp.blocks.iter_enumerated() {
        kept.push(builder.kept(id));
        views.push(
            block
                .views
                .iter()
                .map(|v| builder.view(v, id))
                .collect::<Result<Vec<_>, _>>()?,
        );
    }
    let plans = comp
        .blocks
        .iter()
        .zip(kept)
        .zip(views)
        .zip(builder.reactions.raw)
        .map(|(((block, kept), views), reactions)| BlockPlan {
            params: block.params.iter().map(|c| places[*c].index).collect(),
            kept,
            views,
            reactions,
        });
    Ok((plans.collect(), builder.reads))
}

struct Builder<'p> {
    planner: Planner<'p>,
    reads: Vec<(BlockId, Reads)>,
    reactions: IndexVec<BlockId, Vec<Reaction>>,
}

impl<'p> Builder<'p> {
    fn codes(&mut self, block: BlockId) -> Codes<'p, '_> {
        Codes::Block {
            planner: self.planner,
            block,
            reads: &mut self.reads,
            reactions: &mut self.reactions,
        }
    }

    /// The `let`s of a block that functions name. They don't wait for the size of the instance: until that is known, they are computed with the one
    /// of the window, like whatever a built-in view gets, because functions can read them from the beginning.
    fn kept(&mut self, id: BlockId) -> Vec<KeptLet> {
        let comp = &self.planner.program().comps[self.planner.comp];
        let mut kept = Vec::new();
        for cell in &comp.blocks[id].lets {
            if let CellKind::Let(code) = &comp.cells[*cell].kind
                && comp.kept.contains(cell.index())
            {
                let value = (self.codes(id)).part_with(&code.expr, &code.locals, false, false);
                let index = self.planner.source.facts.places[self.planner.comp][*cell].index;
                kept.push(KeptLet {
                    cell: *cell,
                    index,
                    value,
                });
            }
        }
        kept
    }

    fn view(&mut self, view: &'p View, block: BlockId) -> Result<ViewPlan, Trap> {
        Ok(match view {
            View::Node(node) => ViewPlan::Node(Rc::new(self.node(node, block)?)),
            View::Comp(usage) => ViewPlan::Comp(Rc::new(self.codes(block).usage(usage)?)),
            View::If {
                cond,
                then,
                or_else,
                ..
            } => {
                let binds = !self.planner.program().comps[self.planner.comp].blocks[*then]
                    .params
                    .is_empty();
                let cond = self.inside(cond, block, if binds { *then } else { block });
                ViewPlan::If(IfPlan {
                    cond,
                    binds,
                    then: *then,
                    or_else: *or_else,
                })
            }
            View::Match { value, arms, .. } => {
                let value_part = self.codes(block).part(value);
                let mut guards = Vec::new();
                let mut plans = Vec::with_capacity(arms.len());
                for arm in arms {
                    let guard = arm.guard.as_ref().map(|guard| {
                        guards.push(self.inside(guard, block, arm.body));
                        guards.len() - 1
                    });
                    plans.push(ArmPlan {
                        pattern: self.matching(&arm.pattern, value.expr.ty, arm.body),
                        guard,
                        body: arm.body,
                    });
                }
                ViewPlan::Match(MatchPlan {
                    value: value_part,
                    guards,
                    arms: plans,
                })
            }
            View::For {
                iter,
                range,
                pattern,
                key,
                body,
                span,
            } => {
                let item = self.item_type(iter.expr.ty, range.is_some());
                ViewPlan::For(Rc::new(ForPlan {
                    items: self.codes(block).part(iter),
                    range: *range,
                    pattern: self.matching(pattern, item, *body),
                    key: key.as_ref().map(|key| self.inside(key, block, *body)),
                    body: *body,
                    span: *span,
                    warned: std::cell::Cell::new(false),
                }))
            }
            View::Slot { value, .. } => ViewPlan::Slot(SlotPlan {
                value: self.codes(block).part(value),
            }),
            View::ProvideContext {
                context,
                value,
                body,
            } => ViewPlan::Context {
                context: *context,
                value: self.codes(block).part(value),
                body: *body,
            },
            View::ProvideService {
                service,
                value,
                body,
            } => {
                let mut codes = self.codes(block);
                let props = value
                    .props
                    .iter()
                    .map(|(cell, code)| (*cell, codes.part(code)))
                    .collect();
                ViewPlan::Service {
                    service: *service,
                    plan: Rc::new(ProvidePlan {
                        comp: value.comp,
                        props,
                    }),
                    body: *body,
                }
            }
        })
    }

    /// Code that belongs to a view in one block, but uses names that another one inside binds.
    fn inside(&mut self, code: &'p mosaic_ir::Code, block: BlockId, home: BlockId) -> Part {
        let waits = code.needs_size;
        match self.planner.quick(code, home) {
            Quick::Value(value) if !waits => Part::constant(value),
            quick => {
                let mut found = self.planner.reads(code);
                found.waits = waits;
                Part {
                    code: quick,
                    at: self.codes(block).reaction(found),
                    waits,
                }
            }
        }
    }

    fn node(&mut self, node: &'p Node, block: BlockId) -> Result<NodePlan, Trap> {
        let source = self.planner.source;
        let layer = source
            .facts
            .styles
            .borrow_mut()
            .node(source.program, node)
            .map_err(too_many)?;
        let layer = self
            .codes(block)
            .layer(layer, &node.attrs, &node.handlers, &node.gestures)?;
        let inner = match &node.comp {
            Some(usage) => Some(Rc::new(self.codes(block).usage(usage)?)),
            None => None,
        };
        let blocks = &source.program.comps[self.planner.comp].blocks;
        let one_each = matches!(&node.children[..], [View::For { body, .. }]
            if matches!(blocks[*body].views[..], [View::Node(_) | View::Comp(_)]));
        let is_lazy = node.attrs.iter().any(|a| a.prop == PropId::Lazy)
            || node
                .rules
                .iter()
                .flat_map(|r| &r.attrs)
                .any(|a| a.prop == PropId::Lazy);
        Ok(NodePlan {
            kind: node.kind,
            layer,
            inner,
            can_be_lazy: node.kind == NodeKind::Column && is_lazy && one_each,
            children: node
                .children
                .iter()
                .map(|v| self.view(v, block))
                .collect::<Result<_, _>>()?,
            span: node.span,
        })
    }

    fn matching(&self, pattern: &'p Pattern, ty: mosaic_ir::TyId, body: BlockId) -> Matching {
        match pattern {
            Pattern::Any => Matching::Any,
            Pattern::Bind(PatternVar::Cell(cell)) => {
                Matching::Bind(self.planner.source.facts.places[self.planner.comp][*cell].index)
            }
            _ => {
                let home = self.planner.home(body);
                Matching::Chunk(Rc::new(compile::matching(
                    self.planner.source,
                    home,
                    pattern,
                    ty,
                )))
            }
        }
    }

    /// The type of what a `for` goes through.
    fn item_type(&self, ty: mosaic_ir::TyId, is_range: bool) -> mosaic_ir::TyId {
        use mosaic_ir::Ty;
        let program = self.planner.program();
        match program.types.get(crate::cells::underlying(program, ty)) {
            Ty::Tuple(ends) if is_range => ends[0],
            Ty::List(item) | Ty::Set(item) => *item,
            Ty::Map(key, value) => {
                let pair = |(_, ty): &(_, &Ty)| matches!(ty, Ty::Tuple(parts) if parts[..] == [*key, *value]);
                program.types.iter().find(pair).map_or(ty, |(id, _)| id)
            }
            Ty::Str => mosaic_ir::TypeTable::CHAR,
            _ => ty,
        }
    }
}

/// Prepares a view that a function makes, and gives the codes whose values the function has to put with it.
pub(crate) fn made<'p>(
    source: Source<'p>,
    usage: &'p CompUse,
) -> Result<(Rc<UsePlan>, Vec<&'p Expr>), Trap> {
    let mut codes = Vec::new();
    let mut plan = Codes::Given {
        source,
        codes: &mut codes,
    }
    .usage(usage)?;
    plan.given = codes.len() as u16;
    Ok((Rc::new(plan), codes))
}
