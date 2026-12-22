//! The simulation. One call to [`World::step`] is one year.
//!
//! Order within a year: edicts, weather, harvest, trade and learning, plague,
//! settlement, diplomacy, war, unrest, succession, bookkeeping. Everything
//! iterates in index order over plain vectors, so there is nothing for two
//! machines to disagree about.

use crate::link::{rule, Edict, Genesis, Rules, YEARS};
use crate::names::Language;
use crate::paths::Paths;
use crate::rng::{below, chance, draw, isqrt, mix, noise, P};
use crate::terrain::{distance, neighbours, Terrain, H, N, NONE, W};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// Population is kept in 1/256ths of a person so slow growth is not rounded away.
const PERSON: i64 = 256;
const MAX_TOWNS_ALIVE: usize = 420;
const CATCHMENT: u16 = 125;

pub mod tech {
    pub const IRRIGATION: u32 = 0;
    pub const BRONZE: u32 = 1;
    pub const WHEEL: u32 = 2;
    pub const SAILING: u32 = 3;
    pub const WRITING: u32 = 4;
    pub const IRON: u32 = 5;
    pub const CALENDAR: u32 = 6;
    pub const AQUEDUCTS: u32 = 7;
    pub const COINAGE: u32 = 8;
    pub const CAVALRY: u32 = 9;
    pub const WATERMILL: u32 = 10;
    pub const COMPASS: u32 = 11;
    pub const MEDICINE: u32 = 12;
    pub const GUNPOWDER: u32 = 13;
    pub const PRINTING: u32 = 14;
    pub const ROTATION: u32 = 15;
    pub const COUNT: u32 = 16;
}

pub const TECH_NAMES: [&str; tech::COUNT as usize] = [
    "irrigation",
    "bronze",
    "the wheel",
    "sailing",
    "writing",
    "iron",
    "the calendar",
    "aqueducts",
    "coinage",
    "the stirrup",
    "the watermill",
    "the compass",
    "medicine",
    "gunpowder",
    "printing",
    "crop rotation",
];

const fn bit(t: u32) -> u32 {
    1 << t
}

const PREREQ: [u32; tech::COUNT as usize] = [
    0,
    0,
    0,
    0,
    bit(tech::CALENDAR),
    bit(tech::BRONZE),
    0,
    bit(tech::IRRIGATION) | bit(tech::WRITING),
    bit(tech::WRITING) | bit(tech::BRONZE),
    bit(tech::WHEEL) | bit(tech::BRONZE),
    bit(tech::WHEEL) | bit(tech::IRON),
    bit(tech::SAILING) | bit(tech::WRITING),
    bit(tech::WRITING) | bit(tech::AQUEDUCTS),
    bit(tech::IRON) | bit(tech::COINAGE) | bit(tech::MEDICINE),
    bit(tech::WRITING) | bit(tech::WATERMILL),
    bit(tech::CALENDAR) | bit(tech::IRON),
];

pub const TRAITS: [&str; 8] = ["conqueror", "builder", "scholar", "merchant", "pious", "cruel", "idle", "just"];
const EPITHETS: [&str; 8] =
    ["the Bold", "the Builder", "the Wise", "the Open-Handed", "the Pious", "the Cruel", "the Idle", "the Just"];
const WONDERS: [&str; 8] = [
    "the Great Library",
    "the Hanging Terraces",
    "the Sun Observatory",
    "the Colossus",
    "the Long Bridge",
    "the Hall of Laws",
    "the Thousand Steps",
    "the Tomb of Kings",
];
const FEVERS: [&str; 10] = [
    "Red Fever",
    "Grey Cough",
    "Sweating Death",
    "Black Spots",
    "Sleeping Sickness",
    "White Plague",
    "Harbour Fever",
    "Weeping Pox",
    "Shaking Fever",
    "Silent Death",
];

/// Event kinds, as the page sees them.
pub mod kind {
    pub const DAWN: u8 = 0;
    pub const TOWN: u8 = 1;
    pub const IDEA: u8 = 2;
    pub const WAR: u8 = 3;
    pub const CAPTURE: u8 = 4;
    pub const RAZE: u8 = 5;
    pub const PEACE: u8 = 6;
    pub const FALL: u8 = 7;
    pub const SPLIT: u8 = 8;
    pub const CRISIS: u8 = 9;
    pub const PLAGUE: u8 = 10;
    pub const FAMINE: u8 = 11;
    pub const RUIN: u8 = 12;
    pub const WONDER: u8 = 13;
    pub const EMPIRE: u8 = 14;
    pub const RULER: u8 = 15;
    pub const EDICT: u8 = 16;
    pub const SICK: u8 = 17;
}

pub struct Event {
    pub year: i32,
    pub kind: u8,
    /// 0 = marker only, 1 = detail, 2 = notable, 3 = turning point.
    pub weight: u8,
    pub cell: u16,
    pub realm: u16,
    pub other: u16,
    pub text: String,
}

#[derive(Clone, Copy)]
struct Road {
    to: u16,
    cost: u16,
    sea: bool,
}

pub struct Town {
    pub cell: u16,
    pub realm: u16,
    pub culture: u16,
    pub name: String,
    pub born: i32,
    /// Year it was lost, or -1.
    pub died: i32,
    pop: i64,
    store: i64,
    soil: i64,
    unrest: i64,
    hungry: bool,
    sick: i32,
    fever: u16,
    immune: i32,
    /// Looked for new land and found none; do not look again before this year.
    hemmed: i32,
    yields: i64,
    dryness: i64,
    trade: i64,
    cap: i64,
    reach: Vec<(u16, u8)>,
    roads: Vec<Road>,
    /// People, one entry per year from `born`.
    pub series: Vec<u32>,
}

impl Town {
    pub fn alive(&self) -> bool {
        self.died < 0
    }
    pub fn people(&self) -> i64 {
        self.pop / PERSON
    }
}

pub struct Reign {
    pub from: i32,
    pub name: String,
    pub nature: u8,
}

pub struct Realm {
    pub name: String,
    pub culture: u16,
    pub capital: u16,
    pub parent: u16,
    pub colour: u8,
    pub born: i32,
    pub died: i32,
    /// Same key in two worlds means the same realm: founded in the same year
    /// at the same place under the same name.
    pub key: u32,
    techs: u32,
    pub ideas: Vec<(i32, u8)>,
    pub reigns: Vec<Reign>,
    reign_ends: i32,
    gains: i32,
    towns: i64,
    pop: i64,
    peak: i64,
    army: i64,
    weary: i64,
    shaken: i64,
    empire: bool,
    last_wonder: i32,
    last_famine: i32,
    pub series: Vec<u32>,
}

impl Realm {
    pub fn alive(&self) -> bool {
        self.died < 0
    }
    fn knows(&self, t: u32) -> bool {
        self.techs & bit(t) != 0
    }
    fn nature(&self) -> u8 {
        self.reigns.last().map_or(6, |r| r.nature)
    }
}

struct War {
    a: u16,
    b: u16,
    since: i32,
    taken: [i32; 2],
}

struct Fever {
    name: String,
    origin: u16,
    since: i32,
    strength: i64,
    dead: i64,
    towns: i64,
    active: bool,
}

pub struct Mark {
    pub cell: u16,
    pub kind: u8,
    pub name: String,
}

pub struct World {
    pub genesis: Genesis,
    seed: u64,
    rules: Rules,
    pub year: i32,
    pub land: Terrain,
    pub towns: Vec<Town>,
    pub realms: Vec<Realm>,
    pub cultures: Vec<String>,
    tongues: Vec<Language>,
    taken: Vec<String>,
    wars: Vec<War>,
    fevers: Vec<Fever>,
    grudge: BTreeMap<(u16, u16), i64>,
    truce: BTreeMap<(u16, u16), i32>,
    pub events: Vec<Event>,
    pub marks: Vec<Mark>,
    /// Which town works each cell, and the realm that implies.
    worked: Vec<u16>,
    owner: Vec<u16>,
    town_at: Vec<u16>,
    crowd: Vec<u8>,
    dirty: bool,
    // Territory changes, reversible: cell, before, after; `year_at[y]..year_at[y+1]`.
    pub year_at: Vec<u32>,
    pub delta: Vec<[u16; 3]>,
    pub hashes: Vec<u64>,
    pub world_pop: Vec<u32>,
    pub wars_fought: u32,
    pub battles: u32,
    pub fever_dead: i64,
    pub widest: (u32, u16, i32),
    paths: Paths,
}

fn pair(a: u16, b: u16) -> (u16, u16) {
    (a.min(b), a.max(b))
}

