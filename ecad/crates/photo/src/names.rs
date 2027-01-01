//! What parts and nets are called.

use crate::board::{Named, Names};
use crate::letters::Word;
use crate::nets::Nets;
use crate::parts::{Part, turned};
use crate::pieces::{P, Pieces};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};

/// What a part is, as far as its form tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Resistor,
    Capacitor,
    Inductor,
    Diode,
    Led,
    Crystal,
    Transistor,
    Fuse,
    Switch,
    Connector,
    Chip,
    /// Two pads that a resistor, a capacitor or a coil could stand on.
    TwoPads,
}

impl Kind {
    /// Whether a part with these pads can be named like one of another kind.
    fn can_be(self, named: Kind, pads: usize) -> bool {
        let small = |k: Kind| matches!(k, Kind::TwoPads | Kind::Resistor | Kind::Capacitor | Kind::Inductor | Kind::Fuse | Kind::Diode | Kind::Led | Kind::Crystal);
        match named {
            Kind::Chip | Kind::Transistor => pads > 2,
            Kind::Connector | Kind::Switch => true,
            _ => small(self) || pads <= 4,
        }
    }

    pub fn letters(self) -> &'static str {
        match self {
            Kind::Resistor => "R",
            Kind::Capacitor => "C",
            Kind::Inductor => "L",
            Kind::Diode | Kind::Led => "D",
            Kind::Crystal => "Y",
            Kind::Transistor => "Q",
            Kind::Fuse => "F",
            Kind::Switch => "SW",
            Kind::Connector => "J",
            Kind::Chip => "U",
            Kind::TwoPads => "Z",
        }
    }

    /// By the letters that boards have printed beside parts.
    pub fn of_reference(reference: &str) -> Option<Kind> {
        let letters: String = reference.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        Some(match letters.to_ascii_uppercase().as_str() {
            "R" | "RN" | "RV" | "VR" => Kind::Resistor,
            "C" | "CP" => Kind::Capacitor,
            "L" | "FB" => Kind::Inductor,
            "LED" => Kind::Led,
            "D" | "ZD" => Kind::Diode,
            "Y" | "X" | "XTAL" => Kind::Crystal,
            "Q" | "T" | "TR" => Kind::Transistor,
            "F" => Kind::Fuse,
            "S" | "SW" | "K" => Kind::Switch,
            "J" | "P" | "CN" | "CON" | "H" | "JP" => Kind::Connector,
            "U" | "IC" => Kind::Chip,
            _ => return None,
        })
    }

    fn of_id(id: &str) -> Option<Kind> {
        let (library, name) = id.split_once(':')?;
        let starts = |all: &[&str]| all.iter().any(|s| library.starts_with(s));
        Some(if starts(&["Resistor", "Potentiometer", "Varistor"]) {
            Kind::Resistor
        } else if starts(&["Capacitor"]) {
            Kind::Capacitor
        } else if starts(&["Inductor", "Ferrite"]) {
            Kind::Inductor
        } else if starts(&["Diode"]) {
            Kind::Diode
        } else if starts(&["LED"]) {
            Kind::Led
        } else if starts(&["Crystal"]) {
            Kind::Crystal
        } else if starts(&["Fuse"]) {
            Kind::Fuse
        } else if starts(&["Button"]) {
            Kind::Switch
        } else if starts(&["Connector", "TerminalBlock", "Jumper", "Battery", "Socket"]) {
            Kind::Connector
        } else if starts(&["Package_TO"]) && ["SOT-23", "SOT-323", "SOT-223", "SC-59", "SC-70", "SOT-523", "TO-92", "TO-126", "TO-220-3", "TO-252", "TO-247"].iter().any(|s| name.starts_with(s)) && !["-5", "-6", "-8"].iter().any(|s| name.contains(s)) {
            Kind::Transistor
        } else {
            Kind::Chip
        })
    }

    pub fn of(part: &Part) -> Kind {
        if part.id.is_empty() {
            return if part.pads.len() == 2 { Kind::TwoPads } else { Kind::Connector };
        }
        let first = Kind::of_id(&part.id).unwrap_or(Kind::Chip);
        // Footprints for resistors, capacitors and coils of one size have the same pads.
        let small = [Kind::Resistor, Kind::Capacitor, Kind::Inductor, Kind::Fuse];
        let others: HashSet<Kind> = part.alike.iter().filter_map(|i| Kind::of_id(i)).chain([first]).collect();
        if part.pads.len() == 2 && small.contains(&first) && others.iter().filter(|k| small.contains(k)).count() > 1 { Kind::TwoPads } else { first }
    }
}

