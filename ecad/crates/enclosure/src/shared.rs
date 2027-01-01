//! Several boards that warm the same case. Each board is worked out by itself, with the others in the case as plates and
//! boxes that make the heat which they were found to make. So a board feels the warm air, the walls and the glow of all.
//!
//! What one board takes from another through a plug or a cable counts on both: as a current that the first one gives,
//! and as the voltage that the second one gets.

use ecad_say::{Said, code, say};
use crate::fitted::Fitted;
use crate::inside::{Inside, Use};
use crate::look::{About, Finding, of_heat};
use crate::meet::Level;
use crate::packed::{Packed, Told};
use crate::setup::Setup;
use crate::tree::{P, size};
use crate::warm::{Run, Warm, by_word, powered};
use ecad_bench::{Bench, HOT, HOT_BOARD, Settings, degrees};
use ecad_board::NetId;
use ecad_intent::Intent;
use ecad_product::family::pitch;
use ecad_product::{By, End, Whole};
use ecad_roles::NetKind;
use rayon::prelude::*;
use std::sync::Arc;

/// A board as it is used.
pub struct Works<'a> {
    pub fitted: &'a Fitted<'a>,
    pub intent: &'a Intent,
    pub settings: Settings,
}

/// Power that goes from one board to another.
#[derive(Clone, PartialEq, Debug)]
pub struct Feed {
    /// Its number among the links of the product.
    pub link: usize,
    /// The boards that give and take.
    pub from: usize,
    pub to: usize,
    /// The nets there.
    nets: [NetId; 2],
    /// The name of the net on the board that gives.
    pub name: String,
    pub volts: f64,
    pub amps: f64,
}

/// All boards of a product, warm in one case.
#[derive(Clone, Debug)]
pub struct Shared {
    /// In the order of the boards of the product. `None` for one that is not in the case.
    pub boards: Vec<Option<Warm>>,
    pub feeds: Vec<Feed>,
    /// The air inside, in °C.
    pub air: f64,
    pub watts: f64,
    /// Boards that nothing feeds, so that they only take on the warmth of the others.
    pub idle: Vec<usize>,
    /// Boards and parts that get warmer than they stand.
    pub hot: Vec<Told>,
}

/// Brass passes about 0.12 W on through each millimetre and degree. The springs that hold a pin leave half of it.
const PIN: f64 = 0.06;
/// Boards are run again until none of them makes more heat than this part of it differently.
const SETTLED: f64 = 0.02;
const ROUNDS: usize = 4;

