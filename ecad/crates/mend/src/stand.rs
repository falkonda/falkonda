//! Small parts that would stand up in the oven: the pad that warms up last gets less copper, so
//! that both ends melt together.

use ecad_say::{Said, say};
use crate::change::Change;
use crate::tally::{Tally, key, matters};
use crate::{LABEL, Mend, Mender, Refusal};
use ecad_board::{Board, Edit, EditError, Footprint, Layer, Margins, Pad, Track, Zone};
use ecad_compute::Watch;
use ecad_drc::{Finding, Kind};
use ecad_edit::values::set_value;
use ecad_geom::{MM, Nm, Pt, Vec2, format_mm};
use ecad_poly::Fit;
use ecad_rules::{Item, Settings};
use ecad_sexpr::NodeId;
use ecad_shape::item::Outlines;
use ecad_signal::{Stack, current::Bar};
use ecad_solder::{Bed, Fault, Hangs, Kind as Wrong, Oven, Seen, ends};
use rayon::prelude::*;
use std::collections::BTreeSet;

/// Tracks are narrower for so far from the edge of the pad: the first millimetre is what counts
/// (<https://www.atlaspcb.com/blog/pcb-tombstoning-prevention-smt/>).
const NECK: f64 = 1e6;
/// Bridges as the same source wants them for small parts, and longer ones, which hold back more
/// heat: how wide they are, and the gap that they go over.
const BRIDGES: Step = Step::Bridges(250_000, 250_000);
const LONG: Step = Step::Bridges(200_000, 500_000);
const ONE: Step = Step::One(250_000, 0);
const LONG_ONE: Step = Step::One(200_000, 500_000);
/// No factory has trouble with tracks of this width.
const LEAST: Nm = 150_000;
/// How much warmer a neck may get by its current, in degrees.
const WARMER: f64 = 10.0;
/// Paste on both pads is the same if it differs by less than this part.
const SAME: f64 = 0.05;
/// A new mistake so near to a part comes from what was changed there, in nanometres.
const NEAR: f64 = 4e6;

/// What is done at the pad that warms up last.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    /// Copper areas join it by bridges of this width, over a gap of at least this size.
    Bridges(Nm, Nm),
    /// Only one bridge is left, of this width, over a gap of at least this size.
    One(Nm, Nm),
    /// Its tracks begin with a neck, this part as wide as the track.
    Neck(f64),
    /// The tracks at the other pad begin wider, so that it waits: this part as wide as the pad.
    Wide(f64),
    /// It gets as much paste as the other one.
    Paste,
}

/// The steps to try, the smallest changes first.
const WAYS: &[&[Step]] = &[
    &[BRIDGES],
    &[Step::Neck(0.5)],
    &[Step::Wide(0.5)],
    &[Step::Wide(0.8)],
    &[LONG],
    &[Step::Neck(0.25)],
    &[BRIDGES, Step::Neck(0.5)],
    &[BRIDGES, Step::Wide(0.5)],
    &[LONG, Step::Neck(0.25), Step::Wide(0.5)],
    &[ONE],
    &[LONG_ONE],
    &[ONE, Step::Wide(0.5)],
    &[LONG_ONE, Step::Wide(0.5)],
    &[LONG_ONE, Step::Neck(0.25), Step::Wide(0.5)],
    &[LONG_ONE, Step::Neck(0.25), Step::Wide(0.8)],
];

/// A small part that was helped.
#[derive(Clone, Debug)]
pub struct Settled {
    pub fault: Fault,
    pub words: Said,
}

/// A part that is being helped.
struct Case<'a> {
    fault: &'a Fault,
    /// The place of the way that is tried now.
    way: usize,
    /// What was tried, as other ways can come to the same.
    known: BTreeSet<Vec<Said>>,
    /// What this way does, and how it turned out.
    words: Vec<Said>,
    then: Said,
    is_good: bool,
    /// Something helped, but made another mistake.
    is_other: bool,
    /// Nobody waits for more.
    is_stopped: bool,
}