/// What the print beside a part says.
#[derive(Clone, Debug)]
pub struct Label {
    pub text: String,
    /// Nothing speaks against it.
    pub is_sure: bool,
    /// Which of the words that were read it is, if nobody said it.
    pub word: Option<usize>,
}

/// Which name stands beside which part, by the index of the part.
pub fn labels(pieces: &Pieces, parts: &[Part], words: &[Word]) -> HashMap<usize, Label> {
    // A name belongs to the part that it is closest to, if no other one needs it more.
    let boxes: Vec<[f64; 4]> = parts.iter().map(|p| {
        p.pads.iter().map(|(i, _)| &pieces.pads[*i]).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| {
            let r = q.size.0.min(q.size.1) / 2.0;
            [b[0].min(q.at.0 - r), b[1].min(q.at.1 - r), b[2].max(q.at.0 + r), b[3].max(q.at.1 + r)]
        })
    }).collect();
    // Without a name it is as good as with one that costs this much.
    const NONE: f64 = 3.2;
    let mut cost = vec![vec![NONE * 2.0; words.len()]; parts.len()];
    for (n, w) in words.iter().enumerate().filter(|(_, w)| !w.text.is_empty()) {
        let (sin, cos) = w.turn.to_radians().sin_cos();
        let half = ((w.size.0 * cos.abs() + w.size.1 * sin.abs()) / 2.0, (w.size.0 * sin.abs() + w.size.1 * cos.abs()) / 2.0);
        for (k, p) in parts.iter().enumerate().filter(|(_, p)| p.back == w.back) {
            let b = boxes[k];
            let apart = |at: f64, half: f64, from: f64, to: f64| (from - at - half).max(at - half - to).max(0.0);
            let off = apart(w.at.0, half.0, b[0], b[2]).hypot(apart(w.at.1, half.1, b[1], b[3]));
            let fits = Kind::of_reference(&w.text).is_none_or(|kind| Kind::of(p).can_be(kind, p.pads.len()));
            let usual = p.label.iter().map(|l| (l.0 - w.at.0).hypot(l.1 - w.at.1)).fold(f64::MAX, f64::min);
            cost[k][n] = off + middle(&b, w.at).0.hypot(middle(&b, w.at).1) * 0.2 + if fits { 0.0 } else { 2.5 } + (w.off * 30.0).min(1.5) - 0.6 * (1.0 - usual / 0.5).max(0.0);
        }
    }
    let mut of = fewest(&cost, NONE);
    // People put names to the same place beside each part of a kind, so what most do helps with the others.
    for _ in 0..2 {
        // Beside which part of this kind, as seen from it when it is not turned.
        let place = |k: usize, n: usize| turned(middle(&boxes[k], words[n].at), -parts[k].angle);
        let usual: Vec<(&str, usize, P)> = of.iter().enumerate().filter_map(|(k, n)| Some((parts[k].id.as_str(), k, place(k, (*n)?.0)))).collect();
        let mut more = cost.clone();
        for (k, row) in more.iter_mut().enumerate() {
            let same: Vec<P> = usual.iter().filter(|u| u.1 != k && u.0 == parts[k].id).map(|u| u.2).collect();
            for (n, c) in row.iter_mut().enumerate().filter(|(_, c)| **c < NONE * 1.5) {
                let p = place(k, n);
                let near = same.iter().filter(|q| (q.0 - p.0).hypot(q.1 - p.1).min((q.0 + p.0).hypot(q.1 + p.1)) < 0.35).count() as f64;
                *c -= 1.2 * near / (same.len() as f64 + 1.0);
            }
        }
        of = fewest(&more, NONE);
    }
    let count = |t: &str| words.iter().filter(|w| w.text == t).count();
    of.iter().enumerate().filter_map(|(k, n)| {
        let (n, more) = (*n)?;
        let w = &words[n];
        let fits = Kind::of_reference(&w.text).is_none_or(|kind| Kind::of(&parts[k]).can_be(kind, parts[k].pads.len()));
        Some((k, Label { text: w.text.clone(), is_sure: w.is_sure() && fits && more > 0.6 && count(&w.text) == 1, word: Some(n) }))
    }).collect()
}

