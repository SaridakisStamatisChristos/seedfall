//! The link: everything a world needs, as a short readable string.
//!
//! ```text
//! v=1&s=stamatis&r=a24r9&e=400r3.700b
//! ```
//!
//! `s` is any word, `r` the rules that differ from the default (letter, then
//! 0..=31) and `e` the edicts: rule changes that take effect in a given year.
//! `f` holds edicts that apply only to the forked twin of the world.

use crate::rng::hash_str;

/// Bump whenever any change alters any history; old links then say so.
pub const VERSION: u32 = 1;
pub const YEARS: i32 = 1200;
pub const RULES: usize = 12;
pub const MAX_LEVEL: u8 = 31;
pub const MAX_EDICTS: usize = 8;
pub const MAX_SEED: usize = 24;

/// Indices into [`Rules`].
pub mod rule {
    pub const LAND: usize = 0;
    pub const PEOPLES: usize = 1;
    pub const RAIN: usize = 2;
    pub const WARMTH: usize = 3;
    pub const VOLATILITY: usize = 4;
    pub const FERTILITY: usize = 5;
    pub const SICKNESS: usize = 6;
    pub const AMBITION: usize = 7;
    pub const COHESION: usize = 8;
    pub const INVENTION: usize = 9;
    pub const TRADE: usize = 10;
    pub const WANDERLUST: usize = 11;
    /// Not a rule: the edict that adds exactly one person to the world.
    pub const BUTTERFLY: usize = 12;
}

pub const LETTERS: [char; RULES + 1] = ['l', 'p', 'r', 'w', 'v', 'f', 's', 'a', 'c', 'i', 't', 'e', 'b'];
pub const RULE_NAMES: [&str; RULES] = [
    "Land",
    "Peoples",
    "Rain",
    "Warmth",
    "Wild weather",
    "Fertility",
    "Sickness",
    "Ambition",
    "Cohesion",
    "Invention",
    "Trade",
    "Wanderlust",
];