fn thousands(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Round for prose: chronicles do not know the last digit.
fn about(n: i64) -> String {
    let unit = match n {
        0..=999 => 10,
        1000..=99_999 => 100,
        _ => 1000,
    };
    thousands((n / unit).max(1) * unit)
}

impl World {
    pub fn new(genesis: Genesis) -> Self {
        let seed = genesis.seed_bits();
        let rules = genesis.rules;
        let land = Terrain::new(seed, &rules);
        let paths = Paths::new(&land);
        let mut w = Self {
            genesis,
            seed,
            rules,
            year: 0,
            land,
            towns: vec![],
            realms: vec![],
            cultures: vec![],
            tongues: vec![],
            taken: vec![],
            wars: vec![],
            fevers: vec![],
            grudge: BTreeMap::new(),
            truce: BTreeMap::new(),
            events: vec![],
            marks: vec![],
            worked: vec![NONE; N],
            owner: vec![NONE; N],
            town_at: vec![NONE; N],
            crowd: vec![0; N],
            dirty: true,
            year_at: vec![0],
            delta: vec![],
            hashes: vec![],
            world_pop: vec![],
            wars_fought: 0,
            battles: 0,
            fever_dead: 0,
            widest: (0, NONE, 0),
            paths,
        };
        w.name_the_map();
        w.first_peoples();
        w.assign_land();
        w.census();
        w.record();
        w
    }

    /// Run to the end of history.
    pub fn run(&mut self) {
        while self.year < YEARS {
            self.step();
        }
    }

    pub fn step(&mut self) {
        if self.year >= YEARS {
            return;
        }
        self.year += 1;
        self.edicts();
        self.harvest();
        self.exchange();
        self.plague();
        self.settle();
        self.war();
        self.unrest();
        self.succession();
        if self.dirty || self.year % 4 == 0 {
            self.assign_land();
        }
        self.census();
        self.record();
    }

    pub fn final_hash(&self) -> u64 {
        *self.hashes.last().unwrap_or(&0)
    }

    fn roll(&self, p: P, a: u64, b: u64) -> u64 {
        draw(self.seed, self.year, p, a, b)
    }

    /// Luck that belongs to a town. It folds in the exact head count, so what
    /// happens somewhere depends on who is there: change one life and only that
    /// place, and whoever it then touches, can turn out differently.
    fn town_luck(&self, p: P, t: usize, b: u64) -> u64 {
        self.roll(p, t as u64, b ^ (self.towns[t].pop as u64) << 20)
    }

    /// Luck that belongs to a realm, on the same principle.
    fn realm_luck(&self, p: P, r: u16, b: u64) -> u64 {
        self.roll(p, r.into(), b ^ (self.realms[r as usize].pop as u64) << 20)
    }

    fn rule(&self, r: usize) -> i64 {
        i64::from(self.rules[r])
    }

    fn say(&mut self, kind: u8, weight: u8, cell: u16, realm: u16, other: u16, text: String) {
        self.events.push(Event { year: self.year, kind, weight, cell, realm, other, text });
    }

    fn living(&self) -> Vec<usize> {
        (0..self.towns.len()).filter(|&t| self.towns[t].alive()).collect()
    }

    fn realm_of(&self, t: usize) -> usize {
        self.towns[t].realm as usize
    }

    // ---- genesis -----------------------------------------------------------

    fn name_the_map(&mut self) {
        let tongue = Language::new(self.seed, 9_999);
        // Widest waters: cells farthest from any land, kept well apart.
        let mut dist = vec![u16::MAX; N];
        let mut queue: Vec<usize> = (0..N).filter(|&i| self.land.is_land(i)).collect();
        queue.iter().for_each(|&i| dist[i] = 0);
        let mut at = 0;
        while at < queue.len() {
            let i = queue[at];
            at += 1;
            for n in neighbours(i) {
                if dist[n] == u16::MAX {
                    dist[n] = dist[i] + 1;
                    queue.push(n);
                }
            }
        }
        let inland = |i: usize| (14..W - 14).contains(&(i % W)) && (8..H - 8).contains(&(i / W));
        let mut seas: Vec<usize> = vec![];
        for _ in 0..3 {
            let best = (0..N)
                .filter(|&i| inland(i) && seas.iter().all(|&s| distance(s, i) > 700))
                .max_by_key(|&i| (dist[i], Reverse(i)));
            if let Some(i) = best.filter(|&i| dist[i] != u16::MAX && dist[i] > 6) {
                seas.push(i);
            }
        }
        for (n, &i) in seas.iter().enumerate() {
            let name = tongue.place(100 + n as u64, &mut self.taken);
            let name = if n == 0 { format!("{name} Ocean") } else { format!("Sea of {name}") };
            self.marks.push(Mark { cell: i as u16, kind: 0, name });
        }
        let mut peaks: Vec<usize> = vec![];
        for n in 0..3 {
            let best = (0..N)
                .filter(|&i| self.land.elev[i] > 1500 && peaks.iter().all(|&s| distance(s, i) > 400))
                .max_by_key(|&i| (self.land.elev[i], Reverse(i)));
            if let Some(i) = best {
                peaks.push(i);
                let name = tongue.place(200 + n, &mut self.taken);
                self.marks.push(Mark { cell: i as u16, kind: 1, name: format!("Mt {name}") });
            }
        }
    }

    fn first_peoples(&mut self) {
        let want = 2 + self.rules[rule::PEOPLES] as usize / 2;
        let score: Vec<i64> = (0..N)
            .map(|i| i64::from(self.land.site[i]) * (500 + below(self.roll(P::Site, i as u64, 0), 700) as i64))
            .collect();
        let mut homes: Vec<usize> = vec![];
        let mut gap = 260;
        while homes.len() < want && gap > 40 {
            let best = (0..N)
                .filter(|&i| score[i] > 0 && homes.iter().all(|&h| distance(h, i) >= gap))
                .max_by_key(|&i| (score[i], Reverse(i)));
            match best {
                Some(i) => homes.push(i),
                None => gap -= 40,
            }
        }
        for cell in homes {
            let id = self.tongues.len();
            let tongue = Language::new(self.seed, id as u64);
            self.cultures.push(tongue.realm(7_000, &mut self.taken));
            self.tongues.push(tongue);
            let realm = self.new_realm(id as u16, NONE, cell);
            let town = self.new_town(cell, realm, id as u16, 1200 * PERSON);
            self.realms[realm as usize].capital = town;
            let text = format!(
                "The {} people light their first hearths at {}.",
                self.cultures[id], self.towns[town as usize].name
            );
            self.say(kind::DAWN, 2, cell as u16, realm, NONE, text);
        }
    }

    // ---- making things -----------------------------------------------------

    fn new_realm(&mut self, culture: u16, parent: u16, cell: usize) -> u16 {
        let id = self.realms.len() as u16;
        let salt = u64::from(self.year as u32) << 16 | cell as u64;
        let name = self.tongues[culture as usize].realm(salt, &mut self.taken);
        // The least-used ink, avoiding the parent's, counted near and far.
        let mut used = [0i64; 16];
        for r in self.realms.iter().filter(|r| r.alive()) {
            let away = distance(self.towns.get(r.capital as usize).map_or(cell, |t| t.cell as usize), cell);
            used[r.colour as usize] += 2 + (900 - away).max(0) / 60;
        }
        if parent != NONE {
            used[self.realms[parent as usize].colour as usize] += 100;
        }
        let colour = (0..16usize).min_by_key(|&c| (used[c], self.roll(P::Colour, c as u64, salt))).unwrap_or(0) as u8;
        let (techs, ideas) = match self.realms.get(parent as usize) {
            Some(p) => (p.techs, p.ideas.clone()),
            None => (0, vec![]),
        };
        let key = mix(salt ^ name.bytes().fold(0, |h, b| mix(h ^ u64::from(b)))) as u32;
        self.realms.push(Realm {
            name,
            culture,
            capital: NONE,
            parent,
            colour,
            born: self.year,
            died: -1,
            key,
            techs,
            ideas,
            reigns: vec![],
            reign_ends: 0,
            gains: 0,
            towns: 0,
            pop: 0,
            peak: 0,
            army: 0,
            weary: 0,
            shaken: 0,
            empire: false,
            last_wonder: -999,
            last_famine: -999,
            series: vec![],
        });
        self.crown(id);
        id
    }

    fn crown(&mut self, id: u16) {
        let r = &self.realms[id as usize];
        let n = (u64::from(r.key) << 8) ^ self.year as u64;
        let name = self.tongues[r.culture as usize].person(n);
        let nature = below(self.realm_luck(P::Trait, id, 0), 8) as u8;
        let a = below(self.realm_luck(P::Ruler, id, 1), 26);
        let b = below(self.realm_luck(P::Ruler, id, 2), 22);
        let year = self.year;
        let r = &mut self.realms[id as usize];
        r.reigns.push(Reign { from: year, name, nature });
        r.reign_ends = year + 4 + (a + b) as i32;
        r.gains = 0;
    }

    fn new_town(&mut self, cell: usize, realm: u16, culture: u16, pop: i64) -> u16 {
        let id = self.towns.len() as u16;
        let salt = u64::from(self.year as u32) << 16 | cell as u64;
        let name = self.tongues[culture as usize].place(salt, &mut self.taken);
        let mut reach: Vec<(u16, u8)> = vec![];
        self.paths.spread(&self.land, cell, CATCHMENT, 0, |c, cost, wet| {
            if !wet {
                reach.push((c, cost as u8));
            }
            true
        });
        for &(c, cost) in &reach {
            if cost < 22 && self.worked[c as usize] == NONE {
                self.worked[c as usize] = id;
            }
        }
        self.worked[cell] = id;
        self.town_at[cell] = id;
        self.press(cell, 1);
        self.towns.push(Town {
            cell: cell as u16,
            realm,
            culture,
            name,
            born: self.year,
            died: -1,
            pop,
            store: pop,
            soil: 1000,
            unrest: 0,
            hungry: false,
            sick: 0,
            fever: NONE,
            immune: 0,
            hemmed: 0,
            yields: i64::from(self.land.site[cell]) / 3,
            dryness: i64::from(self.land.dry[cell]),
            trade: 0,
            cap: pop,
            reach,
            roads: vec![],
            series: vec![],
        });
        self.realms[realm as usize].towns += 1;
        self.build_roads(id);
        self.dirty = true;
        id
    }

    /// Count towns nearby, so new ones keep their distance.
    fn press(&mut self, cell: usize, by: i32) {
        let (x, y) = (cell % W, cell / W);
        for ny in y.saturating_sub(5)..=(y + 5).min(H - 1) {
            for nx in x.saturating_sub(5)..=(x + 5).min(W - 1) {
                let c = &mut self.crowd[ny * W + nx];
                *c = (i32::from(*c) + by).max(0) as u8;
            }
        }
    }

    fn sea_mode(&self, realm: usize) -> (u8, u16) {
        let r = &self.realms[realm];
        match (r.knows(tech::COMPASS), r.knows(tech::SAILING)) {
            (true, _) => (2, 420),
            (_, true) => (1, 320),
            _ => (0, 230),
        }
    }

    /// Connect a town to its nearest neighbours by land or sea.
    fn build_roads(&mut self, id: u16) {
        let t = &self.towns[id as usize];
        let (cell, realm) = (t.cell as usize, t.realm as usize);
        let (sea, budget) = self.sea_mode(realm);
        let mut found: Vec<Road> = vec![];
        let town_at = &self.town_at;
        self.paths.spread(&self.land, cell, budget, sea, |c, cost, wet| {
            let to = town_at[c as usize];
            if to != NONE && to != id {
                found.push(Road { to, cost, sea: wet });
            }
            found.len() < 9
        });
        for road in found {
            if !self.towns[id as usize].roads.iter().any(|r| r.to == road.to) {
                self.towns[id as usize].roads.push(road);
                self.towns[road.to as usize].roads.push(Road { to: id, ..road });
            }
        }
    }

    // ---- edicts ------------------------------------------------------------

    fn edicts(&mut self) {
        let due: Vec<Edict> = self.genesis.edicts.iter().copied().filter(|e| e.year == self.year).collect();
        for e in due {
            if e.rule == rule::BUTTERFLY {
                if let Some(t) = self.living().into_iter().max_by_key(|&t| (self.towns[t].pop, Reverse(t))) {
                    self.towns[t].pop += PERSON;
                    let text =
                        format!("In {}, one child is born who otherwise would not have been.", self.towns[t].name);
                    let (cell, realm) = (self.towns[t].cell, self.towns[t].realm);
                    self.say(kind::EDICT, 3, cell, realm, NONE, text);
                }
                continue;
            }
            let up = e.level >= self.rules[e.rule];
            self.rules[e.rule] = e.level;
            if e.rule == rule::RAIN || e.rule == rule::WARMTH {
                self.land.apply_climate(&self.rules);
                self.dirty = true;
            }
            let text = match (e.rule, up) {
                (rule::RAIN, true) => "The skies open. Rain falls where it seldom fell.",
                (rule::RAIN, false) => "The rains begin to fail across the world.",
                (rule::WARMTH, true) => "The winters soften, and the ice draws back.",
                (rule::WARMTH, false) => "A long cold settles on the world.",
                (rule::VOLATILITY, true) => "The weather turns wild and will not be read.",
                (rule::VOLATILITY, false) => "The seasons grow steady.",
                (rule::FERTILITY, true) => "Cradles fill in every land.",
                (rule::FERTILITY, false) => "Fewer children are born, and no one can say why.",
                (rule::SICKNESS, true) => "Something foul enters the wells.",
                (rule::SICKNESS, false) => "Old sicknesses lose their grip.",
                (rule::AMBITION, true) => "A hunger for conquest takes hold of rulers everywhere.",
                (rule::AMBITION, false) => "Swords go to rust. War falls out of fashion.",
                (rule::COHESION, true) => "Old oaths are remembered, and peoples hold together.",
                (rule::COHESION, false) => "Loyalty wears thin in every realm.",
                (rule::INVENTION, true) => "A restless curiosity spreads through the workshops.",
                (rule::INVENTION, false) => "New ideas are met with silence.",
                (rule::TRADE, true) => "Markets open their gates to strangers.",
                (rule::TRADE, false) => "Harbours close, and roads fall quiet.",
                (_, true) => "The young look to the horizon and pack their things.",
                (_, false) => "People stay where they were born.",
            };
            self.say(kind::EDICT, 3, NONE, NONE, NONE, text.into());
        }
    }

    // ---- land and food -----------------------------------------------------

    /// Share the land out: each cell goes to the town with the strongest pull.
    fn assign_land(&mut self) {
        let mut pull = vec![u32::MAX; N];
        self.worked.fill(NONE);
        for t in self.living() {
            let town = &self.towns[t];
            let people = town.people().max(1);
            let size = i64::from(64 - people.leading_zeros()) * 8; // 8 per doubling
            let radius = (size - 16).clamp(24, i64::from(CATCHMENT)) as u8;
            for &(c, cost) in &town.reach {
                if cost > radius {
                    break;
                }
                let p = (u32::from(cost) + 6) * 1024 / (size as u32 + 20);
                if p < pull[c as usize] {
                    pull[c as usize] = p;
                    self.worked[c as usize] = t as u16;
                }
            }
        }
        for t in self.living() {
            // A town always holds the ground it stands on.
            self.worked[self.towns[t].cell as usize] = t as u16;
            self.towns[t].yields = 0;
            self.towns[t].dryness = 0;
        }
        let mut cells = vec![0i64; self.towns.len()];
        for i in 0..N {
            let t = self.worked[i] as usize;
            if t < self.towns.len() {
                let f = i64::from(self.land.fert[i]);
                self.towns[t].yields += f;
                self.towns[t].dryness += i64::from(self.land.dry[i]) * f;
                cells[t] += 1;
            }
        }
        for t in &mut self.towns {
            t.dryness /= t.yields.max(1);
        }
        let mut spans = vec![0u32; self.realms.len()];
        for (t, n) in cells.iter().enumerate() {
            spans[self.towns[t].realm as usize] += *n as u32;
        }
        for (r, &n) in spans.iter().enumerate() {
            if n > self.widest.0 {
                self.widest = (n, r as u16, self.year);
            }
        }
        self.dirty = false;
    }

    /// This year's harvest around a cell, in thousandths of an ordinary one.
    fn weather(&self, cell: usize, dry: i64) -> i64 {
        // Steeper than linear: 0 at the bottom, 15 at the default, 61 at the top.
        let wild = self.rule(rule::VOLATILITY);
        let wild = (wild * wild * wild / 256 + wild) / 2 * 53 / 73 + wild * 20 / 73;
        let (x, y) = ((cell % W) as i64, (cell / W) as i64);
        let t = i64::from(self.year) << 16;
        let s = mix(self.seed ^ P::Climate as u64);
        // Bad years, bad generations, bad centuries.
        let quick = noise(s ^ 1, t / 5 + (x << 16) / 45, (y << 16) / 45);
        let slow = noise(s ^ 2, t / 31 + (x << 16) / 90, (y << 16) / 70);
        let long = noise(s ^ 3, t / 190, 1 << 15);
        let anomaly = (quick * 280 + slow * 260 + long * 220) >> 16;
        1000 + anomaly * wild / 16 * (500 + dry * 4) / 1000
    }

    fn harvest(&mut self) {
        let growth = 3 + self.rule(rule::FERTILITY) * 9 / 8;
        let mut tribute = vec![0i64; self.realms.len()];
        let living = self.living();
        for &t in &living {
            let town = &self.towns[t];
            let realm = &self.realms[town.realm as usize];
            let mut skill = 1000;
            for (k, gain) in [
                (tech::IRRIGATION, 100 + town.dryness),
                (tech::CALENDAR, 80),
                (tech::IRON, 120),
                (tech::WATERMILL, 160),
                (tech::ROTATION, 260),
                (tech::AQUEDUCTS, 100),
            ] {
                if realm.knows(k) {
                    skill += gain;
                }
            }
            if realm.nature() == 1 {
                skill += 60;
            }
            let mut sky = self.weather(town.cell as usize, town.dryness);
            if sky < 1000 && realm.knows(tech::IRRIGATION) {
                sky = 1000 - (1000 - sky) * 6 / 10;
            }
            let normal = town.yields * PERSON * skill / 1000 * town.soil / 1000;
            let normal = normal * (1000 + town.trade.min(600)) / 1000;
            let cap = normal * sky.clamp(250, 1500) / 1000;
            self.towns[t].cap = cap;
            if self.towns[t].realm != NONE && realm.capital as usize != t {
                tribute[self.towns[t].realm as usize] += cap / 16;
            }
        }
        for t in living {
            let r = self.realm_of(t);
            if self.realms[r].capital as usize == t {
                self.towns[t].cap += tribute[r];
            }
            let granary = if self.realms[r].knows(tech::CALENDAR) { 2 } else { 1 };
            let town = &mut self.towns[t];
            let cap = town.cap.max(1);
            town.hungry = false;
            let mut lost = 0;
            if cap >= town.pop {
                town.store = (town.store + (cap - town.pop) / 2).min(town.pop * granary);
                town.pop += town.pop * growth / 1000 * (cap - town.pop) / cap;
            } else {
                let mut short = town.pop - cap;
                let eaten = short.min(town.store);
                town.store -= eaten;
                short -= eaten;
                lost = short * 35 / 100;
                town.pop -= lost + (town.pop - cap) / 60;
                town.hungry = short > 0;
            }
            town.soil = if town.pop * 100 > cap * 88 { town.soil - 3 } else { town.soil + 4 }.clamp(520, 1000);
            let (pop, cell, name) = (town.pop, town.cell, town.name.clone());
            if lost * 100 > pop * 6 && pop > 2500 * PERSON && self.year - self.realms[r].last_famine > 30 {
                self.realms[r].last_famine = self.year;
                let text = format!("The harvest fails at {name}. {} starve.", about(lost / PERSON));
                self.say(kind::FAMINE, 1, cell, r as u16, NONE, text);
            }
            if pop < 40 * PERSON {
                let age = self.year - self.towns[t].born;
                self.lose_town(t);
                let text = format!("{name} is abandoned after {age} years. Grass takes the streets.");
                self.say(kind::RUIN, if age > 150 { 2 } else { 1 }, cell, r as u16, NONE, text);
            }
        }
    }

    // ---- trade and ideas ---------------------------------------------------

    fn exchange(&mut self) {
        let trade = self.rule(rule::TRADE);
        let curiosity = self.rule(rule::INVENTION);
        let mut lessons: Vec<(u16, u16, u64)> = vec![];
        for t in self.living() {
            let r = self.towns[t].realm;
            let mut score = 0;
            for road in &self.towns[t].roads {
                let o = &self.towns[road.to as usize];
                if !o.alive() || self.at_war(r, o.realm) {
                    continue;
                }
                score += isqrt(o.people()) * 40 / (30 + i64::from(road.cost));
                if o.realm != r && road.to as usize > t {
                    lessons.push((r, o.realm, (t as u64) << 16 | u64::from(road.to)));
                }
            }
            let realm = &self.realms[r as usize];
            let mut bonus = score * trade / 16;
            if realm.knows(tech::COINAGE) {
                bonus = bonus * 14 / 10;
            }
            if realm.nature() == 3 {
                bonus = bonus * 13 / 10;
            }
            self.towns[t].trade = bonus;
        }
        // Ideas travel along roads between realms.
        for (a, b, salt) in lessons {
            for (from, to) in [(a, b), (b, a)] {
                let gap = self.realms[from as usize].techs & !self.realms[to as usize].techs;
                if gap == 0 || !chance(self.realm_luck(P::Learn, to, salt), 110 * trade) {
                    continue;
                }
                let known = self.realms[to as usize].techs;
                if let Some(k) = (0..tech::COUNT).find(|&k| gap & bit(k) != 0 && PREREQ[k as usize] & !known == 0) {
                    let text = format!(
                        "{} learns {} from {}.",
                        self.realms[to as usize].name, TECH_NAMES[k as usize], self.realms[from as usize].name
                    );
                    self.gain_idea(to, k, 1, text);
                }
            }
        }
        for r in 0..self.realms.len() {
            if !self.realms[r].alive() {
                continue;
            }
            let realm = &self.realms[r];
            let mut ppm = isqrt(realm.pop / PERSON) * curiosity * 2 / 3;
            if realm.nature() == 2 {
                ppm = ppm * 16 / 10;
            }
            if realm.knows(tech::PRINTING) {
                ppm = ppm * 14 / 10;
            }
            if chance(self.realm_luck(P::Invent, r as u16, 0), ppm) {
                let known = realm.techs;
                let open: Vec<u32> =
                    (0..tech::COUNT).filter(|&k| known & bit(k) == 0 && PREREQ[k as usize] & !known == 0).collect();
                if !open.is_empty() {
                    let k = open[below(self.realm_luck(P::InventPick, r as u16, 0), open.len() as u64) as usize];
                    let first = self.realms.iter().all(|o| !o.knows(k));
                    let capital = &self.towns[realm.capital as usize].name;
                    let text = if first {
                        format!(
                            "In {capital}, someone works out {}. The world has not seen it before.",
                            TECH_NAMES[k as usize]
                        )
                    } else {
                        format!("{} discovers {} for itself.", realm.name, TECH_NAMES[k as usize])
                    };
                    self.gain_idea(r as u16, k, if first { 2 } else { 1 }, text);
                }
            }
        }
    }

    fn gain_idea(&mut self, r: u16, k: u32, weight: u8, text: String) {
        let year = self.year;
        let realm = &mut self.realms[r as usize];
        realm.techs |= bit(k);
        realm.ideas.push((year, k as u8));
        let cell = self.towns[realm.capital as usize].cell;
        self.say(kind::IDEA, weight, cell, r, NONE, text);
        if k == tech::SAILING || k == tech::COMPASS {
            for t in self.living() {
                let c = self.towns[t].cell as usize;
                if self.towns[t].realm == r && (self.land.coast[c] || neighbours(c).any(|n| self.land.coast[n])) {
                    self.build_roads(t as u16);
                }
            }
        }
    }

    // ---- plague ------------------------------------------------------------

    fn plague(&mut self) {
        let foul = self.rule(rule::SICKNESS);
        let living = self.living();
        for &t in &living {
            let town = &self.towns[t];
            if town.sick == 0
                && town.immune < self.year
                && town.people() > 6000
                && chance(self.town_luck(P::Plague, t, 0), foul * isqrt(town.people()) / 30)
            {
                let r = self.town_luck(P::Plague, t, 1);
                let name = format!("{} {}", town.name, FEVERS[below(r, FEVERS.len() as u64) as usize]);
                let id = self.fevers.len() as u16;
                self.fevers.push(Fever {
                    name,
                    origin: t as u16,
                    since: self.year,
                    strength: 60 + below(mix(r), 180) as i64,
                    dead: 0,
                    towns: 0,
                    active: true,
                });
                self.infect(t, id);
            }
        }
        let mut next: Vec<(usize, u16)> = vec![];
        for &t in &living {
            if self.towns[t].sick == 0 {
                continue;
            }
            let id = self.towns[t].fever;
            for road in &self.towns[t].roads {
                let o = road.to as usize;
                let ppm = (150_000 + self.fevers[id as usize].strength * 1_500 - i64::from(road.cost) * 1_900)
                    .max(12_000)
                    * (foul + 16)
                    / 32;
                let open = self.towns[o].alive() && self.towns[o].sick == 0 && self.towns[o].immune < self.year;
                if open && chance(self.town_luck(P::Spread, t, road.to.into()), ppm) {
                    next.push((o, id));
                }
            }
            let healing = self.realms[self.realm_of(t)].knows(tech::MEDICINE);
            let town = &mut self.towns[t];
            let rate = self.fevers[id as usize].strength / if healing { 3 } else { 1 };
            let dead = town.pop * rate / 1000;
            town.pop -= dead;
            town.sick -= 1;
            if town.sick == 0 {
                town.immune = self.year + 55;
            }
            self.fevers[id as usize].dead += dead / PERSON;
            self.fever_dead += dead / PERSON;
        }
        for (t, id) in next {
            if self.towns[t].sick == 0 && self.towns[t].alive() {
                self.infect(t, id);
            }
        }
        for id in 0..self.fevers.len() {
            if !self.fevers[id].active {
                continue;
            }
            let still = self.towns.iter().any(|t| t.alive() && t.sick > 0 && t.fever as usize == id);
            if !still {
                self.fevers[id].active = false;
                let f = &self.fevers[id];
                if f.towns >= 4 {
                    let weight = if f.dead > 60_000 { 3 } else { 2 };
                    let years = (self.year - f.since).max(1);
                    let text = format!(
                        "The {} burns out after {years} years and {} towns. It has killed {}.",
                        f.name,
                        f.towns,
                        about(f.dead)
                    );
                    let cell = self.towns[f.origin as usize].cell;
                    self.say(kind::PLAGUE, weight, cell, NONE, NONE, text);
                }
            }
        }
    }

    fn infect(&mut self, t: usize, id: u16) {
        self.towns[t].sick = 2;
        self.towns[t].fever = id;
        self.fevers[id as usize].towns += 1;
        let (cell, realm) = (self.towns[t].cell, self.towns[t].realm);
        self.say(kind::SICK, 0, cell, realm, id, String::new());
        if self.fevers[id as usize].towns == 4 {
            let f = &self.fevers[id as usize];
            let text = format!("The {} jumps from town to town along the trade roads.", f.name);
            let cell = self.towns[f.origin as usize].cell;
            self.say(kind::PLAGUE, 2, cell, NONE, NONE, text);
        }
    }

    // ---- settling ----------------------------------------------------------

    fn settle(&mut self) {
        let wander = self.rule(rule::WANDERLUST);
        let living = self.living();
        let mut count = living.len();
        let sites: Vec<usize> = (0..N).filter(|&i| self.land.site[i] >= 1400 && self.crowd[i] == 0).collect();
        let richest = i64::from(self.land.site.iter().copied().max().unwrap_or(0));
        for t in living {
            let town = &self.towns[t];
            let full = town.pop * 100 / town.cap.max(1);
            if count >= MAX_TOWNS_ALIVE || town.people() < 420 || full < 45 || town.sick > 0 || town.hemmed > self.year
            {
                continue;
            }
            let ppm = (8_000 + wander * 3_600) * if town.hungry { 2 } else { 1 };
            if !chance(self.town_luck(P::Found, t, 0), ppm) {
                continue;
            }
            let (cell, realm, culture) = (town.cell as usize, town.realm, town.culture);
            let (sea, budget) = self.sea_mode(realm as usize);
            let budget = if sea == 0 { 90 + wander as u16 * 5 } else { budget / 2 + wander as u16 * 8 };
            // Most late searches find nothing, so first ask whether any open site
            // could be in range at all, at the cheapest cost per cell there is.
            let cheapest = [7, 6, 4][sea as usize];
            let hope = sites.iter().any(|&i| {
                self.crowd[i] == 0
                    && distance(cell, i) * cheapest / 14 <= i64::from(budget)
                    && (self.worked[i] == NONE || self.towns[self.worked[i] as usize].realm == realm)
            });
            if !hope {
                self.towns[t].hemmed = self.year + 40;
                continue;
            }
            let mut best: Option<(i64, u16, bool)> = None;
            let mut paths = std::mem::take(&mut self.paths);
            paths.spread(&self.land, cell, budget, sea, |c, cost, wet| {
                let i = c as usize;
                let free = match self.worked[i] {
                    NONE => true,
                    holder => self.towns[holder as usize].realm == realm,
                };
                if self.land.site[i] >= 1400 && self.crowd[i] == 0 && free {
                    let luck = 850 + below(self.town_luck(P::Site, t, i as u64), 300) as i64;
                    let score = i64::from(self.land.site[i]) * luck / (400 + i64::from(cost) * 2);
                    if best.is_none_or(|b| score > b.0) {
                        best = Some((score, c, wet));
                    }
                }
                // Stop once even the richest soil could not make up the distance.
                best.is_none_or(|b| richest * 1150 / (400 + i64::from(cost) * 2) > b.0)
            });
            self.paths = paths;
            let Some((_, c, wet)) = best else {
                self.towns[t].hemmed = self.year + 40;
                continue;
            };
            let movers = self.towns[t].pop / 5;
            self.towns[t].pop -= movers;
            count += 1;
            // Before writing, colonists often simply stop answering to home.
            let far = distance(cell, c as usize) > 90;
            let loose = 340_000 - self.rule(rule::COHESION) * 9_000;
            let letters = self.realms[realm as usize].knows(tech::WRITING);
            let free = far && !letters && chance(self.town_luck(P::Found, t, 1), loose);
            if free {
                let child = self.new_realm(culture, realm, c as usize);
                let id = self.new_town(c as usize, child, culture, movers);
                self.realms[child as usize].capital = id;
                let text = format!(
                    "Settlers from {} found {} and answer to no one. They call their land {}.",
                    self.towns[t].name, self.towns[id as usize].name, self.realms[child as usize].name
                );
                self.say(kind::TOWN, 1, c, child, realm, text);
            } else {
                let id = self.new_town(c as usize, realm, culture, movers);
                let over = if wet && distance(cell, c as usize) > 200 { " across the water" } else { "" };
                let text =
                    format!("Families from {} found {}{over}.", self.towns[t].name, self.towns[id as usize].name);
                self.say(kind::TOWN, if over.is_empty() { 0 } else { 1 }, c, realm, NONE, text);
            }
        }
    }

    // ---- war ---------------------------------------------------------------

    fn at_war(&self, a: u16, b: u16) -> bool {
        a != b && self.wars.iter().any(|w| pair(w.a, w.b) == pair(a, b))
    }

    fn muster(&mut self) {
        for r in 0..self.realms.len() {
            let fronts = self.wars.iter().filter(|w| w.a as usize == r || w.b as usize == r).count() as i64;
            let realm = &mut self.realms[r];
            let mut skill = 1000;
            for (k, gain) in [
                (tech::BRONZE, 200),
                (tech::IRON, 300),
                (tech::CAVALRY, 350),
                (tech::GUNPOWDER, 700),
                (tech::WHEEL, 100),
            ] {
                if realm.knows(k) {
                    skill += gain;
                }
            }
            if realm.nature() == 0 {
                skill += 250;
            }
            realm.army = realm.pop / PERSON / 14 * skill / 1000 / fronts.max(1) + 1;
        }
    }

    fn war(&mut self) {
        self.muster();
        let mut borders: BTreeMap<(u16, u16), i64> = BTreeMap::new();
        for t in self.living() {
            let a = self.towns[t].realm;
            for road in &self.towns[t].roads {
                let o = &self.towns[road.to as usize];
                if o.alive() && a < o.realm && road.cost < 200 {
                    *borders.entry((a, o.realm)).or_insert(0) += 1;
                }
            }
        }
        for (&(p, q), &roads) in &borders {
            if self.at_war(p, q) || self.truce.get(&(p, q)).is_some_and(|&y| y > self.year) {
                continue;
            }
            for (a, b) in [(p, q), (q, p)] {
                let busy = self.wars.iter().filter(|w| [w.a, w.b].contains(&a)).count();
                let (ra, rb) = (&self.realms[a as usize], &self.realms[b as usize]);
                if busy >= 2 || ra.weary > 400 || self.at_war(a, b) {
                    continue;
                }
                let ratio = ra.army * 100 / rb.army.max(1);
                let nerve = match ratio {
                    ..=50 => 1,
                    51..=90 => 5,
                    91..=140 => 12,
                    141..=300 => 20,
                    _ => 26,
                };
                let bitter = 10 + self.grudge.get(&pair(a, b)).copied().unwrap_or(0) / 12;
                let nature = match ra.nature() {
                    0 => 24,
                    5 => 14,
                    3 | 6 | 7 => 6,
                    _ => 10,
                };
                let ambition = self.rule(rule::AMBITION);
                let ppm = ambition * ambition * 9 * nerve / 10 * bitter / 10 * nature / 10 * (4 + roads.min(8)) / 8;
                if chance(self.realm_luck(P::War, a, b.into()), ppm) {
                    self.declare(a, b);
                    break;
                }
            }
        }
        let mut i = 0;
        while i < self.wars.len() {
            if self.campaign(i) {
                self.wars.remove(i);
            } else {
                i += 1;
            }
        }
        for r in &mut self.realms {
            r.weary = (r.weary - 12).max(0);
        }
        for g in self.grudge.values_mut() {
            *g = (*g - 1).max(0);
        }
    }

    fn declare(&mut self, a: u16, b: u16) {
        self.wars.push(War { a, b, since: self.year, taken: [0, 0] });
        self.wars_fought += 1;
        let (ra, rb) = (&self.realms[a as usize], &self.realms[b as usize]);
        let who = ra.reigns.last().map_or("", |r| r.name.as_str());
        let old = self.grudge.get(&pair(a, b)).copied().unwrap_or(0) > 90;
        let text = match (old, ra.nature()) {
            (true, _) => format!("The old quarrel wakes. {who} of {} marches on {} again.", ra.name, rb.name),
            (_, 0) => match self.realm_luck(P::Text, a, b.into()) % 3 {
                0 => format!("{who} of {} wants more. War with {}.", ra.name, rb.name),
                1 => format!("{who} of {} redraws the map at dinner. {} is not consulted.", ra.name, rb.name),
                _ => format!("{who} of {} promises the army land, and it is land {} already owns.", ra.name, rb.name),
            },
            (_, 3) => format!("{} closes its markets to {}, then sends soldiers.", ra.name, rb.name),
            (_, 4) => match self.realm_luck(P::Text, a, b.into()) % 3 {
                0 => format!("{who} of {} has a vision. The army crosses into {}.", ra.name, rb.name),
                1 => format!("The priests of {} find that {} has the wrong gods.", ra.name, rb.name),
                _ => format!("{who} of {} vows to free a shrine in {}. No one there had asked.", ra.name, rb.name),
            },
            (_, 5) => match self.realm_luck(P::Text, a, b.into()) % 4 {
                0 => format!("{who} of {} sends back the envoys of {} without their hands.", ra.name, rb.name),
                1 => format!("{who} of {} burns the border villages of {} to begin the season.", ra.name, rb.name),
                2 => format!("{} hangs a trader from {}. It is meant as a declaration.", ra.name, rb.name),
                _ => format!("{who} of {} needs an enemy and settles on {}.", ra.name, rb.name),
            },
            _ => match self.realm_luck(P::Text, a, b.into()) % 4 {
                0 => format!("{} goes to war with {}.", ra.name, rb.name),
                1 => format!("A quarrel over grazing land sets {} against {}.", ra.name, rb.name),
                2 => format!("{} refuses tribute to {}. The horns sound by spring.", rb.name, ra.name),
                _ => format!("The armies of {} cross the border of {}.", ra.name, rb.name),
            },
        };
        let cell = self.towns[rb.capital as usize].cell;
        let weight = if ra.towns.min(rb.towns) >= 8 { 2 } else { 1 };
        self.say(kind::WAR, weight, cell, a, b, text);
    }

    /// One season of one war. Returns true when it is over.
    fn campaign(&mut self, i: usize) -> bool {
        let (a, b, since) = (self.wars[i].a, self.wars[i].b, self.wars[i].since);
        if !self.realms[a as usize].alive() || !self.realms[b as usize].alive() {
            return true;
        }
        let salt = self.realm_luck(P::Battle, a, 9) ^ self.realm_luck(P::Battle, b, 8);
        let (sa, sb) = (self.realms[a as usize].army, self.realms[b as usize].army);
        let a_moves = below(self.roll(P::Battle, salt, 0), (sa + sb).min(1 << 31) as u64) < sa as u64;
        let (x, y, side) = if a_moves { (a, b, 0) } else { (b, a, 1) };
        let sails = self.realms[x as usize].knows(tech::SAILING);
        let home = |r: u16| self.towns[self.realms[r as usize].capital as usize].cell as usize;
        let (hx, hy) = (home(x), home(y));
        let fade = |army: i64, from: usize, at: usize| army * 1000 / (1000 + distance(from, at) * 3);
        let mut target: Option<(i64, usize, i64)> = None;
        for t in self.living().into_iter().filter(|&t| self.towns[t].realm == x) {
            for road in &self.towns[t].roads {
                let o = &self.towns[road.to as usize];
                if !o.alive() || o.realm != y || (road.sea && !sails) || road.cost > 260 {
                    continue;
                }
                let hill = 1000 + i64::from(self.land.elev[o.cell as usize]) / 4;
                let guard =
                    (fade(self.realms[y as usize].army, hy, o.cell as usize) / 2 + o.people() / 12) * hill / 1000;
                let score = guard * (300 + i64::from(road.cost)) / 300;
                if target.is_none_or(|b| score < b.0) {
                    target = Some((score, road.to as usize, guard));
                }
            }
        }
        if let Some((_, t, guard)) = target {
            self.battles += 1;
            let force = fade(self.realms[x as usize].army, hx, self.towns[t].cell as usize);
            let luck = 600 + below(self.roll(P::Battle, salt, 1), 900) as i64;
            self.towns[t].pop -= self.towns[t].pop / 40;
            self.realms[x as usize].weary += 26;
            self.realms[y as usize].weary += 26;
            if force * luck / 1000 > guard {
                self.wars[i].taken[side] += 1;
                self.realms[x as usize].gains += 1;
                self.realms[y as usize].weary += 40;
                if self.take_town(t, x, y) {
                    return true;
                }
            } else {
                self.realms[x as usize].weary += 45;
                let cell = self.towns[t].cell;
                let text = format!("{} holds. {} is thrown back.", self.towns[t].name, self.realms[x as usize].name);
                self.say(kind::CAPTURE, 0, cell, y, x, text);
            }
        }
        if !self.realms[a as usize].alive() || !self.realms[b as usize].alive() {
            return true;
        }
        let years = self.year - since;
        let tired = self.realms[a as usize].weary.max(self.realms[b as usize].weary);
        let ppm = i64::from(years) * 22_000 + (tired - 180).max(0) * 900;
        if target.is_none() || (years >= 2 && chance(self.roll(P::Peace, salt, 0), ppm)) {
            let [ta, tb] = self.wars[i].taken;
            let truce = 20 + below(self.roll(P::Peace, salt, 1), 40) as i32;
            self.truce.insert(pair(a, b), self.year + truce);
            *self.grudge.entry(pair(a, b)).or_insert(0) += 40 + i64::from(ta + tb) * 12;
            let (na, nb) = (&self.realms[a as usize].name, &self.realms[b as usize].name);
            let text = match ta - tb {
                0 if ta == 0 => format!("{na} and {nb} make peace. Nothing has changed but the graves."),
                0 => format!("{na} and {nb} make peace, each holding the other's towns."),
                d if d > 0 => format!("{nb} sues for peace. {na} keeps {} of its towns.", d.abs()),
                d => format!("{na} sues for peace. {nb} keeps {} of its towns.", d.abs()),
            };
            let weight = if (ta - tb).abs() >= 5 { 2 } else { 1 };
            let cell = self.towns[self.realms[b as usize].capital as usize].cell;
            self.say(kind::PEACE, weight, cell, a, b, text);
            return true;
        }
        false
    }

    /// `x` has beaten `y` at town `t`. Returns true if that ended `y`.
    fn take_town(&mut self, t: usize, x: u16, y: u16) -> bool {
        let cell = self.towns[t].cell;
        let (nx, ny) = (self.realms[x as usize].name.clone(), self.realms[y as usize].name.clone());
        let name = self.towns[t].name.clone();
        let was_capital = self.realms[y as usize].capital as usize == t;
        let cruel = if self.realms[x as usize].nature() == 5 { 4 } else { 1 };
        let burn = self.rule(rule::AMBITION) * 2_200 * cruel;
        if !was_capital && chance(self.town_luck(P::Raze, t, 0), burn) {
            let dead = about(self.towns[t].people());
            self.lose_town(t);
            let weight = if self.towns[t].born + 200 < self.year { 2 } else { 1 };
            self.say(kind::RAZE, weight, cell, x, y, format!("{nx} burns {name} to the ground. {dead} lived there."));
            return !self.realms[y as usize].alive();
        }
        self.towns[t].pop -= self.towns[t].pop / 8;
        self.hand_over(t, x);
        self.towns[t].unrest = 450;
        if !self.realms[y as usize].alive() {
            let age = self.year - self.realms[y as usize].born;
            let text = format!("{name} falls to {nx}, and with it {ny}, after {age} years.");
            self.say(
                kind::FALL,
                match age {
                    300.. => 3,
                    80.. => 2,
                    _ => 1,
                },
                cell,
                y,
                x,
                text,
            );
            return true;
        }
        if was_capital {
            let left: Vec<usize> = self.living().into_iter().filter(|&o| self.towns[o].realm == y).collect();
            if left.len() <= 4 {
                for o in left {
                    self.hand_over(o, x);
                    self.towns[o].unrest = 380;
                }
                let age = self.year - self.realms[y as usize].born;
                let text = format!("{name} opens its gates. {ny} kneels to {nx} after {age} years.");
                self.say(
                    kind::FALL,
                    match age {
                        300.. => 3,
                        80.. => 2,
                        _ => 1,
                    },
                    cell,
                    y,
                    x,
                    text,
                );
                return true;
            }
            self.realms[y as usize].shaken = 260;
            let seat = self.towns[self.realms[y as usize].capital as usize].name.clone();
            self.say(kind::CAPTURE, 2, cell, x, y, format!("{nx} takes {name}. The court of {ny} flees to {seat}."));
        } else {
            self.say(kind::CAPTURE, 1, cell, x, y, format!("{nx} takes {name} from {ny}."));
        }
        false
    }

    /// Move a town to another realm, closing its old realm if that was the last.
    fn hand_over(&mut self, t: usize, to: u16) {
        let from = self.towns[t].realm;
        self.towns[t].realm = to;
        self.realms[to as usize].towns += 1;
        self.leave(t, from);
    }

    fn lose_town(&mut self, t: usize) {
        let cell = self.towns[t].cell as usize;
        self.towns[t].died = self.year;
        self.towns[t].pop = 0;
        self.town_at[cell] = NONE;
        self.press(cell, -1);
        self.dirty = true;
        self.leave(t, self.towns[t].realm);
    }

    fn leave(&mut self, t: usize, from: u16) {
        self.dirty = true;
        self.realms[from as usize].towns -= 1;
        if self.realms[from as usize].towns == 0 {
            self.realms[from as usize].died = self.year;
        } else if self.realms[from as usize].capital as usize == t {
            let next = self
                .living()
                .into_iter()
                .filter(|&o| self.towns[o].realm == from && o != t)
                .max_by_key(|&o| (self.towns[o].pop, Reverse(o)));
            if let Some(o) = next {
                self.realms[from as usize].capital = o as u16;
            }
        }
    }

    // ---- holding together --------------------------------------------------

    fn unrest(&mut self) {
        let glue = self.rule(rule::COHESION) * 20;
        let living = self.living();
        for &t in &living {
            let town = &self.towns[t];
            let realm = &self.realms[town.realm as usize];
            if realm.capital as usize == t {
                self.towns[t].unrest = 0;
                continue;
            }
            let seat = &self.towns[realm.capital as usize];
            let mut far = distance(seat.cell as usize, town.cell as usize);
            for (k, pct) in [(tech::WHEEL, 85), (tech::WRITING, 82), (tech::CAVALRY, 88), (tech::PRINTING, 85)] {
                if realm.knows(k) {
                    far = far * pct / 100;
                }
            }
            let mut heat = far * 13 / 10 + isqrt(realm.towns) * 72 + realm.weary / 6 + realm.shaken;
            if town.culture != realm.culture {
                heat += 170;
            }
            if town.hungry {
                heat += 160;
            }
            if town.sick > 0 {
                heat += 60;
            }
            heat += match realm.nature() {
                5 => 90,
                6 => 50,
                4 => -40,
                7 => -90,
                _ => 0,
            };
            if self.year - realm.last_wonder < 60 {
                heat -= 90;
            }
            let goal = (heat - 40 - glue).clamp(0, 1000);
            self.towns[t].unrest += (goal - self.towns[t].unrest) / 7;
            // Peoples living together slowly become one.
            let calm = self.towns[t].unrest < 300;
            if calm && town_differs(&self.towns[t], &self.realms) && chance(self.town_luck(P::Culture, t, 0), 9_000) {
                self.towns[t].culture = self.realms[self.realm_of(t)].culture;
            }
        }
        for r in 0..self.realms.len() {
            if !self.realms[r].alive() || self.realms[r].towns < 2 {
                continue;
            }
            let worst = living
                .iter()
                .copied()
                .filter(|&t| self.towns[t].alive() && self.towns[t].realm as usize == r)
                .max_by_key(|&t| (self.towns[t].unrest, Reverse(t)));
            let Some(t) = worst else { continue };
            let u = self.towns[t].unrest;
            if u > 500 && chance(self.realm_luck(P::Revolt, r as u16, 0), (u - 440) * 120) {
                self.revolt(t, r as u16);
            }
        }
    }

    fn revolt(&mut self, t: usize, old: u16) {
        // The rising spreads to restless neighbours of the same realm.
        let mut rebels = vec![t];
        let mut at = 0;
        let limit = (self.realms[old as usize].towns * 3 / 5).max(1) as usize;
        while at < rebels.len() && rebels.len() < limit {
            let roads = self.towns[rebels[at]].roads.clone();
            at += 1;
            for road in roads {
                let o = road.to as usize;
                let town = &self.towns[o];
                let joins = town.alive()
                    && town.realm == old
                    && self.realms[old as usize].capital as usize != o
                    && town.unrest > 330
                    && !rebels.contains(&o);
                if joins && rebels.len() < limit {
                    rebels.push(o);
                }
            }
        }
        let cell = self.towns[t].cell;
        let mut culture = self.towns[t].culture;
        let away = distance(cell as usize, self.towns[self.realms[old as usize].capital as usize].cell as usize);
        // Far-off rebels who have been gone long enough speak a new tongue.
        let mut drifted = false;
        if away > 450
            && culture == self.realms[old as usize].culture
            && self.year - self.towns[t].born > 60
            && self.tongues.len() < 60
        {
            let id = self.tongues.len();
            let tongue = self.tongues[culture as usize].daughter(self.seed, id as u64);
            self.cultures.push(tongue.realm(7_000, &mut self.taken));
            self.tongues.push(tongue);
            culture = id as u16;
            drifted = true;
        }
        let new = self.new_realm(culture, old, cell as usize);
        let seat = rebels.iter().copied().max_by_key(|&o| (self.towns[o].pop, Reverse(o))).unwrap_or(t);
        for &o in &rebels {
            if self.towns[o].culture == self.realms[old as usize].culture && drifted {
                self.towns[o].culture = culture;
            }
            self.hand_over(o, new);
            self.towns[o].unrest = 0;
        }
        self.realms[new as usize].capital = seat as u16;
        let n = rebels.len();
        let (name, from, place) = (
            self.realms[new as usize].name.clone(),
            self.realms[old as usize].name.clone(),
            self.towns[t].name.clone(),
        );
        let hungry = self.towns[t].hungry;
        let why = if hungry {
            "Bread is short and the tax men come anyway."
        } else if away > 400 {
            "The capital is a rumour there."
        } else if self.realms[old as usize].weary > 200 {
            match self.town_luck(P::Text, t, 0) % 3 {
                0 => "The war has taken too many sons.",
                1 => "Deserters come home with their spears.",
                _ => "They will not pay for another campaign.",
            }
        } else if self.realms[old as usize].shaken > 0 {
            "No one agrees who rules."
        } else {
            match self.town_luck(P::Text, t, 1) % 4 {
                0 => "They have paid enough tribute.",
                1 => "A governor is found dead at his table.",
                2 => "They keep the roads and stop the taxes.",
                _ => "It begins as a riot over salt.",
            }
        };
        let text = if n == 1 {
            format!("{place} breaks from {from} and calls itself {name}. {why}")
        } else {
            format!("{place} rises, and {n} towns leave {from} to become {name}. {why}")
        };
        let weight = if n >= 12 {
            3
        } else if n >= 4 {
            2
        } else {
            1
        };
        self.say(kind::SPLIT, weight, cell, new, old, text);
        if chance(self.town_luck(P::RevoltWar, t, 0), 300_000) {
            self.wars.push(War { a: old, b: new, since: self.year, taken: [0, 0] });
            self.wars_fought += 1;
        } else {
            self.truce.insert(pair(old, new), self.year + 15);
        }
        *self.grudge.entry(pair(old, new)).or_insert(0) += 60;
    }

    fn succession(&mut self) {
        for r in 0..self.realms.len() {
            if !self.realms[r].alive() {
                continue;
            }
            self.realms[r].shaken = (self.realms[r].shaken - 14).max(0);
            let cell = self.towns[self.realms[r].capital as usize].cell;
            let (towns, name) = (self.realms[r].towns, self.realms[r].name.clone());
            if self.realms[r].reign_ends <= self.year {
                if let Some(reign) = self.realms[r].reigns.last() {
                    let years = self.year - reign.from;
                    let (gains, nature) = (self.realms[r].gains, reign.nature as usize);
                    let title = if gains >= 4 { "the Conqueror" } else { EPITHETS[nature] };
                    if gains >= 4 || (years >= 38 && towns >= 5) {
                        let deed = if gains >= 4 { format!(", taker of {gains} towns,") } else { String::new() };
                        let text = format!("{} {title}{deed} dies after ruling {name} for {years} years.", reign.name);
                        self.say(kind::RULER, if gains >= 10 { 2 } else { 1 }, cell, r as u16, NONE, text);
                    }
                }
                self.crown(r as u16);
                let ppm = (90_000 + isqrt(towns) * 26_000 - self.rule(rule::COHESION) * 7_000).max(4_000);
                if towns >= 4 && chance(self.realm_luck(P::Crisis, r as u16, 0), ppm) {
                    self.realms[r].shaken = 330;
                    let heir = self.realms[r].reigns.last().map_or(String::new(), |x| x.name.clone());
                    let text = match self.realm_luck(P::Text, r as u16, 0) % 4 {
                        0 => format!("{name} splits over its heir. {heir} holds the capital and little else."),
                        1 => format!("Two crowns are made in {name} in one week. {heir} wears the heavier."),
                        2 => format!("{heir} inherits {name}, a cousin's army and an empty treasury."),
                        _ => format!("Half of {name} swears to {heir}. The other half waits to see."),
                    };
                    self.say(kind::CRISIS, if towns >= 20 { 3 } else { 2 }, cell, r as u16, NONE, text);
                }
            }
            if towns >= 18 && !self.realms[r].empire {
                self.realms[r].empire = true;
                let ruler = self.realms[r].reigns.last().map_or(String::new(), |x| x.name.clone());
                let text = format!("{ruler} takes the title of emperor. {name} now holds {towns} towns.");
                self.say(kind::EMPIRE, 3, cell, r as u16, NONE, text);
            }
            let seat = self.realms[r].capital as usize;
            let rich = self.towns[seat].people() > 14_000 && self.realms[r].weary < 80;
            if rich
                && self.year - self.realms[r].last_wonder > 160
                && chance(self.realm_luck(P::Wonder, r as u16, 0), 9_000)
            {
                self.realms[r].last_wonder = self.year;
                let what = WONDERS[below(self.realm_luck(P::Wonder, r as u16, 1), 8) as usize];
                let text = format!("{} completes {what}. Travellers come for years to see it.", self.towns[seat].name);
                self.say(kind::WONDER, 2, cell, r as u16, NONE, text);
            }
            // A realm that has lost most of its people forgets things.
            let realm = &self.realms[r];
            if realm.pop * 100 < realm.peak * 35 && realm.peak > 30_000 * PERSON {
                self.realms[r].peak = self.realms[r].pop * 2;
                let known: Vec<u32> = (0..tech::COUNT)
                    .filter(|&k| {
                        self.realms[r].knows(k)
                            && (0..tech::COUNT).all(|o| !self.realms[r].knows(o) || PREREQ[o as usize] & bit(k) == 0)
                    })
                    .collect();
                if !known.is_empty() && chance(self.realm_luck(P::Forget, r as u16, 0), 600_000) {
                    let k = known[below(self.realm_luck(P::Forget, r as u16, 1), known.len() as u64) as usize];
                    self.realms[r].techs &= !bit(k);
                    self.realms[r].ideas.retain(|i| u32::from(i.1) != k);
                    let text =
                        format!("A dark age in {name}. No one left alive understands {}.", TECH_NAMES[k as usize]);
                    self.say(kind::CRISIS, 2, cell, r as u16, NONE, text);
                }
            }
        }
    }

    // ---- bookkeeping -------------------------------------------------------

    fn census(&mut self) {
        for r in &mut self.realms {
            r.pop = 0;
        }
        for t in self.towns.iter_mut().filter(|t| t.alive()) {
            self.realms[t.realm as usize].pop += t.pop;
            t.series.push(t.people() as u32);
        }
        let mut world = 0;
        for r in self.realms.iter_mut().filter(|r| r.alive()) {
            r.peak = r.peak.max(r.pop);
            r.series.push((r.pop / PERSON) as u32);
            world += r.pop / PERSON;
        }
        self.world_pop.push(world as u32);
    }

    fn record(&mut self) {
        let mut h = *self.hashes.last().unwrap_or(&self.seed);
        for i in 0..N {
            let t = self.worked[i];
            let now = if t == NONE { NONE } else { self.towns[t as usize].realm };
            if now != self.owner[i] {
                self.delta.push([i as u16, self.owner[i], now]);
                h = mix(h ^ (i as u64) << 16 ^ u64::from(now));
                self.owner[i] = now;
            }
        }
        self.year_at.push(self.delta.len() as u32);
        for t in self.towns.iter().filter(|t| t.alive()) {
            h = mix(h ^ t.pop as u64 ^ u64::from(t.realm) << 44);
            h = mix(h ^ t.store as u64 ^ (t.unrest as u64) << 40 ^ (t.soil as u64) << 52);
        }
        for r in self.realms.iter().filter(|r| r.alive()) {
            h = mix(h ^ u64::from(r.techs) ^ (r.weary as u64) << 32 ^ u64::from(r.capital) << 48);
        }
        for e in self.events.iter().rev().take_while(|e| e.year == self.year) {
            h = e
                .text
                .bytes()
                .fold(mix(h ^ u64::from(e.kind)), |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        }
        self.hashes.push(mix(h));
    }

    /// Check everything that must always hold. Used by the tests.
    pub fn audit(&self) -> Result<(), String> {
        let mut towns = vec![0i64; self.realms.len()];
        for (i, t) in self.towns.iter().enumerate().filter(|(_, t)| t.alive()) {
            towns[t.realm as usize] += 1;
            if !self.land.is_land(t.cell as usize) {
                return Err(format!("{} stands in the sea", t.name));
            }
            if self.town_at[t.cell as usize] as usize != i {
                return Err(format!("{} is not on the map", t.name));
            }
            if t.pop <= 0 || t.store < 0 || !(520..=1000).contains(&t.soil) || !(0..=1000).contains(&t.unrest) {
                return Err(format!("{} out of range: pop {} store {} unrest {}", t.name, t.pop, t.store, t.unrest));
            }
            if !self.realms[t.realm as usize].alive() {
                return Err(format!("{} belongs to a dead realm", t.name));
            }
        }
        for (r, realm) in self.realms.iter().enumerate() {
            if realm.towns != towns[r] || realm.alive() != (towns[r] > 0) {
                return Err(format!("{} counts {} towns but has {}", realm.name, realm.towns, towns[r]));
            }
            if realm.alive() {
                let seat = &self.towns[realm.capital as usize];
                if !seat.alive() || seat.realm as usize != r {
                    return Err(format!("{} has lost its capital", realm.name));
                }
            }
        }
        for i in 0..N {
            if self.worked[i] != NONE && !self.land.is_land(i) {
                return Err(format!("sea cell {i} is worked"));
            }
            if self.worked[i] != NONE && !self.towns[self.worked[i] as usize].alive() {
                return Err(format!("cell {i} is worked by a ruin"));
            }
        }
        for w in &self.wars {
            if w.a == w.b {
                return Err("a realm is at war with itself".into());
            }
        }
        Ok(())
    }

    pub fn owner_at(&self, year: i32) -> Vec<u16> {
        let mut map = vec![NONE; N];
        for d in &self.delta[..self.year_at[year as usize + 1] as usize] {
            map[d[0] as usize] = d[2];
        }
        map
    }
}

fn town_differs(t: &Town, realms: &[Realm]) -> bool {
    t.culture != realms[t.realm as usize].culture
}