/// Where something is, seen from the middle of a box.
fn middle(b: &[f64; 4], at: P) -> P {
    (at.0 - (b[0] + b[2]) / 2.0, at.1 - (b[1] + b[3]) / 2.0)
}

/// Gives each row a column of its own so that all together cost least. A row may also go without, for `none`. With each
/// column comes how much more all would cost without this pair.
fn fewest(cost: &[Vec<f64>], none: f64) -> Vec<Option<(usize, f64)>> {
    let (n, real) = (cost.len(), cost.first().map_or(0, Vec::len));
    let m = real + n;
    let at = |i: usize, j: usize| if j < real { cost[i][j] } else { none };
    // Row by row along the shortest way to a free column. Everything counts from 1, 0 is none.
    #[derive(Clone)]
    struct State {
        u: Vec<f64>,
        v: Vec<f64>,
        row: Vec<usize>,
    }
    let join = |s: &mut State, i: usize, not: usize| {
        let mut way = vec![0usize; m + 1];
        s.row[0] = i;
        let mut j0 = 0;
        let mut least = vec![f64::INFINITY; m + 1];
        let mut done = vec![false; m + 1];
        while s.row[j0] != 0 {
            done[j0] = true;
            let i0 = s.row[j0];
            let (mut step, mut next) = (f64::INFINITY, 0);
            for j in (1..=m).filter(|j| !done[*j]).collect::<Vec<_>>() {
                let c = if i0 == i && j == not { 1e6 } else { at(i0 - 1, j - 1) } - s.u[i0] - s.v[j];
                if c < least[j] {
                    (least[j], way[j]) = (c, j0);
                }
                if least[j] < step {
                    (step, next) = (least[j], j);
                }
            }
            for j in 0..=m {
                if done[j] {
                    s.u[s.row[j]] += step;
                    s.v[j] -= step;
                } else {
                    least[j] -= step;
                }
            }
            j0 = next;
        }
        while j0 != 0 {
            s.row[j0] = s.row[way[j0]];
            j0 = way[j0];
        }
    };
    let mut s = State { u: vec![0.0; n + 1], v: vec![0.0; m + 1], row: vec![0; m + 1] };
    (1..=n).for_each(|i| join(&mut s, i, 0));
    let sum = |s: &State| (1..=m).filter(|j| s.row[*j] != 0).map(|j| at(s.row[j] - 1, j - 1)).sum::<f64>();
    let all = sum(&s);
    let mut out = vec![None; n];
    let found: Vec<(usize, usize, f64)> = (1..=real).into_par_iter().filter(|j| s.row[*j] != 0).map(|j| {
        let i = s.row[j];
        let mut other = s.clone();
        other.row[j] = 0;
        join(&mut other, i, j);
        (i - 1, j - 1, sum(&other) - all)
    }).collect();
    found.into_iter().for_each(|(i, j, more)| out[i] = Some((j, more)));
    out
}