pub type Rules = [u8; RULES];
pub const DEFAULT_RULES: Rules = [16; RULES];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edict {
    pub year: i32,
    pub rule: usize,
    pub level: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Genesis {
    pub seed: String,
    pub rules: Rules,
    pub edicts: Vec<Edict>,
    pub fork: Vec<Edict>,
}

impl Genesis {
    /// A default world for a seed word.
    pub fn new(seed: &str) -> Result<Self, String> {
        Ok(Self { seed: clean_seed(seed)?, rules: DEFAULT_RULES, edicts: vec![], fork: vec![] })
    }

    pub fn seed_bits(&self) -> u64 {
        hash_str(&self.seed)
    }

    pub fn parse(link: &str) -> Result<Self, String> {
        let link = link.rsplit('#').next().unwrap_or("");
        if link.len() > 512 {
            return Err("This link is too long to be a Seedfall world.".into());
        }
        let mut g = Self { seed: String::new(), rules: DEFAULT_RULES, edicts: vec![], fork: vec![] };
        let mut version = None;
        for part in link.split('&').filter(|p| !p.is_empty()) {
            let (key, value) = part.split_once('=').ok_or_else(|| format!("“{part}” is not a setting."))?;
            match key {
                "v" => version = Some(value.parse::<u32>().map_err(|_| "Unreadable version.".to_string())?),
                "s" => g.seed = clean_seed(value)?,
                "r" => g.rules = parse_rules(value)?,
                "e" => g.edicts = parse_edicts(value)?,
                "f" => g.fork = parse_edicts(value)?,
                _ => return Err(format!("Unknown setting “{key}”.")),
            }
        }
        if g.seed.is_empty() {
            return Err("This link has no seed word.".into());
        }
        match version {
            Some(VERSION) => {}
            Some(v) => {
                return Err(format!("This world was made with rules version {v}; this page runs version {VERSION}."))
            }
            None => return Err("This link has no version.".into()),
        }
        if g.edicts.len() + g.fork.len() > MAX_EDICTS {
            return Err(format!("A world can carry at most {MAX_EDICTS} edicts."));
        }
        Ok(g)
    }

    pub fn format(&self) -> String {
        let mut out = format!("v={VERSION}&s={}", self.seed);
        let rules: String = (0..RULES)
            .filter(|&i| self.rules[i] != DEFAULT_RULES[i])
            .map(|i| format!("{}{}", LETTERS[i], self.rules[i]))
            .collect();
        for (key, value) in [("r", rules), ("e", format_edicts(&self.edicts)), ("f", format_edicts(&self.fork))] {
            if !value.is_empty() {
                out.push_str(&format!("&{key}={value}"));
            }
        }
        out
    }

    /// The same world with the fork's edicts folded in.
    pub fn forked(&self) -> Self {
        let mut g = self.clone();
        g.edicts.append(&mut g.fork);
        g.edicts.sort_by_key(|e| e.year);
        g
    }
}

/// Lower-case, keep letters and digits, turn runs of anything else into `-`.
pub fn clean_seed(raw: &str) -> Result<String, String> {
    let mut out = String::new();
    for c in raw.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= MAX_SEED {
            break;
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() {
        Err("A seed needs at least one letter (a–z) or digit.".into())
    } else {
        Ok(out)
    }
}

fn letter(c: char) -> Result<usize, String> {
    LETTERS.iter().position(|&l| l == c).ok_or_else(|| format!("Unknown rule “{c}”."))
}

fn level(digits: &str, c: char) -> Result<u8, String> {
    match digits.parse::<u8>() {
        Ok(n) if n <= MAX_LEVEL => Ok(n),
        _ => Err(format!("Rule “{c}” needs a level from 0 to {MAX_LEVEL}.")),
    }
}

fn parse_rules(s: &str) -> Result<Rules, String> {
    let mut rules = DEFAULT_RULES;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        let i = letter(c)?;
        if i >= RULES {
            return Err("A butterfly needs a year.".into());
        }
        let mut digits = String::new();
        while let Some(d) = it.next_if(char::is_ascii_digit) {
            digits.push(d);
        }
        rules[i] = level(&digits, c)?;
    }
    Ok(rules)
}

fn parse_edicts(s: &str) -> Result<Vec<Edict>, String> {
    let mut out = vec![];
    for item in s.split('.').filter(|i| !i.is_empty()) {
        let at = item.find(|c: char| !c.is_ascii_digit()).ok_or("An edict needs a rule.")?;
        let year = item[..at].parse::<i32>().map_err(|_| "An edict needs a year.".to_string())?;
        if !(1..=YEARS).contains(&year) {
            return Err(format!("Edicts must fall between year 1 and year {YEARS}."));
        }
        let c = item[at..].chars().next().unwrap_or(' ');
        let rule = letter(c)?;
        if rule == self::rule::LAND || rule == self::rule::PEOPLES {
            return Err("Land and Peoples are fixed when the world is made.".into());
        }
        let rest = &item[at + c.len_utf8()..];
        let level = match (rule == self::rule::BUTTERFLY, rest) {
            (true, "") => 0,
            (true, _) => return Err("A butterfly has no level.".into()),
            _ => level(rest, c)?,
        };
        out.push(Edict { year, rule, level });
    }
    out.sort_by_key(|e| e.year);
    Ok(out)
}

fn format_edicts(edicts: &[Edict]) -> String {
    edicts
        .iter()
        .map(|e| match e.rule {
            rule::BUTTERFLY => format!("{}b", e.year),
            r => format!("{}{}{}", e.year, LETTERS[r], e.level),
        })
        .collect::<Vec<_>>()
        .join(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        for link in ["v=1&s=stamatis", "v=1&s=a-b-9&r=l3a31w0", "v=1&s=x&r=a24&e=400r3.700b&f=701b"] {
            let g = Genesis::parse(link).unwrap();
            assert_eq!(Genesis::parse(&g.format()).unwrap(), g);
        }
        assert_eq!(Genesis::parse("https://x.y/#v=1&s=hi").unwrap().seed, "hi");
    }

    #[test]
    fn rejects_nonsense_with_a_reason() {
        for bad in [
            "",
            "s=hi",
            "v=1",
            "v=2&s=hi",
            "v=1&s=---",
            "v=1&s=a&r=a32",
            "v=1&s=a&r=z1",
            "v=1&s=a&r=a",
            "v=1&s=a&e=0a3",
            "v=1&s=a&e=1201a3",
            "v=1&s=a&e=40",
            "v=1&s=a&e=40b3",
            "v=1&s=a&e=40l3",
            "v=1&s=a&q=1",
            "v=1&s=a&r=b",
            "v=1&s=a&e=99999999999a1",
            "v=1&s=a&e=5é3",
            "v=1&s=a&e=1a1.2a1.3a1.4a1.5a1.6a1.7a1.8a1.9a1",
        ] {
            assert!(Genesis::parse(bad).is_err(), "{bad} should fail");
        }
    }

    #[test]
    fn seeds_are_slugged() {
        assert_eq!(clean_seed("  Hello,  World! ").unwrap(), "hello-world");
        assert_eq!(clean_seed("ABCDEFGHIJKLMNOPQRSTUVWXYZ").unwrap().len(), MAX_SEED);
        assert!(clean_seed("!!!").is_err());
    }
}
