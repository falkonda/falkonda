//! A converter with its circuit and what is measured with it: from what goes in to the number that comes out.

use super::converter::{Against, Converter};
use super::mesh::{Item, Looks, Mesh, Rest};
use super::path::{BURNS, Path, Stands, Start, is_changing};
use super::sensor::{Sensor, Unit};
use crate::view::View;
use crate::{Bench, State};
use ecad_roles::{Kind, NetKind, PadRef};

/// What is turned to change what is measured, by the items of the mesh.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Drive {
    Volts(usize),
    Amps(usize),
    Ohms(usize, Sensor),
    Feels(usize),
    /// Two that rise and two that fall, and what they do at one unit.
    Bridge([usize; 4], f64, f64),
}

/// Where the line of a converter ends.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Eye {
    pub looks: Looks,
    pub is_two: bool,
    /// How many steps its whole range from zero has, if that is known.
    pub steps: Option<f64>,
}

#[derive(Clone, Debug)]
pub(crate) struct Meter {
    pub path: Path,
    pub eye: Eye,
    pub drive: Drive,
    pub sensor: Option<Sensor>,
    pub unit: Unit,
    /// The part where what is measured comes in, and its pads if wires do.
    pub part: u32,
    pub pads: Vec<PadRef>,
    pub span: (f64, f64),
    pub range: (f64, f64),
}

/// The circuit while something certain is measured.
pub(crate) struct Here {
    pub mesh: Mesh,
    pub rest: Rest,
    pub read: f64,
}

/// A resistor straight to ground where wires come in turns a current into a voltage if it is between these, in ohms.
const BURDEN: std::ops::RangeInclusive<f64> = 1.0..=510.0;

impl Meter {
    /// The circuit at one channel, as far as anything says what it is there for. `told` is what hangs at a connector
    /// or what a resistor is, and `from` the part that is meant, if a person says so.
    pub fn new(bench: &Bench, state: &State, own: &Converter, channel: (PadRef, Option<PadRef>), told: &[(u32, Sensor)], from: Option<u32>, steps: Option<f64>, range: f64) -> Option<Meter> {
        let view = bench.view();
        let mut pads = vec![channel.0];
        pads.extend(channel.1);
        if let Against::Pads(a, b) = own.against {
            pads.push(a);
            pads.extend(b);
        }
        pads.extend(own.makes.iter().map(|m| m.0));
        let mut path = Path::find(bench, state, own.part, &pads);
        let at = |path: &Path, r: Option<PadRef>| r.map_or(Some(0), |r| path.at(&view, r));
        for &(r, volts) in &own.makes {
            let node = path.at(&view, r)?;
            path.add(Item::Volts { ends: [node, 0], volts }, Stands::Inside(own.part));
        }
        let (plus, minus) = (path.at(&view, channel.0)?, at(&path, channel.1)?);
        let looks = match own.against {
            Against::Own => Looks { plus, minus, against: None, own: range },
            Against::Pads(a, b) => Looks { plus, minus, against: Some([path.at(&view, a)?, at(&path, b)?]), own: range },
        };
        let eye = Eye { looks, is_two: own.is_two, steps };
        Meter::aim(&view, path, eye, told, from)
    }

    /// The same for a voltage that is looked at with something outside of the board.
    pub fn outside(bench: &Bench, state: &State, plus: PadRef, minus: Option<PadRef>, told: &[(u32, Sensor)], from: Option<u32>) -> Option<Meter> {
        let view = bench.view();
        let pads: Vec<PadRef> = std::iter::once(plus).chain(minus).collect();
        let path = Path::find(bench, state, u32::MAX, &pads);
        let (plus, minus) = (path.at(&view, plus)?, minus.map_or(Some(0), |r| path.at(&view, r))?);
        let eye = Eye { looks: Looks { plus, minus, against: None, own: 1.0 }, is_two: true, steps: None };
        Meter::aim(&view, path, Eye { looks: Looks { own: 1e6, ..eye.looks }, ..eye }, told, from)
    }

