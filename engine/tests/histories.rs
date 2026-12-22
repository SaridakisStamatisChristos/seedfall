//! Whole-history tests: the promises the README makes.

use seedfall_engine::link::{rule, Edict, DEFAULT_RULES, MAX_LEVEL, RULES, YEARS};
use seedfall_engine::rng::{below, draw, P};
use seedfall_engine::sim::{kind, World};
use seedfall_engine::terrain::{distance, NONE};
use seedfall_engine::Genesis;

fn world(link: &str) -> World {
    let mut w = World::new(Genesis::parse(link).expect(link));
    w.run();
    w
}

/// Hashes recorded once and compared on every platform CI runs on.
#[test]
fn golden_histories_have_not_moved() {
    let golden = include_str!("../../tests/golden.txt");
    let mut n = 0;
    for line in golden.lines() {
        let (link, hash) = line.split_once(' ').expect("link and hash");
        assert_eq!(format!("{:016x}", world(link).final_hash()), hash, "{link}");
        n += 1;
    }
    assert_eq!(n, 100);
}

/// Random corners of rule space, audited as they run. Overflow traps in every
/// profile, so this also hunts for arithmetic that could go wrong.
#[test]
fn extreme_worlds_stay_sound() {
    for n in 0..60u64 {
        let pick = |i: u64, max: u64| below(draw(n, 0, P::Text, i, 1), max);
        let mut rules = DEFAULT_RULES;
        for (i, r) in rules.iter_mut().enumerate() {
            *r = match pick(i as u64, 4) {
                0 => 0,
                1 => MAX_LEVEL,
                _ => pick(100 + i as u64, 32) as u8,
            };
        }
        let edicts = (0..pick(50, 8))
            .map(|i| Edict {
                year: 1 + pick(200 + i, YEARS as u64) as i32,
                rule: 2 + pick(300 + i, RULES as u64 - 1) as usize,
                level: if pick(400 + i, 2) == 0 { 0 } else { MAX_LEVEL },
            })
            .collect();
        let g = Genesis { rules, edicts, ..Genesis::new(&format!("fuzz-{n}")).unwrap() };
        let link = g.format();
        let mut w = World::new(g);
        while w.year < YEARS {
            w.step();
            if w.year % 25 == 0 || w.year < 5 {
                w.audit().unwrap_or_else(|e| panic!("{link} year {}: {e}", w.year));
            }
        }
        w.to_json();
    }
}

#[test]
fn all_rules_at_each_end_run() {
    for level in [0, MAX_LEVEL] {
        let g = Genesis { rules: [level; RULES], ..Genesis::new("ends").unwrap() };
        let mut w = World::new(g);
        w.run();
        w.audit().unwrap();
    }
}

#[test]
fn a_fork_shares_its_past_exactly() {
    let base = world("v=1&s=fork");
    for edict in ["400r2", "400b", "400a31", "400w28", "400t0"] {
        let twin = world(&format!("v=1&s=fork&e={edict}"));
        assert_eq!(base.hashes[..400], twin.hashes[..400], "{edict} reached into the past");
        assert_ne!(base.hashes[400], twin.hashes[400], "{edict} did nothing");
        for y in [0, 200, 399] {
            assert_eq!(base.owner_at(y), twin.owner_at(y));
        }
    }
}

/// The claim behind the butterfly: the change spreads by contact. Soon after,
/// everything different lies near the birthplace; centuries on, it does not.
#[test]
fn one_extra_child_spreads_outward() {
    let (mut late, mut worlds) = (0, 0);
    for n in 0..8 {
        let base = world(&format!("v=1&s=wing-{n}"));
        let twin = world(&format!("v=1&s=wing-{n}&e=300b"));
        let born = twin.events.iter().find(|e| e.year == 300 && e.text.contains("one child")).unwrap().cell;
        let key = |w: &World, r: u16| w.realms.get(r as usize).map(|r| r.key);
        let changed = |year: i32| -> Vec<usize> {
            let (a, b) = (base.owner_at(year), twin.owner_at(year));
            (0..a.len()).filter(|&i| key(&base, a[i]) != key(&twin, b[i])).collect()
        };
        for i in changed(303) {
            assert!(distance(i, born as usize) < 900, "wing-{n}: change leapt across the map in 3 years");
        }
        let held = twin.owner_at(1200).iter().filter(|&&o| o != NONE).count();
        late += changed(1200).len() * 100 / held.max(1);
        worlds += 1;
    }
    assert!(late / worlds > 50, "on average only {}% of the world changed", late / worlds);
}

#[test]
fn territory_log_rebuilds_the_map() {
    let w = world("v=1&s=ledger");
    let last = w.owner_at(YEARS);
    for t in w.towns.iter().filter(|t| t.alive()) {
        assert_eq!(last[t.cell as usize], t.realm, "{}", t.name);
    }
    assert_eq!(w.year_at.len(), YEARS as usize + 2);
}

/// Each rule should push the world the way its name says, on average.
#[test]
fn rules_mean_what_they_say() {
    let mean = |r: usize, level: u8, measure: &dyn Fn(&World) -> i64| -> i64 {
        (0..5)
            .map(|n| {
                let mut g = Genesis::new(&format!("lean-{n}")).unwrap();
                g.rules[r] = level;
                let mut w = World::new(g);
                w.run();
                measure(&w)
            })
            .sum::<i64>()
            / 5
    };
    let peak = |w: &World| i64::from(*w.world_pop.iter().max().unwrap());
    let alive = |w: &World| w.realms.iter().filter(|r| r.alive()).count() as i64;
    let famines = |w: &World| w.events.iter().filter(|e| e.kind == kind::FAMINE).count() as i64;
    let sixteen = |w: &World| w.realms.iter().flat_map(|r| &r.ideas).filter(|i| i.0 < 600).count() as i64;
    type Case<'a> = (usize, &'a dyn Fn(&World) -> i64, bool);
    let cases: [Case; 6] = [
        (rule::AMBITION, &|w| i64::from(w.wars_fought), true),
        (rule::SICKNESS, &|w| w.fever_dead, true),
        (rule::VOLATILITY, &famines, true),
        (rule::COHESION, &alive, false),
        (rule::INVENTION, &sixteen, true),
        (rule::TRADE, &peak, true),
    ];
    for (r, measure, rises) in cases {
        let (low, high) = (mean(r, 4, measure), mean(r, 28, measure));
        assert_eq!(high > low, rises, "rule {r}: {low} at level 4, {high} at level 28");
    }
    // Rain and warmth have a sweet spot instead: drought and deluge both hurt.
    for r in [rule::RAIN, rule::WARMTH] {
        let (low, middle, high) = (mean(r, 2, &peak), mean(r, 16, &peak), mean(r, 30, &peak));
        assert!(middle > low && middle > high, "rule {r}: {low}, {middle}, {high}");
    }
}
