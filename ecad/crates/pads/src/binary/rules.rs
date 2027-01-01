//! Rules: distances, widths, lengths and pairs of nets.
//!
//! One list says what each rule is for and where it lay in memory. The rules themselves are not in
//! the table of lists, but the pages of memory they lay on are, with how many were on each.

use ecad_say::word;
use super::drawings::target;
use super::file::{Record, list};
use super::{Reader, length};
use crate::design::*;
use crate::text::BASIC;
use std::collections::HashMap;

/// The lists of rules in the order they lie in, with the bytes of one rule.
const KINDS: [(i32, usize); 5] =
    [(DISTANCES, 188), (HIGH_SPEED, 84), (BETWEEN, 124), (ROUTES, 40), (PAIRS, 864)];
const DISTANCES: i32 = 41;
const HIGH_SPEED: i32 = 42;
/// Distances from one thing to another, without widths.
const BETWEEN: i32 = 45;
const ROUTES: i32 = 46;
const PAIRS: i32 = 48;
/// The bytes of a page, and those before its first rule.
const PAGE: i32 = 4096;
const FRONT: i32 = 8;
/// The bytes of a class of nets.
pub const CLASS: usize = 280;

/// Whom a rule is for.
const ALL: i32 = 3;
const PART: i32 = 22;
const NET: i32 = 23;
const LINK: i32 = 24;
const NET_CLASS: i32 = 66;

/// What the words of a rule about distances mean, from the fourth one on.
const NAMES: [&str; 44] = [
    "TRACK_TO_TRACK",
    "VIA_TO_TRACK",
    "VIA_TO_VIA",
    "PAD_TO_TRACK",
    "PAD_TO_VIA",
    "PAD_TO_PAD",
    "SMD_TO_TRACK",
    "SMD_TO_VIA",
    "SMD_TO_PAD",
    "SMD_TO_SMD",
    "COPPER_TO_TRACK",
    "COPPER_TO_VIA",
    "COPPER_TO_PAD",
    "COPPER_TO_SMD",
    "COPPER_TO_COPPER",
    "TEXT_TO_TRACK",
    "TEXT_TO_VIA",
    "TEXT_TO_PAD",
    "TEXT_TO_SMD",
    "OUTLINE_TO_TRACK",
    "OUTLINE_TO_VIA",
    "OUTLINE_TO_PAD",
    "OUTLINE_TO_SMD",
    "OUTLINE_TO_COPPER",
    "DRILL_TO_TRACK",
    "DRILL_TO_VIA",
    "DRILL_TO_PAD",
    "DRILL_TO_SMD",
    "DRILL_TO_COPPER",
    "SAME_NET_SMD_TO_VIA",
    "SAME_NET_SMD_TO_CRN",
    "SAME_NET_VIA_TO_VIA",
    "SAME_NET_PAD_TO_CRN",
    "MIN_TRACK_WIDTH",
    "REC_TRACK_WIDTH",
    "MAX_TRACK_WIDTH",
    "DRILL_TO_DRILL",
    "BODY_TO_BODY",
    // Never filled in the files seen.
    "",
    "",
    "",
    "",
    // Another distance to the outline, which the text does not have.
    "",
    "SAME_NET_TRACK_TO_CRN",
];

/// Those of a rule from one thing to another, from the second word on.
fn between(i: usize) -> &'static str {
    match i {
        0..15 => NAMES[i],
        24..29 => NAMES[i],
        _ => "",
    }
}

impl<'a> Reader<'a> {
    /// The classes of nets. Which nets are in one is not known yet.
    fn classes(&mut self) {
        let all = self.file.classes.as_chunks::<CLASS>().0.iter().map(|r| Record(r));
        self.design.classes = all.map(|r| (r.text(8, 48), Vec::new())).collect();
        if !self.design.classes.is_empty() {
            self.skip(word!("which nets are in a net class"));
        }
    }

    pub fn rules(&mut self) {
        self.classes();
        let rules: Vec<Record> = self.file.all(list::RULES).collect();
        let places = self.places_of_rules(&rules);
        let mut pairs: Vec<(i32, Vec<String>)> = Vec::new();
        for r in rules {
            let kind = r.int(0);
            let Some(rule) = places.get(&(kind, r.int(1))).copied() else {
                self.skip(word!("rules of a kind that is not known"));
                continue;
            };
            let (of, against) = (self.scope(r.int(2), r.int(3)), self.scope(r.int(4), r.int(5)));
            if kind == PAIRS {
                let Scope::Net(net) = of else {
                    self.skip(word!("differential pairs of pins"));
                    continue;
                };
                match pairs.iter_mut().find(|p| p.0 == r.int(1)) {
                    Some(p) => p.1.push(net),
                    None => pairs.push((r.int(1), vec![net])),
                }
                continue;
            }
            let number = |n: i32| Value::Number(f64::from(n), length(n));
            let named = |name: &str, v: Value| (!name.is_empty()).then(|| (name.to_owned(), v));
            let (kind, values) = match kind {
                DISTANCES => {
                    let all = NAMES.iter().enumerate();
                    let all = all.filter_map(|(i, name)| named(name, number(rule.int(3 + i))));
                    (RuleKind::Clearance, all.collect())
                }
                BETWEEN => {
                    let all = (0..29).filter_map(|i| named(between(i), number(rule.int(1 + i))));
                    (RuleKind::Clearance, all.collect())
                }
                HIGH_SPEED => (RuleKind::HighSpeed, high_speed(rule)),
                _ => (RuleKind::Route, self.route(rule)),
            };
            let (of, against) = (vec![of], vec![against]);
            self.design.rules.push(RuleSet { of, against, layer: r.int(6), kind, values });
        }
        for (place, nets) in pairs {
            let ([one, two], Some(rule)) = (&nets[..], places.get(&(PAIRS, place))) else {
                self.skip(word!("differential pairs that are not of two nets"));
                continue;
            };
            // The same on each layer. Values for single ones were in no file.
            let gap = double(*rule, 7) * BASIC;
            let layers = vec![(0, length(rule.int(145)), gap)];
            self.design.twins.push(Twins { nets: (one.clone(), two.clone()), layers });
        }
    }

