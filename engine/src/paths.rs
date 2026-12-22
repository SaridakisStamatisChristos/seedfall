//! Cheapest routes over land and water.
//!
//! Costs are small integers, so a ring of buckets (Dial's algorithm) replaces
//! a heap, and every step cost is worked out once when the map is made.

use crate::terrain::{biome, neighbours, Terrain, N, W};

const LAND: u8 = 0;
const SHALLOW: u8 = 1;
const OPEN: u8 = 2;
/// Larger than any single step, so the ring never overlaps itself.
const RING: usize = 128;

#[derive(Clone, Copy)]
struct Step {
    to: u16,
    kind: u8,
    cost: u8,
    diagonal: bool,
}

#[derive(Default)]
pub struct Paths {
    steps: Vec<Step>,
    first: Vec<u32>,
    cost: Vec<u16>,
    wet: Vec<bool>,
    touched: Vec<u16>,
    ring: Vec<Vec<u16>>,
}

fn stretch(cost: i32, diagonal: bool) -> i32 {
    if diagonal {
        cost * 14 / 10
    } else {
        cost
    }
}

impl Paths {
    pub fn new(land: &Terrain) -> Self {
        let (mut steps, mut first) = (Vec::with_capacity(N * 8), vec![0]);
        for i in 0..N {
            for n in neighbours(i) {
                let diagonal = n % W != i % W && n / W != i / W;
                let (kind, cost) = if land.is_land(n) {
                    let climb = i32::from(land.elev[n]) - i32::from(land.elev[i].max(0));
                    let rough = match land.biome[n] {
                        biome::DESERT | biome::JUNGLE => 5,
                        biome::ICE | biome::PEAK => 22,
                        _ => 0,
                    };
                    let river = if land.river[n] > 0 { 3 } else { 0 };
                    (LAND, 10 + (climb.abs() / 14).min(40) + rough - river)
                } else if neighbours(n).any(|m| land.is_land(m)) {
                    (SHALLOW, 0)
                } else {
                    (OPEN, 0)
                };
                steps.push(Step { to: n as u16, kind, cost: stretch(cost, diagonal) as u8, diagonal });
            }
            first.push(steps.len() as u32);
        }
        Self { steps, first, cost: vec![u16::MAX; N], wet: vec![false; N], touched: vec![], ring: vec![vec![]; RING] }
    }

    /// Visit cells outward from `from` in order of cost, up to `budget`, until
    /// `visit(cell, cost, crossed water)` returns false. `sea`: 0 hugs the
    /// shore, 1 sails, 2 roams the ocean.
    pub fn spread(
        &mut self,
        land: &Terrain,
        from: usize,
        budget: u16,
        sea: u8,
        mut visit: impl FnMut(u16, u16, bool) -> bool,
    ) {
        let water = [15, 6, 4][sea as usize];
        self.cost[from] = 0;
        self.wet[from] = false;
        self.touched.push(from as u16);
        self.ring[0].push(from as u16);
        let (mut cost, mut idle) = (0usize, 0);
        'outer: while idle < RING {
            let slot = cost % RING;
            if self.ring[slot].is_empty() {
                cost += 1;
                idle += 1;
                continue;
            }
            idle = 0;
            let mut at = 0;
            while at < self.ring[slot].len() {
                let i = self.ring[slot][at] as usize;
                at += 1;
                if self.cost[i] as usize != cost {
                    continue; // reached more cheaply already
                }
                if !visit(i as u16, cost as u16, self.wet[i]) {
                    break 'outer;
                }
                let launch = if land.is_land(i) { 14 } else { 0 };
                for s in &self.steps[self.first[i] as usize..self.first[i + 1] as usize] {
                    let step = match s.kind {
                        LAND => usize::from(s.cost),
                        OPEN if sea == 0 => continue,
                        _ => stretch(water + launch, s.diagonal) as usize,
                    };
                    let (n, next) = (s.to as usize, cost + step);
                    if next <= budget as usize && next < self.cost[n] as usize {
                        if self.cost[n] == u16::MAX {
                            self.touched.push(s.to);
                        }
                        self.cost[n] = next as u16;
                        self.wet[n] = self.wet[i] || s.kind != LAND;
                        self.ring[next % RING].push(s.to);
                    }
                }
            }
            self.ring[slot].clear();
        }
        self.ring.iter_mut().for_each(Vec::clear);
        for i in self.touched.drain(..) {
            self.cost[i as usize] = u16::MAX;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::DEFAULT_RULES;

    /// Compare with a plain relax-until-stable search, which cannot be subtly wrong.
    #[test]
    fn matches_exhaustive_relaxation() {
        let land = Terrain::new(3, &DEFAULT_RULES);
        let mut paths = Paths::new(&land);
        for (from, sea) in (0..N).filter(|&i| land.is_land(i)).step_by(2500).flat_map(|i| [(i, 0u8), (i, 1), (i, 2)]) {
            let budget = 160;
            let mut slow = vec![u32::MAX; N];
            slow[from] = 0;
            loop {
                let mut changed = false;
                for i in (0..N).filter(|&i| land.is_land(i) || sea > 0 || paths_shallow(&land, i)) {
                    if slow[i] == u32::MAX {
                        continue;
                    }
                    for s in &paths.steps[paths.first[i] as usize..paths.first[i + 1] as usize] {
                        let step = match s.kind {
                            LAND => u32::from(s.cost),
                            OPEN if sea == 0 => continue,
                            _ => {
                                let base = [15, 6, 4][sea as usize] + if land.is_land(i) { 14 } else { 0 };
                                stretch(base, s.diagonal) as u32
                            }
                        };
                        if slow[i] + step <= budget && slow[i] + step < slow[s.to as usize] {
                            slow[s.to as usize] = slow[i] + step;
                            changed = true;
                        }
                    }
                }
                if !changed {
                    break;
                }
            }
            let mut fast = vec![u32::MAX; N];
            let mut last = 0;
            paths.spread(&land, from, budget as u16, sea, |c, cost, _| {
                assert!(cost >= last && fast[c as usize] == u32::MAX, "visited out of order or twice");
                last = cost;
                fast[c as usize] = u32::from(cost);
                true
            });
            assert!(fast == slow, "from {from} sea {sea}");
        }
    }

    fn paths_shallow(land: &Terrain, i: usize) -> bool {
        neighbours(i).any(|n| land.is_land(n))
    }
}