    /// Finds what the circuit measures, the best of all that it may be.
    fn aim(view: &View, path: Path, eye: Eye, told: &[(u32, Sensor)], from: Option<u32>) -> Option<Meter> {
        let rank = |s: &Start| match s {
            Start::Feels(..) => 0,
            Start::Changes(..) => 1,
            Start::Shunt(..) => 2,
            Start::Pad(r) => match view.part_kind(r.part) {
                Kind::TestPoint => 5,
                Kind::Chip | Kind::Regulator | Kind::Transistor | Kind::Relay | Kind::Transformer => 4,
                _ => 3,
            },
        };
        let part = |s: &Start| match s {
            Start::Feels(p, _) | Start::Changes(p, _) | Start::Shunt(p, _) => *p,
            Start::Pad(r) => r.part,
        };
        let mut starts = path.starts.clone();
        if let Some(from) = from {
            starts.retain(|s| part(s) == from);
        } else if let Some((told, _)) = told.iter().find(|t| starts.iter().any(|s| part(s) == t.0)) {
            starts.retain(|s| part(s) == *told);
        }
        starts.sort_by_key(rank);
        let mut best: Option<(f64, Meter)> = None;
        let mut level = None;
        for start in &starts {
            if level.is_some_and(|l| l != rank(start)) && best.is_some() {
                break;
            }
            level = Some(rank(start));
            let sensor = told.iter().find(|t| t.0 == part(start)).map(|t| t.1);
            let Some(mut own) = Meter::from(view, &path, eye, start, sensor) else { continue };
            own.only_what_counts();
            let Some(range) = own.find_range() else { continue };
            own.range = range;
            if !own.is_through(start) {
                continue;
            }
            own.turn(start);
            let size = own.sharpness();
            if size > 1e-12 && best.as_ref().is_none_or(|b| size > b.0 * 1.01) {
                best = Some((size, own));
            }
        }
        best.map(|b| b.1).or_else(|| Meter::held(path, eye))
    }

    /// Whether the reading goes by what flows through a resistor, and not by the voltage behind it, as that of a divider
    /// at a supply does.
    fn is_through(&self, start: &Start) -> bool {
        let (Start::Shunt(_, item), Some(here)) = (start, self.at(self.usual())) else { return !matches!(start, Start::Shunt(..)) };
        let Item::Ohms { ends, ohms } = self.path.mesh.items[*item] else { return false };
        if ends.contains(&0) {
            return true;
        }
        let Some(reach) = here.mesh.reach(0.0, &here.rest, &self.eye.looks) else { return false };
        let drop = reach.amps(ends).abs() / ohms;
        let held = self.path.stands.iter().enumerate().filter(|(_, s)| matches!(s, Stands::Held(..)));
        drop > 1.5 * held.map(|(i, _)| reach.of_volts(i).abs()).fold(0.0, f64::max)
    }

    /// Which way a current counts is free, so it is the one that is measured further.
    fn turn(&mut self, start: &Start) {
        if let (Start::Shunt(..), Drive::Amps(i), (low, high)) = (start, &self.drive, self.range)
            && low.abs() > high.abs()
            && let Item::Amps { ends, .. } = &mut self.path.mesh.items[*i]
        {
            ends.reverse();
            self.range = (0.0 - high, 0.0 - low);
        }
    }

    /// How much of the whole range its own range makes use of.
    fn sharpness(&self) -> f64 {
        let (Some(a), Some(b)) = (self.at(self.range.0), self.at(self.range.1)) else { return 0.0 };
        (a.read - b.read).abs()
    }

