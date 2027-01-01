//! A filter between the plug and the board, and which of those that can be bought is the smallest that does.

use super::limits::{Rule, Setup, turning};
use super::{Entry, FROM_STEADY};
use crate::capacitor::{Make, Sold, sold};
use crate::web::Link;
use ecad_sim::Complex;
use rayon::prelude::*;

/// Capacitors side by side, all alike.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Group {
    pub count: usize,
    /// By its value, and what is left of it under voltage, each.
    pub told: f64,
    pub farads: f64,
    pub ohms: f64,
    pub henries: f64,
    /// Of ceramic: `0805`.
    pub size: &'static str,
    pub kind: Holds,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Holds {
    Ceramic,
    /// A can, which has the resistance inside that calms the filter.
    Can {
        /// How wide it is, in tenths of a millimetre.
        wide: u32,
    },
    /// Ceramic with a resistor in series.
    WithResistor {
        ohms: f64,
    },
}

/// A coil with a core, as it is sold.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Coil {
    pub henries: f64,
    pub ohms: f64,
    /// What it has to bear without losing its value, in amperes.
    pub amps: f64,
    /// About how long and wide it is, in millimetres.
    pub wide: f64,
    /// Between its turns, in farads.
    pub farads: f64,
}

/// A filter, from the plug to the board.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Filter {
    /// Two coils on one core, one in each wire, against what goes the same way in both.
    pub choke: Option<Coil>,
    pub first: Option<Group>,
    pub coil: Option<Coil>,
    /// Behind the coil, to calm it.
    pub calms: Option<Group>,
}

/// So much gets past every filter through the air, as parts of it are near each other.
const PAST: f64 = 3e-4;
/// A coil may lose so much of the lowest voltage.
const LOSES: f64 = 0.015;
/// Ohms of a coil for each microhenry, in a cubic millimetre.
const OHMS: f64 = 0.35;
/// What a coil has at least, in ohms, besides that by its henries.
const LEAST: f64 = 0.02;
/// Wider chokes lie on no board by themselves.
const WIDEST: f64 = 16.0;
/// A coil has to bear so many times the current that flows.
const BEARS: f64 = 1.3;
/// Room that each part needs around it, in square millimetres.
const AROUND: f64 = 4.0;
/// Coils that are sold everywhere, in henries.
const COILS: [f64; 13] =
    [0.47e-6, 1e-6, 1.5e-6, 2.2e-6, 3.3e-6, 4.7e-6, 6.8e-6, 10e-6, 15e-6, 22e-6, 33e-6, 47e-6, 100e-6];
const CHOKES: [f64; 5] = [10e-6, 47e-6, 100e-6, 220e-6, 470e-6];
const CANS: [f64; 6] = [22e-6, 47e-6, 100e-6, 220e-6, 470e-6, 1000e-6];
/// Resistors beside a ceramic capacitor, in ohms.
const RESISTORS: [f64; 6] = [0.1, 0.22, 0.47, 1.0, 2.2, 4.7];

fn parallel(a: Complex, b: Complex) -> Complex {
    a * b / (a + b)
}

impl Group {
    fn ceramic(sold: &Sold, volts: f64, count: usize) -> Group {
        let farads = sold.farads * sold.make.left(volts);
        let ohms = sold.make.ohms(sold.farads);
        // The body, and a way of 2 mm with a via.
        Group { count, told: sold.farads, farads, ohms, henries: 1.2e-9, size: sold.size, kind: Holds::Ceramic }
    }

    fn can(farads: f64, volts: f64) -> Option<Group> {
        // What fits into a can goes by its value times its voltage.
        let holds = farads * 1e6 * rated(1.5 * volts)?;
        let sizes = [(500.0, 50), (2500.0, 63), (7700.0, 80), (16_500.0, 100)];
        let wide = sizes.iter().find(|s| holds <= s.0)?.1;
        let ohms = Make::Aluminium.ohms(farads);
        Some(Group { count: 1, told: farads, farads, ohms, henries: 8e-9, size: "", kind: Holds::Can { wide } })
    }

    pub fn is_can(&self) -> bool {
        matches!(self.kind, Holds::Can { .. })
    }

    /// How many parts.
    pub fn parts(&self) -> usize {
        self.count + usize::from(matches!(self.kind, Holds::WithResistor { .. }))
    }