impl Case<'_> {
    fn steps(&self) -> Option<&'static [Step]> {
        match self.fault.kind {
            _ if self.is_stopped => None,
            Wrong::Stands => WAYS.get(self.way).copied(),
            Wrong::Paste => [&[Step::Paste][..]].get(self.way).copied(),
            Wrong::Hole => None,
        }
    }

    fn refusal(&self) -> Refusal {
        match self.fault.kind {
            Wrong::Hole => Refusal::Hole,
            _ if self.is_other || self.is_stopped => Refusal::NoWay,
            Wrong::Paste => Refusal::Paste,
            Wrong::Stands => Refusal::Heat,
        }
    }
}

impl Mender {
    /// Helps one small part, if that can be proven: it no longer stands up, and nothing else is
    /// wrong that was not before.
    pub fn level(&self, fault: &Fault, oven: &Oven, watch: &Watch) -> Result<Mend, Refusal> {
        let (after, mut done, left) = self.clone().level_all(std::slice::from_ref(fault), oven, watch);
        let Some(done) = done.pop() else { return Err(left.first().map_or(Refusal::NoWay, |l| l.1)) };
        let change = Change::between(&self.settled, &after.settled);
        // The pad itself looks the same, its surroundings don't.
        let pad = pad_of(&after.board, fault).1.node;
        let new = change.new.into_iter().chain([pad]).collect();
        Ok(Mend { board: after.board, words: done.words, gone: change.gone, new, settled: 1 })
    }

    /// Helps all of these parts in one step, and tells which stay as they are and why.
    pub fn level_all(
        self,
        faults: &[Fault],
        oven: &Oven,
        watch: &Watch,
    ) -> (Mender, Vec<Settled>, Vec<(Fault, Refusal)>) {
        let case = |fault| Case {
            fault,
            way: 0,
            known: BTreeSet::new(),
            words: Vec::new(),
            then: Said::default(),
            is_good: false,
            is_other: false,
            is_stopped: false,
        };
        let mut cases: Vec<Case> = faults.iter().map(case).collect();
        let mut before: Option<Tally> = None;
        // All of them are tried at once, as filling the copper areas takes longest. Who is not
        // helped by its way goes on to the next one.
        let after = loop {
            if watch.is_stopped() {
                cases.iter_mut().filter(|c| !c.is_good).for_each(|c| c.is_stopped = true);
            }
            let Some(board) = self.with_all(&mut cases) else { break None };
            self.look_at(&board, &mut cases, oven);
            let is_done = |c: &&Case| c.is_good || c.steps().is_none();
            watch.set(cases.iter().filter(is_done).count() as u32, cases.len() as u32);
            if !cases.iter().all(|c| is_done(&c)) {
                continue;
            }
            // Those that went on in the end are still changed on this board.
            if cases.iter().any(|c| !c.words.is_empty() && !c.is_good) {
                continue;
            }
            // What filling the areas alone puts right may not come back.
            let before = before.get_or_insert_with(|| match self.board.zones.is_empty() {
                true => self.tally.clone(),
                false => {
                    let mut filled = self.board.clone();
                    let poured = ecad_fill::refill(filled.clone());
                    let _ = filled.edit(LABEL, |e| poured.store(e));
                    self.tally.both(&Mender::with(filled, self.decisions.clone(), true).tally)
                }
            });
            let after = Mender::with(board, self.decisions.clone(), true);
            if !blame(before, &self.board, &after, &mut cases) {
                break Some(after);
            }
        };
        let left = cases.iter().filter(|c| !c.is_good).map(|c| (c.fault.clone(), c.refusal())).collect();
        let done = cases.iter().filter(|c| c.is_good).map(|c| Settled {
            fault: c.fault.clone(),
            words: Said::join(c.words.iter().cloned().chain((!c.then.is_empty()).then(|| c.then.clone())), " "),
        });
        let done = done.collect();
        (after.unwrap_or(self), done, left)
    }

    /// The board with the way of each part, its copper areas filled. `None` if there is nothing
    /// left to try.
    fn with_all(&self, cases: &mut [Case]) -> Option<Board> {
        let mut work = Work { base: &self.board, board: self.board.clone(), is_begun: self.is_begun };
        for c in cases.iter_mut() {
            c.words.clear();
            while let Some(steps) = c.steps() {
                // One step alone is done or not. Of two, the first can't stay without the second.
                let before = (steps.len() > 1).then(|| work.board.clone());
                match work.take(c.fault, steps) {
                    // Where nothing else can be changed, two ways are the same.
                    Some(words) if !words.is_empty() && (c.is_good || c.known.insert(words.clone())) => {
                        c.words = words;
                        break;
                    }
                    _ => {
                        c.way += 1;
                        work.board = before.unwrap_or(work.board);
                    }
                }
            }
        }
        if cases.iter().all(|c| c.words.is_empty()) {
            return None;
        }
        let mut board = work.board;
        if !board.zones.is_empty() {
            let poured = ecad_fill::refill(board.clone());
            board.edit_along(LABEL, |e| poured.store(e)).ok()?;
        }
        Some(board)
    }