impl Shared {
    /// `works` is in the order of the boards of the product, with `None` for those that are not in the case.
    pub fn new(packed: &Packed, whole: &Whole, works: &[Option<Works>], setup: &Setup) -> Result<Shared, Said> {
        let there: Vec<usize> = (0..works.len()).filter(|b| works[*b].is_some() && packed.boards[*b].is_some()).collect();
        let work = |b: usize| works[b].as_ref().expect("only boards that are there");
        let mut settings: Vec<Settings> = works.iter().map(|w| w.as_ref().map_or_else(Settings::default, |w| w.settings.clone())).collect();
        for (name, watts) in &setup.heat {
            let (board, part) = part_of(whole, works, name)?;
            if settings[board].heat.iter().all(|h| h.0 != part) {
                settings[board].heat.push((part, *watts));
            }
        }
        let wind = settings.iter().map(|s| s.wind).fold(0.0, f64::max);
        for s in &mut settings {
            // Wind outside is no wind for the boards.
            (s.wind, s.case) = (0.0, None);
        }

        let mut feeds = feeds(whole, works, &settings, &there);
        let is_fed = |b: usize, s: &Settings| {
            let w = work(b);
            !Bench::new(w.fitted.board, w.fitted.roles, w.intent, s).inputs.is_empty()
        };
        let powers: Vec<bool> = (0..works.len()).into_par_iter().map(|b| there.contains(&b) && is_fed(b, &settings[b])).collect();
        if there.iter().all(|b| !powers[*b] && settings[*b].heat.is_empty()) {
            return Err(say!("nothing was found that feeds these boards"));
        }
        let run = |b: usize, s: &Settings| if powers[b] { powered(work(b).fitted, work(b).intent, s) } else { by_word(work(b).fitted, s) };

        // In the open, until what they take from each other stays.
        let said = settings.clone();
        let mut open: Vec<Option<Run>> = works.iter().map(|_| None).collect();
        let mut stale = there.clone();
        for round in 0..ROUNDS {
            let new: Vec<(usize, Result<Run, Said>)> = stale.par_iter().map(|&b| (b, run(b, &settings[b]))).collect();
            for (b, r) in new {
                open[b] = Some(r.map_err(|e| say!("{}: {e}", whole.name(b)))?);
            }
            let changed = exchange(&mut feeds, &open, &said, &mut settings);
            stale = there.iter().copied().filter(|b| changed.contains(b)).collect();
            if stale.is_empty() || round + 2 > ROUNDS {
                break;
            }
        }

        // Each of them in the case, with all others as things that are warm.
        let mut about: Vec<Option<Inside>> = (0..works.len())
            .into_par_iter()
            .map(|b| there.contains(&b).then(|| inside(packed, whole, works, setup, b)).transpose())
            .collect::<Result<_, Said>>()?;
        let mut heats: Vec<Vec<(u32, f64)>> = open.iter().map(|r| r.as_ref().map_or(Vec::new(), |r| r.heats.clone())).collect();
        let mut watts: Vec<f64> = open.iter().map(|r| r.as_ref().map_or(0.0, |r| r.watts)).collect();
        let mut out: Vec<Option<(Run, Arc<Inside>, f64)>> = Vec::new();
        for _ in 0..ROUNDS {
            for &b in &there {
                let all: Vec<(P, f64)> = there.iter().filter(|o| **o != b).flat_map(|&o| spread(work(o).fitted, packed, o, &heats[o], watts[o])).collect();
                about[b].as_mut().into_iter().for_each(|a| a.heat(&all));
            }
            let boxed = |b: usize| -> Result<Option<(Run, Arc<Inside>, f64)>, Said> {
                let Some(a) = &about[b] else { return Ok(None) };
                let a = Arc::new(a.clone());
                let s = Settings { wind, case: Some(a.clone()), ..settings[b].clone() };
                let others = there.iter().filter(|o| **o != b).map(|o| watts[*o]).sum();
                Ok(Some((run(b, &s).map_err(|e| say!("{}: {e}", whole.name(b)))?, a, others)))
            };
            out = (0..works.len()).into_par_iter().map(boxed).collect::<Result<_, Said>>()?;
            // Warm parts lose more, and what they take from each other changes with it.
            let now: Vec<Option<Run>> = out.iter().map(|o| o.as_ref().map(|o| o.0.clone())).collect();
            let changed = exchange(&mut feeds, &now, &said, &mut settings);
            let is_settled = there.iter().all(|&b| {
                let new = now[b].as_ref().map_or(0.0, |r| r.watts);
                (new - watts[b]).abs() <= SETTLED * new.max(0.05)
            });
            for (b, r) in now.into_iter().enumerate().filter_map(|(b, r)| Some((b, r?))) {
                (heats[b], watts[b]) = (r.heats, r.watts);
            }
            if there.len() < 2 || is_settled && changed.is_empty() {
                break;
            }
        }
        let outside = there.iter().map(|b| settings[*b].around).fold(f64::NEG_INFINITY, f64::max);
        let join = |((o, open), powers): ((Option<(Run, Arc<Inside>, f64)>, Option<Run>), &bool)| {
            let ((boxed, about, others), open) = (o?, open?);
            Some(Warm::told(open, boxed, about, outside, !powers, others))
        };
        let boards: Vec<Option<Warm>> = out.into_iter().zip(open).zip(&powers).map(|o| join(o).transpose()).collect::<Result<_, Said>>()?;
        let airs: Vec<f64> = boards.iter().flatten().map(|b| b.around.air).collect();
        let idle = there.iter().copied().filter(|b| !powers[*b] && settings[*b].heat.is_empty()).collect();
        let hot = there.iter().flat_map(|&b| boards[b].as_ref().into_iter().flat_map(move |w| too_hot(w, b, whole.name(b), work(b).fitted, packed))).collect();
        Ok(Shared { hot, air: airs.iter().sum::<f64>() / airs.len().max(1) as f64, watts: boards.iter().flatten().map(|b| b.watts).sum(), boards, feeds, idle })
    }

