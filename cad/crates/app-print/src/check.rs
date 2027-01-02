//! What a print is told about in words: whether it will come out well, where not, and a way out with a number that works.
use crate::machines::{Filament, Hurdle, PRINTERS, Printer, hurdle};
use crate::notes::Note;
use crate::settings::{Kind, Settings, Swap};
use crate::notes::spot;
use crate::sides::{around, laid};
use crate::skin::{Place, Shape};
use crate::work::Print;
use ecad_say::{Said, Word, plain, say};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade { Bad, Warn, Good }

/// A way out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fix { /** So wide. */ Brim(f64), /** Only so many. */ Copies(u32), Support, /** By so many degrees on the plate. */ Turn(f64), /** So wide are the strands. */ Width(f64), Holes, /** Another printer, and how far the part is turned on it. */ Printer(&'static str, f64), /** Instead of the round at the bottom. */ Chamfer }
impl Fix {
    pub fn say(&self) -> Said {
        match self {
            Self::Brim(w) if *w <= 0.0 => say!("Leave the brim off"), Self::Brim(w) => say!("Add a {} mm brim", num(*w, 1)), Self::Support => say!("Turn support on"), Self::Copies(n) => say!("Print {n}"), Self::Turn(d) => say!("Turn it by {}°", num(*d, 0)), Self::Width(w) => say!("Use strands of {} mm", num(*w, 2)),
            Self::Holes => say!("Correct them"), Self::Printer(id, _) => say!("Use the {}", crate::printer(id).short), Self::Chamfer => say!("Chamfer it instead"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check { pub grade: Grade, pub say: Said, /** Where to look, on the plate. */ pub at: Vec<[f64; 3]>, pub fix: Option<Fix> }

/// What only others know about the part.
#[derive(Clone, Copy, Debug, Default)]
pub struct Also { /** The part has a rounded edge at the bottom. */ pub round: bool, /** A printer that takes the part, and how far it is turned there. */ pub roomier: Option<(&'static str, f64)> }

/// A number without zeros at its end.
pub fn num(v: f64, digits: usize) -> String { let s = format!("{v:.digits$}"); if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s } }
pub fn hours(s: f64) -> Said { let m = (s / 60.0).round().max(1.0) as u64; match (m / 60, m % 60) { (0, m) => say!("{m} min"), (h, 0) => say!("{h} h"), (h, m) => say!("{h} h {m} min") } }
pub fn grams(g: f64) -> Said { Said::measure(plain!("{} g", num(g, if g < 10.0 { 1 } else { 0 }))) }
pub fn patch(mm2: f64) -> Said { Said::measure(if mm2 < 100.0 { plain!("{} mm²", num(mm2, 1)) } else { plain!("{} cm²", num(mm2 / 100.0, if mm2 < 1000.0 { 1 } else { 0 })) }) }

/// The smallest other printer that takes the part.
pub fn roomier(s: Shape, turn: &Place, now: &Printer, set: &Settings) -> Option<(&'static str, f64)> {
    let mut l: Vec<&Printer> = PRINTERS.iter().filter(|p| p.id != now.id).collect();
    l.sort_by(|a, b| (a.plate[0] * a.plate[1]).total_cmp(&(b.plate[0] * b.plate[1])));
    let size: Vec<(f64, [f64; 3])> = [0.0, 90.0, 45.0, 30.0, 60.0, 135.0].iter().map(|a| { let (lo, hi) = around(s, &laid(s, turn, *a, set)); (*a, [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]) }).collect();
    l.iter().find_map(|p| size.iter().find(|(_, s)| s[2] <= p.plate[2] && spot([s[0], s[1]], set.brim + 1.0, p.plate, p.keep).is_some()).map(|(a, _)| (p.id, *a)))
}

/// Worst first.
pub fn checks(p: &Print, on: &Printer, of: &Filament, also: &Also) -> Vec<Check> {
    let o: &Settings = &p.set;
    let mut l: Vec<Check> = vec![];
    let mut add = |grade, say: Said, at: Vec<[f64; 3]>, fix: Option<Fix>| l.push(Check { grade, say, at, fix });
    let name = Word(of.name);
    if p.notes.contains(&Note::Empty) { return vec![Check { grade: Grade::Bad, say: say!("There is nothing to print"), at: vec![], fix: None }]; }
    let mid = [(p.lo[0] + p.hi[0]) / 2.0, (p.lo[1] + p.hi[1]) / 2.0, p.hi[2]];
    let other = also.roomier.map(|(id, a)| Fix::Printer(id, a));
    use Grade::{Bad, Good, Warn};

    // the plate
    let mut room = true;
    for n in &p.notes {
        match n {
            Note::TooTall => { room = false; add(Bad, say!("Too tall: it stands {} mm high, the printer reaches {} mm", num(p.hi[2], 1), num(o.plate[2], 0)), vec![mid], other); }
            Note::TooLong { long, plate, turn } => {
                room = false;
                match turn {
                    Some(a) => add(Bad, say!("It is {} mm long, the plate {} mm. Turned by {a}° it fits", num(*long, 1), num(*plate, 0)), vec![mid], Some(Fix::Turn(f64::from(*a)))),
                    None => add(Bad, say!("It does not fit: {} mm long, the plate is {} mm", num(*long, 1), num(*plate, 0)), vec![mid], other),
                }
            }
            Note::OverTheEdge => { room = false; add(Bad, say!("It hangs over the edge of the plate"), vec![mid], None); }
            Note::Corner { turn } => { room = false; add(Bad, say!("It lies in the corner where the {} wipes its nozzle", on.short), vec![[on.keep[0] / 2.0, on.keep[1] / 2.0, 0.0]], turn.map(|a| Fix::Turn(f64::from(a))).or(other)); }
            Note::Gaps => add(Warn, say!("The surface has gaps. They were closed with straight lines"), vec![], None),
            Note::NoTower => add(Warn, say!("No room beside the parts for the tower that cleans the nozzle. The colours will mix a little"), vec![mid], other),
            Note::Tiny => add(Bad, say!("Too small to print: thinner than one strand of {} mm", num(o.width, 2)), vec![mid], None),
            _ => {}
        }
    }
    // the brim runs around the supports too
    let low = || p.layers.iter().take(1).flat_map(|l| &l.steps).filter(|s| s.run.kind == Kind::Support).flat_map(|s| &s.run.p).map(|q| q.map(f64::from));
    let free = (0..2).map(|k| low().map(|q| q[k].min(o.plate[k] - q[k])).fold(p.lo[k].min(o.plate[k] - p.hi[k]), f64::min)).fold(f64::INFINITY, f64::min);
    if room && free < o.brim { add(Bad, say!("The brim hangs {} mm over the edge of the plate", num(o.brim - free, 1)), vec![[mid[0], p.lo[1], 0.0]], Some(Fix::Brim((free - 0.5).floor().max(0.0)))); }
    else if room { add(Good, say!("Fits the plate, {} mm to the edge", num(free - o.brim, 0)), vec![], None); }

    // the printer and its filament
    match hurdle(on, of) {
        Some(Hurdle::Nozzle(need, has)) => add(Bad, say!("{} needs a nozzle of {} °C, the {} reaches {} °C", name, num(need, 0), on.short, num(has, 0)), vec![], None),
        Some(Hurdle::Bed(need, has)) => add(Bad, say!("{} needs a plate of {} °C, the {} reaches {} °C", name, num(need, 0), on.short, num(has, 0)), vec![], None),
        Some(Hurdle::Draught) => add(Warn, say!("{} shrinks and cracks in a draught, and the {} is open. Put a box around it", name, on.short), vec![], None),
        None => {}
    }
    if of.hard { add(Warn, say!("{} grinds a brass nozzle down. Use one of hardened steel", name), vec![], None); }

    // how it holds
    match p.notes.iter().find_map(|n| if let Note::Loose { touch, high } = n { Some((*touch, *high)) } else { None }) {
        Some((touch, high)) => add(Warn, say!("Only {} touch the plate, and it stands {} mm high", patch(touch), num(high, 0)), vec![[mid[0], mid[1], 0.0]], Some(Fix::Brim(5.0))),
        None => add(Good, if o.brim > 0.0 { say!("Sticks to the plate, a {} mm brim holds it", num(o.brim, 1)) } else { say!("Sticks to the plate, {} touch it", patch(p.touch)) }, vec![], None),
    }

    // what hangs in the air
    let hangs: Vec<(f64, usize, bool, [f64; 3])> = p.notes.iter().filter_map(|n| if let Note::Hangs { by, layers, low, at } = n { Some((*by, *layers, *low, *at)) } else { None }).collect();
    let foot = |h: &(f64, usize, bool, [f64; 3])| h.2 && also.round;
    let help = (!o.support).then_some(Fix::Support);
    for h in hangs.iter().filter(|h| foot(h)) { add(Warn, say!("The fillet at the bottom starts almost flat. Its first {n} layers hang over and look rough", n = h.1.max(2)), vec![h.3], Some(Fix::Chamfer)); }
    let more: Vec<_> = hangs.iter().filter(|h| !foot(h)).collect();
    match more[..] {
        [] => {}
        [h] => add(Warn, say!("A place hangs out {} mm with nothing below it", num(h.0, 1)), vec![h.3], help),
        _ => add(Warn, say!("{} places hang out by up to {} mm with nothing below them", more.len(), num(more[0].0, 1)), more.iter().map(|h| h.3).collect(), help),
    }
    if hangs.is_empty() { add(Good, if p.sum(Kind::Support).vol > 1.0 { say!("Every overhang is supported") } else { say!("No overhang without support") }, vec![], None); }
    if let Some((len, at)) = p.notes.iter().find_map(|n| if let Note::Bridge { len, at } = n { Some((*len, *at)) } else { None }) {
        if len > 25.0 { add(Warn, say!("A bridge of {} mm sags", num(len, 1)), vec![at], help); } else { add(Good, say!("A bridge of {} mm spans its gap without support", num(len, 1)), vec![at], None); }
    }

    // thin walls
    match p.notes.iter().find_map(|n| if let Note::Thin { t, lost, at } = n { Some((*t, *lost, *at)) } else { None }).filter(|t| t.0 < 2.0 * o.width - 0.005) {
        Some((t, lost, at)) => {
            let w = (t / 2.0 * 100.0 + 1e-6).floor() / 100.0;
            add(if lost { Bad } else { Warn }, if lost { say!("A wall is {} mm thick, too thin for a strand", num(t, 2)) } else { say!("A wall is {} mm thick, less than two strands", num(t, 2)) }, vec![at], (w >= 0.32 && w > o.layer * 1.15).then_some(Fix::Width(w)));
        }
        None => add(Good, say!("No wall thinner than two strands"), vec![], None),
    }

    // changes of filament
    if p.swaps > 0 {
        if o.swap == Swap::Own { add(Good, say!("{n} change of filament, {g} to clean the nozzle|{n} changes of filament, {g} to clean the nozzle", n = p.swaps, g = grams(o.grams(p.sum(Kind::Tower).vol))), vec![], None); }
        else if p.swaps > 4 { add(Warn, say!("{n} change of filament by hand, the printer waits for you every time|{n} changes of filament by hand, the printer waits for you every time", n = p.swaps), vec![], None); }
        else { add(Good, say!("{n} change of filament by hand, the printer stops and waits for you|{n} changes of filament by hand, the printer stops and waits for you", n = p.swaps), vec![], None); }
    }

    // holes
    if p.holes > 0 { if o.hole > 0.0 { add(Good, say!("Every upright hole is made {} mm wider", num(o.hole, 2)), vec![], None); } else { add(Warn, say!("Upright holes come out about {} mm too small", num(on.hole, 2)), vec![], Some(Fix::Holes)); } }
    l.sort_by_key(|c| c.grade);
    l
}

/// One line of true advice, taken from this very print.
pub fn tip(p: &Print) -> Option<Said> {
    let (o, sup) = (&p.set, p.sum(Kind::Support));
    if p.layers.is_empty() || p.notes.iter().any(|n| matches!(n, Note::Tiny | Note::TooTall | Note::TooLong { .. })) { return None; }
    if o.grams(sup.vol) > 0.12 * p.grams() { return Some(say!("Supports take {} and {}. Another side down may save most of that.", grams(o.grams(sup.vol)), hours(sup.time))); }
    // thicker layers are the same lines, fewer of them, as fast as the nozzle can melt
    let h = 0.28f64.min(o.width * 0.65);
    if o.layer < h - 0.03 {
        let (a, b) = (crate::bead(o.width, o.layer), crate::bead(o.width, h));
        let all: f64 = p.by.iter().map(|s| s.time).sum();
        let then: f64 = Kind::ALL.iter().map(|k| { let v = |c: f64| o.speed_of(*k, false).min(o.flow / c); p.sum(*k).time * o.layer / h * (1.0 + (v(a) / v(b) - 1.0) * 0.8) }).sum();
        if all - then > 600.0 { return Some(say!("Layers of {} mm would print about {} faster.", num(h, 2), hours(all - then))); }
    }
    (o.infill < 0.9).then(|| say!("For more strength add a wall rather than infill: one more wall weighs about {}.", grams((o.grams(p.sum(Kind::Outer).vol) * (1.0 - o.infill)).max(0.1))))
}
