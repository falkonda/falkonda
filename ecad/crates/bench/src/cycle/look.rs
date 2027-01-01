//! What the curves tell, held against what chips ask for.

use super::rules::{self, Rule};
use super::{About, DIP, Find, HAND, LEFT, Played, Scene, Supplied, Weight};
use crate::element::Does;
use crate::known::ChipKind;
use crate::note::{MOMENT, watts};
use crate::{Bench, State, amps, three};
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind, PadRef};

/// A part, and what its data sheet asks of its supply.
pub(super) struct Asked {
    part: u32,
    rule: &'static Rule,
    /// Its supply, and what that has at rest.
    supply: NetId,
    rest: f64,
    /// The net at the pin that resets it.
    pin: Option<NetId>,
    /// The supplies of two pins, if one has to come first, and if one may never be below the other.
    first: Option<[NetId; 2]>,
    above: Option<[NetId; 2]>,
}

impl Asked {
    pub fn nets(&self) -> impl Iterator<Item = NetId> + use<> {
        let pairs = self.first.into_iter().chain(self.above).flatten();
        [self.supply].into_iter().chain(self.pin).chain(pairs).collect::<Vec<_>>().into_iter()
    }

    /// From this voltage on it works. One that is made for several voltages needs less at a low one.
    fn works(&self) -> Option<f64> {
        self.rule.works.map(|v| v.min(0.9 * self.rest))
    }

    /// From when until when after it was unplugged its supply is too low to work, but not low enough to start
    /// anew. None if there is no such time, and an open end if it didn't end.
    fn between(&self, off: &Played) -> Option<(f64, Option<f64>)> {
        if self.rule.guards {
            return None;
        }
        let (from, to) = (off.moves[1], f64::INFINITY);
        let low = off.first_below(self.supply, self.works()?, 0.0, from, to)?;
        let by_supply = self.rule.clears.and_then(|(v, holds)| off.first_below(self.supply, v, holds, from, to));
        // A pin that is let go too early holds nothing, but its supply was off by then.
        let by_pin = self.rule.pin.as_ref().zip(self.pin).and_then(|(p, net)| off.first_below(net, p.low, p.after, from, to));
        if self.rule.clears.is_none() && self.pin.is_none() {
            return None;
        }
        let clear = [by_supply, by_pin].into_iter().flatten().min_by(f64::total_cmp);
        if clear.is_some_and(|c| c <= low) {
            return None;
        }
        Some((low - from, clear.map(|c| c - from)))
    }
}

/// A time as people say it.
pub(super) fn time(seconds: f64) -> String {
    match seconds {
        s if s >= 1.0 => format!("{} s", three(s)),
        s if s >= 1e-3 => format!("{} ms", three(s * 1e3)),
        s => format!("{} µs", three(s * 1e6)),
    }
}

/// A supply that falls below this part of its voltage has to come again.
const FALLS: f64 = 0.6;
const UP: f64 = 0.9;
/// So much energy in a jump is what the pins of a chip bear from a spark of 2 kV on a human (100 pF), in joules.
const SPARK: f64 = 2e-4;
/// A jump with less than this does nothing at all.
const NOTHING: f64 = 2e-6;
/// What is over sooner than this is the ringing of a cable, in seconds.
const RINGS: f64 = 2e-4;
/// A port of USB is made for so many farads at a plug, and says so as a charge at 5 V.
const USB: f64 = 1e-5;
/// A bit more is a matter of tolerance.
const ROOM: f64 = 1.3;
/// What flows for longer than this fills no capacitors, in seconds.
const SURGE: f64 = 3e-3;
/// What a port of USB gives while nothing counts yet, in amperes.
const IDLE: f64 = 0.1;
/// A chip is surely on from this part of its supply at the pin that resets it.
const HIGH: f64 = 0.75;
/// So soon should a supply be empty, in seconds.
const EMPTY: f64 = 0.1;
/// More than this in a resistor that only empties a supply is a waste, in watts.
const WASTE: f64 = 0.1;
/// Who plugs something in again waits for some seconds at most.
const LONG: f64 = 3.0;
/// Breaks that are shorter than this don't happen at a plug, in seconds.
const SHORT: f64 = 0.02;