    fn area(&self) -> f64 {
        let one = match (self.kind, self.size) {
            (Holds::Can { wide }, _) => (f64::from(wide) / 10.0 + 0.5).powi(2),
            (_, "0603") => 1.3,
            (_, "0805") => 2.5,
            (_, "1206") => 5.1,
            _ => 8.0,
        };
        let resistor = if matches!(self.kind, Holds::WithResistor { .. }) { 5.1 } else { 0.0 };
        one * self.count as f64 + resistor
    }

    /// `left` and `resists` are how far its value and its resistance are off.
    fn ohms(&self, s: Complex, left: f64, resists: f64) -> Complex {
        let resists = if self.is_can() { resists } else { 1.0 };
        let link = Link::Series { ohms: self.ohms * resists, henries: self.henries, farads: self.farads * left };
        Complex::from(1.0 / self.count as f64) / link.gives(s)
    }
}

/// The voltage that a capacitor is sold for.
pub(crate) fn rated(volts: f64) -> Option<f64> {
    [6.3, 10.0, 16.0, 25.0, 35.0, 50.0, 63.0, 100.0].into_iter().find(|r| *r >= volts - 1e-9)
}

impl Coil {
    /// The smallest with a core that bears a current and has no more ohms than `most`.
    fn new(henries: f64, amps: f64, most: f64) -> Option<Coil> {
        let bears = (BEARS * amps).max(0.3);
        // About 2 µJ fit into a cubic millimetre, by the sheets of moulded ones.
        let room = (henries * bears * bears * 1e6 / 2.0).max(6.0).max(OHMS * henries * 1e6 / most);
        let wide = (2.0 * room).cbrt();
        // Larger ones lie on no board.
        (wide <= 13.0).then(|| Coil {
            henries,
            ohms: OHMS * henries * 1e6 / room,
            amps: bears,
            wide,
            // They ring by themselves at about 100 MHz by the root of their microhenries.
            farads: 1.0 / (std::f64::consts::TAU * 1e8).powi(2) / 1e-6,
        })
    }

    fn choke(henries: f64, amps: f64) -> Coil {
        let wide = (30.0 * (henries * 1e6).sqrt() * amps.max(0.5)).sqrt().clamp(5.0, 25.0);
        Coil { henries, ohms: 0.02, amps, wide, farads: 10e-12 }
    }

    pub(crate) fn ohms(&self, s: Complex) -> Complex {
        let coil = Complex::from(self.ohms) + s * self.henries.into();
        // Its core loses something as well.
        let core = 1e3 * (self.henries * 1e6).sqrt();
        let one = Complex::from(1.0);
        one / (one / coil + s * self.farads.into() + (1.0 / core).into())
    }
}

/// What a filter makes of its two ends.
pub(crate) struct Between {
    /// From the board into the filter, with the cable behind it.
    pub ohms: Complex,
    /// The part of the voltage at the board that is left at the plug.
    pub left: Complex,
}

impl Filter {
    pub fn is_empty(&self) -> bool {
        *self == Filter::default()
    }

    /// How many parts it has.
    pub fn parts(&self) -> usize {
        let coils = usize::from(self.coil.is_some()) + usize::from(self.choke.is_some());
        coils + self.first.map_or(0, |g| g.parts()) + self.calms.map_or(0, |g| g.parts())
    }

    /// The room on the board, in square millimetres.
    pub fn area(&self) -> f64 {
        let coils: f64 = [self.coil, self.choke].iter().flatten().map(|c| c.wide * c.wide).sum();
        let groups: f64 = [self.first, self.calms].iter().flatten().map(Group::area).sum();
        coils + groups + AROUND * self.parts() as f64
    }

    /// `cable` is what the plug sees. Values may be off by `left`, resistances of cans by `resists`.
    pub(crate) fn between(&self, s: Complex, cable: Complex, left: f64, resists: f64) -> Between {
        let outer = self.first.map_or(cable, |g| parallel(cable, g.ohms(s, left, resists)));
        let mut passed = Complex::from(1.0);
        let mut ohms = outer;
        if let Some(coil) = self.coil {
            ohms = outer + coil.ohms(s);
            passed = outer / ohms + PAST.into();
        }
        if let Some(group) = self.calms {
            ohms = parallel(ohms, group.ohms(s, left, resists));
        }
        Between { ohms, left: passed }
    }
}

