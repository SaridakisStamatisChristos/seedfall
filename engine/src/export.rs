//! What the page needs to know, as JSON (names, events) and flat arrays.

use crate::link::{Edict, LETTERS, RULE_NAMES, VERSION, YEARS};
use crate::sim::{World, TECH_NAMES, TRAITS};
use crate::terrain::{H, W};
use std::fmt::Write;

pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn list<T>(items: impl IntoIterator<Item = T>, each: impl Fn(T) -> String) -> String {
    format!("[{}]", items.into_iter().map(each).collect::<Vec<_>>().join(","))
}

fn edicts(e: &[Edict]) -> String {
    list(e, |e| format!("[{},{},{}]", e.year, e.rule, e.level))
}

impl World {
    /// Everything about a finished history except the big arrays.
    pub fn to_json(&self) -> String {
        let g = &self.genesis;
        let mut o = String::from("{");
        let _ = write!(
            o,
            "\"version\":{VERSION},\"years\":{YEARS},\"width\":{W},\"height\":{H},\"link\":{},\"seed\":{},\"hash\":\"{:016x}\"",
            quote(&g.format()),
            quote(&g.seed),
            self.final_hash()
        );
        let _ = write!(o, ",\"rules\":{},\"edicts\":{}", list(g.rules, |r| r.to_string()), edicts(&g.edicts));
        let _ = write!(
            o,
            ",\"ruleNames\":{},\"ruleLetters\":{}",
            list(RULE_NAMES, quote),
            list(LETTERS, |c| quote(&c.to_string()))
        );
        let _ = write!(o, ",\"techNames\":{},\"natures\":{}", list(TECH_NAMES, quote), list(TRAITS, quote));
        let _ = write!(o, ",\"cultures\":{}", list(&self.cultures, |c| quote(c)));
        let _ =
            write!(o, ",\"marks\":{}", list(&self.marks, |m| format!("[{},{},{}]", m.cell, m.kind, quote(&m.name))));
        let _ = write!(
            o,
            ",\"realms\":{}",
            list(&self.realms, |r| {
                format!(
                "{{\"name\":{},\"culture\":{},\"capital\":{},\"parent\":{},\"colour\":{},\"born\":{},\"died\":{},\"key\":{},\"ideas\":{},\"reigns\":{}}}",
                quote(&r.name),
                r.culture,
                r.capital,
                if r.parent == u16::MAX { -1 } else { i32::from(r.parent) },
                r.colour,
                r.born,
                r.died,
                r.key,
                list(&r.ideas, |i| format!("[{},{}]", i.0, i.1)),
                list(&r.reigns, |k| format!("[{},{},{}]", k.from, quote(&k.name), k.nature)),
            )
            })
        );
        let _ = write!(
            o,
            ",\"towns\":{}",
            list(&self.towns, |t| format!("[{},{},{},{}]", quote(&t.name), t.cell, t.born, t.died))
        );
        let _ = write!(
            o,
            ",\"events\":{}",
            list(&self.events, |e| format!(
                "[{},{},{},{},{},{},{}]",
                e.year,
                e.kind,
                e.weight,
                e.cell,
                e.realm,
                e.other,
                quote(&e.text)
            ))
        );
        let (cells, realm, year) = self.widest;
        let _ = write!(
            o,
            ",\"facts\":{{\"wars\":{},\"battles\":{},\"feverDead\":{},\"widest\":[{cells},{realm},{year}]}}}}",
            self.wars_fought, self.battles, self.fever_dead
        );
        o
    }

    /// Series laid end to end, one run per town (or realm), from its first year.
    pub fn town_series(&self) -> Vec<u32> {
        self.towns.iter().flat_map(|t| t.series.iter().copied()).collect()
    }
    pub fn realm_series(&self) -> Vec<u32> {
        self.realms.iter().flat_map(|r| r.series.iter().copied()).collect()
    }
}
