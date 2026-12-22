//! The map: continents, erosion, rivers, weather and soil. Integers only.

use crate::link::{rule, Rules};
use crate::rng::{draw, fbm, isqrt, noise, P};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub const W: usize = 256;
pub const H: usize = 144;
pub const N: usize = W * H;
/// Marks the absence of a cell, settlement or realm.
pub const NONE: u16 = u16::MAX;

pub mod biome {
    pub const SEA: u8 = 0;
    pub const ICE: u8 = 1;
    pub const TUNDRA: u8 = 2;
    pub const TAIGA: u8 = 3;
    pub const FOREST: u8 = 4;
    pub const GRASS: u8 = 5;
    pub const STEPPE: u8 = 6;
    pub const DESERT: u8 = 7;
    pub const SAVANNA: u8 = 8;
    pub const JUNGLE: u8 = 9;
    pub const PEAK: u8 = 10;
}

pub struct Terrain {
    /// Metres; negative under water.
    pub elev: Vec<i16>,
    /// Tenths of a degree Celsius, before the warmth rule.
    temp: Vec<i16>,
    /// 0..=255, before the rain rule.
    rain: Vec<u8>,
    pub biome: Vec<u8>,
    /// River size, 0 for none.
    pub river: Vec<u8>,
    /// Where each land cell drains to.
    pub down: Vec<u16>,
    pub coast: Vec<bool>,
    /// What the soil gives in an ordinary year, 0..=255. Follows the rules.
    pub fert: Vec<u8>,
    /// How dry the land is, 0 (wet) to 255 (parched). Follows the rules.
    pub dry: Vec<u8>,
    /// Summed fertility around a cell, for judging town sites.
    pub site: Vec<i32>,
}

/// The up-to-eight neighbours of a cell.
pub fn neighbours(i: usize) -> impl Iterator<Item = usize> {
    let (x, y) = ((i % W) as i32, (i / W) as i32);
    const D: [(i32, i32); 8] = [(0, -1), (-1, 0), (1, 0), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)];
    D.into_iter().filter_map(move |(dx, dy)| {
        let (nx, ny) = (x + dx, y + dy);
        (nx >= 0 && ny >= 0 && nx < W as i32 && ny < H as i32).then(|| ny as usize * W + nx as usize)
    })
}

/// Straight-line distance in tenths of a cell.
pub fn distance(a: usize, b: usize) -> i64 {
    let dx = (a % W) as i64 - (b % W) as i64;
    let dy = (a / W) as i64 - (b / W) as i64;
    isqrt((dx * dx + dy * dy) * 100)
}

fn raw_height(seed: u64) -> Vec<i64> {
    let s = |n| draw(seed, 0, P::Terrain, n, 0);
    let (a, b, c, d) = (s(1), s(2), s(3), s(4));
    let q = |v: usize, scale: i64| ((v as i64) << 16) / scale;
    (0..N)
        .map(|i| {
            let (x, y) = (i % W, i / W);
            // Warp the coordinates so coastlines wander.
            let wx = q(x, 58) + fbm(c, q(x, 40), q(y, 40), 3) / 2;
            let wy = q(y, 58) + fbm(d, q(x, 40), q(y, 40), 3) / 2;
            let base = fbm(a, wx, wy, 6);
            let ridge = 65536 - (noise(b, wx * 2, wy * 2).abs() * 2).min(65536);
            let ridge = (ridge * ridge) >> 16;
            let mask = (base + 20000).clamp(0, 65536);
            let relief = (ridge * mask) >> 17;
            // Sink the frame so the world is an ocean with lands in it.
            let edge = |v: usize, max: usize| {
                let m = v.min(max - 1 - v) as i64;
                if m < 22 {
                    (22 - m) * (22 - m) * 190
                } else {
                    0
                }
            };
            base + relief - edge(x, W) - edge(y, H)
        })
        .collect()
}

/// Priority-flood from the sea: gives every land cell a way down to it.
/// Returns cells in the order reached (downstream first).
fn drain(h: &[i64], down: &mut [u16]) -> Vec<usize> {
    let mut seen = vec![false; N];
    let mut heap = BinaryHeap::new();
    let mut order = Vec::with_capacity(N);
    for i in 0..N {
        if h[i] < 0 {
            seen[i] = true;
            if neighbours(i).any(|n| h[n] >= 0) {
                heap.push(Reverse((h[i], i)));
            }
        }
    }
    while let Some(Reverse((level, i))) = heap.pop() {
        if h[i] >= 0 {
            order.push(i);
        }
        for n in neighbours(i) {
            if !seen[n] {
                seen[n] = true;
                down[n] = i as u16;
                heap.push(Reverse((h[n].max(level + 1), n)));
            }
        }
    }
    order
}