    /// A supply of the board whose voltage is measured.
    fn held(mut path: Path, eye: Eye) -> Option<Meter> {
        let against = eye.looks.against.map_or([0, 0], |a| a);
        let all: Vec<usize> = (0..path.stands.len()).filter(|i| matches!(path.stands[*i], Stands::Held(..))).collect();
        // What only feeds the reference isn't measured.
        let looks = Looks { against: None, ..eye.looks };
        let found = all.into_iter().filter_map(|i| {
            let Item::Volts { ends, .. } = path.mesh.items[i] else { return None };
            let rest = path.mesh.rest()?;
            let strong = path.mesh.reach(0.0, &rest, &looks)?.of_volts(i);
            (!against.contains(&ends[0]) && strong > 1e-9).then_some((strong, i))
        });
        let (_, item) = found.max_by(|a, b| a.0.total_cmp(&b.0))?;
        let Stands::Held(..) = path.stands[item] else { return None };
        let Item::Volts { volts, .. } = path.mesh.items[item] else { return None };
        let held = std::mem::replace(&mut path.stands[item], Stands::Outside);
        let mut own = Meter { path, eye, drive: Drive::Volts(item), sensor: Some(Sensor::Volts), unit: Unit::Volts, part: u32::MAX, pads: Vec::new(), span: Sensor::Volts.span(), range: (0.0, 0.0) };
        // The part that holds it is where it comes from.
        if let Stands::Held(net, _) = held {
            own.path.measured = Some(net);
        }
        own.range = own.find_range()?;
        // One that the converter is fed from as well tells nothing of itself.
        let volts = if volts.abs() > 0.01 { volts } else { own.range.1 / 2.0 };
        let now = own.at(volts)?.read - own.at(0.9 * volts)?.read;
        (now.abs() > 1e-3).then_some(own)
    }

    fn from(view: &View, path: &Path, eye: Eye, start: &Start, sensor: Option<Sensor>) -> Option<Meter> {
        let mut path = path.clone();
        let ohms_of = |path: &Path, item: usize| if let Item::Ohms { ohms, .. } = path.mesh.items[item] { ohms } else { 0.0 };
        let (drive, sensor, unit, span, part, pads) = match *start {
            Start::Feels(part, item) => {
                let feel = crate::live::fit(view, part)?.feel?;
                let unit = if feel.unit == "°C" { Unit::Celsius } else if feel.unit == "A" { Unit::Amps } else { Unit::Own(feel.unit) };
                (Drive::Feels(item), None, unit, (feel.least, feel.most), part, Vec::new())
            }
            Start::Changes(part, item) => {
                let ohms = ohms_of(&path, item);
                let sensor = sensor.unwrap_or_else(|| is_changing(view, part).map_or(Sensor::Ohms, |c| Sensor::of(view, part, c, ohms)));
                (Drive::Ohms(item, sensor), Some(sensor), sensor.unit(), sensor.span(), part, Vec::new())
            }
            Start::Shunt(part, item) => {
                let Item::Ohms { ends, .. } = path.mesh.items[item] else { return None };
                // What flows through it comes from the side that nothing holds.
                let held = |n: usize| n == 0 || path.mesh.items.iter().any(|i| matches!(i, Item::Volts { ends, .. } if ends[0] == n));
                let ends = match (held(ends[0]), held(ends[1])) {
                    (true, false) => [ends[1], ends[0]],
                    _ => ends,
                };
                let amps = path.add(Item::Amps { ends, amps: 0.0 }, Stands::Outside);
                // Nothing else holds the far side then.
                // More than some watts would burn it.
                let most = (BURNS / ohms_of(&path, item)).sqrt();
                (Drive::Amps(amps), Some(Sensor::Amps), Unit::Amps, (-most, most), part, Vec::new())
            }
            Start::Pad(r) => return Meter::wires(view, path, eye, r, sensor),
        };
        Some(Meter { path, eye, drive, sensor, unit, part, pads, span, range: span })
    }

