//! Parts by kind, for who looks around and doesn't know a name: a tree of kinds, and a table of the parts of one kind
//! with their own fields and figures beside each other.

use crate::{Fact, SymbolInfo, facts};
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// Fields that say where a part belongs, such as `Resistors/Thick film`.
const FIELDS: [&str; 5] = ["Category", "Part Category", "Kind", "Group", "Folder"];

/// What is no property of a part, or has its own place.
const NOT_SHOWN: [&str; 9] =
    ["Reference", "Footprint", "Datasheet", "Description", "Figures", "ki_description", "ki_keywords", "ki_fp_filters", "ki_locked"];

/// Figures of data sheets that one chooses parts by, as people call them.
const FIGURES: [(&str, &str, &str); 11] = [
    ("vin", "Input", "V"),
    ("iout", "Gives up to", "A"),
    ("vfb", "Reference", "V"),
    ("drop", "Loses", "V"),
    ("iq", "Needs itself", "A"),
    ("fsw", "Switches at", "Hz"),
    ("psrr", "Ripple rejection", "dB"),
    ("gbw", "Bandwidth", "Hz"),
    ("slew", "Slew rate", "V/s"),
    ("vos", "Offset", "V"),
    ("ron", "On resistance", "Ω"),
];

/// Where a part belongs: what its own field says, or else the name of its library.
pub fn path(library: &str, info: &SymbolInfo) -> Vec<String> {
    let own = FIELDS.iter().find_map(|f| info.field(f));
    let words: Vec<String> = match own {
        Some(text) => text.split(['/', '\\', '>', '|']).map(|w| w.trim().to_owned()).collect(),
        None => library.split('_').map(str::to_owned).collect(),
    };
    words.into_iter().filter(|w| !w.is_empty()).collect()
}

/// A kind of parts and the finer ones in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kind {
    pub name: String,
    /// The parts that are of no finer kind, by their place in the list.
    pub own: Vec<usize>,
    pub finer: Vec<Kind>,
}

impl Kind {
    /// The tree of all these paths.
    pub fn tree(paths: impl IntoIterator<Item = Vec<String>>) -> Kind {
        #[derive(Default)]
        struct Node {
            name: String,
            own: Vec<usize>,
            finer: BTreeMap<String, Node>,
        }
        fn kind(mut node: Node) -> Kind {
            // Nobody wants to open what has only one thing in it.
            while node.own.is_empty() && node.finer.len() == 1 && !node.name.is_empty() {
                let (_, only) = node.finer.pop_first().expect("there is one");
                node = Node { name: format!("{} {}", node.name, only.name), ..only };
            }
            let mut finer: Vec<Kind> = node.finer.into_values().map(kind).collect();
            finer.sort_by(|a, b| natural(&a.name, &b.name));
            Kind { name: node.name, own: node.own, finer }
        }
        let mut top = Node::default();
        for (i, path) in paths.into_iter().enumerate() {
            let mut at = &mut top;
            for word in path {
                at = at.finer.entry(word.to_lowercase()).or_default();
                if at.name.is_empty() {
                    at.name = word;
                }
            }
            at.own.push(i);
        }
        kind(top)
    }

    /// All parts of this kind, the finer ones included.
    pub fn parts(&self) -> Vec<usize> {
        let mut all = self.own.clone();
        all.extend(self.finer.iter().flat_map(Kind::parts));
        all
    }

    pub fn count(&self) -> usize {
        self.own.len() + self.finer.iter().map(Kind::count).sum::<usize>()
    }

    /// The kind with these names, one in the other.
    pub fn find(&self, names: &[impl AsRef<str>]) -> Option<&Kind> {
        let Some((first, rest)) = names.split_first() else { return Some(self) };
        self.finer.iter().find(|k| k.name.eq_ignore_ascii_case(first.as_ref()))?.find(rest)
    }
}

/// A column of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    /// How many of the parts have it.
    pub count: usize,
    figure: Option<(&'static str, &'static str)>,
}

impl Column {
    /// The fields and figures that these parts have, those that most have first.
    pub fn of<'a>(parts: impl IntoIterator<Item = &'a SymbolInfo>) -> Vec<Column> {
        let mut all: Vec<Column> = Vec::new();
        let mut add = |name: &str, figure| match all.iter_mut().find(|c| c.name == name) {
            Some(c) => c.count += 1,
            None => all.push(Column { name: name.to_owned(), count: 1, figure }),
        };
        for info in parts {
            for (name, _) in info.fields.iter().filter(|(n, _)| !FIELDS.contains(&&**n)) {
                add(name, None);
            }
            let Some(facts) = facts(&info.name).filter(|_| !info.is_power) else { continue };
            for (key, name, unit) in FIGURES {
                if facts.get(key).is_some() {
                    add(name, Some((key, unit)));
                }
            }
        }
        all.sort_by_key(|c| std::cmp::Reverse(c.count));
        all
    }

    /// What it says of a part, or nothing.
    pub fn of_part(&self, info: &SymbolInfo) -> String {
        match self.figure {
            None => info.field(&self.name).unwrap_or_default().to_owned(),
            Some((key, unit)) => {
                facts(&info.name).and_then(|f| f.get(key)).map(|f| written(f, key, unit)).unwrap_or_default()
            }
        }
    }
}

/// Its own name for what is shown as a column and for what isn't a property.
pub(crate) fn is_property(name: &str) -> bool {
    !NOT_SHOWN.contains(&name) && !name.starts_with("Sim.")
}

fn written(fact: &Fact, key: &str, unit: &str) -> String {
    let limits = (fact.least, fact.most);
    match (key, limits) {
        ("vin", (Some(a), Some(b))) => format!("{} to {}", short(a, ""), short(b, unit)),
        ("vin" | "iout", (_, Some(b))) => short(b, unit),
        _ => fact.value().map_or(String::new(), |v| short(v, unit)),
    }
}