/// A filter that was tried.
#[derive(Clone, PartialEq, Debug)]
pub struct Tried {
    pub filter: Filter,
    /// How far the loudest tone is above its limit, in decibels. Below zero it is under it.
    pub over: f64,
    pub steady: Steady,
    /// How far away from the converters it has to be, in millimetres. 0 if that doesn't matter.
    pub away: f64,
    /// Whether there is as much room below the limit as was asked for.
    pub is_enough: bool,
}

/// Whether the supply of a regulator keeps still. A switching one takes more current when its voltage falls, which
/// is a resistance below zero. If what feeds it has more ohms than that somewhere, the two swing for ever.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Steady {
    /// The most ohms of what feeds the regulators, and where, in hertz.
    pub ohms: f64,
    pub hertz: f64,
    /// Those of the regulators at their lowest voltage and full load, without the sign.
    pub takes: f64,
}

impl Steady {
    /// So many times fewer ohms it has to have: 6 dB.
    pub const ROOM: f64 = 2.0;

    /// How many times fewer ohms the feed has.
    pub fn times(&self) -> f64 {
        self.takes / self.ohms.max(1e-9)
    }

    pub fn is_safe(&self) -> bool {
        self.times() >= Steady::ROOM
    }
}

/// The cables that a device may hang on, as ohms and henries: none at all, 2 m, and a long one.
const CABLES: [(f64, f64); 3] = [(0.01, 5e-8), (0.05, 1.4e-6), (0.1, 5e-6)];
/// How far values are off: capacitance, and resistance of cans, warm and when old or in the cold.
const CORNERS: [(f64, f64); 4] = [(1.0, 1.0), (1.0, 0.4), (0.65, 1.0), (0.65, 4.0)];

impl Entry {
    /// How still the supply is with a filter, at its worst.
    pub fn steady(&self, filter: &Filter) -> Steady {
        self.steady_until(filter, f64::MAX)
    }

    /// The same if it is safe.
    fn safe(&self, filter: &Filter) -> Option<Steady> {
        Some(self.steady_until(filter, self.takes() / Steady::ROOM)).filter(Steady::is_safe)
    }

    /// Looks no further where there are more ohms than `most`.
    fn steady_until(&self, filter: &Filter, most: f64) -> Steady {
        let takes = self.takes();
        // Whoever buys a better coil than the usual one of its size gets less resistance, which calms less.
        let mut filter = *filter;
        if let Some(coil) = &mut filter.coil {
            coil.ohms = coil.ohms.min(LEAST + crate::stand::WIRE * coil.henries);
        }
        let mut worst = Steady { ohms: 0.0, hertz: FROM_STEADY, takes };
        // Above half of its speed a regulator doesn't see what its supply does.
        let to = self.senders.iter().map(|s| s.hertz).fold(self.fastest, f64::max) / 2.0;
        let corners: &[(f64, f64)] = if filter.first.or(filter.calms).is_some() { &CORNERS } else { &CORNERS[..1] };
        for &(ohms, henries) in &CABLES {
            for &(left, resists) in corners {
                let at = |hertz: f64| {
                    let s = turning(hertz);
                    let choke = filter.choke.map_or(0.0, |c| 0.01 * c.henries);
                    let cable = Complex::from(ohms) + s * (henries + choke).into();
                    let cable = filter.between(s, cable, left, resists).ohms;
                    self.ports.seen(hertz, cable)
                };
                let grid = || self.ports.hertz.iter().copied().take_while(|&h| h <= to);
                let own: Vec<(f64, f64)> = grid().map(|h| (h, at(h))).collect();
                for (i, &(hertz, ohms)) in own.iter().enumerate() {
                    if ohms > most {
                        return Steady { ohms, hertz, takes };
                    }
                    let mut near = own[i.saturating_sub(1)..(i + 2).min(own.len())].iter();
                    if near.any(|o| o.1 > ohms) || ohms < 0.2 * worst.ohms {
                        continue;
                    }
                    // Peaks are sharp, so this one is looked at closely.
                    let (mut low, mut high) = (own[i.saturating_sub(1)].0, own[(i + 1).min(own.len() - 1)].0);
                    let mut best = (hertz, ohms);
                    for _ in 0..14 {
                        let (a, b) = (low + 0.382 * (high - low), low + 0.618 * (high - low));
                        let (of_a, of_b) = (at(a), at(b));
                        if of_a > of_b {
                            high = b;
                        } else {
                            low = a;
                        }
                        best = [(a, of_a), (b, of_b)].into_iter().fold(best, |m, n| if n.1 > m.1 { n } else { m });
                    }
                    if best.1 > worst.ohms {
                        (worst.hertz, worst.ohms) = best;
                    }
                }
            }
        }
        worst
    }