    /// What comes in by wires. Its circuit tells mostly what that is.
    fn wires(view: &View, mut path: Path, eye: Eye, r: PadRef, sensor: Option<Sensor>) -> Option<Meter> {
        let node = path.at(view, r)?;
        let part = r.part;
        // All that lead to other places of the circuit at the same connector.
        let mut others: Vec<(PadRef, usize)> = Vec::new();
        for s in &path.starts {
            if let Start::Pad(o) = s
                && let Some(n) = path.at(view, *o)
                && n != node
                && !others.iter().any(|x| x.1 == n)
                && !matches!(view.part_kind(o.part), Kind::TestPoint | Kind::Chip | Kind::Regulator | Kind::Transistor | Kind::Relay | Kind::Transformer)
            {
                others.push((*o, n));
            }
        }
        let held = |path: &Path, n: usize| path.mesh.items.iter().any(|i| matches!(i, Item::Volts { ends, .. } if ends[0] == n));
        let leads = |path: &Path, to: &dyn Fn(usize) -> bool| -> Vec<f64> {
            let of = |i: &Item| match i {
                Item::Ohms { ends: [a, b], ohms } if *a == node && to(*b) || *b == node && to(*a) => Some(*ohms),
                _ => None,
            };
            path.mesh.items.iter().filter_map(of).collect()
        };
        let down = leads(&path, &|n| n == 0);
        let up = leads(&path, &|n| n != 0 && held(&path, n));
        let is_differential = eye.looks.minus != 0;
        // The input of an amplifier whose output comes back there takes a current.
        let takes_current = path.mesh.items.iter().any(|i| matches!(i, Item::Amplifier { ends: [_, minus, _], .. } if *minus == node));
        // What is held against a resistor that carries the same current.
        let is_ratio = eye.looks.against.is_some_and(|[a, b]| a != 0 && !held(&path, a) && b != a && (b != 0 || !leads(&path, &|n| n == a).is_empty()));
        // Outputs of chips that tell a current by a current: IMON, ILIM, ISENSE.
        let pin = view.pin(r);
        let is_monitor = view.part_kind(part) == Kind::Chip && pin.starts_with('I') && !pin.starts_with("IN") && !pin.starts_with("IO") && up.is_empty() && !down.is_empty();
        let guess = || {
            if is_monitor {
                Sensor::Amps
            } else if is_ratio {
                Sensor::Ohms
            } else if takes_current || down.iter().any(|o| BURDEN.contains(o)) && up.is_empty() && !is_differential {
                Sensor::Amps
            } else if is_differential && others.iter().any(|o| o.0.part == part) && eye.looks.own < 0.1 {
                Sensor::Bridge { ohms: 1000.0, millivolts: 2.0, full: None }
            } else if !up.is_empty() && down.is_empty() {
                Sensor::Ohms
            } else {
                Sensor::Volts
            }
        };
        let sensor = sensor.unwrap_or_else(guess);
        let mut pads = vec![r];
        let drive = match sensor {
            Sensor::Volts if is_differential => {
                // Both wires, around a voltage in the middle that amplifiers and converters can take.
                let other = others.iter().find(|o| o.0.part == part).copied();
                pads.extend(other.map(|o| o.0));
                let low = other.map_or(0, |o| o.1);
                if low != 0 && !leads_down(&path, low) {
                    path.add(Item::Volts { ends: [low, 0], volts: 0.0 }, Stands::Outside);
                }
                Drive::Volts(path.add(Item::Volts { ends: [node, low], volts: 0.0 }, Stands::Outside))
            }
            Sensor::Volts => Drive::Volts(path.add(Item::Volts { ends: [node, 0], volts: 0.0 }, Stands::Outside)),
            Sensor::Amps => Drive::Amps(path.add(Item::Amps { ends: [0, node], amps: 0.0 }, Stands::Outside)),
            Sensor::Ohms | Sensor::Ntc { .. } | Sensor::Platinum { .. } => {
                // With four wires the current comes in by others than those that are looked at.
                let mut ends = [node, 0];
                if is_ratio || is_differential {
                    let low = others.iter().filter(|o| o.1 != eye.looks.plus).map(|o| o.1).find(|n| *n == eye.looks.minus);
                    ends = [eye.looks.plus, low.unwrap_or(0)];
                    let [a, b] = eye.looks.against.unwrap_or([0, 0]);
                    let near = |path: &Path, n: usize| {
                        let is_near = |x: usize| path.mesh.items.iter().any(|i| matches!(i, Item::Ohms { ends: [p, q], ohms } if (*p == n && *q == x || *q == n && *p == x) && *ohms < 1.0));
                        others.iter().map(|o| o.1).chain([node]).find(|x| *x == n || is_near(*x))
                    };
                    // The wire with the current is the one that isn't looked at, or the end of the resistor that is held
                    // against.
                    let source = near(&path, b).or_else(|| near(&path, a)).or_else(|| path.mesh.items.iter().any(|i| matches!(i, Item::Ohms { ends, .. } if ends.contains(&b))).then_some(b));
                    if let Some(source) = source.filter(|s| *s != ends[0] && *s != 0) {
                        path.add(Item::Ohms { ends: [source, ends[0]], ohms: 1e-3 }, Stands::Outside);
                    }
                    let known: Vec<usize> = ends.iter().copied().chain(source).collect();
                    let last = others.iter().map(|o| o.1).find(|n| !known.contains(n) && *n != node);
                    if ends[1] != 0 {
                        // It goes back to ground there, over the last wire or straight.
                        path.add(Item::Ohms { ends: [ends[1], last.unwrap_or(0)], ohms: 1e-3 }, Stands::Outside);
                        if let Some(last) = last.filter(|l| !leads_down(&path, *l)) {
                            path.add(Item::Ohms { ends: [last, 0], ohms: 1e-3 }, Stands::Outside);
                        }
                    }
                    pads.extend(others.iter().map(|o| o.0).filter(|o| o.part == part));
                }
                Drive::Ohms(path.add(Item::Ohms { ends, ohms: 1e3 }, Stands::Outside), sensor)
            }
            Sensor::Bridge { ohms, millivolts, full } => {
                let (plus, minus) = (eye.looks.plus, eye.looks.minus);
                // The wires that it gets its voltage from.
                let on_plug = view.pads(part).filter(|r| view.kind(*r) == NetKind::Supply).find_map(|r| path.at(view, r));
                let high = eye.looks.against.map(|a| a[0]).filter(|a| held(&path, *a)).or(on_plug)?;
                let [p, m] = [plus, minus].map(|n| {
                    // Filters in between stay in between.
                    let is_wire = |x: usize| x == node || others.iter().any(|o| o.1 == x);
                    nearest(&path, n, &is_wire).unwrap_or(n)
                });
                let all = [[high, p], [m, 0], [p, 0], [high, m]].map(|ends| path.add(Item::Ohms { ends, ohms }, Stands::Outside));
                pads.extend(others.iter().map(|o| o.0).filter(|o| o.part == part));
                // So much they all change at one unit.
                let one = 1e-3 * full.map_or(1.0, |f| millivolts / f.0);
                Drive::Bridge(all, ohms, one)
            }
        };
        let unit = sensor.unit();
        Some(Meter { path, eye, drive, sensor: Some(sensor), unit, part, pads, span: sensor.span(), range: sensor.span() })
    }