    /// The warmest place outside, from the board whose sums find the most there.
    pub fn touch(&self) -> &Warm {
        let all = self.boards.iter().flatten();
        all.max_by(|a, b| a.around.touch.total_cmp(&b.around.touch)).expect("there is a board in the case")
    }

    /// What is too warm to touch.
    pub fn findings(&self) -> Vec<Finding> {
        let w = self.touch();
        of_heat(&w.about, &w.around, w.outside)
    }

    /// The same, and what gets warmer than it stands.
    pub fn all_findings(&self) -> Vec<Told> {
        self.findings().into_iter().map(|finding| Told { board: None, finding }).chain(self.hot.iter().cloned()).collect()
    }

    pub fn says(&self) -> Said {
        self.touch().says()
    }
}

/// Plain boards are made for at most this many °C. Then they get soft and brown.
const SOFT: f64 = 130.0;
/// Hardly a chip is made for more than this inside.
const NO_CHIP: f64 = 150.0;

/// What of a board gets too warm in the case: the board itself, or else its warmest part.
fn too_hot(w: &Warm, b: usize, name: &str, fitted: &Fitted, packed: &Packed) -> Option<Told> {
    let warmest = w.parts.first().and_then(|p| Some((fitted.board.footprints.get(p.0 as usize)?, p)));
    let [was, is] = w.board;
    let (level, title, was, limit) = match warmest {
        _ if is > HOT_BOARD => {
            let warm = degrees(is);
            let title = match warmest {
                Some((f, _)) => say!("{name} itself gets {warm} warm, most of all at {}. Plain boards are made for 105 to 130 °C", f.reference()),
                None => say!("{name} itself gets {warm} warm. Plain boards are made for 105 to 130 °C"),
            };
            (if is > SOFT { Level::Wrong } else { Level::Doubt }, title, was, HOT_BOARD)
        }
        Some((f, &(_, was, is))) if is > HOT => (if is > NO_CHIP { Level::Wrong } else { Level::Doubt }, say!("{} of {name} gets {} warm", f.reference(), degrees(is)), was, HOT),
        _ => return None,
    };
    let is_hot = was > limit;
    let was = degrees(was);
    let help = match is_hot {
        true => say!("In the open air it gets {was} as well, so it has to make less heat, or needs more copper"),
        false => say!("In the open air it gets {was}. Openings below and above, a case of metal or a pad to the case help"),
    };
    let at = warmest.map(|(f, _)| {
        let [x, y] = fitted.space.at(f.transform.translate).map(f64::from);
        [x, y, 0.0]
    }).zip(packed.boards[b].as_ref()).map_or([0.0; 3], |(p, put)| put.seat.point(p));
    let footprint = warmest.map(|(_, p)| p.0 as usize);
    Some(Told { board: Some(b), finding: Finding { about: About::Heat, level, title, help, footprint, at, meeting: None } })
}

/// The board and the part of a name such as `Main.U1`. In a product of one board the part alone will do.
fn part_of(whole: &Whole, works: &[Option<Works>], name: &str) -> Result<(usize, u32), Said> {
    let boards = &whole.product.boards;
    let first = boards.first().map_or(code("Main"), |b| &b.name);
    let end = End::parse(name).or_else(|| (boards.len() == 1).then(|| End::new(first, name)));
    let end = end.ok_or_else(|| say!("Which {name}? Say the board as well, such as {first}.{name}"))?;
    let board = whole.product.place_of(&end.board).ok_or_else(|| say!("The product has no board {}", end.board))?;
    let fitted = works[board].as_ref().ok_or_else(|| say!("{} is not in the case", end.board))?.fitted;
    let part = fitted.board.footprints.iter().position(|f| f.reference() == end.plug);
    Ok((board, part.ok_or_else(|| say!("{} has no part {}", end.board, end.plug))? as u32))
}

