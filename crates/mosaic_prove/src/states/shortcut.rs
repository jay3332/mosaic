//! Inputs with which a component gets somewhere in one turn.
//!
//! A count gets to 100000 by a hundred thousand clicks, or by one if whoever uses the component says how much a click adds.

use mosaic_solver::Formula;

use super::plan::World;
use super::values::Fixed;
use super::walk::Walk;

/// The most turns that are tried after the start.
const MOST_TURNS: usize = 12;

/// The most values from outside that stay as they were, if they can.
const MOST_KEPT: usize = 24;

impl Walk<'_, '_> {
    /// What comes from outside, if one turn after the start gets to these cells then. The window is the same as in `world`, and the rest is
    /// as far as possible.
    pub(super) fn shortcut(&mut self, goal: &[Fixed], world: &World) -> Option<World> {
        let mut ways: Vec<(usize, usize)> = Vec::new();
        for first in &self.explored.first {
            for next in &self.explored.out[first.to] {
                let way = (first.turn, self.explored.edges[*next].turn);
                if ways.len() < MOST_TURNS && !ways.contains(&way) {
                    ways.push(way);
                }
            }
        }
        ways.into_iter()
            .find_map(|(start, turn)| self.in_two(start, turn, goal, world))
    }

    fn in_two(
        &mut self,
        start: usize,
        turn: usize,
        goal: &[Fixed],
        world: &World,
    ) -> Option<World> {
        if !self.can_be_tried(turn) {
            return None;
        }
        let first = self.after(start);
        let after = self.after(turn);
        let mut facts = self.explored.happens(start);
        facts.extend(self.explored.happens(turn));
        facts.extend(self.only_planned(turn));
        let cells = self.cells.clone();
        let m = self.explored.m();
        let same = cells.iter().zip(&first);
        facts.extend(same.map(|(cell, first)| m.equal(&cell.before, first)));
        let there = after.iter().zip(goal);
        facts.extend(there.map(|(value, fixed)| m.pin(value, fixed)));
        let [width, height] = world.size.clone();
        let g = &m.g;
        facts.extend([
            g.window.0.eq(width.clone()),
            g.window.1.eq(height.clone()),
            g.given_width.eq(width),
            g.given_height.eq(height),
        ]);
        self.queries += 1;
        let mut model = self.explored.model_of(facts.clone())?;
        for pin in world.pins.iter().take(MOST_KEPT) {
            if !model.holds(pin) {
                let more: Vec<Formula> = facts.iter().chain([pin]).cloned().collect();
                self.queries += 1;
                let Some(closer) = self.explored.model_of(more) else {
                    continue;
                };
                model = closer;
            }
            facts.push(pin.clone());
        }
        Some(self.world(&model))
    }
}