    /// Whether each part is helped. Those that are not go on to the next way.
    fn look_at(&self, board: &Board, cases: &mut [Case], oven: &Oven) {
        let bed = Bed::new(board);
        cases.par_iter_mut().filter(|c| !c.words.is_empty()).for_each(|c| {
            let small = &c.fault.small;
            c.is_good = match (c.fault.kind, &bed) {
                (Wrong::Stands, Some(bed)) => {
                    let seen = Seen::new(*small, ends(bed, small, oven), oven);
                    let (now, then) = (seen.ends.apart(), c.fault.apart);
                    c.then = say!("The ends are then {now:.1} °C apart instead of {then:.1}.");
                    !seen.is_over(oven)
                }
                (Wrong::Paste, _) => {
                    let [now, before] = [board, &self.board].map(|b| small.pastes(b));
                    let own = c.fault.pad;
                    c.then = say!(
                        "It is then {:.2} mm² instead of {:.2}, as much as on the other pad.",
                        now[own], before[own]
                    );
                    (now[0] - now[1]).abs() < SAME * now[1 - own]
                }
                _ => false,
            };

            c.way += usize::from(!c.is_good);
        });
    }

}

/// Finds who made a mistake that was not there before, and sends them on to their next way.
fn blame(before: &Tally, board: &Board, after: &Mender, cases: &mut [Case]) -> bool {
    let is_new = |f: &&Finding<Kind>| {
        let key = key(f);
        // That a part is not as in its library is what happens here on purpose.
        matters(f) && f.kind != Kind::LibFootprintMismatch && after.tally.count(&key) > before.count(&key)
    };
    let mut is_any = false;
    for f in after.findings.iter().filter(is_new) {
        is_any = true;
        let far = |c: &Case| pad_of(board, c.fault).1.position.distance(f.at);
        let mut near: Vec<&mut Case> = cases.iter_mut().filter(|c| c.is_good).collect();
        near.sort_by(|a, b| far(a).total_cmp(&far(b)));
        // The nearest one, and all that are close.
        for (i, c) in near.into_iter().enumerate() {
            if i == 0 || far(c) < NEAR {
                (c.is_good, c.is_other, c.way) = (false, true, c.way + 1);
            }
        }
    }
    is_any
}

/// A size as people say it, without the last digits of an inch.
fn mm(v: Nm) -> String {
    format!("{}", (f64::from(v) / 1e4).round() / 100.0)
}

/// A board on which steps are taken, one part after the other.
struct Work<'a> {
    /// The board as it was, with its copper areas.
    base: &'a Board,
    board: Board,
    is_begun: bool,
}