/// Which supplies go from board to board. A board gives one if it makes it or gets it elsewhere, and the other one finds
/// it at the plug between them only.
fn feeds(whole: &Whole, works: &[Option<Works>], settings: &[Settings], there: &[usize]) -> Vec<Feed> {
    // For each board its inputs: at which part, and which net.
    let inputs: Vec<Vec<(Option<u32>, NetId)>> = (0..works.len())
        .into_par_iter()
        .map(|b| match works[b].as_ref().filter(|_| there.contains(&b)) {
            Some(w) => Bench::new(w.fitted.board, w.fitted.roles, w.intent, &settings[b]).inputs.iter().map(|i| (i.part, i.net)).collect(),
            None => Vec::new(),
        })
        .collect();
    let number = |b: usize, name: &str| works[b].as_ref()?.fitted.board.footprints.iter().position(|f| f.reference() == name).map(|i| i as u32);
    // Plugs that go to another board bring nothing from outside.
    let joins: Vec<Vec<Option<u32>>> = (0..works.len())
        .map(|b| whole.links.iter().filter_map(|l| l.ends).flatten().filter(|e| e.0 == b).filter_map(|e| Some(number(b, &whole.part(e)?.reference))).collect())
        .collect();
    let has_own = |b: usize| inputs[b].iter().any(|i| i.0.is_some() && !joins[b].contains(&i.0));
    let mut out: Vec<Feed> = Vec::new();
    for (link, seen) in whole.links.iter().enumerate() {
        let Some(ends) = seen.ends.filter(|e| e[0].0 != e[1].0 && e.iter().all(|e| there.contains(&e.0))) else { continue };
        for wire in &seen.wires {
            let [Some(a), Some(b)] = whole.nets_of(seen, wire) else { continue };
            let (Some(x), Some(y)) = (whole.net(a), whole.net(b)) else { continue };
            if x.kind != NetKind::Supply && y.kind != NetKind::Supply || x.kind == NetKind::Ground || y.kind == NetKind::Ground {
                continue;
            }
            let id = |b: usize, name: &str| Some(NetId(works[b].as_ref()?.fitted.board.nets.iter().position(|n| n == name)? as u32));
            let (Some(p), Some(q)) = (id(a.0, &x.name), id(b.0, &y.name)) else { continue };
            // Whether a board gets this net here, and has it from nowhere else.
            let takes = |k: usize, net: NetId| {
                let (board, part) = ends[k];
                let plug = whole.part((board, part)).and_then(|p| number(board, &p.reference));
                inputs[board].iter().any(|i| i.1 == net && (i.0.is_none() || i.0 == plug))
            };
            let is_first = match (takes(0, p), takes(1, q)) {
                (false, true) => true,
                (true, false) => false,
                // Both could take it: the one with a supply of its own gives.
                (true, true) if has_own(a.0) != has_own(b.0) => has_own(a.0),
                _ => continue,
            };
            let (from, to, nets) = if is_first { (a.0, b.0, [p, q]) } else { (b.0, a.0, [q, p]) };
            if !out.iter().any(|f| f.to == to && f.nets[1] == nets[1]) {
                out.push(Feed { link, from, to, nets, name: if is_first { x.name.clone() } else { y.name.clone() }, volts: 0.0, amps: 0.0 });
            }
        }
    }
    out
}

/// Tells each board what the others give it and take from it, by how they ran. Gives the boards for which that changed.
fn exchange(feeds: &mut [Feed], runs: &[Option<Run>], said: &[Settings], settings: &mut [Settings]) -> Vec<usize> {
    let mut out = Vec::new();
    for f in feeds.iter_mut() {
        let volts = runs[f.from].as_ref().and_then(|r| r.volts.get(f.nets[0].0 as usize)).copied().unwrap_or(0.0);
        let amps = runs[f.to].as_ref().map_or(0.0, |r| r.takes.iter().filter(|t| t.1 == f.nets[1].0).map(|t| t.2).sum());
        // One that is off gives nothing to go by.
        if volts > 0.1 && (volts - f.volts).abs() > 0.01 * volts {
            f.volts = volts;
            out.push(f.to);
        }
        if (amps - f.amps).abs() > SETTLED * amps.max(1e-3) {
            f.amps = amps;
            out.push(f.from);
        }
    }
    for (b, s) in settings.iter_mut().enumerate() {
        (s.volts, s.loads) = (said[b].volts.clone(), said[b].loads.clone());
        for f in feeds.iter().filter(|f| f.to == b && f.volts > 0.0 && said[b].volts.iter().all(|v| v.0 != f.nets[1])) {
            s.volts.push((f.nets[1], f.volts));
        }
        s.loads.extend(feeds.iter().filter(|f| f.from == b && f.amps > 0.0).map(|f| (f.nets[0], f.amps)));
    }
    out
}

