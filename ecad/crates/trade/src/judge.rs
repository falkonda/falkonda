//! Whether a stand-in does on this board, thing by thing: what it needs and bears, against what the board gives.

use crate::given::{Given, Pad};
use ecad_instead::{Limits, Original, StandIn, Topic, Unit, Way, Wire, written};

/// What a difference means on this board.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Weight {
    Fine,
    /// Nobody knows, or there is little to spare: a person should look.
    Look,
    /// It would not work, or not last.
    Bad,
}

/// One thing in which a stand-in differs, or that is close on this board.
#[derive(Clone, PartialEq, Debug)]
pub struct Verdict {
    pub topic: Topic,
    pub weight: Weight,
    /// `starts at 1.2 V instead of 0.9 V: your board has 3.3 V, fine`.
    pub text: String,
}

/// Another part that changes with it.
#[derive(Clone, PartialEq, Debug)]
pub struct Change {
    pub reference: String,
    pub from: String,
    pub to: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Judged {
    pub verdicts: Vec<Verdict>,
    pub change: Option<Change>,
}

impl Judged {
    pub fn worst(&self) -> Weight {
        self.verdicts.iter().map(|v| v.weight).max().unwrap_or(Weight::Fine)
    }
}

/// What a voltage may be over or under a limit before it counts, as no supply is exact.
const EXACT: f64 = 1.005;
/// From this share of a limit on, little is left.
const CLOSE: f64 = 0.9;
/// What a simple regulator loses, where nobody tells it.
const SIMPLE_DROP: f64 = 1.5;
/// A pin to switch a chip on often bears no more than this, in volts, whatever its supply may have.
const SWITCH_BEARS: f64 = 5.5;

fn volts(v: f64) -> String {
    written((v * 1000.0).round() / 1000.0, Unit::Volt)
}

fn amps(v: f64) -> String {
    written(v, Unit::Amp)
}

struct Judge<'a> {
    given: &'a Given,
    new: &'a StandIn,
    out: Judged,
}

/// Judges all in which they differ, and what comes close to a limit although both are alike.
pub fn judge(given: &Given, original: &Original, new: &StandIn) -> Judged {
    let old = original.limits();
    let mut j = Judge { given, new, out: Judged::default() };
    let is_single = original.is_single();
    if is_single {
        j.single(original);
    } else {
        j.supply(original);
        j.gives();
        j.drop(original);
        j.starts();
        j.levels();
        j.feedback(&old, &original.name);
    }
    let done: Vec<Topic> = j.out.verdicts.iter().map(|v| v.topic).collect();
    for note in new.notes.iter().filter(|n| !done.contains(&n.topic) || matches!(n.topic, Topic::Other | Topic::Pins)) {
        let weight = if note.is_less { Weight::Look } else { Weight::Fine };
        j.out.verdicts.push(Verdict { topic: note.topic, weight, text: note.text.clone() });
    }
    j.out.verdicts.sort_by_key(|v| std::cmp::Reverse(v.weight));
    j.out
}

