//! What a picture can not tell for sure, as questions, and what people answer.
//!
//! An answer goes by its place on the board. So it holds when the pictures are read again, and it can be kept in a file.

use crate::design::Found;
use crate::names::Kind;
use crate::nets::LINE;
use crate::pic::Gray;
use crate::parts::{Part, turned};
use crate::pieces::{P, Pieces};

/// Answers count for what is this close, in millimetres.
const NEAR: f64 = 0.35;

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Whether two pads are connected, which a multimeter tells. What was taken for now, where they are, and their names,
    /// such as U1.7. The place of the question is where the copper between them can't be seen well.
    Joined { taken: bool, pads: [(bool, P); 2], names: [String; 2] },
    /// What is printed beside a part, with what was read.
    Name { part: usize, read: String },
    /// Two pads that fit a resistor as well as a capacitor.
    Kind { part: usize },
    /// Which way round a part stands.
    Turn { part: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub ask: Ask,
    pub back: bool,
    /// From the top left corner of the board, in millimetres, seen from the front.
    pub at: P,
    /// From 0 to 1, how sure what was taken is.
    pub sure: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Connected with the pad there, or not.
    Joined { to: (bool, P), is: bool },
    /// Empty if nothing is printed there.
    Name(String),
    Kind(Kind),
    /// Whether the first pin is where it was taken to be, seen as a turn by half.
    Turn(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub back: bool,
    pub at: P,
    pub what: What,
}

/// What people can call them.
pub const KINDS: [(Kind, &str); 12] = [
    (Kind::Resistor, "resistor"),
    (Kind::Capacitor, "capacitor"),
    (Kind::Inductor, "inductor"),
    (Kind::Diode, "diode"),
    (Kind::Led, "led"),
    (Kind::Crystal, "crystal"),
    (Kind::Transistor, "transistor"),
    (Kind::Fuse, "fuse"),
    (Kind::Switch, "switch"),
    (Kind::Connector, "connector"),
    (Kind::Chip, "chip"),
    (Kind::TwoPads, "unknown"),
];

impl Kind {
    pub fn word(self) -> &'static str {
        KINDS.iter().find(|k| k.0 == self).map_or("", |k| k.1)
    }

    pub fn of_word(word: &str) -> Option<Kind> {
        KINDS.iter().find(|k| k.1 == word.to_lowercase()).map(|k| k.0)
    }
}

impl Question {
    pub fn answer(&self, what: What) -> Answer {
        Answer { back: self.back, at: self.at, what }
    }

    /// Yes or no, for questions that take one.
    pub fn say(&self, yes: bool) -> Option<Answer> {
        match &self.ask {
            Ask::Joined { pads, .. } => Some(Answer { back: pads[0].0, at: pads[0].1, what: What::Joined { to: pads[1], is: yes } }),
            Ask::Name { read, .. } => Some(self.answer(What::Name(if yes { read.clone() } else { String::new() }))),
            Ask::Turn { .. } => Some(self.answer(What::Turn(!yes))),
            Ask::Kind { .. } => None,
        }
    }

    fn is_answered(&self, a: &Answer) -> bool {
        if let (Ask::Joined { pads, .. }, What::Joined { to, .. }) = (&self.ask, &a.what) {
            let is = |p: (bool, P), q: (bool, P)| p.0 == q.0 && is_near(p.1, q.1);
            let own = (a.back, a.at);
            return is(pads[0], own) && is(pads[1], *to) || is(pads[1], own) && is(pads[0], *to);
        }
        let same = matches!((&self.ask, &a.what), (Ask::Name { .. }, What::Name(_)) | (Ask::Kind { .. }, What::Kind(_) | What::Name(_)) | (Ask::Turn { .. }, What::Turn(_)));
        same && a.back == self.back && is_near(a.at, self.at)
    }
}

fn is_near(a: P, b: P) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) < NEAR
}

/// Answers as lines of text, one each.
pub fn written(answers: &[Answer]) -> String {
    let one = |a: &Answer| {
        let side = if a.back { "back" } else { "front" };
        let what = match &a.what {
            What::Joined { to, is } => format!("{} {} {:.2} {:.2}", if *is { "joined" } else { "apart" }, if to.0 { "back" } else { "front" }, to.1.0, to.1.1),
            What::Name(n) if n.is_empty() => "name".to_owned(),
            What::Name(n) => format!("name {n}"),
            What::Kind(k) => format!("kind {}", k.word()),
            What::Turn(true) => "turned".to_owned(),
            What::Turn(false) => "right".to_owned(),
        };
        format!("{side} {:.2} {:.2} {what}\n", a.at.0, a.at.1)
    };
    answers.iter().map(one).collect()
}

