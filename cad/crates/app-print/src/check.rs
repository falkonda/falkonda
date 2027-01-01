//! What a print is told about in words: whether it will come out well, where not, and a way out with a number that works.
use crate::machines::{Filament, Hurdle, PRINTERS, Printer, hurdle};
use crate::notes::Note;
use crate::settings::{Kind, Settings};
use crate::notes::spot;
use crate::sides::{around, laid};
use crate::skin::{Place, Shape};
use crate::work::Print;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade { Bad, Warn, Good }

/// A way out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fix { /** So wide. */ Brim(f64), Support, /** By so many degrees on the plate. */ Turn(f64), /** So wide are the strands. */ Width(f64), Holes, /** Another printer, and how far the part is turned on it. */ Printer(&'static str, f64), /** Instead of the round at the bottom. */ Chamfer }
impl Fix {
    pub fn say(&self) -> String {
        match self {
            Self::Brim(w) if *w <= 0.0 => "Leave the brim off".into(), Self::Brim(w) => format!("Add a {} mm brim", num(*w, 1)), Self::Support => "Turn support on".into(), Self::Turn(d) => format!("Turn it by {}°", num(*d, 0)), Self::Width(w) => format!("Use strands of {} mm", num(*w, 2)),
            Self::Holes => "Correct them".into(), Self::Printer(id, _) => format!("Use the {}", crate::printer(id).short), Self::Chamfer => "Chamfer it instead".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check { pub grade: Grade, pub say: String, /** Where to look, on the plate. */ pub at: Vec<[f64; 3]>, pub fix: Option<Fix> }

/// What only others know about the part.
#[derive(Clone, Copy, Debug, Default)]
pub struct Also { /** The part has a rounded edge at the bottom. */ pub round: bool, /** A printer that takes the part, and how far it is turned there. */ pub roomier: Option<(&'static str, f64)> }

/// A number without zeros at its end.
pub fn num(v: f64, digits: usize) -> String { let s = format!("{v:.digits$}"); if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s } }
pub fn hours(s: f64) -> String { let m = (s / 60.0).round().max(1.0) as u64; match (m / 60, m % 60) { (0, m) => format!("{m} min"), (h, 0) => format!("{h} h"), (h, m) => format!("{h} h {m} min") } }
pub fn grams(g: f64) -> String { format!("{} g", num(g, if g < 10.0 { 1 } else { 0 })) }
pub fn patch(mm2: f64) -> String { if mm2 < 100.0 { format!("{} mm²", num(mm2, 1)) } else { format!("{} cm²", num(mm2 / 100.0, if mm2 < 1000.0 { 1 } else { 0 })) } }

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
    let mut add = |grade, say: String, at: Vec<[f64; 3]>, fix: Option<Fix>| l.push(Check { grade, say, at, fix });
    if p.notes.contains(&Note::Empty) { return vec![Check { grade: Grade::Bad, say: "There is nothing to print".into(), at: vec![], fix: None }]; }
    let mid = [(p.lo[0] + p.hi[0]) / 2.0, (p.lo[1] + p.hi[1]) / 2.0, p.hi[2]];
    let other = also.roomier.map(|(id, a)| Fix::Printer(id, a));
    use Grade::{Bad, Good, Warn};

    // the plate
    let mut room = true;
    for n in &p.notes {
        match n {
            Note::TooTall => { room = false; add(Bad, format!("Too tall: it stands {} mm high, the printer reaches {} mm", num(p.hi[2], 1), num(o.plate[2], 0)), vec![mid], other); }
            Note::TooLong { long, plate, turn } => {
                room = false;
                match turn {
                    Some(a) => add(Bad, format!("It is {} mm long, the plate {} mm. Turned by {a}° it fits", num(*long, 1), num(*plate, 0)), vec![mid], Some(Fix::Turn(f64::from(*a)))),
                    None => add(Bad, format!("It does not fit: {} mm long, the plate is {} mm", num(*long, 1), num(*plate, 0)), vec![mid], other),
                }
            }
            Note::OverTheEdge => { room = false; add(Bad, "It hangs over the edge of the plate".into(), vec![mid], None); }
            Note::Corner { turn } => { room = false; add(Bad, format!("It lies in the corner where the {} wipes its nozzle", on.short), vec![[on.keep[0] / 2.0, on.keep[1] / 2.0, 0.0]], turn.map(|a| Fix::Turn(f64::from(a))).or(other)); }
            Note::Gaps => add(Warn, "The surface has gaps. They were closed with straight lines".into(), vec![], None),
            Note::Tiny => add(Bad, format!("Too small to print: thinner than one strand of {} mm", num(o.width, 2)), vec![mid], None),
            _ => {}
        }
    }
    let free = (0..2).map(|k| p.lo[k].min(o.plate[k] - p.hi[k])).fold(f64::INFINITY, f64::min);
    if room && free < o.brim { add(Bad, format!("The brim hangs {} mm over the edge of the plate", num(o.brim - free, 1)), vec![[mid[0], p.lo[1], 0.0]], Some(Fix::Brim((free - 0.5).floor().max(0.0)))); }
    else if room { add(Good, format!("Fits the plate, {} mm to the edge", num(free - o.brim, 0)), vec![], None); }

    // the printer and its filament
    match hurdle(on, of) {
        Some(Hurdle::Nozzle(need, has)) => add(Bad, format!("{} needs a nozzle of {} °C, the {} reaches {} °C", of.name, num(need, 0), on.short, num(has, 0)), vec![], None),
        Some(Hurdle::Bed(need, has)) => add(Bad, format!("{} needs a plate of {} °C, the {} reaches {} °C", of.name, num(need, 0), on.short, num(has, 0)), vec![], None),
        Some(Hurdle::Draught) => add(Warn, format!("{} shrinks and cracks in a draught, and the {} is open. Put a box around it", of.name, on.short), vec![], None),
        None => {}
    }
    if of.hard { add(Warn, format!("{} grinds a brass nozzle down. Use one of hardened steel", of.name), vec![], None); }

    // how it holds
    match p.notes.iter().find_map(|n| if let Note::Loose { touch, high } = n { Some((*touch, *high)) } else { None }) {
        Some((touch, high)) => add(Warn, format!("Only {} touch the plate, and it stands {} mm high", patch(touch), num(high, 0)), vec![[mid[0], mid[1], 0.0]], Some(Fix::Brim(5.0))),
        None => add(Good, format!("Sticks to the plate, {}", if o.brim > 0.0 { format!("a {} mm brim holds it", num(o.brim, 1)) } else { format!("{} touch it", patch(p.touch)) }), vec![], None),
    }

    // what hangs in the air
    let hangs: Vec<(f64, usize, bool, [f64; 3])> = p.notes.iter().filter_map(|n| if let Note::Hangs { by, layers, low, at } = n { Some((*by, *layers, *low, *at)) } else { None }).collect();
    let foot = |h: &(f64, usize, bool, [f64; 3])| h.2 && also.round;
    let help = (!o.support).then_some(Fix::Support);
    for h in hangs.iter().filter(|h| foot(h)) { add(Warn, format!("The fillet at the bottom starts almost flat. Its first {} layers hang over and look rough", h.1.max(2)), vec![h.3], Some(Fix::Chamfer)); }
    let more: Vec<_> = hangs.iter().filter(|h| !foot(h)).collect();
    match more[..] {
        [] => {}
        [h] => add(Warn, format!("A place hangs out {} mm with nothing below it", num(h.0, 1)), vec![h.3], help),
        _ => add(Warn, format!("{} places hang out by up to {} mm with nothing below them", more.len(), num(more[0].0, 1)), more.iter().map(|h| h.3).collect(), help),
    }
    if hangs.is_empty() { add(Good, if p.sum(Kind::Support).vol > 1.0 { "Every overhang is supported" } else { "No overhang without support" }.into(), vec![], None); }
    if let Some((len, at)) = p.notes.iter().find_map(|n| if let Note::Bridge { len, at } = n { Some((*len, *at)) } else { None }) {
        if len > 25.0 { add(Warn, format!("A bridge of {} mm sags", num(len, 1)), vec![at], help); } else { add(Good, format!("A bridge of {} mm spans its gap without support", num(len, 1)), vec![at], None); }
    }

    // thin walls
    match p.notes.iter().find_map(|n| if let Note::Thin { t, lost, at } = n { Some((*t, *lost, *at)) } else { None }).filter(|t| t.0 < 2.0 * o.width - 0.005) {
        Some((t, lost, at)) => {
            let w = (t / 2.0 * 100.0 + 1e-6).floor() / 100.0;
            add(if lost { Bad } else { Warn }, format!("A wall is {} mm thick, {}", num(t, 2), if lost { "too thin for a strand" } else { "less than two strands" }), vec![at], (w >= 0.32 && w > o.layer * 1.15).then_some(Fix::Width(w)));
        }
        None => add(Good, "No wall thinner than two strands".into(), vec![], None),
    }

    // holes
    if p.holes > 0 { if o.hole > 0.0 { add(Good, format!("Every upright hole is made {} mm wider", num(o.hole, 2)), vec![], None); } else { add(Warn, format!("Upright holes come out about {} mm too small", num(on.hole, 2)), vec![], Some(Fix::Holes)); } }
    l.sort_by_key(|c| c.grade);
    l
}

/// One line of true advice, taken from this very print.
pub fn tip(p: &Print) -> Option<String> {
    let (o, sup) = (&p.set, p.sum(Kind::Support));
    if p.layers.is_empty() || p.notes.iter().any(|n| matches!(n, Note::Tiny | Note::TooTall | Note::TooLong { .. })) { return None; }
    if o.grams(sup.vol) > 0.12 * p.grams() { return Some(format!("Supports take {} and {}. Another side down may save most of that.", grams(o.grams(sup.vol)), hours(sup.time))); }
    // thicker layers are the same lines, fewer of them, as fast as the nozzle can melt
    let h = 0.28f64.min(o.width * 0.65);
    if o.layer < h - 0.03 {
        let (a, b) = (crate::bead(o.width, o.layer), crate::bead(o.width, h));
        let all: f64 = p.by.iter().map(|s| s.time).sum();
        let then: f64 = Kind::ALL.iter().map(|k| { let v = |c: f64| o.speed_of(*k, false).min(o.flow / c); p.sum(*k).time * o.layer / h * (1.0 + (v(a) / v(b) - 1.0) * 0.8) }).sum();
        if all - then > 600.0 { return Some(format!("Layers of {} mm would print about {} faster.", num(h, 2), hours(all - then))); }
    }
    (o.infill < 0.9).then(|| format!("For more strength add a wall rather than filling: one more wall weighs about {}.", grams((o.grams(p.sum(Kind::Outer).vol) * (1.0 - o.infill)).max(0.1))))
}