impl Work<'_> {
    fn edit(&mut self, change: impl FnOnce(&mut Edit) -> Result<(), EditError>) -> Option<()> {
        let done = match self.is_begun {
            true => self.board.edit_along(LABEL, change),
            false => self.board.edit(LABEL, change),
        };
        self.is_begun = true;
        done.ok()
    }

    /// What was done, in words. `None` if something can't be done.
    fn take(&mut self, fault: &Fault, way: &[Step]) -> Option<Vec<Said>> {
        let mut words = Vec::new();
        for step in way {
            words.extend(match *step {
                Step::Bridges(wide, gap) => self.bridges(fault, wide, gap)?,
                Step::One(wide, gap) => self.one(fault, wide, gap)?,
                Step::Neck(part) => self.neck(fault, part)?,
                Step::Wide(part) => self.wide(fault, part)?,
                Step::Paste => self.paste(fault)?,
            });
        }
        Some(words)
    }

    fn bridges(&mut self, fault: &Fault, wide: Nm, gap: Nm) -> Option<Option<Said>> {
        let (f, pad) = pad_of(self.base, fault);
        let hangs = Hangs::of(&Outlines::without_rules(self.base, FINE), f, pad);
        let is_solid = hangs.area >= Hangs::SOLID;
        if !is_solid && hangs.spokes.is_empty() {
            return Some(None);
        }
        let zones = areas(self.base, f, pad);
        // A bridge can't be thinner than what the area is drawn with.
        let wide = wide.max(zones.iter().map(|z| z.min_thickness).max()?);
        let is_wider = hangs.spokes.iter().any(|s| s * f64::from(MM) > f64::from(wide) * 1.15);
        let doc = &self.base.doc;
        let gap_of = |node| ecad_geom::parse_mm(&doc.text(doc.arg(doc.find(node, "thermal_gap")?, 0)?));
        let of_zones = || zones.iter().filter_map(|z| gap_of(doc.find(z.node, "fill")?)).max();
        let now = gap_of(pad.node).or_else(of_zones).unwrap_or(0);
        if !is_solid && !is_wider && now >= gap {
            return Some(None);
        }
        let (node, gap) = (pad.node, gap.max(now));
        self.edit(|e| {
            e.change(node, |doc| {
                set_value(doc, node, "zone_connect", "1")?;
                set_value(doc, node, "thermal_bridge_width", &format_mm(wide))?;
                set_value(doc, node, "thermal_gap", &format_mm(gap))
            })?
        })?;
        let (number, wide, gap) = (&pad.number, mm(wide), mm(gap));
        Some(Some(match is_solid {
            true => say!(
                "Joins pad {number} to the copper area by bridges, {wide} mm wide and {gap} mm long, instead of solidly."
            ),
            false => say!("Makes the bridges from pad {number} to the copper area {wide} mm wide and {gap} mm long."),
        }))
    }

    fn one(&mut self, fault: &Fault, wide: Nm, gap: Nm) -> Option<Option<Said>> {
        let (f, pad) = pad_of(self.base, fault);
        let hangs = Hangs::of(&Outlines::without_rules(self.base, FINE), f, pad);
        if hangs.area < Hangs::SOLID && hangs.spokes.len() < 2 {
            return Some(None);
        }
        let now = areas(self.base, f, pad).iter().map(|z| z.clearance).max()?.max(pad.clearance.unwrap_or(0));
        // The gap goes all around the pad, and the other pad of the part has to stay outside of it.
        let outlines = Outlines::without_rules(self.base, FINE);
        let ends = fault.small.ends(self.base);
        let [a, b] = ends.map(|p| outlines.polygons(Item::Pad(f, p), f.side, 0, Fit::Outside));
        let apart = a.rings().flat_map(|r| ecad_poly::edges(r)).map(|e| b.distance_sq(&e)).min()?;
        let gap = gap.min(((apart as f64).sqrt() / 1e4).floor() as Nm * 10_000);
        let to = way_out(self.base, f, pad, fault, gap.max(now))?;
        let (node, net) = (pad.node, self.base.nets[pad.net.0 as usize].clone());
        let [a, b] = [pad.position, to].map(|p| format!("{} {}", format_mm(p.x), format_mm(p.y)));
        self.edit(|e| {
            e.change(node, |doc| {
                if gap > now {
                    set_value(doc, node, "clearance", &format_mm(gap))?;
                }
                set_value(doc, node, "zone_connect", "0")
            })??;
            let (wide, layer) = (format_mm(wide), e.layer_name(f.side));
            let new = e.add(&format!("(segment (start {a}) (end {b}) (width {wide}) (layer {layer:?}))"))?;
            e.set_net(new, &net)
        })?;
        Some(Some(say!(
            "Joins pad {} to the copper area by a single bridge of {} mm. That is enough for {:.1} A.",
            pad.number,
            mm(wide),
            amps(self.base, f.side, wide)
        )))
    }

    fn neck(&mut self, fault: &Fault, part: f64) -> Option<Option<Said>> {
        let (f, pad) = pad_of(self.base, fault);
        let least = Settings::of(self.base).setup.track_width.max(LEAST);
        // Another part may have changed the same track already.
        let necks = necks(&self.board, f, pad, |before| {
            let now = ((f64::from(before) * part / 1e4).round() as Nm * 10_000).max(least);
            // Hardly narrower helps nobody.
            (f64::from(now) < 0.85 * f64::from(before)).then_some(now)
        });
        let Some(widest) = necks.iter().max_by_key(|n| n.before) else { return Some(None) };
        self.edit(|e| necks.iter().try_for_each(|n| n.make(e)))?;
        Some(Some(say!(
            "Makes the track narrower for the first millimetre at pad {}: {} mm instead of {} mm. That is enough for \
             {:.1} A.",
            pad.number,
            mm(widest.now),
            mm(widest.before),
            amps(self.base, f.side, widest.now)
        )))
    }

    fn wide(&mut self, fault: &Fault, part: f64) -> Option<Option<Said>> {
        let other = Fault { pad: 1 - fault.pad, ..fault.clone() };
        let (f, pad) = pad_of(self.base, &other);
        let size = pad.stack.on(f.side).size;
        let now = (f64::from(size.x.min(size.y)) * part / 1e4).round() as Nm * 10_000;
        let necks = necks(&self.board, f, pad, |before| (f64::from(now) > 1.3 * f64::from(before)).then_some(now));
        let Some(least) = necks.iter().map(|n| n.before).min() else { return Some(None) };
        self.edit(|e| necks.iter().try_for_each(|n| n.make(e)))?;
        Some(Some(say!(
            "Makes the track wider for the first millimetre at pad {}, so that it warms up later: {} mm instead of {} mm.",
            pad.number,
            mm(now),
            mm(least)
        )))
    }

    fn paste(&mut self, fault: &Fault) -> Option<Option<Said>> {
        let (f, pad) = pad_of(self.base, fault);
        // Openings that are pads of their own belong to the footprint.
        if !pad.layers.iter().any(|l| l == Layer::F_PASTE || l == Layer::B_PASTE) {
            return None;
        }
        let wanted = fault.small.pastes(self.base)[1 - fault.pad];
        let size = pad.stack.on(f.side).size;
        let [w, h] = [size.x, size.y].map(|v| f64::from(v) / 1e6);
        // Round corners take the same part of a larger opening, about.
        let plain = Margins { mask: None, paste: Some(0), paste_ratio: Some(0.0) };
        let part = fault.small.paste_with(self.base, fault.pad, plain) / (w * h);
        // So much less on each side leaves an opening of the wanted size.
        let grow = (((w - h) * (w - h) + 4.0 * wanted / part).sqrt() - (w + h)) / 4.0;
        let grow = format_mm((grow * 1e6).round() as Nm);
        let node = pad.node;
        self.edit(|e| {
            e.change(node, |doc| {
                set_value(doc, node, "solder_paste_margin", &grow)?;
                set_value(doc, node, "solder_paste_margin_ratio", "0")
            })?
        })?;
        Some(Some(say!("Makes the opening for solder paste on pad {} smaller.", pad.number)))
    }
}

