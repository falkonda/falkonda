//! How a finished harness is tested: first that each wire goes where it should, then that nothing else touches. The steps
//! are those that a cable tester makes, and somebody with a multimeter can go through them as well.

use crate::cables::{Foot, Harness, row};
use crate::family::ohms;
use crate::file::End;
use std::collections::{BTreeMap, BTreeSet};

/// A contact that a tip can be held to.
pub type Point = (End, String);

#[derive(Clone, PartialEq, Debug)]
pub enum Step {
    /// From one to the other there are at most so many ohms.
    Joined { from: Point, to: Point, most_ohms: f64 },
    /// From the first, and all that belongs to it, there is no way to any other contact of the harness.
    Apart { from: Point, with: Vec<Point> },
}

/// Between two contacts that don't belong together there are more ohms than this, in millions.
pub const APART_MEGOHMS: f64 = 10.0;
/// For both contacts and the tips of the tester.
const CONTACTS: f64 = 0.1;
/// Where nobody said how thick a wire is.
const ANY: f64 = 1.0;

/// All contacts of a harness, in the order of its plugs, also those without a wire.
pub fn points(h: &Harness) -> Vec<Point> {
    h.plugs.iter().flat_map(|p| p.face.holes.iter().map(|o| (p.end.clone(), o.0.clone()))).collect()
}

/// What is joined, each group with its first contact first, and the ohms from there.
pub fn groups(h: &Harness) -> Vec<Vec<(Point, Option<f64>)>> {
    #[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
    enum Spot {
        At(Point),
        Splice(usize),
        Braid(usize),
    }
    let spot = |f: &Foot| match f {
        Foot::Pin(e, pin) => Spot::At((e.clone(), pin.clone())),
        Foot::Splice(i) => Spot::Splice(*i),
    };
    let mut near: BTreeMap<Spot, Vec<(Spot, Option<f64>)>> = BTreeMap::new();
    let mut join = |a: Spot, b: Spot, r: Option<f64>| {
        near.entry(a.clone()).or_default().push((b.clone(), r));
        near.entry(b).or_default().push((a, r));
    };
    for r in &h.runs {
        join(spot(&r.feet[0]), spot(&r.feet[1]), r.wire_mm2.map(|w| ohms(r.cut_mm, w)));
    }
    for (i, j) in h.jackets.iter().enumerate() {
        // A braid has far more copper than one wire.
        j.shield.iter().flatten().for_each(|f| join(Spot::Braid(i), spot(f), Some(0.0)));
    }
    let mut done: BTreeSet<Spot> = BTreeSet::new();
    let mut out = Vec::new();
    for p in points(h) {
        let first = Spot::At(p);
        if done.contains(&first) {
            continue;
        }
        let mut open = vec![(first, Some(0.0))];
        let mut group = Vec::new();
        while let Some((s, r)) = open.pop() {
            if !done.insert(s.clone()) {
                continue;
            }
            for (next, more) in near.get(&s).into_iter().flatten().rev() {
                open.push((next.clone(), r.zip(*more).map(|(a, b)| a + b)));
            }
            if let Spot::At(p) = s {
                group.push((p, r));
            }
        }
        out.push(group);
    }
    out
}

pub fn steps(h: &Harness) -> Vec<Step> {
    let groups = groups(h);
    let mut out = Vec::new();
    for g in &groups {
        for (to, r) in &g[1..] {
            let most = r.map_or(ANY, |r| ((r * 1.3 + CONTACTS) * 100.0).ceil() / 100.0);
            out.push(Step::Joined { from: g[0].0.clone(), to: to.clone(), most_ohms: most });
        }
    }
    for (i, g) in groups.iter().enumerate() {
        // Each against those after it: so every two are looked at once.
        let with: Vec<Point> = groups[i + 1..].iter().map(|o| o[0].0.clone()).collect();
        if !with.is_empty() {
            out.push(Step::Apart { from: g[0].0.clone(), with });
        }
    }
    out
}

pub(crate) fn amount(ohms: f64) -> String {
    format!("{ohms:.2} Ω")
}

/// One line for each step, for a tester or for a multimeter.
pub fn csv(all: &[Harness]) -> String {
    let mut out = "Cable,Step,Test,From,Pin,To,Pin,Expected\n".to_owned();
    for h in all {
        for (i, s) in steps(h).into_iter().enumerate() {
            let head = |what: &str, p: Point| vec![h.name.clone(), (i + 1).to_string(), what.to_owned(), p.0.to_string(), p.1];
            match s {
                Step::Joined { from, to, most_ohms } => {
                    let mut cells = head("joined", from);
                    cells.extend([to.0.to_string(), to.1, format!("at most {}", amount(most_ohms))]);
                    out += &row(&cells);
                }
                Step::Apart { from, with } => {
                    let mut cells = head("apart", from);
                    let all: Vec<String> = with.iter().map(|p| format!("{} {}", p.0, p.1)).collect();
                    cells.extend([all.join("; "), String::new(), format!("more than {APART_MEGOHMS} MΩ")]);
                    out += &row(&cells);
                }
            }
        }
    }
    out
}

/// What a harness really joins, to ask the steps whether they would notice what is wrong with it.
pub fn passes(steps: &[Step], really: &[Vec<Point>]) -> bool {
    let of = |p: &Point| really.iter().position(|g| g.contains(p));
    steps.iter().all(|s| match s {
        Step::Joined { from, to, .. } => of(from).is_some() && of(from) == of(to),
        Step::Apart { from, with } => with.iter().all(|p| of(p).is_none() || of(p) != of(from)),
    })
}