    /// How far the loudest tone is over its limit.
    pub fn over(&self, rule: Rule, filter: &Filter) -> f64 {
        self.over_with(rule, filter, &rule.bench())
    }

    fn over_with(&self, rule: Rule, filter: &Filter, setup: &Setup) -> f64 {
        let over = self.heard(setup, filter).into_iter().filter_map(|l| Some(l.level - rule.at(l.hertz)?.mean));
        over.fold(f64::MIN, f64::max)
    }

    /// Filters for a limit, with all tones `room` decibels below it: the smallest, the smallest without a can if
    /// that is another, and one with much more room. None of them lets the supply swing. If nothing is enough, the
    /// best that there is.
    pub fn filters(&self, rule: Rule, room: f64) -> Vec<Tried> {
        if self.goes_past(rule, room).is_some() {
            return Vec::new();
        }
        let away = self.away(rule, room);
        let all = self.sold();
        let setup = rule.bench();
        let find = |room: f64, allowed: &(dyn Fn(&Filter) -> bool + Sync)| {
            let allowed = |f: &&Filter| allowed(f);
            let good = |filter: &Filter| {
                let over = self.over_with(rule, filter, &setup);
                let steady = if over <= -room { self.safe(filter)? } else { return None };
                Some(Tried { filter: *filter, over, steady, away, is_enough: true })
            };
            all.par_iter().filter(allowed).find_map_first(good)
        };
        let Some(best) = find(room, &|_| true) else {
            // Nothing is enough. What helps the most without a swing, but no larger than it has to be.
            let mut own: Vec<(f64, &Filter)> = all.par_iter().map(|f| (self.over_with(rule, f, &setup), f)).collect();
            let least = own.iter().map(|o| o.0).fold(f64::MAX, f64::min);
            own.retain(|o| o.0 < least + 12.0);
            own.sort_by(|a, b| ((a.0 * 2.0).round() + a.1.area() / 100.0).total_cmp(&((b.0 * 2.0).round() + b.1.area() / 100.0)));
            let safe = |&(over, filter): &(f64, &Filter)| Some(Tried { filter: *filter, over, steady: self.safe(filter)?, away, is_enough: false });
            let found = own.par_iter().find_map_first(safe);
            let before = self.over_with(rule, &Filter::default(), &setup);
            return found.into_iter().filter(|f| f.over < before - 1.0).collect();
        };
        let mut out = vec![best];
        let has_can = |f: &Filter| [f.first, f.calms].iter().flatten().any(Group::is_can);
        if has_can(&out[0].filter) {
            out.extend(find(room, &|f| !has_can(f)));
        }
        out.extend(find(room + 10.0, &|_| true).filter(|f| f.filter != out[0].filter));
        out.dedup_by(|a, b| a.filter == b.filter);
        out
    }