impl Bench<'_> {
    /// The parts of the board whose demands are known.
    pub(super) fn asked(&self, rest: &State) -> Vec<Asked> {
        let view = self.view();
        let at = |net: NetId| rest.volts[net.0 as usize];
        let mut out = Vec::new();
        for part in 0..view.roles.parts.len() as u32 {
            if view.is_absent(part) || !matches!(view.part_kind(part), Kind::Chip | Kind::Connector) {
                continue;
            }
            let Some(rule) = rules::of(&view.names(part)) else { continue };
            let pin = |name: &str| {
                let is_it = |r: &PadRef| {
                    let own = view.pin(*r);
                    own == name || own.strip_prefix(name).is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '_'))
                };
                let net = view.net(view.pads(part).find(|r| is_it(r) && view.kind(*r) != NetKind::Ground)?);
                (net != NetId::NONE).then_some(net)
            };
            let pair = |names: Option<(&str, &str)>| {
                let (a, b) = names?;
                let (a, b) = (pin(a)?, pin(b)?);
                (self.rails.of(a) != self.rails.of(b) && at(a) > 0.5 && at(b) > 0.5).then_some([a, b])
            };
            // The one with the lowest voltage that is still enough for it.
            let fed = self.fed_by(part).into_iter().filter(|n| at(*n) > 0.8 * rule.works.unwrap_or(1.0).min(3.0));
            let Some(supply) = fed.min_by(|a, b| at(*a).total_cmp(&at(*b))) else { continue };
            let reset = rule.pin.as_ref().and_then(|p| p.names.iter().find_map(|n| pin(n)));
            out.push(Asked {
                part,
                rule,
                supply,
                rest: at(supply),
                pin: reset.filter(|n| self.rails.of(*n) != self.rails.of(supply)).or(reset),
                first: pair(rule.first),
                above: pair(rule.above),
            });
        }
        out
    }

    /// Processors and chips with a program of which nothing is known here.
    pub(super) fn not_asked(&self) -> Vec<u32> {
        let view = self.view();
        let is_one = |p: &u32| {
            view.known(*p).is_some_and(|k| k.kind == ChipKind::Program) && !view.is_absent(*p) && rules::of(&view.names(*p)).is_none()
        };
        (0..view.roles.parts.len() as u32).filter(is_one).collect()
    }

    /// For how long it should be unplugged, so that most chips are caught between too little to work and too
    /// much to start anew.
    pub(super) fn worst_gap(&self, off: &Played, asked: &[Asked]) -> Option<f64> {
        let spans = asked.iter().filter_map(|a| a.between(off));
        let spans: Vec<(f64, f64)> = spans.map(|(a, b)| (a.max(HAND.0), b.unwrap_or(LEFT).min(HAND.1))).filter(|s| s.1 > s.0).collect();
        let tries = spans.iter().map(|s| (s.0 * s.1).sqrt().min(s.0 + 1.0));
        let hit = |t: f64| spans.iter().filter(|s| s.0 < t && t < s.1).count();
        tries.max_by(|a, b| hit(*a).cmp(&hit(*b)).then(b.total_cmp(a)))
    }

    /// The capacitors between a supply and ground, in farads, with all that is joined to it.
    fn farads_at(&self, net: NetId) -> f64 {
        let view = self.view();
        let rail = self.rails.of(net);
        let is_on = |end: crate::End| end.net(&view).is_some_and(|n| self.rails.of(n) == rail);
        let is_low = |end: crate::End| end.net(&view).is_none_or(|n| view.roles.kind(n) == NetKind::Ground);
        let own = self.elements.iter().filter_map(|e| match e.does {
            Does::Capacitor { farads } if is_on(e.ends[0]) && is_low(e.ends[1]) || is_on(e.ends[1]) && is_low(e.ends[0]) => Some(farads),
            _ => None,
        });
        own.sum()
    }

    /// The resistor that empties a supply soon enough, in words.
    fn empties(&self, net: NetId, rest: f64, to: f64) -> String {
        let name = self.view().net_name(net);
        let farads = self.farads_at(net);
        if farads <= 0.0 {
            return format!("A reset chip, or a regulator that empties its output, brings {name} down.");
        }
        let ohms = EMPTY / (farads * (rest / to).ln());
        let ohms = round_down(ohms);
        let heat = rest * rest / ohms;
        match heat > WASTE {
            true => format!("A regulator that empties its output when it is off brings {name} down at once. A resistor for its {} µF would take {} all the time.", three(farads * 1e6), watts(heat)),
            false => format!("A resistor of {}Ω from {name} to ground empties its {} µF in {} and takes {}.", ohm(ohms), three(farads * 1e6), time(EMPTY), watts(heat)),
        }
    }

    /// A line for each supply.
    pub(super) fn supplied(&self, played: &[Played], rest: &State) -> Vec<Supplied> {
        let of = |scene: Scene| played.iter().find(|p| p.scene == scene);
        let supplies = self.supplies(rest);
        let mut out: Vec<Supplied> = supplies
            .iter()
            .filter(|s| s.volts > 0.3)
            .map(|s| {
                let (net, rest) = (s.net, s.volts);
                let quick = of(Scene::Quick);
                let peak = of(Scene::Cable).or(quick).map_or(rest, |p| p.part(net, 0.0, f64::INFINITY).map(|x| x.1).fold(0.0, f64::max));
                let dip = of(Scene::Dip).map_or(rest, |p| p.part(net, p.moves[1], p.moves[2] + 1e-3).map(|x| x.1).fold(rest, f64::min));
                let empty = of(Scene::Off).and_then(|p| Some(p.first_below(net, 0.5, 0.0, p.moves[1], f64::INFINITY)? - p.moves[1]));
                Supplied { net, rest, up: quick.and_then(|p| p.stays_above(net, UP * rest, 0.0, f64::INFINITY)), peak, dip, empty }
            })
            .collect();
        out.sort_by(|a, b| a.up.unwrap_or(f64::INFINITY).total_cmp(&b.up.unwrap_or(f64::INFINITY)));
        out
    }

    /// Everything that the curves tell.
    pub(super) fn look(&self, played: &[Played], asked: &[Asked], rest: &State, fine: &mut Vec<String>) -> Vec<Find> {
        let mut out = self.over_limits(played, rest, fine);
        out.extend(self.currents(played, rest, fine));
        out.extend(self.comings(played, rest, fine));
        out.extend(self.orders(played, asked, fine));
        out.extend(self.early(played, asked, fine));
        for f in self.stuck(played, asked, fine) {
            // One reset chip is the cure for both.
            let is_same = |e: &&mut Find| e.about == About::Early && e.scenes == [Scene::Slow] && e.part == f.part;
            match out.iter_mut().find(is_same) {
                Some(e) => {
                    let text = format!("{} {}", f.text, e.text);
                    let scenes = [&e.scenes[..], &f.scenes].concat();
                    *e = Find { text, scenes, ..f };
                }
                None => out.push(f),
            }
        }
        out
    }

    /// More volts than a part is made for.
    fn over_limits(&self, played: &[Played], rest: &State, fine: &mut Vec<String>) -> Vec<Find> {
        let view = self.view();
        let mut out = Vec::new();
        let mut looked = 0;
        for s in self.supplies(rest) {
            let Some((part, limit)) = self.weakest(s.net).filter(|w| s.volts > 0.3 && s.volts < w.1) else { continue };
            looked += 1;
            let peak = |p: &Played| p.part(s.net, 0.0, p.first_end()).map(|x| x.1).fold(0.0, f64::max);
            let over: Vec<(Scene, f64)> = played.iter().filter(|p| p.moves.len() == 1).map(|p| (p.scene, peak(p))).filter(|x| x.1 > MOMENT * limit).collect();
            let Some(worst) = over.iter().map(|x| x.1).max_by(f64::total_cmp) else { continue };
            let name = view.net_name(s.net);
            let is_usb = self.inputs.iter().any(|i| self.rails.of(i.net) == self.rails.of(s.net) && i.part.is_some_and(|p| view.about(p).contains("USB")));
            let cure = match is_usb {
                true => "0.47 Ω in series right after the connector and 4.7 µF behind it take the jump away.".to_owned(),
                false => format!("A capacitor with some resistance of its own, no ceramic one, at the plug: 5 times the {} µF that are there. Or a diode for surges that lets go below {} V.", three(self.farads_at(s.net) * 1e6), three(limit)),
            };
            // What a tiny capacitor holds does no harm to most chips.
            let energy = 0.5 * self.farads_at(s.net) * (worst * worst - limit * limit);
            if energy < NOTHING {
                continue;
            }
            let is_small = energy < 0.25 * SPARK;
            // How a regulator answers is known only roughly, unlike the ringing of a cable.
            let is_made = self.elements.iter().any(|e| matches!(e.does, Does::Linear { .. } | Does::Switching { .. }) && e.ends[1..].iter().step_by(2).any(|end| end.net(&view).is_some_and(|n| self.rails.of(n) == self.rails.of(s.net))));
            out.push(Find {
                weight: if is_small || is_made { Weight::Look } else { Weight::Bad },
                about: About::Jump,
                scenes: over.iter().map(|x| x.0).collect(),
                part: Some(part),
                net: Some(s.net),
                beside: None,
                text: format!(
                    "{name} jumps to {} V, and {} is made for {} V.{}",
                    three(worst), view.name(part), three(limit),
                    if is_made { " Its regulator is known only roughly, so measure it.".to_owned() } else if is_small { format!(" There are only {} µJ in it, which most chips bear.", three(energy * 1e6)) } else { String::new() }
                ),
                cure,
                source: "",
            });
        }
        if out.is_empty() && looked > 0 {
            fine.push(format!("No supply jumps above what its parts bear, as far as that is known ({looked} looked at)."));
        }
        out
    }

    /// What flows at the plug in the first moment.
    fn currents(&self, played: &[Played], rest: &State, fine: &mut Vec<String>) -> Vec<Find> {
        let view = self.view();
        let mut out = Vec::new();
        let Some(quick) = played.iter().find(|p| p.scene == Scene::Quick) else { return out };
        for (&i, flows) in &quick.amps {
            let input = &self.inputs[i];
            let called = input.part.map_or_else(|| view.net_name(input.net).to_owned(), |p| view.name(p));
            let usual = -rest.amps[input.element][0];
            let peak = flows.iter().copied().fold(0.0, f64::max);
            // All that comes in at once above what the board takes anyway, as the test of USB counts it: until the
            // current is gone for the first time.
            let above = |a: f64| (a - usual.max(IDLE)).max(0.0);
            let (mut charge, mut own, mut since) = (0.0f64, 0.0, 0.0);
            for (k, t) in quick.times.windows(2).enumerate() {
                if above(flows[k]) <= 0.0 {
                    (own, since) = (0.0, t[0]);
                }
                if t[1] - since < SURGE {
                    own += (t[1] - t[0]) * (above(flows[k]) + above(flows[k + 1])) / 2.0;
                    charge = charge.max(own);
                }
            }
            let farads = charge / input.volts.abs().max(1.0);
            let is_usb = input.part.is_some_and(|p| view.about(p).contains("USB"));
            if is_usb && farads > ROOM * USB {
                out.push(Find {
                    weight: Weight::Look,
                    about: About::Current,
                    scenes: vec![Scene::Quick],
                    part: input.part,
                    net: Some(input.net),
                    beside: None,
                    text: format!(
                        "{called} takes {} in the first moment, as much as {} µF. USB allows 10 µF, and a weak port lets its other devices drop out.",
                        amps(peak), three(farads * 1e6)
                    ),
                    cure: "A load switch with a slow start behind the plug, and not more than 10 µF before it.".into(),
                    source: "USB 2.0, 7.2.4.1",
                });
            } else if farads > 5e-7 || peak > 2.0 * usual.max(IDLE) {
                let much = if farads > 5e-7 { format!(", as much as {} µF take", three(farads * 1e6)) } else { String::new() };
                fine.push(format!("The current at {called} jumps to {} for a moment{much}.", amps(peak)));
            }
        }
        out
    }

    /// Supplies that never come, or come several times.
    fn comings(&self, played: &[Played], rest: &State, fine: &mut Vec<String>) -> Vec<Find> {
        let view = self.view();
        let mut out: Vec<Find> = Vec::new();
        for s in self.supplies(rest).iter().filter(|s| s.volts > 0.5) {
            let name = view.net_name(s.net);
            let (mut never, mut late) = (Vec::new(), 0);
            let mut again: Vec<(Scene, usize)> = Vec::new();
            for p in played.iter().filter(|p| !matches!(p.scene, Scene::Off)) {
                // In a break it may fall, but has to come back.
                let from = match p.scene {
                    Scene::Dip | Scene::Back => p.moves[2],
                    _ => 0.0,
                };
                let end = p.times.last().copied().unwrap_or(0.0);
                let (mut ups, mut is_up, mut fell) = (0, false, None::<f64>);
                for (t, v) in p.part(s.net, from, end) {
                    if v >= UP * s.volts && !is_up {
                        (is_up, ups, fell) = (true, ups + 1, None);
                    } else if is_up && v < FALLS * s.volts {
                        let since = *fell.get_or_insert(t);
                        if t - since > RINGS {
                            is_up = false;
                        }
                    } else if is_up {
                        fell = None;
                    }
                }
                let last = p.part(s.net, 0.98 * end, end).map(|x| x.1).fold(0.0, f64::max);
                let before = p.part(s.net, 0.85 * end, 0.9 * end).map(|x| x.1).fold(0.0, f64::max);
                // What still rises at the end only needs longer than was looked.
                if last > before + 0.01 * s.volts && last < 0.8 * s.volts {
                    late += 1;
                    continue;
                }
                if last < 0.8 * s.volts {
                    never.push(p.scene);
                } else if ups > 1 {
                    again.push((p.scene, ups));
                }
            }
            let mut add = |weight, scenes: Vec<Scene>, text: String, cure: &str| {
                out.push(Find { weight, about: About::Supply, scenes, part: None, net: Some(s.net), beside: None, text, cure: cure.into(), source: "" });
            };
            // What doesn't come at all is no matter of how it is switched on.
            if !never.is_empty() && never.len() + late < played.len().saturating_sub(1) {
                add(Weight::Bad, never, format!("{name} doesn't come up."), "Let its regulator start only once its input is there, with a divider at its enable pin.");
            }
            if let Some(most) = again.iter().map(|a| a.1).max() {
                let scenes: Vec<Scene> = again.iter().map(|a| a.0).collect();
                let weight = if scenes.iter().all(|s| *s == Scene::Slow) { Weight::Look } else { Weight::Bad };
                add(weight, scenes, format!("{name} comes up {most} times before it stays: what starts on it pulls its input down again."), "A divider at the enable pin with some hysteresis, and more capacitors at the input.");
            }
        }
        if out.is_empty() {
            fine.push("Every supply comes up once and stays, also with a slow supply and a long cable.".into());
        }
        out
    }

    /// Which supply comes first, and how fast.
    fn orders(&self, played: &[Played], asked: &[Asked], fine: &mut Vec<String>) -> Vec<Find> {
        let view = self.view();
        let mut out = Vec::new();
        let ons: Vec<&Played> = played.iter().filter(|p| p.moves.len() == 1).collect();
        for a in asked {
            let who = view.name(a.part);
            let name = |n: NetId| view.net_name(n);
            let mut is_fine = a.rule.rise.is_some() || a.first.is_some() || a.above.is_some();
            if let (Some(rise), Some(works)) = (a.rule.rise, a.works()) {
                let took = |p: &Played| Some((p.scene, p.stays_above(a.supply, works, 0.0, p.first_end())? - p.first_above(a.supply, rise.from, 0.0, p.first_end())?));
                let wrong: Vec<(Scene, f64)> = ons.iter().filter_map(|p| took(p)).filter(|t| t.1 > rise.most).collect();
                if let Some(worst) = wrong.iter().max_by(|x, y| x.1.total_cmp(&y.1)) {
                    is_fine = false;
                    let is_slow = wrong.iter().all(|w| w.0 == Scene::Slow);
                    out.push(Find {
                        weight: if a.rule.told || is_slow { Weight::Look } else { Weight::Bad },
                        about: About::Order,
                        scenes: wrong.iter().map(|w| w.0).collect(),
                        part: Some(a.part),
                        net: Some(a.supply),
                        beside: None,
                        text: format!(
                            "{} takes {} to rise to {} V, and {who} asks for {} at most. Its own reset doesn't work then.",
                            name(a.supply), time(worst.1), three(works), time(rise.most)
                        ),
                        cure: match a.rule.told {
                            true => "The program has to set it up by commands, as the usual libraries do, and wait some 50 ms first.".into(),
                            false => "A regulator or a load switch in front of it that starts only once its input is there.".into(),
                        },
                        source: a.rule.source,
                    });
                }
            }
            if let Some([first, second]) = a.first {
                let up = |p: &Played, n: NetId| {
                    let end = p.part(n, 0.0, f64::INFINITY).last().map_or(0.0, |x| x.1);
                    p.stays_above(n, UP * end, 0.0, f64::INFINITY)
                };
                let wrong: Vec<Scene> = ons.iter().filter(|p| up(p, first) > up(p, second).map(|t| t + 1e-5)).map(|p| p.scene).collect();
                if !wrong.is_empty() {
                    is_fine = false;
                    out.push(Find {
                        weight: Weight::Bad,
                        about: About::Order,
                        scenes: wrong,
                        part: Some(a.part),
                        net: Some(second),
                        beside: Some(first),
                        text: format!("{} comes before {}, and {who} needs them the other way round.", name(second), name(first)),
                        cure: format!("Switch the regulator of {} on by {}, or by its power-good pin.", name(second), name(first)),
                        source: a.rule.source,
                    });
                }
            }
            if let Some([high, low]) = a.above {
                let over = |p: &Played| {
                    let both = p.part(high, 0.0, f64::INFINITY).zip(p.part(low, 0.0, f64::INFINITY));
                    both.map(|(h, l)| l.1 - h.1).fold(0.0, f64::max)
                };
                let wrong: Vec<(Scene, f64)> = played.iter().map(|p| (p.scene, over(p))).filter(|x| x.1 > 0.3).collect();
                if let Some(worst) = wrong.iter().max_by(|x, y| x.1.total_cmp(&y.1)) {
                    is_fine = false;
                    out.push(Find {
                        weight: Weight::Bad,
                        about: About::Order,
                        scenes: wrong.iter().map(|w| w.0).collect(),
                        part: Some(a.part),
                        net: Some(high),
                        beside: Some(low),
                        text: format!("{} is up to {} V below {}, and {who} never allows that.", name(high), three(worst.1), name(low)),
                        cure: format!("Let {} come first and go last: more capacitors at it, and the regulator of {} switched on by it.", name(high), name(low)),
                        source: a.rule.source,
                    });
                }
            }
            if is_fine {
                fine.push(format!("{who} gets its supply as fast and in the order that it asks for."));
            }
        }
        out
    }

    /// Chips that are let go before their supply is there.
    fn early(&self, played: &[Played], asked: &[Asked], fine: &mut Vec<String>) -> Vec<Find> {
        let view = self.view();
        let mut out = Vec::new();
        for a in asked {
            let (Some(reset), Some(net), Some(works)) = (&a.rule.pin, a.pin, a.works()) else { continue };
            let ahead = |p: &&Played, volts: f64| {
                let good = p.stays_above(a.supply, works, 0.0, p.first_end())? + reset.after;
                let up = p.first_above(net, volts, 0.0, p.first_end())?;
                (up < good).then_some((p.scene, good - up))
            };
            let ons = || played.iter().filter(|p| p.moves.len() == 1);
            let surely: Vec<(Scene, f64)> = ons().filter_map(|p| ahead(&p, HIGH * works)).collect();
            let maybe: Vec<(Scene, f64)> = ons().filter(|p| p.scene != Scene::Slow).filter_map(|p| ahead(&p, reset.low)).collect();
            let (who, pin) = (view.name(a.part), view.net_name(net));
            let is_slow = surely.iter().all(|s| s.0 == Scene::Slow);
            let (wrong, weight, text) = if let Some(worst) = surely.iter().max_by(|x, y| x.1.total_cmp(&y.1)) {
                let weight = if is_slow { Weight::Look } else { Weight::Bad };
                let worst = surely.iter().filter(|s| s.0 != Scene::Slow).max_by(|x, y| x.1.total_cmp(&y.1)).unwrap_or(worst);
                let pin = if is_slow { format!("With a supply that comes up slowly, {pin}") } else { pin.to_owned() };
                let text = format!("{pin} is high {} before {} has the {} V that {who} needs, so it starts with too little.", time(worst.1), view.net_name(a.supply), three(works));
                (surely, weight, text)
            } else if let Some(worst) = maybe.iter().max_by(|x, y| x.1.total_cmp(&y.1)) {
                let text = format!("{pin} leaves the {} V that hold {who} in reset {} before its supply is there. Most start even so, but its maker doesn't promise it.", three(reset.low), time(worst.1));
                (maybe, Weight::Look, text)
            } else {
                fine.push(format!("{who} is held in reset until its supply is there."));
                continue;
            };
            out.push(Find {
                weight,
                about: About::Early,
                scenes: wrong.iter().map(|w| w.0).collect(),
                part: Some(a.part),
                net: Some(net),
                beside: (net != a.supply).then_some(a.supply),
                text,
                cure: match is_slow && weight == Weight::Look && wrong.iter().any(|w| w.0 == Scene::Slow) {
                    true => format!("If its supply can come slowly, as from the sun or an empty battery: a reset chip for some {} V at {pin}.", three(works)),
                    false => format!("10 kΩ from its supply to {pin} and 1 µF from there to ground."),
                },
                source: a.rule.source,
            });
        }
        out
    }

    /// Chips that don't start anew after a short break.
    fn stuck(&self, played: &[Played], asked: &[Asked], fine: &mut Vec<String>) -> Vec<Find> {
        let view = self.view();
        let mut out = Vec::new();
        let Some(off) = played.iter().find(|p| p.scene == Scene::Off) else { return out };
        let dip = played.iter().find(|p| p.scene == Scene::Dip);
        for a in asked {
            let who = view.name(a.part);
            if a.rule.guards {
                fine.push(format!("{who} holds itself in reset whenever its supply is too low."));
                continue;
            }
            let Some(works) = a.works() else { continue };
            let Some((low, clear)) = a.between(off).filter(|(low, clear)| clear.is_none_or(|c| c - low > SHORT && c > HAND.0)) else {
                if a.rule.clears.is_some() || a.pin.is_some() {
                    fine.push(format!("{who} starts anew after each break that a hand can make."));
                }
                continue;
            };
            let name = view.net_name(a.supply);
            let (what, limit, net) = match (&a.rule.clears, &a.rule.pin, a.pin) {
                (_, Some(p), Some(net)) => (format!("{} at {}", three(p.low), view.net_name(net)), p.low, net),
                (Some((v, _)), ..) => (format!("{} V at {name}", three(*v)), *v, a.supply),
                _ => continue,
            };
            let what = if what.contains(" V at") { what } else { what.replacen(" at", " V at", 1) };
            // Whether the break of 10 ms ends just there.
            let least = dip.map(|p| p.part(a.supply, p.moves[1], p.moves[2]).map(|x| x.1).fold(f64::INFINITY, f64::min));
            let mut scenes = vec![Scene::Back];
            if least.is_some_and(|v| v < works) && low < DIP {
                scenes.insert(0, Scene::Dip);
            }
            let until = clear.map_or(format!("more than {}", time(LEFT)), |c| format!("some {}", time(c)));
            let text = format!(
                "From {} to {until} after it is unplugged, {who} has too little to work, but too much to start anew: it needs less than {what} \
                 for that. Plugged in again in that time it may hang{}.",
                time(low),
                if a.rule.told { " or show nonsense" } else { "" }
            );
            let hangs = !a.rule.told && !a.rule.fuse && a.rule.pin.is_none();
            let mut cure = match (a.rule.told, a.rule.fuse) {
                (true, _) => "The program should set it up by commands at each start, as the usual libraries do. ".to_owned(),
                (_, true) => "Switch its brown-out reset on, a fuse that is off in new chips. ".to_owned(),
                _ => String::new(),
            };
            cure += &match a.rule.pin.is_some() {
                true => format!("A reset chip for some {} V at {}, or a diode from there to {name}, so that it falls with its supply. ", three(works), view.net_name(net)),
                false => String::new(),
            };
            if a.rule.pin.is_none() {
                cure += &self.empties(a.supply, a.rest, limit);
            }
            out.push(Find {
                weight: if hangs && clear.is_none_or(|c| c > LONG) { Weight::Bad } else { Weight::Look },
                about: About::Stuck,
                scenes,
                part: Some(a.part),
                net: Some(net),
                beside: (net != a.supply).then_some(a.supply),
                text,
                cure: cure.trim_end().to_owned(),
                source: a.rule.source,
            });
        }
        out
    }
}

/// The next value of a resistor that is sold everywhere and not above this one.
fn round_down(ohms: f64) -> f64 {
    let ten = 10f64.powf(ohms.log10().floor());
    let steps = [1.0, 1.2, 1.5, 1.8, 2.2, 2.7, 3.3, 3.9, 4.7, 5.6, 6.8, 8.2];
    steps.into_iter().rev().find(|s| s * ten <= ohms * 1.001).unwrap_or(1.0) * ten
}

/// `330`, `4.7 k`.
fn ohm(ohms: f64) -> String {
    match ohms >= 1e3 {
        true => format!("{} k", three(ohms * 1e-3)),
        false => format!("{} ", three(ohms)),
    }
}