    /// The circuit while `x` is measured.
    pub fn mesh(&self, x: f64) -> Mesh {
        let mut mesh = self.path.mesh.clone();
        match &self.drive {
            Drive::Volts(i) => if let Item::Volts { volts, .. } = &mut mesh.items[*i] { *volts = x },
            Drive::Amps(i) => if let Item::Amps { amps, .. } = &mut mesh.items[*i] { *amps = x },
            Drive::Ohms(i, sensor) => if let Item::Ohms { ohms, .. } = &mut mesh.items[*i] { *ohms = sensor.ohms(x) },
            Drive::Feels(i) => if let Item::Law { law, .. } | Item::Flow { law, .. } = &mut mesh.items[*i] { law.feel(x) },
            Drive::Bridge(all, whole, one) => {
                for (k, i) in all.iter().enumerate() {
                    let sign = if k < 2 { -1.0 } else { 1.0 };
                    if let Item::Ohms { ohms, .. } = &mut mesh.items[*i] {
                        *ohms = whole * (1.0 + sign * x * one);
                    }
                }
            }
        }
        mesh
    }

    pub fn at(&self, x: f64) -> Option<Here> {
        let mesh = self.mesh(x);
        let rest = mesh.rest()?;
        let read = self.eye.looks.read(&rest);
        read.is_finite().then_some(Here { mesh, rest, read })
    }

    /// Forgets how far outputs can go that don't move the reading: another amplifier may hang at the same wire.
    fn only_what_counts(&mut self) {
        let reach = [0.0, 1e-3, 1.0].into_iter().find_map(|x| self.at(x).and_then(|here| here.mesh.reach(0.0, &here.rest, &self.eye.looks)));
        if let Some(reach) = reach {
            self.path.limits.retain(|l| reach.of_volts(l.0) > 1e-7);
        }
    }

    /// Whether the converter and all outputs on the way can follow.
    fn fits(&self, x: f64) -> bool {
        let Some(here) = self.at(x) else { return false };
        let least = if self.eye.is_two { -1.0 } else { 0.0 };
        (least - 1e-6..=1.0 + 1e-6).contains(&here.read)
            && self.path.limits.iter().all(|&(_, n, low, high)| high <= low || (low - 2e-3..=high + 2e-3).contains(&here.rest.volts(n)))
    }

