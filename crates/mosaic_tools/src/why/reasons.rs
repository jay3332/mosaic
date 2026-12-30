//! From what is said about a view to the answers: which properties to explain, and which of them have the same reason.

use mosaic_abi::{Extent, PropId};
use mosaic_base::diagnostic::closest;
use mosaic_base::{Span, Symbol};
use mosaic_ir::CompId;
use mosaic_scene::{NodeId, Value};

use super::chain::{Layer, Looker, property};
use super::{Now, Origin, Reason, Said, names, sizes, value};
use crate::answer::Failure;
use crate::declarations::declarations;

impl Looker<'_> {
    /// What to call a view: `button #save "Save"`, as in an action.
    pub fn view(&mut self, node: NodeId, layers: &[Layer]) -> String {
        let tree = self.stage.tree();
        match tree.line_of(node.to_u64()) {
            Some(line) => crate::stage::called(&line.view),
            None => self.called(node, layers),
        }
    }

    /// Why a view has its value for a property that somebody has named.
    pub fn about(
        &mut self,
        node: NodeId,
        layers: &[Layer],
        name: &str,
    ) -> Result<Vec<Reason>, Failure> {
        // A component can have a property of its own with a name that every view has, and gives it on as it likes. Then both matter.
        let own = layers.iter().filter(|layer| {
            let comp = layer.comp.map(|comp| &self.program.comps[comp]);
            comp.is_some_and(|comp| property(comp, name).is_some())
        });
        let own: Vec<_> = own.collect();
        let mut reasons: Vec<Reason> = Vec::new();
        for layer in own {
            reasons.extend(self.own_reason(node, layer, name));
        }
        let props = names::props(name);
        if props.is_empty() && reasons.is_empty() {
            return Err(self.unknown(layers, name));
        }
        reasons.extend(self.of_props(node, layers, &props, Some(name)));
        Ok(reasons)
    }

    /// Everything that something is said about.
    pub fn overview(&mut self, node: NodeId, layers: &[Layer]) -> Vec<Reason> {
        let mut reasons = Vec::new();
        for layer in layers {
            let Some(comp) = layer.comp else { continue };
            let props = self.program.comps[comp].props.iter().map(|prop| prop.cell);
            let given: Vec<Symbol> = props
                .map(|cell| self.program.comps[comp].cells[cell].name)
                .filter(|name| !self.own(layer, *name).is_empty())
                .collect();
            reasons.extend(
                given
                    .iter()
                    .filter_map(|name| self.own_reason(node, layer, name.as_str())),
            );
        }
        let mut props: Vec<PropId> = layers.iter().flat_map(Layer::props).collect();
        props.extend([PropId::Width, PropId::Height]);
        props.sort();
        props.dedup();
        reasons.extend(self.of_props(node, layers, &props, None));
        reasons
    }

    /// The reasons for some properties, with those together that are the same: `pad` for all four sides.
    fn of_props(
        &mut self,
        node: NodeId,
        layers: &[Layer],
        props: &[PropId],
        asked: Option<&str>,
    ) -> Vec<Reason> {
        let mut reasons: Vec<(Vec<PropId>, Reason)> = Vec::new();
        for prop in props {
            // Its color and kind of line are written with the width of a border, and `label` is two properties.
            let is_part =
                PropId::BORDER_STYLES.contains(prop) || PropId::BORDER_COLORS.contains(prop);
            if is_part && !asked.is_some_and(|asked| asked == prop.name())
                || *prop == PropId::Hidden && props.contains(&PropId::Label)
            {
                continue;
            }
            if let Some([length, part]) = names::LIMITS.iter().find(|pair| pair.contains(prop)) {
                // Only one of the two says something.
                let part_now = self.stage.session().scene().prop(node, *part);
                let is_part = matches!(part_now, Value::Extent(Extent::Ratio(_)));
                if *prop != if is_part { *part } else { *length } {
                    continue;
                }
            }
            let mut reason = self.reason(node, layers, *prop);
            // Every offset has a length and a part, and most parts are nothing.
            let is_share = matches!(prop, PropId::OffsetXPart | PropId::OffsetYPart);
            if is_share && matches!(&*reason.value, "none" | "0%") {
                continue;
            }
            if let Some(side) = PropId::BORDER_WIDTHS.iter().position(|width| width == prop) {
                reason.value = self.border(node, side, reason.value);
            }
            if matches!(prop, PropId::Width | PropId::Height) {
                let is_width = *prop == PropId::Width;
                let around = self.stage.session().scene().parent(node);
                let around = around.map(|node| {
                    let layers = self.layers(node);
                    self.called(node, &layers)
                });
                let scene = self.stage.session().scene();
                reason.steps = sizes::steps(scene, node, is_width, &around.unwrap_or_default());
                if let Some(size) = reason.steps.last().and_then(|step| step.size) {
                    reason.value = value::number_of(size) + "px";
                }
            }
            let alike = reasons.iter_mut().find(|(props, known)| {
                names::family(props[0]) == names::family(*prop) && known.is_like(&reason)
            });
            match alike {
                Some((props, _)) => props.push(*prop),
                None => reasons.push((vec![*prop], reason)),
            }
        }
        let named = reasons.into_iter().map(|(props, mut reason)| {
            reason.property = names::together(&props);
            reason
        });
        named.collect()
    }

    /// Why a component has its value for a property of its own.
    fn own_reason(&mut self, node: NodeId, layer: &Layer, name: &str) -> Option<Reason> {
        let id = layer.comp?;
        let cell = property(&self.program.comps[id], name)?;
        let ty = self.program.comps[id].cells[cell].ty;
        let window = self.stage.session().window();
        let value = self
            .stage
            .session()
            .runtime()
            .cell_for(window, node, id, cell);
        let mut chain = Vec::new();
        // The first one without a condition counts in any case, and what is behind it never does.
        let mut is_decided = false;
        for written in self.own(layer, Symbol::new(name)) {
            let now = match (is_decided, written.when.is_empty()) {
                (true, _) => Now::Weaker,
                (false, true) if chain.is_empty() => Now::Decides,
                (false, _) => Now::Perhaps,
            };
            is_decided |= written.when.is_empty();
            chain.push(self.said(layer, Some(written), None, now, None));
        }
        let default = self.program.comps[id]
            .props
            .iter()
            .find(|prop| prop.cell == cell);
        if let Some(default) = default.and_then(|prop| prop.default.as_ref()) {
            let place = self.default_of(id, name).unwrap_or(default.expr.span);
            chain.push(Said {
                now: match (is_decided, chain.is_empty()) {
                    (true, _) => Now::Weaker,
                    (false, true) => Now::Decides,
                    (false, false) => Now::Perhaps,
                },
                text: self.text(place).unwrap_or_else(|| "a value".to_owned()),
                value: None,
                origin: Origin::Default(layer.name.to_string()),
                when: None,
                place,
            });
        }
        let uses = match layer.given(cell).cloned() {
            Some(given) => self.uses(node, layer.home, &given),
            None => Vec::new(),
        };
        let value = value.and_then(|value| self.told(ty, &value));
        // Views and functions have no other form than how they are written.
        let decides = chain.iter().find(|said| said.now == Now::Decides);
        let value = value.or_else(|| Some(decides?.text.clone()));
        Some(Reason {
            property: name.to_owned(),
            component: Some(layer.name.to_string()),
            value: value.unwrap_or_else(|| "a value".to_owned()),
            chain,
            uses,
            ..Reason::default()
        })
    }

    /// Where the default of a property is written.
    fn default_of(&self, comp: CompId, name: &str) -> Option<Span> {
        let comp = &self.program.comps[comp];
        let file = comp.span.file;
        let module = &self.workspace.project().parsed(file).module;
        let all = declarations(self.workspace.sources(), file, module);
        let declared = all
            .iter()
            .find(|one| one.whole.touches(comp.span.start) && one.whole.touches(comp.span.end))?;
        declared.parts.iter().find(|part| part.name == name)?.value
    }

    /// The whole border of a side: `1px #d0d7de`.
    fn border(&mut self, node: NodeId, side: usize, width: String) -> String {
        if width == "0px" || width == "none" {
            return "none".to_owned();
        }
        let scene = self.stage.session().scene();
        let color = PropId::BORDER_COLORS[side];
        let color = value::written(color, &scene.prop(node, color));
        let style = PropId::BORDER_STYLES[side];
        match scene.prop(node, style) {
            Value::Enum(0) => format!("{width} {color}"),
            other => format!("{width} {} {color}", value::written(style, &other)),
        }
    }

    /// A name that means nothing for a view.
    fn unknown(&self, layers: &[Layer], name: &str) -> Failure {
        let comps = layers.iter().filter_map(|layer| layer.comp);
        let own = comps.flat_map(|comp| {
            let comp = &self.program.comps[comp];
            comp.props
                .iter()
                .map(|prop| comp.cells[prop.cell].name.as_str())
        });
        let every = PropId::ALL.iter().map(|prop| names::plain(*prop));
        let near = closest(name, own.chain(every).chain(names::VAGUE.iter().copied()));
        let of = layers.first().map_or("a view", |layer| layer.name.as_str());
        let failure = Failure::usage(format!("{of} has no property `{name}`"));
        match near {
            Some(near) => failure.hint(format!("Is it `{near}`?")),
            None => {
                failure.hint("Without a property, this lists all that something is said about.")
            }
        }
    }
}