fn flow(order: &[usize], down: &[u16], rain: impl Fn(usize) -> i64) -> Vec<i64> {
    let mut acc: Vec<i64> = (0..N).map(rain).collect();
    for &i in order.iter().rev() {
        acc[down[i] as usize] += acc[i];
    }
    acc
}

/// Prevailing winds carry sea moisture inland and lose it on high ground.
fn rainfall(elev: &[i64]) -> Vec<u8> {
    let mut rain = vec![0i64; N];
    for y in 0..H {
        let lat = (y as i64 * 2 - H as i64).abs() * 100 / H as i64; // 0 equator .. 100 pole
        let west_to_east = (30..70).contains(&lat);
        let belt = match lat {
            0..=16 => 150,
            17..=30 => 150 - (lat - 16) * 5,
            31..=50 => 80 + (lat - 30) * 3,
            _ => 140 - (lat - 50),
        };
        let mut wet = 600i64;
        for step in 0..W {
            let x = if west_to_east { step } else { W - 1 - step };
            let i = y * W + x;
            if elev[i] < 0 {
                wet = (wet + 45).min(1000);
                rain[i] = belt;
            } else {
                let ahead = if west_to_east { (x + 1).min(W - 1) } else { x.saturating_sub(1) };
                let lift = (elev[y * W + ahead] - elev[i]).max(0) / 6;
                let fall = (wet * (14 + lift.min(120)) / 1000).max(1);
                wet = (wet - fall * 3 / 4 + 4).max(60);
                rain[i] = belt * wet / 640 + lift.min(60);
            }
        }
    }
    // Two soft passes so rain bands do not print as stripes.
    for _ in 0..2 {
        let src = rain.clone();
        for i in 0..N {
            let (sum, n) = neighbours(i).fold((src[i] * 2, 2), |(s, n), j| (s + src[j], n + 1));
            rain[i] = sum / n;
        }
    }
    rain.iter().map(|&r| r.clamp(0, 255) as u8).collect()
}

impl Terrain {
    pub fn new(seed: u64, rules: &Rules) -> Self {
        let raw = raw_height(seed);
        let mut sorted = raw.clone();
        sorted.sort_unstable();
        let land_percent = 17 + usize::from(rules[rule::LAND]) * 13 / 10;
        let sea = sorted[N * (100 - land_percent) / 100];
        let (top, floor) = ((sorted[N - 1] - sea).max(1), (sea - sorted[0]).max(1));
        // Metres, with most land low and a few real mountains.
        let mut h: Vec<i64> = raw
            .iter()
            .map(|&r| {
                if r >= sea {
                    let t = (r - sea) * 1000 / top;
                    3 + t * 900 / 1000 + t * t / 1000 * t / 1000 * 3600 / 1000
                } else {
                    -4 - (sea - r) * 4200 / floor
                }
            })
            .collect();

        let mut down = vec![NONE; N];
        for _ in 0..4 {
            let order = drain(&h, &mut down);
            let acc = flow(&order, &down, |_| 1);
            for &i in &order {
                let drop = h[i] - h[down[i] as usize].max(0);
                if drop > 0 {
                    let cut = drop * isqrt(acc[i] * 16).min(120) / 260;
                    h[i] = (h[i] - cut).max(1);
                }
            }
        }
        let order = drain(&h, &mut down);
        let rain = rainfall(&h);
        let acc = flow(&order, &down, |i| i64::from(rain[i]) / 8);
        let river: Vec<u8> = (0..N)
            .map(|i| if h[i] >= 0 && acc[i] > 420 { (isqrt(acc[i]) / 8).clamp(1, 24) as u8 } else { 0 })
            .collect();
        for i in 0..N {
            if h[i] < 0 {
                down[i] = NONE;
            }
        }
        let temp: Vec<i16> = (0..N)
            .map(|i| {
                let lat = ((i / W) as i64 * 2 - H as i64).abs() * 1000 / H as i64;
                let wobble = noise(seed ^ 77, ((i % W) as i64) << 11, ((i / W) as i64) << 11) >> 11;
                (285 - lat * lat / 1000 * 400 / 1000 - h[i].max(0) * 6 / 100 + wobble) as i16
            })
            .collect();
        let coast = (0..N).map(|i| h[i] >= 0 && neighbours(i).any(|n| h[n] < 0)).collect();
        let mut t = Self {
            elev: h.iter().map(|&m| m as i16).collect(),
            temp,
            rain,
            biome: vec![0; N],
            river,
            down,
            coast,
            fert: vec![0; N],
            dry: vec![0; N],
            site: vec![0; N],
        };
        t.apply_climate(rules);
        t.biome = (0..N).map(|i| t.classify(i, rules)).collect();
        t
    }