    /// From where to where it can measure.
    fn find_range(&self) -> Option<(f64, f64)> {
        let (from, to) = self.span;
        let mut all: Vec<f64> = vec![0.0, from, to];
        let is_wide = matches!(self.unit, Unit::Volts | Unit::Amps | Unit::Ohms);
        for k in -15..=7 {
            if is_wide {
                all.extend([1.0, 1.5, 2.2, 3.3, 4.7, 6.8].iter().flat_map(|m| [m * 10f64.powi(k), -m * 10f64.powi(k)]));
            }
        }
        if !is_wide {
            all.extend((0..=100).map(|k| from + (to - from) * f64::from(k) / 100.0));
        }
        all.retain(|x| (from..=to).contains(x));
        all.sort_by(f64::total_cmp);
        all.dedup();
        let good: Vec<bool> = all.iter().map(|x| self.fits(*x)).collect();
        // The longest stretch where it works.
        let mut best = (0, 0);
        let mut start = 0;
        for k in 0..=good.len() {
            if k == good.len() || !good[k] {
                if k - start > best.1 - best.0 {
                    best = (start, k);
                }
                start = k + 1;
            }
        }
        let (a, b) = best;
        if a == b {
            return None;
        }
        let edge = |mut good: f64, mut bad: f64| {
            for _ in 0..40 {
                let mid = (good + bad) / 2.0;
                if self.fits(mid) { good = mid } else { bad = mid }
            }
            good
        };
        let low = if a == 0 { all[0] } else { edge(all[a], all[a - 1]) };
        let high = if b == all.len() { all[b - 1] } else { edge(all[b - 1], all[b]) };
        // Halving ends near a zero, and not at it.
        let clean = |v: f64| if v.abs() < 3e-5 * (high - low) { 0.0 } else { v };
        let (low, high) = (clean(low), clean(high));
        // Against a resistor, no number is too large. But from some on nothing is told any more.
        let high = if self.unit == Unit::Ohms && b == all.len() { self.where_reads((low, high), 0.98).unwrap_or(high) } else { high };
        (high > low).then_some((low, high))
    }

    /// How much the reading changes for one unit of what is measured.
    pub fn slope(&self, x: f64) -> Option<f64> {
        let step = (self.range.1 - self.range.0) * 1e-4;
        let (a, b) = ((x - step).max(self.span.0), (x + step).min(self.span.1));
        let slope = (self.at(b)?.read - self.at(a)?.read) / (b - a);
        (slope.abs() > 1e-15).then_some(slope)
    }

    /// What is measured where the reading is at some part of the way between its ends. The reading of a resistance goes
    /// by a curve that has no end, so a part of the resistance would say little.
    fn where_reads(&self, (mut low, mut high): (f64, f64), part: f64) -> Option<f64> {
        let (a, b) = (self.at(low)?.read, self.at(high)?.read);
        let goal = a + (b - a) * part;
        for _ in 0..60 {
            let mid = (low + high) / 2.0;
            if (self.at(mid)?.read < goal) == (a < b) { low = mid } else { high = mid }
        }
        Some((low + high) / 2.0)
    }

    /// Where it is looked at if nobody says: where it is warm as in a room, or else in the middle.
    pub fn usual(&self) -> f64 {
        let (low, high) = self.range;
        if self.unit == Unit::Celsius && (low..=high).contains(&25.0) {
            return 25.0;
        }
        if let Some(half) = self.where_reads(self.range, 0.5).filter(|_| self.unit == Unit::Ohms) {
            return half;
        }
        if low <= high * 0.05 { high / 2.0 } else { (low + high) / 2.0 }
    }

    /// Two places where it could be set right, far from each other but where people get to.
    pub fn marks(&self) -> [f64; 2] {
        if self.unit == Unit::Ohms && let (Some(a), Some(b)) = (self.where_reads(self.range, 0.1), self.where_reads(self.range, 0.9)) {
            return [a.min(b), a.max(b)];
        }
        let (mut low, mut high) = self.range;
        if self.unit == Unit::Celsius && low < 90.0 && high > 10.0 {
            (low, high) = (low.max(0.0), high.min(100.0));
        } else if low < 0.0 && high > 0.0 {
            low = 0.0;
        }
        [low + 0.1 * (high - low), low + 0.9 * (high - low)]
    }