    /// All that can be made of parts that are sold, the smallest first.
    fn sold(&self) -> Vec<Filter> {
        let volts = self.volts.abs();
        let amps = self.amps.abs() * volts / self.lowest.abs().max(0.1);
        let ceramic = |micro: f64| {
            // The smallest size that keeps at least a third of its value.
            let sizes = ["0603", "0805", "1206", "1210"].into_iter();
            let mut own = sizes.flat_map(|size| sold(size, 1.2 * volts)).filter(|s| (s.farads * 1e6 / micro - 1.0).abs() < 0.01);
            own.find(|s| s.make.left(volts) >= 1.0 / 3.0).map(|s| Group::ceramic(&s, volts, 1))
        };
        let firsts: Vec<Group> = [0.1, 0.47, 1.0, 2.2, 4.7, 10.0, 22.0].into_iter().filter_map(ceramic).collect();
        let more = |g: &Group| [2, 3].map(|count| Group { count, ..*g });
        let firsts = firsts.iter().copied().chain(firsts.iter().filter(|g| g.told > 0.9e-6).flat_map(more));
        let firsts: Vec<Option<Group>> = [None].into_iter().chain(firsts.map(Some)).collect();
        let coils = COILS.into_iter().filter_map(|l| Coil::new(l, amps, LOSES * self.lowest.abs() / amps.max(1e-3))).map(Some);
        let coils: Vec<Option<Coil>> = [None].into_iter().chain(coils).collect();
        let cans = CANS.into_iter().filter_map(|f| Group::can(f, volts));
        let with = |g: Group| {
            let of = move |ohms| Group { ohms: ohms + g.ohms, kind: Holds::WithResistor { ohms }, ..g };
            RESISTORS.into_iter().map(of)
        };
        let calms = [4.7, 10.0, 22.0].into_iter().filter_map(ceramic).flat_map(with);
        let calms: Vec<Option<Group>> = [None].into_iter().chain(cans.chain(calms).map(Some)).collect();
        // A choke only where what goes the same way in both wires is there at all, and has no other wire to take.
        let has_common = self.is_alone && self.senders.iter().any(|s| s.stray > 0.0);
        let chokes = CHOKES.into_iter().filter(|_| has_common).map(|l| Coil::choke(l, amps)).filter(|c| c.wide <= WIDEST).map(Some);
        let chokes: Vec<Option<Coil>> = [None].into_iter().chain(chokes).collect();
        let mut out = Vec::new();
        for &choke in &chokes {
            for &first in &firsts {
                for &coil in &coils {
                    // Without a coil there is nothing to calm but the cable, and one place for capacitors.
                    let calms = calms.iter().filter(|c| coil.is_some() || c.is_none() || first.is_none());
                    out.extend(calms.map(|&calms| Filter { choke, first, coil, calms }));
                }
            }
        }
        out.retain(|f| !f.is_empty());
        out.sort_by(|a, b| a.area().total_cmp(&b.area()));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::sender::{Flow, Sender};
    use super::super::Ports;
    use super::*;
    use crate::web::Web;
    use ecad_board::NetId;

    /// A converter from `volts` down to 5 V with ceramic capacitors that have so many farads left.
    fn down(volts: f64, amps: f64, farads: f64) -> Entry {
        let mut web = Web::default();
        let [plug, converter] = [0, 1].map(|p| web.place(p, NetId(1)));
        web.links.push((plug, Some(converter), Link::Series { ohms: 0.005, henries: 5e-9, farads: 0.0 }));
        web.links.push((converter, None, Link::Series { ohms: 0.003, henries: 1e-9, farads }));
        let (duty, hertz) = (5.0 / volts / 0.95, 500e3);
        let flow = Flow::Steps { amps, more: 0.3 * amps, duty };
        let watts = 5.0 * amps / 0.9;
        Entry {
            net: NetId(1),
            part: 0,
            volts,
            lowest: 0.8 * volts,
            amps: watts / volts,
            watts,
            is_alone: true,
            fastest: hertz,
            senders: vec![Sender::new(1, Some(hertz), 0.0, flow, volts, duty)],
            ports: Ports::of(&web, &[plug, converter]),
        }
    }

    /// The converter as what it is to its supply, a load that takes the same power at any voltage, behind a cable and a
    /// filter, step by step after a small push. Gives how far the voltage goes up and down at the end, against the push.
    fn swings(entry: &Entry, filter: &Filter, farads: f64, cable: (f64, f64)) -> f64 {
        let (first, coil, calms) = (filter.first, filter.coil.unwrap(), filter.calms);
        let own = |g: Option<Group>| g.map_or((1e-8, 1.0), |g| (g.farads * g.count as f64, g.ohms / g.count as f64));
        let ((c1, r1), (c3, r3)) = (own(first), own(calms));
        let volts = entry.lowest;
        // Currents of the cable and the coil, voltages of the capacitors: first, on the board, calming.
        let slopes = |x: [f64; 5]| {
            let [cabled, coiled, v1, v2, v3] = x;
            let outer = v1 + r1 * (cabled - coiled);
            let takes = entry.watts / v2.max(0.3 * volts);
            let calmed = if calms.is_some() { (v2 - v3) / r3 } else { 0.0 };
            [
                (volts - cable.0 * cabled - outer) / cable.1,
                (outer - coil.ohms * coiled - v2) / coil.henries,
                (cabled - coiled) / c1,
                (coiled - takes - calmed) / farads,
                calmed / c3,
            ]
        };
        let amps = entry.watts / volts;
        let still = volts - amps * (cable.0 + coil.ohms);
        let push = 0.02 * volts;
        let mut x = [amps, amps, volts - amps * cable.0, still + push, still];
        let step = 2e-9;
        let (mut low, mut high) = (f64::MAX, f64::MIN);
        const COUNT: usize = 1_500_000;
        for i in 0..COUNT {
            let add = |x: [f64; 5], d: [f64; 5], by: f64| std::array::from_fn(|k| x[k] + by * d[k]);
            let a = slopes(x);
            let b = slopes(add(x, a, step / 2.0));
            x = add(x, b, step);
            if i > COUNT * 9 / 10 {
                (low, high) = (low.min(x[3]), high.max(x[3]));
            }
        }
        (high - low) / push
    }

    /// Everything that is offered comes below its limit, and keeps still in a simulation that knows nothing of ohms.
    #[test]
    fn what_is_offered_is_quiet_and_keeps_still() {
        for (volts, amps, farads, rule) in [
            (12.0, 2.0, 5e-6, Rule::Car(5)),
            (12.0, 3.0, 5e-6, Rule::Home),
            (24.0, 1.0, 3e-6, Rule::Car(3)),
            (9.0, 5.0, 10e-6, Rule::Home),
        ] {
            let entry = down(volts, amps, farads);
            assert!(entry.over(rule, &Filter::default()) > 0.0);
            let start = std::time::Instant::now();
            let all = entry.filters(rule, 6.0);
            println!("{volts} V, {amps} A, {}: {:?}", rule.name().english(), start.elapsed());
            assert!(!all.is_empty());
            for t in &all {
                println!("{:.1} dB, {:.1} times, {:.0} mm²: {:?}", t.over, t.steady.times(), t.filter.area(), t.filter);
                assert!(t.over <= -6.0 && t.steady.is_safe());
                if t.filter.coil.is_some() {
                    for &cable in &CABLES {
                        let left = swings(&entry, &t.filter, farads, cable);
                        assert!(left < 0.1, "{left} of the push is left with {cable:?}");
                    }
                }
            }
        }
    }

    /// A large coil before small ceramic capacitors is quiet, and swings. The guard has to see that, the simulation
    /// shows that it is right, and none like it is offered.
    #[test]
    fn what_swings_is_never_offered() {
        let entry = down(9.0, 4.0, 4e-6);
        let coil = Coil::new(22e-6, 3.5, 1.0).unwrap();
        let bad = Filter { coil: Some(coil), ..Filter::default() };
        assert!(!entry.steady(&bad).is_safe(), "{:?}", entry.steady(&bad));
        assert!(swings(&entry, &bad, 4e-6, CABLES[1]) > 5.0);
        // With a can that calms it, it is well.
        let calm = Filter { calms: Group::can(470e-6, 9.0), ..bad };
        assert!(entry.steady(&calm).is_safe(), "{:?}", entry.steady(&calm));
        assert!(swings(&entry, &calm, 4e-6, CABLES[1]) < 0.1);
        // Far too much power for any filter here: rather none than one that swings.
        let mut tried = 0;
        for watts in [5.0, 21.0, 30.0, 100.0, 300.0, 1000.0] {
            let entry = Entry { watts, ..entry.clone() };
            for rule in Rule::ALL {
                for Tried { filter, .. } in entry.filters(rule, 6.0) {
                    assert!(entry.steady(&filter).is_safe());
                    // The best coil that somebody could buy, on each cable.
                    let Some(coil) = filter.coil else { continue };
                    let filter = Filter { coil: Some(Coil { ohms: LEAST + crate::stand::WIRE * coil.henries, ..coil }), ..filter };
                    for cable in CABLES {
                        let left = swings(&entry, &filter, 4e-6, cable);
                        assert!(left < 0.5, "{watts} W, {}: {left} of the push are left", filter.told().english());
                        tried += 1;
                    }
                }
            }
        }
        assert!(tried > 0);
    }
}