impl Judge<'_> {
    /// Tells something if it differs, or if it matters here. `own` is how to say it if both are alike.
    fn say(&mut self, topic: Topic, weight: Weight, own: String, here: String) {
        let mut noted = self.new.notes.iter().filter(|n| n.topic == topic).map(|n| n.text.clone());
        let text = match noted.next() {
            Some(first) => noted.fold(first, |a, b| format!("{a}, {b}")),
            None if weight == Weight::Fine => return,
            None => own,
        };
        let end = if weight == Weight::Fine { ", fine" } else { "" };
        self.out.verdicts.push(Verdict { topic, weight, text: format!("{text}: {here}{end}") });
    }

    /// What its pins with this meaning will be on.
    fn pins(&self, means: &[&str]) -> Vec<(&Wire, &Pad)> {
        let of = self.new.wires.iter().filter(|w| means.contains(&&*w.means()));
        of.filter_map(|w| Some((w, self.given.pads.get(w.to.as_ref()?)?))).collect()
    }

    /// The same as a voltage against its ground, state by state.
    fn against_ground(&self, pad: &Pad) -> Vec<f64> {
        let ground = self.pins(&["GND"]).first().map(|(_, p)| p.volts.clone()).unwrap_or_default();
        pad.volts.iter().enumerate().map(|(i, v)| (v - ground.get(i).unwrap_or(&0.0)).abs()).collect()
    }

    fn supply(&mut self, original: &Original) {
        let pins = self.pins(&["IN", "VCC", "VDDIO", "VIO", "VCCIO", "VL"]);
        let all: Vec<Vec<f64>> = pins.iter().map(|(_, p)| self.against_ground(p)).filter(|v| !v.is_empty()).collect();
        let high = all.iter().flatten().copied().fold(0.0, f64::max);
        // Supplies of the pins may be lower than that of the chip, which its figures are of.
        let low = |from: usize, to: usize| {
            let of = |v: &Vec<f64>| v.iter().skip(from).take(to).copied().fold(f64::INFINITY, f64::min);
            all.iter().map(of).filter(|v| v.is_finite()).fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))))
        };
        let limit = self.new.limits.get(Topic::Supply);
        let range = limit.map_or("nobody says what supply it bears".to_owned(), |l| match (l.least, l.most) {
            (Some(a), Some(b)) => format!("takes {} to {}", volts(a), volts(b)),
            (Some(a), None) => format!("takes {} and more", volts(a)),
            (_, Some(b)) => format!("takes up to {}", volts(b)),
            _ => String::new(),
        });
        let Some(usual) = low(0, 2).filter(|_| high > 0.05) else {
            return self.say(Topic::Supply, Weight::Look, range, "nobody knows what your board gives it".into());
        };
        let Some(limit) = limit else {
            let here = format!("your board gives it {}", volts(high));
            // Two of one family, or both without a word about it.
            let weight = if self.new.is_family && original.limits().get(Topic::Supply).is_none() { Weight::Fine } else { Weight::Look };
            return self.say(Topic::Supply, weight, range, here);
        };
        let empty = low(2, 9).unwrap_or(usual);
        let (weight, here) = if limit.most.is_some_and(|m| high > m * EXACT) {
            (Weight::Bad, format!("your board gives it {}", volts(high)))
        } else if limit.least.is_some_and(|l| usual < l / EXACT) {
            (Weight::Bad, format!("your board gives it only {}", volts(usual)))
        } else if limit.least.is_some_and(|l| empty < l / EXACT) {
            (Weight::Look, format!("your board gives it only {} when its battery is empty", volts(empty)))
        } else if limit.most.is_some_and(|m| high > m * 0.96) {
            (Weight::Look, format!("your board gives it {}, which leaves next to nothing", volts(high)))
        } else if limit.most.is_none() && !self.new.is_family {
            (Weight::Look, format!("your board gives it {}", volts(high)))
        } else {
            (Weight::Fine, format!("your board has {}", volts(high)))
        };
        self.say(Topic::Supply, weight, range, here);
    }

    fn gives(&mut self) {
        let own = self.new.limits.most(Topic::Gives);
        let words = own.map_or("nobody says how much it gives".to_owned(), |a| format!("gives {}", amps(a)));
        let outs = self.pins(&["OUT"]);
        let through: f64 = outs.iter().map(|(_, p)| p.amps).sum();
        let makes = self.given.makes.map(|m| m.1).or(Some(through).filter(|a| *a > 1e-5));
        let Some(takes) = makes else {
            if own.is_none() || self.new.notes.iter().any(|n| n.topic == Topic::Gives) {
                self.say(Topic::Gives, Weight::Look, words, "nobody knows how much your board takes".into());
            }
            return;
        };
        let has_plug = outs.iter().any(|(_, p)| p.is_rough);
        let here = format!("your board takes {}", amps(takes));
        let Some(own) = own else {
            return self.say(Topic::Gives, Weight::Look, words, here);
        };
        let plug = if has_plug { ", and what you plug in comes on top" } else { "" };
        let is_less = self.new.notes.iter().any(|n| n.topic == Topic::Gives && n.is_less);
        let weight = match takes / own {
            s if s > 1.0 => Weight::Bad,
            s if s > CLOSE || has_plug && is_less => Weight::Look,
            _ => Weight::Fine,
        };
        self.say(Topic::Gives, weight, words, format!("{here}{}", if weight == Weight::Look { plug } else { "" }));
    }

    fn drop(&mut self, original: &Original) {
        if !original.does("linear regulator") {
            return;
        }
        let own = self.new.limits.most(Topic::Drop);
        let words = own.map_or("nobody says how much voltage it loses".to_owned(), |d| format!("loses {}", volts(d)));
        let Some((_, takes, above)) = self.given.makes.filter(|m| m.2.is_finite()) else {
            return self.say(Topic::Drop, if own.is_none() { Weight::Fine } else { Weight::Look }, words, "nobody knows what your board leaves it".into());
        };
        let here = format!("your board leaves it {}", volts(above.max(0.0)));
        let Some(own) = own else {
            let weight = if above < SIMPLE_DROP { Weight::Look } else { Weight::Fine };
            return self.say(Topic::Drop, weight, words, here);
        };
        // With less current it loses less, but not less than in proportion.
        let share = self.new.limits.most(Topic::Gives).map_or(1.0, |most| (takes / most).clamp(0.0, 1.0));
        let weight = match above {
            a if a >= own => Weight::Fine,
            a if a >= own * share => Weight::Look,
            _ => Weight::Bad,
        };
        self.say(Topic::Drop, weight, words, here);
    }

    /// The pin that switches it on.
    fn starts(&mut self) {
        let pins = self.pins(&["EN"]);
        let Some((wire, pad)) = pins.first().map(|(w, p)| (w.name.replace(['{', '}'], ""), (*p).clone())) else { return };
        let pad = &pad;
        let limits = &self.new.limits;
        let (starts, stops) = (limits.least(Topic::Starts), limits.most(Topic::Stops));
        let own = starts.map_or("nobody says from what voltage on it starts".to_owned(), |v| format!("starts at {}", volts(v)));
        let all = self.against_ground(pad);
        let usual = all.iter().take(2).copied().fold(f64::INFINITY, f64::min);
        // What a program switches is off in the simulation.
        let level = match (&pad.driver, usual) {
            (Some((chip, v)), _) => Some((*v, format!("{chip} gives it {}", volts(*v)))),
            (None, v) if v.is_finite() && v > 0.3 => Some((v, format!("your board has {}", volts(v)))),
            _ => None,
        };
        let bears = all.iter().copied().fold(0.0, f64::max);
        let supply = self.pins(&["IN"]).first().map(|(_, p)| p.net.clone());
        if bears > SWITCH_BEARS && pad.driver.is_none() && supply.as_ref() == Some(&pad.net) {
            let text = format!("its pin {} gets {}: look in its data sheet whether it bears that", wire, volts(bears));
            self.out.verdicts.push(Verdict { topic: Topic::Other, weight: Weight::Look, text });
        }
        let Some((level, here)) = level else {
            return self.say(Topic::Starts, Weight::Look, own, "nobody knows what your board gives this pin".into());
        };
        let weight = match starts {
            Some(s) if level < s / EXACT => Weight::Bad,
            Some(s) if level < s * 1.05 => Weight::Look,
            None if level < 1.9 => Weight::Look,
            _ => Weight::Fine,
        };
        self.say(Topic::Starts, weight, own, here);
        let own = stops.map_or(String::new(), |v| format!("stops below {}", volts(v)));
        match &pad.driver {
            None => self.say(Topic::Stops, Weight::Fine, own, "on your board it is always on".into()),
            Some(_) if stops.is_some_and(|s| s < 0.2) => self.say(Topic::Stops, Weight::Look, own, "few chips pull a pin that low".into()),
            Some(_) => self.say(Topic::Stops, Weight::Fine, own, "your board pulls it to ground".into()),
        }
    }

    /// What its other inputs read as 1 and 0.
    fn levels(&mut self) {
        let limits = &self.new.limits;
        let (high, low) = (limits.least(Topic::High), limits.most(Topic::Low));
        let driven = self.new.wires.iter().filter(|w| !matches!(&*w.means(), "EN" | "IN" | "VCC" | "GND" | "FB" | "OUT"));
        let driven = driven.filter_map(|w| self.given.pads.get(w.to.as_ref()?)?.driver.clone());
        let least = driven.min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some(high) = high {
            let own = format!("reads 1 from {}", volts(high));
            match &least {
                Some((chip, v)) => {
                    let weight = if *v < high { Weight::Bad } else if *v < high * 1.1 { Weight::Look } else { Weight::Fine };
                    self.say(Topic::High, weight, own, format!("{chip} gives it {}", volts(*v)));
                }
                None if self.new.notes.iter().any(|n| n.topic == Topic::High) => {
                    self.say(Topic::High, Weight::Look, own, "nobody knows what your board gives it".into());
                }
                None => {}
            }
        }
        if let Some(low) = low {
            let weight = if low < 0.4 { Weight::Look } else { Weight::Fine };
            self.say(Topic::Low, weight, format!("reads 0 up to {}", volts(low)), "most chips give 0.4 V or less for a 0".into());
        }
    }

    /// The two resistors that set the voltage go by what it compares with.
    fn feedback(&mut self, old: &Limits, original: &str) {
        let pins = self.pins(&["FB"]);
        if pins.is_empty() {
            return;
        }
        let same = |means: &str| self.new.wires.iter().any(|w| w.means() == means);
        // Without a ground it holds the voltage between its output and this pin.
        let is_upper = !same("GND") && !same("EP");
        let was_upper = !self.given.had_ground;
        if is_upper != was_upper {
            let text = "needs its two resistors the other way round: both would have to be chosen anew".to_owned();
            return self.out.verdicts.push(Verdict { topic: Topic::Feedback, weight: Weight::Bad, text });
        }
        // Where no sheet tells it, its two resistors do, with the voltage that the board has.
        let shown = || {
            let d = self.given.divider.as_ref()?;
            let volts = self.given.makes.map(|m| m.0).or(d.named)?;
            let share = if is_upper { d.upper.1 } else { d.lower.1 } / (d.upper.1 + d.lower.1);
            Some(volts.abs() * share).filter(|v| *v > 0.3)
        };
        let (a, b) = (old.least(Topic::Feedback).or_else(shown), self.new.limits.least(Topic::Feedback));
        let (Some(a), Some(b)) = (a, b) else {
            if !(self.new.is_family && self.new.way == Way::Same) && !is_same_chip(&self.new.name, original) {
                let whose = if b.is_none() { "it" } else { "the part that you have" };
                let text = format!("nobody says what voltage {whose} compares with, so your board could get a wrong one");
                self.out.verdicts.push(Verdict { topic: Topic::Feedback, weight: Weight::Bad, text });
            }
            return;
        };
        if (a / b - 1.0).abs() <= 0.005 {
            return;
        }
        let words = format!("compares with {} instead of {}", volts(b), volts(a));
        let bad = |why: &str| Verdict { topic: Topic::Feedback, weight: Weight::Bad, text: format!("{words}: {why}") };
        let Some(d) = self.given.divider.clone() else {
            return self.out.verdicts.push(bad("nobody can tell which two resistors set its voltage"));
        };
        let (upper, lower) = (d.upper.1, d.lower.1);
        let makes = |v: f64, lower: f64| if is_upper { v * (1.0 + lower / upper) } else { v * (1.0 + upper / lower) };
        let wanted = makes(a, lower);
        if wanted <= b * 1.01 {
            let why = format!("it can't make the {} of your board", volts(wanted));
            return self.out.verdicts.push(bad(&why));
        }
        // The one to ground changes: the other one also sets how fast it answers.
        let ohms = nearest(if is_upper { upper * (wanted / b - 1.0) } else { upper / (wanted / b - 1.0) });
        let is = makes(b, ohms);
        if (is / wanted - 1.0).abs() > 0.02 {
            return self.out.verdicts.push(bad("no usual resistor gives the voltage of your board"));
        }
        let (from, to) = (resistor(lower), resistor(ohms));
        if from == to {
            let text = format!("{words}: your board gets {} instead of {}, fine", volts(is), volts(wanted));
            return self.out.verdicts.push(Verdict { topic: Topic::Feedback, weight: Weight::Fine, text });
        }
        let text = format!("{words}: {} becomes {to} instead of {from}, which gives {}", d.lower.0, volts(is));
        self.out.verdicts.push(Verdict { topic: Topic::Feedback, weight: Weight::Fine, text });
        self.out.change = Some(Change { reference: d.lower.0, from, to });
    }

    /// Transistors and diodes.
    fn single(&mut self, original: &Original) {
        let signals: Vec<&Pad> = self.new.wires.iter().filter_map(|w| self.given.pads.get(w.to.as_ref()?)).collect();
        let main = ["D", "S", "C", "E", "A", "K"];
        let ends: Vec<&Pad> = self.pins(&main).into_iter().map(|p| p.1).collect();
        let ends = if ends.is_empty() { signals } else { ends };
        let states = ends.iter().map(|p| p.volts.len()).min().unwrap_or(0);
        let span = |i: usize| {
            let all = ends.iter().map(|p| p.volts[i]);
            all.clone().fold(f64::MIN, f64::max) - all.fold(f64::MAX, f64::min)
        };
        let across = (0..states).map(span).fold(0.0, f64::max);
        let is_rough = ends.iter().any(|p| p.is_rough);
        let through = ends.iter().map(|p| p.amps).fold(0.0, f64::max);
        // The simulation at rest shows a transistor open or closed: the other way it has the whole supply.
        for (topic, is, unit, does) in [(Topic::Across, across, Unit::Volt, "bears"), (Topic::Through, through, Unit::Amp, "carries")] {
            let own = self.new.limits.most(topic);
            let words = own.map_or(format!("nobody says how much it {does}"), |m| format!("{does} {}", written(m, unit)));
            let is_noted = self.new.notes.iter().any(|n| n.topic == topic);
            // Closed it has little between its ends, and open all that the board has at most.
            let highest = self.given.highest.filter(|h| topic == Topic::Across && *h > 0.3 && !is_rough);
            if let (Some(highest), Some(own)) = (highest, own) && highest <= own * 0.8 {
                self.say(topic, Weight::Fine, words, format!("nothing on your board has more than {}", volts(highest)));
                continue;
            }
            if is < 1e-4 {
                if is_noted || own.is_none() {
                    self.say(topic, Weight::Look, words, "nobody knows how much it gets on your board".into());
                }
                continue;
            }
            let here = format!("your board has {} there", written((is * 1000.0).round() / 1000.0, unit));
            let weight = match own {
                None => Weight::Look,
                Some(m) if is > m * EXACT => Weight::Bad,
                Some(m) if is > m * 0.8 => Weight::Look,
                Some(_) if is_noted && is_rough => Weight::Look,
                _ => Weight::Fine,
            };
            let more = if weight == Weight::Look && is_rough { ", and a coil or a plug can bring more for a moment" } else { "" };
            self.say(topic, weight, words, format!("{here}{more}"));
        }
        if original.does("MOSFET") && let Some(&(_, gate)) = self.pins(&["G"]).first() {
            let source = self.pins(&["S"]).first().map(|(_, p)| p.volts.clone()).unwrap_or_default();
            let drives = gate.volts.iter().zip(&source).map(|(g, s)| (g - s).abs()).fold(0.0, f64::max);
            let drives = gate.driver.as_ref().map(|d| d.1).unwrap_or(drives);
            if drives > 0.3 {
                let text = format!("look in its data sheet whether it is fully on with the {} that your board gives its gate", volts(drives));
                self.out.verdicts.push(Verdict { topic: Topic::Starts, weight: Weight::Look, text });
            }
        }
        if let (Some(ohms), true) = (self.new.limits.most(Topic::Resistance), through > 1e-4) {
            let watts = ohms * through * through;
            let here = format!("with the {} of your board that is {} of heat", amps(through), written(watts, Unit::Watt));
            let weight = if watts > 0.5 { Weight::Look } else { Weight::Fine };
            self.say(Topic::Resistance, weight, format!("has {} when on", written(ohms, Unit::Ohm)), here);
        }
    }
}

