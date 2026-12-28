//! What something unknown is like in an example: a box with a size of its own.

use mosaic_solver::Formula;

use super::{Content, Ext, Geometry, Metric, NodeId};

impl Geometry<'_> {
    /// Conditions under which each unknown node is a box of a fixed size that does nothing else. They aren't facts: a caller can pass
    /// anything. But an example can only run with something, and this is the simplest.
    pub(crate) fn plain_boxes(&self) -> Vec<Formula> {
        let mut all = Vec::new();
        for (index, node) in self.nodes.iter().enumerate() {
            let id = NodeId(index as u32);
            if !matches!(node.content, Content::Unknown) {
                continue;
            }
            let style = &node.style;
            for limit in [&style.max_width, &style.max_height] {
                all.push(!&limit.set);
            }
            let parts = [&style.offset_x_part, &style.offset_y_part];
            for offset in [&style.offset_x, &style.offset_y].into_iter().chain(parts) {
                all.push(offset.eq(0));
            }
            all.push(style.align_self.is(|align| align.is_none()));
            all.push(style.sticky.is(|sticky| *sticky == mosaic_abi::Sticky::Off));
            all.push(style.column_span.is(|n| *n <= 1) & style.row_span.is(|n| *n <= 1));
            all.extend(self.shrinks.get(&id).map(|shrinks| !shrinks));
            all.extend(self.scrolls_inside.get(&id).map(|scrolls| !scrolls));
            let sides = [
                (
                    &style.width,
                    &style.min_width,
                    &[Metric::Width, Metric::Natural, Metric::Least][..],
                ),
                (
                    &style.height,
                    &style.min_height,
                    &[Metric::Height, Metric::NaturalHeight, Metric::OwnHeight][..],
                ),
            ];
            for ((extent, least, metrics), sideways) in sides.into_iter().zip([true, false]) {
                all.push(extent.is(|extent| matches!(extent, Ext::Px(_))));
                all.extend(self.fills.get(&(id, sideways)).map(|fills| !fills));
                let size = extent.iter().find_map(|(_, extent)| match extent {
                    Ext::Px(size) => Some(size),
                    _ => None,
                });
                let Some(size) = size else { continue };
                all.push(least.set.clone() & least.value.eq(size));
                let known = metrics.iter().filter_map(|metric| self.known(id, *metric));
                all.extend(known.map(|known| known.eq(size)));
                let item = self.items.get(&(id, sideways));
                all.extend(item.map(|item| item.base.eq(size)));
            }
        }
        all
    }
}