/// `0.0017` and `A` as `1.7 mA`.
fn short(v: f64, unit: &str) -> String {
    const STEPS: [(f64, &str); 7] = [(1e9, "G"), (1e6, "M"), (1e3, "k"), (1.0, ""), (1e-3, "m"), (1e-6, "µ"), (1e-9, "n")];
    let plain = unit.is_empty() || unit == "dB" || v == 0.0;
    let (by, sign) = STEPS.into_iter().find(|s| v.abs() >= s.0 * 0.9995).filter(|_| !plain).unwrap_or((1.0, ""));
    let v = v / by;
    let digits = if v.abs() >= 99.95 { 0 } else if v.abs() >= 9.995 { 1 } else { 2 };
    let text = format!("{v:.digits$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    if unit.is_empty() { text.to_owned() } else { format!("{text} {sign}{unit}") }
}

/// The order of a column: amounts by their size, with `4.7k` after `220`, then words, then what is empty.
pub fn order(a: &str, b: &str) -> Ordering {
    match (amount(a), amount(b)) {
        (Some(x), Some(y)) => x.total_cmp(&y).then_with(|| natural(a, b)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        _ => a.is_empty().cmp(&b.is_empty()).then_with(|| natural(a, b)),
    }
}

/// The size of `4.7k`, `4k7`, `100 nF` or `5%`.
fn amount(text: &str) -> Option<f64> {
    let text = text.trim().trim_start_matches(['±', '+', '<', '>', '≤', '≥']);
    let end = text.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(text.len());
    let number: f64 = text[..end].parse().ok()?;
    let mut rest = text[end..].trim_start().chars();
    let by = match rest.next() {
        Some('p') => 1e-12,
        Some('n') => 1e-9,
        Some('u' | 'µ' | 'μ') => 1e-6,
        Some('m') if rest.clone().next().is_some_and(char::is_alphabetic) => 1e-3,
        Some('k' | 'K') => 1e3,
        Some('M') => 1e6,
        Some('G') => 1e9,
        _ => return Some(number),
    };
    let after: String = rest.take_while(char::is_ascii_digit).collect();
    let more = after.parse::<f64>().map_or(0.0, |v| v / 10f64.powi(after.len() as i32));
    Some((number + more.copysign(number)) * by)
}

/// `R2` before `R10`.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (&a[..], &b[..]);
    loop {
        let (m, n) = (digits(x), digits(y));
        if m > 0 && n > 0 {
            let (p, q) = (x[..m].trim_start_matches('0'), y[..n].trim_start_matches('0'));
            let o = p.len().cmp(&q.len()).then_with(|| p.cmp(q));
            if o.is_ne() {
                return o;
            }
            (x, y) = (&x[m..], &y[n..]);
            continue;
        }
        let (mut i, mut j) = (x.chars(), y.chars());
        match (i.next(), j.next()) {
            (Some(c), Some(d)) if c == d => (x, y) = (i.as_str(), j.as_str()),
            (c, d) => return c.cmp(&d),
        }
    }
}

fn digits(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, fields: &[(&str, &str)]) -> SymbolInfo {
        let fields = fields.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
        SymbolInfo { name: name.into(), fields, ..SymbolInfo::default() }
    }

    #[test]
    fn parts_lie_in_a_tree() {
        let thick = part("RC0603", &[("Category", "Resistors / Thick film"), ("Tolerance", "1%")]);
        let libraries = ["MCU_ST_STM32F4", "MCU_ST_STM32F10", "MCU_Nordic", "Device", "Power_Protection", "Mine"];
        let none = SymbolInfo::default();
        let all = Kind::tree(libraries.iter().map(|l| path(l, if *l == "Mine" { &thick } else { &none })));
        let names = |k: &Kind| k.finer.iter().map(|k| k.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&all), ["Device", "MCU", "Power Protection", "Resistors Thick film"]);
        assert_eq!(names(all.find(&["mcu", "st"]).unwrap()), ["STM32F4", "STM32F10"]);
        assert_eq!((all.find(&["MCU"]).unwrap().parts(), all.count()), (vec![2, 0, 1], 6));
        assert!(all.find(&["MCU", "TI"]).is_none());
    }

    #[test]
    fn columns_are_what_the_parts_have() {
        let all = [
            part("A", &[("Tolerance", "5%"), ("Category", "R")]),
            part("B", &[("Tolerance", "1%"), ("Power", "100mW")]),
            part("NCP1597A", &[]),
        ];
        let columns = Column::of(&all);
        let names: Vec<&str> = columns.iter().map(|c| &*c.name).collect();
        assert_eq!(names[..4], ["Tolerance", "Power", "Input", "Gives up to"]);
        assert_eq!((columns[1].of_part(&all[1]), columns[1].of_part(&all[0])), ("100mW".into(), String::new()));
        assert_eq!((columns[2].of_part(&all[2]), columns[3].of_part(&all[2])), ("4 to 5.5 V".into(), "2 A".into()));
    }

    #[test]
    fn amounts_go_by_size() {
        let mut all = ["", "4k7", "1M", "220", "4.5k", "words", "10 mA", "0.1uF", "1%"];
        all.sort_by(|a, b| order(a, b));
        assert_eq!(all, ["0.1uF", "10 mA", "1%", "220", "4.5k", "4k7", "1M", "words", ""]);
        assert_eq!(natural("R2", "r10"), Ordering::Less);
        assert_eq!([short(0.0017, "A"), short(1e6, "Hz"), short(61.3, "dB"), short(0.0005, "")], ["1.7 mA", "1 MHz", "61.3 dB", "0"]);
    }
}