/// Reads what [`written`] wrote. Lines that say nothing known come back as they are.
pub fn parsed(text: &str) -> (Vec<Answer>, Vec<String>) {
    let (mut out, mut wrong) = (Vec::new(), Vec::new());
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let one = || {
            let mut words = line.split_whitespace();
            let back = match words.next()? {
                "front" => false,
                "back" => true,
                _ => return None,
            };
            let at = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
            let what = match (words.next()?, words.next()) {
                (word @ ("joined" | "apart"), Some(side @ ("front" | "back"))) => What::Joined { to: (side == "back", (words.next()?.parse().ok()?, words.next()?.parse().ok()?)), is: word == "joined" },
                ("name", None) => What::Name(String::new()),
                ("name", Some(n)) => What::Name(n.to_owned()),
                ("kind", Some(k)) => What::Kind(Kind::of_word(k)?),
                ("turned", None) => What::Turn(true),
                ("right", None) => What::Turn(false),
                _ => return None,
            };
            Some(Answer { back, at, what })
        };
        match one() {
            Some(a) => out.push(a),
            None => wrong.push(line.to_owned()),
        }
    }
    (out, wrong)
}

/// Adds an answer. A newer one to the same question takes the place of the old one.
pub fn add(answers: &mut Vec<Answer>, new: Answer) {
    let kind = |w: &What| std::mem::discriminant(w);
    let same_end = |a: &What| match (a, &new.what) {
        (What::Joined { to: a, .. }, What::Joined { to: b, .. }) => a.0 == b.0 && is_near(a.1, b.1),
        _ => true,
    };
    answers.retain(|a| a.back != new.back || !is_near(a.at, new.at) || kind(&a.what) != kind(&new.what) || !same_end(&a.what));
    answers.push(new);
}

/// The middle of a part.
pub fn middle(pieces: &Pieces, p: &Part) -> P {
    let n = p.pads.len().max(1) as f64;
    p.pads.iter().map(|(i, _)| pieces.pads[*i].at).fold((0.0, 0.0), |s, q| (s.0 + q.0 / n, s.1 + q.1 / n))
}

/// What is said about a part.
pub fn about<'a>(answers: &'a [Answer], pieces: &Pieces, p: &Part) -> impl Iterator<Item = &'a What> {
    let (at, back) = (middle(pieces, p), p.back);
    answers.iter().filter(move |a| a.back == back && is_near(a.at, at)).map(|a| &a.what)
}

/// Takes a bridge away. What is clearly copper stays, and all that is as weak as it goes, so that no other way is left
/// beside it.
pub fn cut(c: &mut Gray, at: P, level: f32, per_mm: f64) {
    let r = per_mm * 0.25;
    for y in (at.1 - r).max(0.0) as usize..((at.1 + r) as usize + 1).min(c.h) {
        for x in (at.0 - r).max(0.0) as usize..((at.0 + r) as usize + 1).min(c.w) {
            let far = (x as f64 + 0.5 - at.0).hypot(y as f64 + 0.5 - at.1);
            let v = &mut c.v[y * c.w + x];
            if far <= r && *v <= (level + 0.08).min(0.75) || far <= per_mm * 0.12 && *v <= level + 0.01 {
                *v = 0.0;
            }
        }
    }
}

impl Part {
    /// The same part turned by half.
    pub fn turn(&mut self, pieces: &Pieces) {
        let c = middle(pieces, self);
        let old = self.pads.clone();
        for (i, number) in &mut self.pads {
            let at = pieces.pads[*i].at;
            let other = (2.0 * c.0 - at.0, 2.0 * c.1 - at.1);
            let off = |p: P| (p.0 - other.0).hypot(p.1 - other.1);
            if let Some((_, n)) = old.iter().min_by(|a, b| off(pieces.pads[a.0].at).total_cmp(&off(pieces.pads[b.0].at))) {
                number.clone_from(n);
            }
        }
        let d = turned((self.at.0 - c.0, self.at.1 - c.1), 180.0);
        self.at = (c.0 + d.0, c.1 + d.1);
        self.angle = (self.angle + 180.0).rem_euclid(360.0);
    }
}