/// How exactly curves are followed.
const FINE: Nm = 5_000;

/// The current that warms a track of this width by a little. A short neck stays cooler than that.
fn amps(board: &Board, side: Layer, width: Nm) -> f64 {
    let stack = Stack::of(board);
    let thickness = stack.copper.iter().find(|c| c.layer == side).map_or(0.035, |c| c.thickness);
    Bar { width: f64::from(width) / 1e6, thickness, is_inner: false }.amps_for(WARMER)
}

/// The copper areas on the side of a pad that have its net.
fn areas<'a>(board: &'a Board, f: &Footprint, pad: &Pad) -> Vec<&'a Zone> {
    let own = |z: &&Zone| z.net == pad.net && z.keepout.is_none() && z.layers.contains(f.side);
    board.zones.iter().filter(own).collect()
}

fn pad_of<'a>(board: &'a Board, fault: &Fault) -> (&'a Footprint, &'a Pad) {
    let f = &board.footprints[fault.small.part as usize];
    (f, fault.small.ends(board)[fault.pad])
}

/// Where a bridge from a pad ends in the copper area around it: away from the other pad if there is
/// copper, else to a side.
fn way_out(board: &Board, f: &Footprint, pad: &Pad, fault: &Fault, gap: Nm) -> Option<Pt> {
    let outlines = Outlines::without_rules(board, FINE);
    let own = outlines.polygons(Item::Pad(f, pad), f.side, 0, Fit::Inside);
    let other = fault.small.ends(board)[1 - fault.pad].position;
    let out = (pad.position - other).vec();
    let out = out.scaled(1.0 / out.length());
    let fills = board.zones.iter().filter(|z| z.net == pad.net && z.keepout.is_none()).flat_map(|z| &z.fills);
    let fills: Vec<_> = fills.filter(|a| a.layer == f.side).map(|a| a.outline.points()).collect();
    let ways = [out, Vec2::new(-out.y, out.x), Vec2::new(out.y, -out.x)];
    ways.into_iter().find_map(|way| {
        let at = |d: f64| (pad.position.vec() + way.scaled(d)).round();
        let edge = (0..500).map(|i| f64::from(i) * 1e4).find(|d| !own.contains(at(*d)))?;
        let end = edge + f64::from(gap) + 300_000.0;
        let is_copper = |d: f64| fills.iter().any(|ring| ecad_poly::ring_contains(ring, at(d)));
        [end - 200_000.0, end, end + 200_000.0].into_iter().all(is_copper).then(|| at(end))
    })
}

