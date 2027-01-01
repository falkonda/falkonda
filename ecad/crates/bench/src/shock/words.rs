//! What is said about sparks and kicks, the same in the window and in a terminal.

use ecad_say::{Said, say, word};
use super::kick::{Bare, Kick, KickFault, Load};
use super::spark::{Fails, Reach, Spark, Sparks};
use crate::{Bench, State, amps, three};
use ecad_board::NetId;
use ecad_roles::PadRef;

/// What all of this can't say.
pub const NO_LAB: &str = word!("This is a simulation and doesn't replace a test in a laboratory. It looks at what breaks, not at chips \
that only stumble and start again. Sparks through the air are different each time and aren't simulated, and the case of the \
device isn't seen.");

/// What is said about one thing.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Says {
    pub head: Said,
    pub what: Said,
    /// What helps, if anything has to be done.
    pub cure: Said,
}

/// Pins of a part with the same fault.
#[derive(Clone, PartialEq, Debug)]
pub struct Pins {
    pub part: u32,
    pub reach: Reach,
    pub fails: Option<Fails>,
    /// Places in [`Sparks::all`], the weakest first.
    pub sparks: Vec<usize>,
}

impl Sparks {
    /// All sparks, those of a part with the same fault together. What fails comes first, and of that what is
    /// at the edge of the device.
    pub fn pins(&self) -> Vec<Pins> {
        let mut out: Vec<Pins> = Vec::new();
        for (i, s) in self.all.iter().enumerate() {
            match out.iter_mut().find(|p| p.part == s.pad.part && p.fails == s.fails) {
                Some(own) => own.sparks.push(i),
                None => out.push(Pins { part: s.pad.part, reach: s.reach, fails: s.fails, sparks: vec![i] }),
            }
        }
        out.sort_by_key(|p| (p.fails.is_none(), p.reach));
        out
    }

    /// How many pins at the edge of the device don't bear it, and how many others.
    pub fn failing(&self) -> [usize; 2] {
        let count = |outside: bool| self.all.iter().filter(|s| s.fails.is_some() && (s.reach == Reach::Outside) == outside).count();
        [count(true), count(false)]
    }
}

/// `3.5 kV`.
fn kilovolts(kv: f64) -> Said {
    match kv >= super::spark::MOST {
        true => say!("more than {} kV", super::spark::MOST),
        false if kv >= 10.0 => Said::measure(format!("{kv:.0} kV")),
        false => Said::measure(format!("{kv:.1} kV")),
    }
}