    /// The rules by their list and where they lay in memory.
    fn places_of_rules(&self, rules: &[Record]) -> HashMap<(i32, i32), Record<'a>> {
        let pages: Vec<(i32, usize)> = self
            .file
            .all(list::PAGES)
            .filter(|p| p.int(1).wrapping_sub(p.int(0)) == PAGE)
            .filter_map(|p| Some((p.int(0), p.index(2)?)))
            .collect();
        let mut out = HashMap::new();
        let mut at = 0_usize;
        for (kind, size) in KINDS {
            let own: Vec<i32> = rules.iter().filter(|r| r.int(0) == kind).map(|r| r.int(1)).collect();
            let on = |page: i32, p: &i32| (0..PAGE).contains(&p.wrapping_sub(page));
            for (page, count) in &pages {
                if !own.iter().any(|p| on(*page, p)) {
                    continue;
                }
                for i in 0..*count {
                    let from = at.saturating_add(i.saturating_mul(size));
                    let Some(data) = self.file.rules.get(from..from.saturating_add(size)) else {
                        break;
                    };
                    let place = page.wrapping_add(FRONT).wrapping_add((i * size) as i32);
                    out.insert((kind, place), Record(data));
                }
                at = at.saturating_add(count.saturating_mul(size));
            }
        }
        out
    }

    fn scope(&self, kind: i32, of: i32) -> Scope {
        let (_, i) = target(of);
        match kind {
            ALL => Scope::All,
            NET => match self.file.get(list::NETS, i) {
                Some(net) => Scope::Net(super::net_name(net)),
                None => Scope::Other(format!("net {i}")),
            },
            // By where the class lay in memory.
            NET_CLASS => {
                let page = self.file.all(list::PAGES).find(|p| (p.int(0)..p.int(1)).contains(&of));
                let place = page.and_then(|p| usize::try_from(of - p.int(0) - FRONT).ok());
                let class = place.and_then(|p| self.design.classes.get(p / CLASS));
                class.map_or_else(|| Scope::Other("class".to_owned()), |c| Scope::Class(c.0.clone()))
            }
            PART => match self.file.get(list::PARTS, i) {
                Some(part) => Scope::Part(part.text(0, 16)),
                None => Scope::Other(format!("part {i}")),
            },
            LINK => {
                let link = self.file.get(list::LINKS, i);
                let pin = |part, pin| {
                    let (part, pin) = link.and_then(|l| l.index(part).zip(l.index(pin)))?;
                    self.pin_name(part, pin).map(|(part, pin)| format!("{part}.{pin}"))
                };
                match (pin(6, 8), pin(7, 9)) {
                    (Some(a), Some(b)) => Scope::Pair(a, b),
                    _ => Scope::Other(format!("connection {i}")),
                }
            }
            other => Scope::Other(format!("{i} of the kind {other}")),
        }
    }

    fn route(&self, rule: Record) -> Vec<(String, Value)> {
        let mut out = vec![
            ("ROUTE_PRIORITY".to_owned(), Value::Number(f64::from(rule.int(3)), length(rule.int(3)))),
        ];
        for layer in (1..=32).filter(|l| rule.int(5) >> (l - 1) & 1 != 0) {
            out.push(("VALID_LAYER".to_owned(), Value::Number(f64::from(layer), length(layer))));
        }
        // Which vias are allowed is not known. The usual one has this name in every file.
        const USUAL: &str = "STANDARDVIA";
        if self.design.vias.iter().any(|v| v.name == USUAL) {
            out.push(("VALID_VIA_TYPE".to_owned(), Value::Word(USUAL.to_owned())));
        }
        out
    }
}

/// A number of eight bytes.
fn double(r: Record, word: usize) -> f64 {
    let half = |i: usize| u64::from(r.int(i) as u32);
    let v = f64::from_bits(half(word) | half(word + 1) << 32);
    if v.is_finite() { v } else { 0.0 }
}

fn high_speed(rule: Record) -> Vec<(String, Value)> {
    let lengths = [
        ("MIN_LENGTH", double(rule, 2)),
        ("MAX_LENGTH", double(rule, 4)),
        ("STUB_LENGTH", f64::from(rule.int(6))),
        ("PARALLEL_LENGTH", f64::from(rule.int(7))),
        ("PARALLEL_GAP", f64::from(rule.int(8))),
        ("TANDEM_LENGTH", f64::from(rule.int(9))),
        ("TANDEM_GAP", f64::from(rule.int(10))),
        ("SHIELD_GAP", f64::from(rule.int(17))),
        ("MATCH_LENGTH_TOLERANCE", f64::from(rule.int(18))),
    ];
    let numbers = [
        ("MIN_DELAY", 11),
        ("MAX_DELAY", 12),
        ("MIN_CAPACITANCE", 13),
        ("MAX_CAPACITANCE", 14),
        ("MIN_IMPEDANCE", 15),
        ("MAX_IMPEDANCE", 16),
    ];
    let numbers = numbers.map(|(name, i)| (name, rule.float(i)));
    let all = lengths.into_iter().chain(numbers);
    all.map(|(name, v)| (name.to_owned(), Value::Number(v, v * BASIC))).collect()
}