/// The first piece of a track that gets another width.
struct Neck {
    track: NodeId,
    before: Nm,
    now: Nm,
    /// Where it ends, if that is within the track, and whether it begins at the track's start.
    cut: Option<(Pt, bool)>,
}

impl Neck {
    fn make(&self, e: &mut Edit) -> Result<(), EditError> {
        let Some((at, is_from_start)) = self.cut else { return e.set_width(self.track, self.now) };
        let rest = e.duplicate(&[self.track])?[0];
        let place = format!("{} {}", format_mm(at.x), format_mm(at.y));
        let (of_neck, of_rest) = if is_from_start { ("end", "start") } else { ("start", "end") };
        e.change(self.track, |doc| set_value(doc, self.track, of_neck, &place))??;
        e.change(rest, |doc| set_value(doc, rest, of_rest, &place))??;
        e.set_width(self.track, self.now)
    }
}

/// The first millimetre of all tracks at a pad, with the widths that they get.
fn necks(board: &Board, f: &Footprint, pad: &Pad, width: impl Fn(Nm) -> Option<Nm>) -> Vec<Neck> {
    let outlines = Outlines::without_rules(board, FINE);
    let own = outlines.polygons(Item::Pad(f, pad), f.side, 0, Fit::Inside);
    let on_layer = |t: &&Track| t.layer == f.side && t.net == pad.net;
    let tracks: Vec<&Track> = board.tracks.iter().filter(on_layer).collect();
    let mut seen: BTreeSet<NodeId> = BTreeSet::new();
    let mut out = Vec::new();
    let starts = tracks.iter().flat_map(|t| [(*t, t.start, t.end, true), (*t, t.end, t.start, false)]);
    for (track, from, to, is_forward) in starts.filter(|s| own.contains(s.1)) {
        if own.contains(to) {
            continue;
        }
        let mut next = Some((track, from, to, is_forward));
        let mut left = NECK;
        while let Some((t, from, to, is_forward)) = next.take() {
            if t.locked || t.mid.is_some() || !seen.insert(t.node) {
                break;
            }
            let long = from.distance(to);
            let at = |d: f64| (from.vec() + (to - from).vec().scaled(d / long)).round();
            // Only what lies outside of the pad counts.
            let steps = (long / 10_000.0) as usize;
            let inside = (0..steps).take_while(|i| own.contains(at(*i as f64 * 1e4))).count() as f64 * 1e4;
            let end = inside + left;
            let is_cut = end + 1e5 < long;
            let cut = is_cut.then(|| (at(end), is_forward));
            out.extend(width(t.width).map(|now| Neck { track: t.node, before: t.width, now, cut }));
            if is_cut {
                break;
            }
            left -= long - inside;
            let ends_there = |o: &&&Track| o.node != t.node && (o.start == to || o.end == to);
            let others: Vec<&&Track> = tracks.iter().filter(ends_there).collect();
            let has_via = board.vias.iter().any(|v| v.position == to);
            if let ([o], false, true) = (&others[..], has_via, left > 1e5) {
                let is_forward = o.start == to;
                next = Some((o, to, if is_forward { o.end } else { o.start }, is_forward));
            }
        }
    }
    out
}