/// Everything that is open, what matters most first.
pub fn open(f: &Found, answers: &[Answer]) -> Vec<Question> {
    let w = &f.whole;
    let mut out: Vec<Question> = Vec::new();
    // Pads of parts by their place.
    let mut pins: Vec<(bool, P, String)> = Vec::new();
    for (k, p) in f.parts.iter().enumerate() {
        pins.extend(p.pads.iter().map(|(i, n)| (p.back, f.pieces.pads[*i].at, format!("{}.{n}", f.names.parts[k].reference))));
    }
    let size = w.w * w.h;
    let pad = |i: u32| {
        let (layer, i) = (i as usize / size, i as usize % size);
        let at = ((i % w.w) as f64 / w.per_mm, (i / w.w) as f64 / w.per_mm);
        // A hole with a pad is on both sides.
        let near = f.pieces.pads.iter().filter(|p| p.sides[layer]).map(|p| ((p.at.0 - at.0).hypot(p.at.1 - at.1), p)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|n| n.0 < n.1.size.0.max(n.1.size.1));
        let name = near.and_then(|n| pins.iter().find(|q| is_near(q.1, n.1.at))).map(|p| p.2.clone());
        ((layer == 1, at), name.unwrap_or_else(|| format!("the {} at ({:.1}, {:.1})", if near.is_some() { "pad" } else { "metal" }, at.0, at.1)))
    };
    // Hardly any part with two pins has one that is joined to nothing.
    let mut count: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    f.pieces.pads.iter().for_each(|p| *count.entry(p.net).or_default() += 1);
    let odd: std::collections::HashSet<u32> = f.parts.iter().filter(|p| p.pads.len() == 2).flat_map(|p| &p.pads).map(|(i, _)| f.pieces.pads[*i].net).filter(|n| count[n] == 1).collect();
    for d in &w.nets.doubts {
        let nets = d.between.map(|p| w.nets.of(p));
        if d.is_weak && !nets.iter().any(|n| odd.contains(n)) || d.level < f64::from(LINE) && nets[0] == nets[1] && !d.is_weak && count.get(&nets[0]).is_none_or(|n| *n > 2) {
            continue;
        }
        let taken = w.nets.of(d.pads[0]) == w.nets.of(d.pads[1]);
        let [a, b] = d.pads.map(pad);
        // Two pads of one pin.
        if a.1 == b.1 {
            continue;
        }
        out.push(Question {
            ask: Ask::Joined { taken, pads: [a.0, b.0], names: [a.1, b.1] },
            back: d.layer == 1,
            at: (d.x / w.per_mm, d.y / w.per_mm),
            sure: (0.5 + (d.level - 0.5).abs() * 2.0).min(1.0),
        });
    }
    for (k, p) in f.parts.iter().enumerate() {
        let at = middle(&f.pieces, p);
        let kind = f.kinds[k];
        let ask = |ask: Ask, sure: f64| Question { ask, back: p.back, at, sure };
        match f.labels.get(&k) {
            Some(l) if !l.is_sure => out.push(ask(Ask::Name { part: k, read: l.text.clone() }, 0.6)),
            _ if kind == Kind::TwoPads => out.push(ask(Ask::Kind { part: k }, 0.4)),
            _ => {}
        }
        if p.turns && matches!(kind, Kind::Diode | Kind::Led | Kind::Chip | Kind::Transistor) {
            out.push(ask(Ask::Turn { part: k }, 0.5));
        }
    }
    out.retain(|q| !answers.iter().any(|a| q.is_answered(a)));
    let rank = |q: &Question| match q.ask {
        Ask::Joined { .. } => 0,
        Ask::Turn { .. } => 1,
        Ask::Kind { .. } => 2,
        Ask::Name { .. } => 3,
    };
    out.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.sure.total_cmp(&b.sure)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_come_back_from_their_text() {
        let all = vec![
            Answer { back: false, at: (1.25, 30.5), what: What::Joined { to: (true, (3.5, 4.0)), is: true } },
            Answer { back: true, at: (4.0, 2.0), what: What::Joined { to: (false, (3.5, 4.0)), is: false } },
            Answer { back: false, at: (4.0, 2.0), what: What::Name("R12".into()) },
            Answer { back: false, at: (7.0, 2.0), what: What::Kind(Kind::Capacitor) },
            Answer { back: false, at: (9.0, 2.0), what: What::Turn(true) },
        ];
        assert_eq!(parsed(&written(&all)), (all.clone(), Vec::new()));
        assert_eq!(parsed("front 1 2 dances").1, ["front 1 2 dances"]);
        // A second answer to the same question.
        let mut two = all.clone();
        add(&mut two, Answer { back: false, at: (1.3, 30.5), what: What::Joined { to: (true, (3.5, 4.0)), is: false } });
        assert_eq!(two.len(), all.len());
    }
}