/// The case with all other boards in it, around one of them.
fn inside(packed: &Packed, whole: &Whole, works: &[Option<Works>], setup: &Setup, board: usize) -> Result<Inside, Said> {
    let seat = |b: usize| packed.boards[b].as_ref().map(|p| p.seat);
    let (Some(own), Some(work)) = (seat(board), works[board].as_ref()) else { return Err(say!("this board is not in the case")) };
    let mut pads = Vec::new();
    for name in &setup.pads {
        let (b, part) = part_of(whole, works, name)?;
        if b == board {
            pads.push(part as usize);
        }
    }
    let used = Use { up: setup.up, on_table: setup.on_table, fan: setup.fan, screws: setup.screws, pads };
    let guests: Vec<_> = (0..works.len())
        .into_par_iter()
        .filter(|b| *b != board)
        .filter_map(|b| Some(crate::guest::pieces(works[b].as_ref()?.fitted, &seat(b)?, b, whole.name(b), crate::packed::copper(works[b].as_ref()?.fitted))))
        .collect();
    let bare = packed.case.clone().without(&packed.own()).with(guests.into_iter().flatten());
    let mut out = Inside::new(bare, work.fitted, own, used);
    // The pins of plugs join the boards themselves.
    for (link, seen) in whole.product.links.iter().zip(&whole.links).filter(|l| l.0.by == By::Plugged) {
        let Some(ends) = seen.ends else { continue };
        let Some(k) = ends.iter().position(|e| e.0 == board).filter(|_| ends[0].0 != ends[1].0) else { continue };
        let (here, there) = (ends[k], ends[1 - k]);
        let (Some(other), Some(at)) = (works[there.0].as_ref().map(|w| w.fitted), seat(there.0)) else { continue };
        let across = whole.part(here).and_then(pitch).map_or(0.05, |p| if p >= 2.0 { 0.41 } else if p >= 1.2 { 0.16 } else { 0.05 });
        let pad = |f: &Fitted, part: (usize, usize), number: &str| {
            let name = &whole.part(part)?.reference;
            let own = f.board.footprints.iter().find(|f| f.reference() == name)?;
            Some(f.space.at(own.pads.iter().find(|p| p.number == number)?.position).map(f64::from))
        };
        let _ = link;
        for wire in &seen.wires {
            let (Some(a), Some(b)) = (pad(work.fitted, here, &wire.numbers[k]), pad(other, there, &wire.numbers[1 - k])) else { continue };
            let (from, to) = (own.point([a[0], a[1], 0.0]), at.point([b[0], b[1], 0.0]));
            let long = crate::tree::length(crate::tree::sub(from, to)).max(2.0);
            out.pin(a, to, PIN * across / long);
        }
    }
    Ok(out)
}

/// Where a board makes its heat: right under its parts, and all else evenly.
fn spread(fitted: &Fitted, packed: &Packed, board: usize, heats: &[(u32, f64)], watts: f64) -> Vec<(P, f64)> {
    let Some(put) = &packed.boards[board] else { return Vec::new() };
    const SIDE: usize = 8;
    let over = |low: [f64; 2], wide: [f64; 2], watts: f64| -> Vec<(P, f64)> {
        let at = |n: usize| [n % SIDE, n / SIDE].map(|i| (i as f64 + 0.5) / SIDE as f64);
        let all = (0..SIDE * SIDE).map(|n| [low[0] + at(n)[0] * wide[0], low[1] + at(n)[1] * wide[1]]);
        let on: Vec<[f64; 2]> = all.filter(|p| fitted.is_board(*p)).collect();
        on.iter().map(|p| (put.seat.point([p[0], p[1], 0.0]), watts / on.len() as f64)).collect()
    };
    let mut out = Vec::new();
    let mut rest = watts;
    for &(part, w) in heats {
        let Some(p) = fitted.part(part as usize) else { continue };
        let wide = size(p.room);
        let own = over([p.room[0][0], p.room[0][1]], [wide[0], wide[1]], w);
        if !own.is_empty() {
            rest -= w;
            out.extend(own);
        }
    }
    let wide = size(fitted.plate);
    if rest > 1e-6 {
        out.extend(over([fitted.plate[0][0], fitted.plate[0][1]], [wide[0], wide[1]], rest));
    }
    out
}
