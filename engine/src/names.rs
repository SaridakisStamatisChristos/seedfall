//! Invented languages. Each culture draws its own sounds, so names from one
//! people look related, and daughter tongues drift from their parent.

use crate::rng::{below, draw, mix, P};

const SOFT: [&str; 14] = ["b", "d", "g", "k", "l", "m", "n", "p", "r", "s", "t", "v", "h", "y"];
const SHARP: [&str; 14] = ["th", "sh", "ch", "kh", "br", "dr", "tr", "gr", "st", "z", "f", "w", "j", "q"];
/// Each people keeps to one small set of vowels.
const VOWELS: [[&str; 4]; 9] = [
    ["a", "i", "u", "a"],
    ["a", "e", "o", "i"],
    ["e", "i", "a", "ae"],
    ["o", "u", "a", "o"],
    ["a", "e", "i", "ia"],
    ["i", "e", "o", "ei"],
    ["a", "o", "u", "au"],
    ["u", "i", "e", "a"],
    ["e", "o", "a", "e"],
];
const CODAS: [&str; 14] = ["n", "r", "s", "l", "m", "k", "t", "sh", "th", "nd", "rn", "x", "d", "lk"];
const PLACE: [&str; 24] = [
    "", "", "a", "os", "um", "ar", "eth", "ona", "is", "ur", "ane", "ak", "esh", "olo", "ir", "adu", "emi", "ond",
    "ast", "iki", "ova", "ent", "usa", "il",
];
const REALM: [&str; 16] =
    ["ia", "an", "ar", "or", "eth", "und", "esh", "ai", "ene", "ara", "oum", "is", "ova", "ur", "enna", "ath"];
/// Fragments that would read as slurs or obscenities; such names are redrawn.
const AVOID: [&str; 18] = [
    "fuk", "fuc", "kunt", "cunt", "nig", "fag", "shit", "sex", "rap", "nazi", "hitl", "dik", "kok", "tit", "anus",
    "kik", "sut", "pis",
];

/// Plain English words a realm should not be called.
const WORDS: [&str; 12] =
    ["none", "than", "that", "this", "them", "then", "seas", "rush", "bath", "dish", "mist", "dead"];

#[derive(Clone)]
pub struct Language {
    key: u64,
    soft: [u8; 6],
    sharp: [u8; 2],
    vowels: u8,
    codas: [u8; 3],
    /// How often, out of eight, a syllable closes.
    closed: u8,
    place: [u8; 4],
    realm: [u8; 2],
}

fn pick(h: u64, i: usize, n: usize) -> u8 {
    below(mix(h.wrapping_add(i as u64 * 977)), n as u64) as u8
}

impl Language {
    pub fn new(seed: u64, id: u64) -> Self {
        let h = draw(seed, 0, P::Culture, id, 0);
        Self {
            key: h,
            soft: std::array::from_fn(|i| pick(h, i, SOFT.len())),
            sharp: std::array::from_fn(|i| pick(h, 10 + i, SHARP.len())),
            vowels: pick(h, 20, VOWELS.len()),
            closed: 1 + pick(h, 21, 6),
            codas: std::array::from_fn(|i| pick(h, 40 + i, CODAS.len())),
            place: std::array::from_fn(|i| pick(h, 60 + i, PLACE.len())),
            realm: std::array::from_fn(|i| pick(h, 80 + i, REALM.len())),
        }
    }

    /// A daughter tongue: a few sounds shift, the rest stay recognisable.
    pub fn daughter(&self, seed: u64, id: u64) -> Self {
        let fresh = Self::new(seed, id);
        let mut out = self.clone();
        out.key = fresh.key;
        out.soft[..2].copy_from_slice(&fresh.soft[..2]);
        out.sharp[0] = fresh.sharp[0];
        out.codas[0] = fresh.codas[0];
        out.place[..2].copy_from_slice(&fresh.place[..2]);
        out.realm[0] = fresh.realm[0];
        out
    }

    fn stem(&self, h: u64, syllables: usize) -> String {
        let mut s = String::new();
        for i in 0..syllables {
            let r = mix(h.wrapping_add(i as u64));
            if i > 0 || r & 7 != 0 {
                s.push_str(match (r >> 8) % 8 {
                    n @ 0..=5 => SOFT[self.soft[n as usize] as usize],
                    n => SHARP[self.sharp[n as usize - 6] as usize],
                });
            }
            s.push_str(VOWELS[self.vowels as usize][(r >> 16) as usize % 4]);
            if (r >> 24) % 8 < u64::from(self.closed) && (i + 1 == syllables || r >> 63 == 0) {
                s.push_str(CODAS[self.codas[(r >> 32) as usize % 3] as usize]);
            }
        }
        s
    }

    fn make(&self, n: u64, salt: u64, taken: &mut Vec<String>, build: impl Fn(&Self, u64) -> String) -> String {
        let mut last = String::new();
        for attempt in 0..40u64 {
            let name = build(self, mix(self.key ^ mix(n) ^ (salt << 40) ^ (attempt << 50)));
            let ok = (4..=10).contains(&name.len())
                && !WORDS.contains(&name.as_str())
                && !AVOID.iter().any(|bad| name.contains(bad));
            let mut chars = name.chars();
            let first = chars.next().unwrap_or('A').to_ascii_uppercase();
            last = format!("{first}{}", chars.as_str());
            if ok && !taken.contains(&last) {
                break;
            }
        }
        taken.push(last.clone());
        last
    }

    pub fn place(&self, n: u64, taken: &mut Vec<String>) -> String {
        self.make(n, 1, taken, |l, h| {
            let stem = l.stem(h, 1 + (h >> 60) as usize % 2);
            join(stem, PLACE[l.place[(h >> 56) as usize % 4] as usize])
        })
    }

    pub fn realm(&self, n: u64, taken: &mut Vec<String>) -> String {
        self.make(n, 2, taken, |l, h| {
            let stem = l.stem(h, 1 + usize::from(h >> 62 == 0));
            join(stem, REALM[l.realm[(h >> 57) as usize % 2] as usize])
        })
    }

    pub fn person(&self, n: u64) -> String {
        self.make(n, 3, &mut Vec::new(), |l, h| l.stem(h, 2))
    }
}

/// Glue a suffix on without piling vowels on vowels.
fn join(mut stem: String, suffix: &str) -> String {
    let vowel = |c: char| "aeiou".contains(c);
    if suffix.starts_with(vowel) {
        while stem.len() > 1 && stem.ends_with(vowel) {
            stem.pop();
        }
    }
    stem + suffix
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_clean_and_distinct() {
        for id in 0..200 {
            let lang = Language::new(7, id);
            let mut taken = vec![];
            for n in 0..40 {
                lang.place(n, &mut taken);
            }
            let mut unique = taken.clone();
            unique.sort();
            unique.dedup();
            assert!(unique.len() >= 36, "language {id} repeats itself: {}", unique.len());
            for t in &taken {
                assert!(!AVOID.iter().any(|a| t.to_lowercase().contains(a)), "{t}");
            }
        }
    }
}