/// Names for all nets and parts. `read` has what the print beside a part says, by its index, and `fixed` what somebody
/// said it is.
pub fn give(pieces: &Pieces, parts: &[Part], read: &HashMap<usize, Label>, fixed: &HashMap<usize, Kind>) -> (Names, Vec<Kind>, Option<u32>) {
    let mut out = Names::default();
    // Copper of a net, and how many pads it has.
    let mut of: BTreeMap<u32, (f64, usize)> = BTreeMap::new();
    for a in pieces.areas.iter().filter(|a| a.net != Nets::NONE) {
        of.entry(a.net).or_default().0 += a.size;
    }
    for p in pieces.pads.iter().filter(|p| p.net != Nets::NONE) {
        of.entry(p.net).or_default().1 += 1;
    }
    let board = pieces.wide * pieces.high;
    // Ground is on nearly each board the largest area, with many pads on it.
    let most = of.values().map(|v| v.1).max().unwrap_or(0);
    let ground = of.iter().filter(|(_, v)| v.0 > board * 0.15 && v.1 * 2 >= most && v.1 > 2).max_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|(n, _)| *n);
    let mut count = 0;
    for (n, (_, pads)) in &of {
        if Some(*n) == ground {
            out.nets.insert(*n, "GND".into());
        } else if *pads > 0 {
            count += 1;
            out.nets.insert(*n, format!("N{count}"));
        }
    }
    let mut kinds: Vec<Kind> = parts.iter().map(Kind::of).collect();
    let mut used: HashSet<String> = HashSet::new();
    out.parts = vec![Named::default(); parts.len()];
    for (k, label) in (0..parts.len()).filter_map(|k| Some((k, read.get(&k)?))) {
        let text = &label.text;
        // What can hardly be read only says what the pads leave open.
        let helps = label.is_sure || kinds[k] == Kind::TwoPads && matches!(Kind::of_reference(text), Some(Kind::Resistor | Kind::Capacitor | Kind::Inductor | Kind::Diode | Kind::Led));
        if !helps && Kind::of_reference(text) != Some(kinds[k]) {
            continue;
        }
        if used.insert(text.to_uppercase()) {
            out.parts[k] = Named { reference: text.clone(), value: String::new(), is_read: true };
            if let Some(kind) = Kind::of_reference(text) {
                // The print knows better than the pads, but two pads are no chip.
                kinds[k] = match (kind, kinds[k]) {
                    (Kind::Diode, Kind::Led) => Kind::Led,
                    (Kind::Transistor, _) if parts[k].pads.len() == 2 => kinds[k],
                    (Kind::Chip, _) if parts[k].pads.len() == 2 => kinds[k],
                    _ => kind,
                };
            }
        }
    }
    fixed.iter().for_each(|(k, kind)| kinds[*k] = *kind);
    // The rest from the top left on, as people number parts.
    let mut order: Vec<usize> = (0..parts.len()).filter(|k| out.parts[*k].reference.is_empty()).collect();
    order.sort_by(|a, b| {
        let key = |k: usize| (parts[k].back, (parts[k].at.1 / 5.0) as i32);
        key(*a).cmp(&key(*b)).then(parts[*a].at.0.total_cmp(&parts[*b].at.0))
    });
    let mut next: HashMap<&str, u32> = HashMap::new();
    for k in order {
        let letters = kinds[k].letters();
        let n = next.entry(letters).or_insert(1);
        while used.contains(&format!("{letters}{n}")) {
            *n += 1;
        }
        let name = format!("{letters}{n}");
        used.insert(name.clone());
        out.parts[k].reference = name;
    }
    for (k, p) in parts.iter().enumerate() {
        let size = p.id.split_once(':').map_or("", |i| i.1);
        out.parts[k].value = match kinds[k] {
            Kind::TwoPads => "R, C or L?".into(),
            Kind::Chip | Kind::Connector | Kind::Transistor if !size.is_empty() => size.split('_').next().unwrap_or(size).to_owned(),
            _ => "?".into(),
        };
    }
    (out, kinds, ground)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_together_cost_least() {
        // Greedy would give the first its best one and leave the second with 9.
        let cost = [vec![1.0, 2.0, 9.0], vec![1.5, 9.0, 9.0], vec![9.0, 9.0, 9.0]];
        assert_eq!(fewest(&cost, 5.0), [Some((1, 2.5)), Some((0, 3.5)), None]);
    }
}