/// `TLV62569DBV` and `TLV62569DRL` are one chip in two packages.
fn is_same_chip(a: &str, b: &str) -> bool {
    let root = |name: &str| -> String {
        let end = name.rfind(|c: char| c.is_ascii_digit()).map_or(0, |i| i + 1);
        let first = name.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
        let own = name[first..end].find(|c: char| !c.is_ascii_digit()).map_or(end, |i| first + i);
        name[..own].to_uppercase()
    };
    root(a) == root(b) && root(a).chars().filter(char::is_ascii_digit).count() >= 4
}

/// The closest of the usual values with a tolerance of 1 %.
fn nearest(ohms: f64) -> f64 {
    let ten = 10f64.powf(ohms.log10().floor());
    let steps = (0..=96).map(|i| (10f64.powf(f64::from(i) / 96.0) * 100.0).round() / 100.0 * ten);
    // The round ones are in every drawer.
    let usual = [1.0, 1.2, 1.5, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6, 6.2, 6.8, 7.5, 8.2, 9.1].map(|v| v * ten);
    let off = |v: &f64| (v / ohms - 1.0).abs();
    let round = usual.into_iter().min_by(|a, b| off(a).total_cmp(&off(b))).filter(|v| off(v) < 0.006);
    round.or_else(|| steps.min_by(|a, b| off(a).total_cmp(&off(b)))).unwrap_or(ohms)
}

/// As people write it on a page: `49.9k`.
fn resistor(ohms: f64) -> String {
    let (value, sign) = match ohms {
        o if o >= 999_900.0 => (o / 1e6, "M"),
        o if o >= 999.9 => (o / 1e3, "k"),
        o => (o, ""),
    };
    let text = format!("{value:.2}");
    format!("{}{sign}", text.trim_end_matches('0').trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resistors_are_those_of_the_shops() {
        let of = |ohms: f64| resistor(nearest(ohms));
        assert_eq!([of(10_020.0), of(49_700.0), of(31_400.0), of(1_000_000.0), of(470.0)], ["10k", "49.9k", "31.6k", "1M", "470"]);
    }
}