    /// The parts from what is measured to the converter.
    pub fn way(&self) -> Vec<u32> {
        let part = |i: usize| match self.path.stands[i] {
            Stands::Resistor(p) | Stands::Amplifier(p) | Stands::Chip(p) => Some(p),
            _ => None,
        };
        let starts: Vec<usize> = match &self.drive {
            Drive::Volts(i) | Drive::Amps(i) | Drive::Ohms(i, _) => vec![*i],
            Drive::Feels(i) => vec![*i],
            Drive::Bridge(all, ..) => all[..1].to_vec(),
        };
        let held = |n: usize| n == 0 || self.path.mesh.items.iter().enumerate().any(|(k, i)| !starts.contains(&k) && matches!(i, Item::Volts { ends, .. } if ends[0] == n));
        // Each node that is reached, with the one before and the item in between.
        let mut from: Vec<Option<(usize, usize)>> = vec![None; self.path.mesh.nodes];
        let mut all: Vec<usize> = Vec::new();
        for i in &starts {
            let ends: Vec<usize> = match &self.path.mesh.items[*i] {
                Item::Volts { ends, .. } | Item::Amps { ends, .. } | Item::Ohms { ends, .. } | Item::Flow { ends, .. } => ends.to_vec(),
                Item::Law { out, .. } => vec![*out],
                _ => Vec::new(),
            };
            for n in ends.into_iter().filter(|n| !held(*n)) {
                from[n] = Some((n, *i));
                all.push(n);
            }
        }
        let goals: Vec<usize> = [self.eye.looks.plus, self.eye.looks.minus].into_iter().filter(|n| *n != 0).collect();
        let mut k = 0;
        while k < all.len() && !goals.contains(&all[k]) {
            let n = all[k];
            k += 1;
            for (i, item) in self.path.mesh.items.iter().enumerate() {
                let next: Vec<usize> = match item {
                    Item::Ohms { ends: [a, b], .. } | Item::Henries { ends: [a, b], .. } if *a == n || *b == n => vec![a + b - n],
                    Item::Amplifier { ends: [p, m, out], .. } if *p == n || *m == n => vec![*out],
                    Item::Law { out, law, .. } if law.places.contains(&super::formula::Place::Node(n)) => vec![*out],
                    Item::Flow { ends, law, .. } if law.places.contains(&super::formula::Place::Node(n)) => ends.to_vec(),
                    _ => continue,
                };
                for next in next.into_iter().filter(|x| !held(*x)) {
                    if from[next].is_none() {
                        from[next] = Some((n, i));
                        all.push(next);
                    }
                }
            }
        }
        let Some(mut n) = all.get(k).copied() else { return Vec::new() };
        let mut out = Vec::new();
        while let Some((before, i)) = from[n] {
            out.extend(part(i));
            if before == n {
                break;
            }
            n = before;
        }
        out.reverse();
        out.dedup();
        out
    }
}

/// Whether a node has a resistor to ground, or is held.
fn leads_down(path: &Path, n: usize) -> bool {
    path.mesh.items.iter().any(|i| match i {
        Item::Ohms { ends: [a, b], ohms } => (*a == n && *b == 0 || *b == n && *a == 0) && *ohms < 1e5,
        Item::Volts { ends, .. } => ends[0] == n,
        _ => false,
    })
}

/// The first node over resistors from `n` on that `fits`.
fn nearest(path: &Path, n: usize, fits: &dyn Fn(usize) -> bool) -> Option<usize> {
    let mut all = vec![n];
    let mut k = 0;
    while k < all.len() {
        let n = all[k];
        if fits(n) {
            return Some(n);
        }
        for i in &path.mesh.items {
            if let Item::Ohms { ends: [a, b], .. } | Item::Henries { ends: [a, b], .. } = i
                && (*a == n || *b == n)
                && a + b - n != 0
                && !all.contains(&(a + b - n))
            {
                all.push(a + b - n);
            }
        }
        k += 1;
    }
    None
}
