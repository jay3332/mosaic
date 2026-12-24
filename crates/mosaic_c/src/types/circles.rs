//! Which types lead back to themselves, and to each other.

/// For each number, the group of numbers that lead to each other through `edges`; 0 for those that don't lead back to themselves.
pub fn circles(edges: Vec<Vec<usize>>) -> Vec<u32> {
    Groups::find(edges)
}

struct Groups {
    edges: Vec<Vec<usize>>,
    order: Vec<u32>,
    low: Vec<u32>,
    stack: Vec<usize>,
    waits: Vec<bool>,
    next: u32,
    group: Vec<u32>,
    groups: u32,
}

impl Groups {
    fn find(edges: Vec<Vec<usize>>) -> Vec<u32> {
        let count = edges.len();
        let (order, low, group) = (vec![0; count], vec![0; count], vec![0; count]);
        let mut state = Self {
            edges,
            order,
            low,
            stack: Vec::new(),
            waits: vec![false; count],
            next: 1,
            group,
            groups: 0,
        };
        for id in 0..count {
            if state.order[id] == 0 {
                state.visit(id);
            }
        }
        state.group
    }

    /// Tarjan's algorithm, without calling itself, because types can be in long chains.
    fn visit(&mut self, start: usize) {
        let mut calls = vec![(start, 0)];
        while let Some((at, edge)) = calls.last_mut() {
            let at = *at;
            if *edge == 0 {
                self.order[at] = self.next;
                self.low[at] = self.next;
                self.next += 1;
                self.stack.push(at);
                self.waits[at] = true;
            }
            if let Some(&to) = self.edges[at].get(*edge) {
                *edge += 1;
                if self.order[to] == 0 {
                    calls.push((to, 0));
                } else if self.waits[to] {
                    self.low[at] = self.low[at].min(self.order[to]);
                }
                continue;
            }
            calls.pop();
            if let Some((from, _)) = calls.last() {
                self.low[*from] = self.low[*from].min(self.low[at]);
            }
            if self.low[at] == self.order[at] {
                let start = self
                    .stack
                    .iter()
                    .rposition(|x| *x == at)
                    .expect("it is on the stack");
                let group = self.stack.split_off(start);
                group.iter().for_each(|x| self.waits[*x] = false);
                if group.len() > 1 || self.edges[at].contains(&at) {
                    self.groups += 1;
                    for x in group {
                        self.group[x] = self.groups;
                    }
                }
            }
        }
    }
}