    pub fn is_land(&self, i: usize) -> bool {
        self.elev[i] >= 0
    }

    fn weather(&self, i: usize, rules: &Rules) -> (i64, i64) {
        let rain = i64::from(self.rain[i]) * (8 + i64::from(rules[rule::RAIN])) / 24;
        let temp = i64::from(self.temp[i]) + (i64::from(rules[rule::WARMTH]) - 16) * 9;
        (rain.min(255), temp)
    }

    fn classify(&self, i: usize, rules: &Rules) -> u8 {
        let (rain, temp) = self.weather(i, rules);
        match () {
            () if self.elev[i] < 0 => biome::SEA,
            () if temp < -60 => biome::ICE,
            () if self.elev[i] > 2100 => biome::PEAK,
            () if temp < 5 => biome::TUNDRA,
            () if temp < 60 => biome::TAIGA,
            () if rain < 42 => biome::DESERT,
            () if rain < 70 => biome::STEPPE,
            () if temp > 210 && rain > 135 => biome::JUNGLE,
            () if temp > 210 => biome::SAVANNA,
            () if rain > 100 => biome::FOREST,
            () => biome::GRASS,
        }
    }

    /// Recompute soil for the current rain and warmth. Called at genesis and
    /// again whenever an edict changes either.
    pub fn apply_climate(&mut self, rules: &Rules) {
        for i in 0..N {
            let e = i64::from(self.elev[i]);
            if e < 0 {
                continue;
            }
            let (rain, temp) = self.weather(i, rules);
            let warm = match temp {
                t if t < 0 => 0,
                0..=120 => temp * 100 / 120,
                121..=260 => 100,
                _ => (100 - (temp - 260) * 2).max(20),
            };
            let wet = match rain {
                r if r < 25 => r / 2,
                25..=120 => 12 + (rain - 25) * 88 / 95,
                121..=175 => 100,
                _ => (100 - (rain - 175)).max(45),
            };
            let steep = (100 - e / 22).max(4);
            let mut f = warm * wet * steep / 5200;
            if self.river[i] > 0 {
                f += (35 + i64::from(self.river[i]) * 4) * warm / 100;
            }
            if self.coast[i] {
                f += 22;
            }
            self.fert[i] = f.clamp(0, 255) as u8;
            self.dry[i] = (255 - rain * 2).clamp(0, 255) as u8;
        }
        // Box sum of radius 3, rows then columns.
        let rows: Vec<i32> = (0..N)
            .map(|i| {
                let (x, y) = (i % W, i / W);
                (x.saturating_sub(3)..=(x + 3).min(W - 1)).map(|v| i32::from(self.fert[y * W + v])).sum()
            })
            .collect();
        for i in 0..N {
            let (x, y) = (i % W, i / W);
            let area: i32 = (y.saturating_sub(3)..=(y + 3).min(H - 1)).map(|v| rows[v * W + x]).sum();
            let bonus = i32::from(self.river[i].min(10)) * 90 + i32::from(self.coast[i]) * 500;
            self.site[i] = if self.is_land(i) && self.fert[i] > 8 { area + bonus } else { 0 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::DEFAULT_RULES;

    #[test]
    fn rivers_run_downhill_to_the_sea() {
        for seed in 0..4 {
            let t = Terrain::new(seed, &DEFAULT_RULES);
            for i in (0..N).filter(|&i| t.is_land(i)) {
                let (mut at, mut steps) = (i, 0);
                while t.is_land(at) {
                    at = t.down[at] as usize;
                    steps += 1;
                    assert!(steps < N, "cell {i} never reaches the sea");
                }
            }
        }
    }

    #[test]
    fn land_rule_sets_the_share_of_land() {
        let share = |level| {
            let mut r = DEFAULT_RULES;
            r[rule::LAND] = level;
            let t = Terrain::new(5, &r);
            (0..N).filter(|&i| t.is_land(i)).count() * 100 / N
        };
        assert!((15..=19).contains(&share(0)));
        assert!((36..=39).contains(&share(16)));
        assert!((55..=59).contains(&share(31)));
    }
}