impl Bench<'_> {
    fn net_called(&self, net: NetId) -> String {
        self.view().net_name(net).trim_start_matches('/').to_owned()
    }

    fn part_called(&self, part: u32) -> String {
        self.view().part(part).reference.clone()
    }

    /// `U2 pin 33 (PA12)`.
    fn pad_called(&self, pad: PadRef) -> Said {
        let view = self.view();
        let (own, name) = (view.roles.pad(pad), view.pin(pad));
        let part = self.part_called(pad.part);
        match name.is_empty() || name == *own.number {
            true => say!("{part} pin {}", own.number),
            false => say!("{part} pin {} ({name})", own.number),
        }
    }

    /// Who gets to a part with sparks, in a word or two.
    pub fn reach_says(&self, reach: Reach) -> Said {
        match reach {
            Reach::Outside => say!("at the edge, for hands and cables"),
            Reach::Finger => say!("under a finger"),
            Reach::Inside => say!("inside, only if a hand gets there"),
        }
    }

    /// What is said about pins of a part that got sparks. `rest`: the board at rest.
    pub fn spark_says(&self, rest: &State, sparks: &Sparks, pins: &Pins) -> Says {
        let s: &Spark = &sparks.all[pins.sparks[0]];
        let own = self.part_called(pins.part);
        // Where some pins of a part fail, the others are named as such.
        let has_others = sparks.all.iter().any(|o| o.pad.part == pins.part && o.fails != s.fails);
        let called = if has_others && s.fails.is_none() { say!("{own}, other pins") } else { Said::name(own.clone()) };
        let count = pins.sparks.len();
        let guard = s.guards.first().map(|g| self.part_called(g.part));
        let of = match count {
            1 => say!("its pin {} ({})", self.view().roles.pad(s.pad).number, self.net_called(s.net)),
            _ => say!("pin {} ({}), the weakest of these {count}", self.view().roles.pad(s.pad).number, self.net_called(s.net)),
        };
        let Some(hit) = s.hits.first() else {
            return Says { head: say!("{called}: a spark reaches no chip"), what: say!("Behind {of} is nothing that a spark breaks, as far as is known."), cure: Said::default() };
        };
        let to = self.pad_called(hit.pad);
        let sum = match hit.share >= 1.0 {
            true => say!("{:.1} times", hit.share, as "factor"),
            false => say!("{:.0} % of", 100.0 * hit.share),
        };
        let gets = match (hit.limit_volts, hit.limit_amps) {
            (Some(limit), _) => say!("puts up to {} V on the gate at {to}. That is {sum} what it bears for so short a time, about {} V", three(hit.volts.abs()), three(limit)),
            (_, limit) => {
                let (sends, bears) = (amps(hit.amps.abs()), amps(limit.unwrap_or(0.0)));
                match hit.is_told {
                    true => say!("sends up to {sends} into {to}. That is {sum} what it bears (about {bears} for 100 ns)"),
                    false => say!(
                        "sends up to {sends} into {to}. That is {sum} what it bears (about {bears} for 100 ns, as usual for chips)"
                    ),
                }
            }
        };
        let mut what = say!("A spark of {} kV into {of} {gets}.", three(sparks.kilovolts));
        let bears = match s.fails {
            Some(_) => say!("It breaks from about {} on.", kilovolts(s.bears)),
            None => say!("It bears about {}.", kilovolts(s.bears)),
        };
        what = what.then(bears, " ");
        if s.is_open {
            what = what.then(say!("Some of the copper isn't laid yet, so its length is only guessed."), " ");
        }
        let Some(fails) = s.fails else {
            let head = match guard {
                Some(guard) => say!("{called}: {guard} leads sparks away"),
                None => say!("{called}: bears it"),
            };
            return Says { head, what, cure: Said::default() };
        };
        if !hit.is_told && hit.limit_amps.is_some() {
            what = what.then(say!("If its data sheet says more, write that into the field ESD of {}, such as 8kV or 2kV HBM.", self.part_called(hit.pad.part)), " ");
        }
        let guard = guard.unwrap_or_default();
        let head = match fails {
            Fails::Missing => say!("{own}: nothing leads sparks away"),
            Fails::TooFar => say!("{own}: {guard} is too far away"),
            Fails::TooWeak => say!("{own}: {guard} lets too much through"),
        };
        if let Some(near) = s.guards.first() {
            what = what.then(say!("{guard} is {} mm away, over {} nH of copper.", three(near.mm), three(near.henries * 1e9)), " ");
        }
        let Some(shield) = &s.shield else {
            return Says { head, what, cure: say!("Nothing simple that was tried is enough. Lead the line of {own} through a stronger protection first, then through a resistor.") };
        };
        let mut does = Vec::new();
        if let Some(part) = shield.moves {
            does.push(say!("move {} right beside {own}, so that the line passes it first", self.part_called(part)));
        }
        if shield.is_new {
            let volts = pins.sparks.iter().map(|&i| rest.volts.get(sparks.all[i].net.0 as usize).map_or(0.0, |v| v.abs())).fold(0.0, f64::max);
            let made = [5.0, 12.0, 15.0, 24.0, 36.0, 48.0, 60.0].into_iter().find(|v| volts <= 1.05 * v).unwrap_or(60.0);
            does.push(match made == 5.0 {
                true => say!("put a protection diode for {made} V right beside {own}, with a via to ground at its pad, such as USBLC6-2SC6 for two lines"),
                false => say!("put a protection diode for {made} V right beside {own}, with a via to ground at its pad"),
            });
        }
        if let Some(ohms) = shield.ohms {
            does.push(say!("put {} Ω into the line, between the protection and {}", three(ohms), self.part_called(hit.pad.part)));
        }
        let does = does.into_iter().reduce(|a, b| say!("{a} and {b}")).unwrap_or_default().large();
        let mut cure = say!("{does}. It then bears about {}.", kilovolts(shield.bears));
        if shield.bears < sparks.kilovolts {
            cure = cure.then(say!("That is better, but not enough."), " ");
        }
        if shield.is_new {
            cure = cure.then(say!("Fast lines want one with less than 1 pF."), " ");
        }
        if s.reach == Reach::Finger {
            cure = cure.then(say!("Not needed if plastic covers it."), " ");
        }
        Says { head, what, cure }
    }

    /// What is said about a coil that is switched off.
    pub fn kick_says(&self, kick: &Kick) -> Says {
        let (own, switch) = (self.part_called(kick.part), self.part_called(kick.switch));
        let by: Vec<String> = kick.by.iter().map(|b| self.part_called(b.0)).collect();
        let by = by.join(" and ");
        let goes = match kick.is_guess {
            true => say!("When {switch} lets go of {own}, its {}, as usual for its kind, go on.", amps(kick.amps)),
            false => say!("When {switch} lets go of {own}, its {} go on.", amps(kick.amps)),
        };
        let peak = kick.peak.unwrap_or(0.0);
        let made = match kick.is_told {
            true => say!("made for {} V", three(kick.rated)),
            false => say!("taken as made for {} V, as its name tells nothing", three(kick.rated)),
        };
        let alone = say!("With nothing there it would go to about {:.0} V.", 10.0 * (kick.alone / 10.0).round());
        let (head, what) = match kick.fault {
            None if kick.peak.is_none() && by.is_empty() => (
                say!("{own}: {switch} catches its kick"),
                say!("{goes} The diodes inside of {switch} lead them in a circle. {alone}"),
            ),
            None if kick.peak.is_none() => (say!("{own}: {by} catches its kick"), say!("{goes} {by} leads them in a circle. {alone}")),
            None if by.is_empty() => (say!("{own}: {switch} bears its kick"), say!("{goes} {switch} gets {} V and is {made}. {alone}", three(peak))),
            None => {
                let mut text = say!("{goes} {by} leads them on, so {switch} gets {} V and is {made}. {alone}", three(peak));
                if kick.load == Load::Relay {
                    text = text.then(say!("It lets go after about {} ms.", three(kick.goes_on * 1e3)), " ");
                }
                (say!("{own}: {by} catches its kick"), text)
            }
            Some(KickFault::Backwards) => (
                say!("{own}: {by} is the wrong way round"),
                say!("It conducts as soon as {switch} switches {own} on, and shorts the supply. Something will burn."),
            ),
            Some(fault) => {
                let head = match fault {
                    KickFault::TooHigh => say!("{own}: {by} holds its kick too high"),
                    _ => say!("{own}: nothing catches its kick"),
                };
                let breaks = match kick.rated > 0.0 {
                    true => say!("They push {switch} to {} V, and it is {made}. It breaks through and turns {} mJ into heat each time.", three(peak), three(kick.joules * 1e3)),
                    false => say!("{switch} has no diode for that which is connected."),
                };
                (head, say!("{goes} {breaks} {alone}"))
            }
        };
        let cure = match (&kick.cure, kick.fault) {
            (_, Some(KickFault::Backwards)) => say!("Turn it round: its line, the cathode, belongs to the side of the supply."),
            (Some(c), Some(_)) => {
                let put = say!(
                "Put a {} right beside {own}: its line, the cathode, at {}, the other end at {}. {switch} then gets {} V.",
                c.name, self.net_called(c.cathode), self.net_called(c.anode), three(c.peak)
                );
                match kick.load == Load::Relay {
                    true => put.then(say!("The relay lets go some milliseconds later."), " "),
                    false => put,
                }
            }
            (None, Some(_)) => say!("A diode across {own} isn't enough. Take a switch that is made for more, or see what else holds {} up.", self.net_called(self.view().net(kick.pad))),
            _ => Said::default(),
        };
        Says { head, what, cure }
    }

    /// What is said about a pin of a plug that is switched, where a coil may come.
    pub fn bare_says(&self, bare: &Bare) -> Says {
        let (own, switch) = (self.pad_called(bare.pad), self.part_called(bare.switch));
        Says {
            head: say!("{own}: nothing for a coil there"),
            what: say!("{switch} switches this pin. If a relay, a valve or a motor is plugged in, its kick goes into {switch}."),
            cure: say!("Put a diode from this pin to its supply, with its line at the supply. For lights and heaters nothing is needed."),
        }
    }
}
