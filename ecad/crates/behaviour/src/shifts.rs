//! The numbers of two versions side by side, and what is different in words.

use crate::pace::STEADY;
use crate::{Beat, Behaviour, Least};
use ecad_bench::{Course, Hot, Note, Rail, Report, Story, Strain, What, amps, three};
use ecad_board::NetId;
use ecad_diff::Same;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kind {
    Troubles,
    Supplies,
    Start,
    Pace,
    Heat,
    Limits,
    Noise,
    Signals,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Troubles => "Mistakes in simulation",
            Kind::Supplies => "Voltages and currents",
            Kind::Start => "When it is plugged in",
            Kind::Pace => "What shines and swings",
            Kind::Heat => "Heat",
            Kind::Limits => "What parts bear",
            Kind::Noise => "Noise on supplies",
            Kind::Signals => "Fast signals",
        }
    }
}

/// Whether it got better. Most differences are neither: a cooler part is only good if it was too hot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn {
    Better,
    Worse,
    Other,
}

/// Something that the new version does differently.
#[derive(Clone, PartialEq, Debug)]
pub struct Shift {
    pub kind: Kind,
    pub turn: Turn,
    /// A net, a part with its value, or `The board`.
    pub name: String,
    /// `8 °C cooler`.
    pub short: String,
    /// `52 °C inside at most, was 60 °C`. Empty if `short` has it all.
    pub more: String,
    /// The two numbers in volts, amperes, watts, seconds, °C or parts of one, if it is about numbers.
    pub before: Option<f64>,
    pub after: Option<f64>,
    /// `V`, `A`, `W`, `s`, `°C`, or nothing for a part of one.
    pub unit: &'static str,
    /// What it is about on the new board, or what it was about on the old one.
    pub part: Option<u32>,
    pub net: Option<NetId>,
    pub was_part: Option<u32>,
    pub was_net: Option<NetId>,
    /// The model of the part is a guess, so the numbers are, too.
    pub is_guess: bool,
    /// So small that the calculation itself could make it.
    pub is_little: bool,
    /// How many times larger it is than what counts as different.
    weight: f64,
}

impl Shift {
    fn new(kind: Kind, name: impl Into<String>, short: impl Into<String>, more: impl Into<String>) -> Shift {
        Shift {
            kind,
            turn: Turn::Other,
            name: name.into(),
            short: short.into(),
            more: more.into(),
            before: None,
            after: None,
            unit: "",
            part: None,
            net: None,
            was_part: None,
            was_net: None,
            is_guess: false,
            is_little: false,
            weight: f64::INFINITY,
        }
    }

    fn numbers(mut self, before: f64, after: f64, unit: &'static str, least: Least) -> Shift {
        (self.before, self.after, self.unit) = (Some(before), Some(after), unit);
        self.weight = least.times(before, after);
        self.is_little = self.weight < 1.0;
        self
    }

    fn turn(mut self, turn: Turn) -> Shift {
        self.turn = turn;
        self
    }

    /// How many times larger it is than what counts as different.
    pub fn times(&self) -> f64 {
        self.weight
    }

    /// All of it in one line, without the name.
    pub fn words(&self) -> String {
        if self.more.is_empty() { self.short.clone() } else { format!("{}: {}", self.short, self.more) }
    }
}

/// Below this, two numbers are the same one written twice.
const SAME: f64 = 1e-6;
/// A new part is told if it gets so much warmer than the air, in °C.
const WARM: f64 = 10.0;
/// So many parts are named that only get warmer or cooler with the board around them.
const BESIDE: usize = 3;
/// From this share of its limit on, what a part bears is worth a word, and if it changes by so much.
const NEAR: f64 = 0.8;
const NEARER: f64 = 0.05;
/// A supply counts as up when it has this part of its voltage.
const UP: f64 = 0.9;

fn is_same(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME * a.abs().max(b.abs())
}

/// `23.4 mV`.
fn with(value: f64, unit: &str) -> String {
    match amps(value) {
        zero if zero.starts_with("0 ") => format!("0 {unit}"),
        text => text.replace('A', unit),
    }
}

/// Both numbers in the same unit, with as many digits as it takes to see that they are different.
fn both(before: f64, after: f64, unit: &str) -> (String, String) {
    let most = before.abs().max(after.abs());
    let (factor, prefix) = match most {
        m if m >= 0.9995 => (1.0, ""),
        m if m >= 0.9995e-3 => (1e3, "m"),
        m if m >= 0.9995e-6 => (1e6, "µ"),
        _ => (1e9, "n"),
    };
    let apart = (before - after).abs() * factor;
    let places = if apart > 0.0 { (-apart.log10()).ceil().clamp(0.0, 4.0) as usize } else { 0 };
    // Three digits that count, as a meter shows them.
    let usual = (2 - (most * factor).max(1e-9).log10().floor() as i32).clamp(0, 2) as usize;
    let text = |v: f64| {
        let v = v * factor;
        let v = if v.abs() < 0.5 * 10f64.powi(-(places.max(usual) as i32)) { 0.0 } else { v };
        let text = format!("{v:.*}", places.max(usual));
        let text = if text.contains('.') && places < usual {
            let whole = text.trim_end_matches('0');
            whole.trim_end_matches('.').to_owned()
        } else {
            text
        };
        format!("{text} {prefix}{unit}")
    };
    (text(before), text(after))
}

fn degrees(celsius: f64) -> String {
    ecad_bench::degrees(celsius).english().replace("about ", "")
}

/// The things of both sides that belong together.
struct Pair<'a> {
    old: &'a Behaviour,
    new: &'a Behaviour,
    a: &'a Report,
    b: &'a Report,
    parts: HashMap<u32, u32>,
    nets: HashMap<NetId, NetId>,
}

impl Pair<'_> {
    fn part(&self, old: u32) -> Option<u32> {
        self.parts.get(&old).copied()
    }

    fn net(&self, old: NetId) -> Option<NetId> {
        self.nets.get(&old).copied()
    }

    fn part_name(all: &Behaviour, part: u32) -> String {
        match all.parts.get(part as usize) {
            Some((name, value)) if value.is_empty() || value == "~" => name.clone(),
            Some((name, value)) => format!("{name} ({value})"),
            None => "a part".to_owned(),
        }
    }

    fn net_name(all: &Behaviour, net: NetId) -> String {
        all.nets.get(net.0 as usize).map_or("a net".to_owned(), |n| ecad_schematic::unescape(n))
    }

    fn at_part(&self, s: Shift, old: u32, new: u32) -> Shift {
        let is_guess = s.is_guess || self.b.guessed.contains(&new) || self.a.guessed.contains(&old);
        Shift { part: Some(new), was_part: Some(old), is_guess, ..s }
    }

    fn at_net(&self, s: Shift, old: NetId, new: NetId) -> Shift {
        let of = |r: &Report, n: NetId| {
            let own = r.fed.iter().any(|f| f.net == n && f.is_guess);
            let from = r.rails.iter().find(|r| r.net == n).and_then(|r| r.from);
            own || from.is_some_and(|p| r.guessed.contains(&p))
        };
        let is_guess = s.is_guess || of(self.a, old) || of(self.b, new);
        Shift { net: Some(new), was_net: Some(old), is_guess, ..s }
    }

    /// Pairs of what is in two lists, by a key that is told as it is on the new board.
    fn paired<'t, T, K: std::hash::Hash + Eq>(
        old: &'t [T],
        new: &'t [T],
        then: impl Fn(&T) -> Option<K>,
        now: impl Fn(&T) -> K,
    ) -> (Vec<(&'t T, &'t T)>, Vec<&'t T>, Vec<&'t T>) {
        let mut known: HashMap<K, Vec<&T>> = HashMap::new();
        for t in new.iter().rev() {
            known.entry(now(t)).or_default().push(t);
        }
        let (mut both, mut gone) = (Vec::new(), Vec::new());
        for t in old {
            match then(t).and_then(|k| known.get_mut(&k)?.pop()) {
                Some(n) => both.push((t, n)),
                None => gone.push(t),
            }
        }
        let fresh = new.iter().filter(|n| known.values().flatten().any(|k| std::ptr::eq(*k, *n))).collect();
        (both, gone, fresh)
    }
}

/// What a note says without its numbers.
fn gist(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let c = if c.is_ascii_digit() { '#' } else { c };
        let is_more = c == '#' && out.ends_with('#') || c == '.' && out.ends_with('#');
        if !is_more {
            out.push(c);
        }
    }
    // `5 mA` and `0.2 A` say the same thing.
    ["# m", "# µ", "# n"].iter().fold(out, |t, u| t.replace(u, "# "))
}

/// What only sums up several parts goes by what each of them bears.
fn is_sum(n: &Note) -> bool {
    n.text.starts_with("Close to what they are made for")
}

fn troubles(p: &Pair, out: &mut Vec<Shift>) {
    let own = |r: &Report| -> Vec<Note> { r.notes.iter().filter(|n| !is_sum(n)).cloned().collect() };
    let (a, b) = (own(p.a), own(p.b));
    let then = |n: &Note| {
        let part = n.part.map(|x| p.part(x).ok_or(())).transpose().ok()?;
        let net = n.net.map(|x| p.net(x).ok_or(())).transpose().ok()?;
        Some((part, net, n.during.map(|d| d as u8), gist(&n.text.english())))
    };
    let now = |n: &Note| (n.part, n.net, n.during.map(|d| d as u8), gist(&n.text.english()));
    let (both, gone, fresh) = Pair::paired(&a, &b, then, now);
    let name = |all: &Behaviour, n: &Note| match (n.part, n.net) {
        (Some(x), _) => Pair::part_name(all, x),
        (_, Some(x)) => Pair::net_name(all, x),
        _ => "The board".to_owned(),
    };
    for n in fresh {
        let s = Shift::new(Kind::Troubles, name(p.new, n), "New", n.text.clone()).turn(Turn::Worse);
        out.push(Shift { part: n.part, net: n.net, ..s });
    }
    for (a, b) in both {
        if a.is_bad != b.is_bad {
            let (short, turn) = match b.is_bad {
                true => ("Happens in normal use now", Turn::Worse),
                false => ("Only happens at the most now", Turn::Better),
            };
            let s = Shift::new(Kind::Troubles, name(p.new, b), short, b.text.clone()).turn(turn);
            out.push(Shift { part: b.part, net: b.net, was_part: a.part, was_net: a.net, ..s });
        }
    }
    for n in gone {
        let s = Shift::new(Kind::Troubles, name(p.old, n), "Gone", n.text.clone()).turn(Turn::Better);
        let (part, net) = (n.part.and_then(|x| p.part(x)), n.net.and_then(|x| p.net(x)));
        out.push(Shift { part, net, was_part: n.part, was_net: n.net, ..s });
    }
}

fn supplies(p: &Pair, out: &mut Vec<Shift>) {
    // The board as a whole first.
    let taken = |r: &Report| r.fed.iter().map(|f| (f.volts * f.amps).abs()).sum::<f64>();
    let (a, b) = (taken(p.a), taken(p.b));
    let (was, is) = both(a, b, "W");
    let short = format!("takes {} {}", with((b - a).abs(), "W"), if b > a { "more" } else { "less" });
    let s = Shift::new(Kind::Supplies, "The board", short, format!("{is} when all chips take their most, was {was}"));
    out.push(Shift {
        is_guess: p.a.fed.iter().chain(&p.b.fed).any(|f| f.is_guess),
        ..s.numbers(a, b, "W", Least::WATTS)
    });

    let (pairs, gone, fresh) = Pair::paired(&p.a.rails, &p.b.rails, |r: &Rail| p.net(r.net), |r| r.net);
    for (a, b) in pairs {
        let name = Pair::net_name(p.new, b.net);
        let (was, is) = both(a.volts, b.volts, "V");
        let far = with((b.volts - a.volts).abs(), "V");
        // Further from zero, whichever side it is on.
        let way = if b.volts.abs() > a.volts.abs() { "higher" } else { "lower" };
        let s = Shift::new(Kind::Supplies, &*name, format!("{far} {way}"), format!("{is}, was {was}"));
        out.push(p.at_net(s.numbers(a.volts, b.volts, "V", Least::VOLTS), a.net, b.net));

        // One number for both, unless only the most is another one.
        let is_usual = Least::AMPS.times(a.amps, b.amps) >= 1.0;
        let (x, y) = if is_usual { (a.amps, b.amps) } else { (a.most, b.most) };
        let (was, is) = both(x, y, "A");
        let short = format!("gives {} {}", with((y - x).abs(), "A"), if y > x { "more" } else { "less" });
        let more = match is_usual {
            true => format!("{is} in normal use, was {was}; {} at most, was {}", with(b.most, "A"), with(a.most, "A")),
            false => format!("{is} at most, was {was}"),
        };
        let s = Shift::new(Kind::Supplies, &*name, short, more);
        out.push(p.at_net(s.numbers(x, y, "A", Least::AMPS), a.net, b.net));

        if let (Some((x, _)), Some((y, part))) = (a.lost, b.lost) {
            let (was, is) = both(x, y, "V");
            let short = format!("loses {} {} in the copper", with((y - x).abs(), "V"), if y > x { "more" } else { "less" });
            let to = p.new.parts.get(part as usize).map_or("a part", |n| &n.0);
            let s = Shift::new(Kind::Supplies, name, short, format!("{is} on the way to {to}, was {was}"));
            out.push(p.at_net(s.numbers(x, y, "V", Least::LOST), a.net, b.net));
        }
    }
    let about = |r: &Rail| format!("{}, {} at most", with(r.volts, "V"), with(r.most, "A"));
    for r in fresh {
        let s = Shift::new(Kind::Supplies, Pair::net_name(p.new, r.net), "new supply", about(r));
        out.push(Shift { net: Some(r.net), ..s });
    }
    for r in gone {
        let s = Shift::new(Kind::Supplies, Pair::net_name(p.old, r.net), "no supply any more", format!("had {}", about(r)));
        out.push(Shift { was_net: Some(r.net), net: p.net(r.net), ..s });
    }

    // What chips look at and what goes to connectors.
    let own = |r: &Report| r.spreads.nets.iter().filter(|s| !s.is_supply).cloned().collect::<Vec<_>>();
    let (a, b) = (own(p.a), own(p.b));
    let (pairs, ..) = Pair::paired(&a, &b, |s| p.net(s.net), |s| s.net);
    for (a, b) in pairs {
        let (was, is) = both(a.volts, b.volts, "V");
        let way = if b.volts > a.volts { "higher" } else { "lower" };
        let short = format!("{} {way}", with((b.volts - a.volts).abs(), "V"));
        let s = Shift::new(Kind::Supplies, Pair::net_name(p.new, b.net), short, format!("{is}, was {was}"));
        out.push(p.at_net(s.numbers(a.volts, b.volts, "V", Least::VOLTS), a.net, b.net));
    }
}

/// When a supply is there to stay. The simulator takes steps of up to some percent of the time, so what lies between
/// two of them is taken as straight.
fn up(story: &Story, c: &Course) -> Option<f64> {
    c.up?;
    let sign = c.rest.signum();
    let level = UP * c.rest * sign;
    let before = story.times.iter().take_while(|t| **t < story.burst[0]).count();
    let last_low = (0..before).rev().find(|&i| c.volts[i] * sign < level)?;
    let (t, v) = (story.times.get(last_low..=last_low + 1)?, c.volts.get(last_low..=last_low + 1)?);
    let (low, high) = (v[0] * sign, v[1] * sign);
    let part = if high > low { ((level - low) / (high - low)).clamp(0.0, 1.0) } else { 1.0 };
    Some((t[0] + part * (t[1] - t[0])).max(0.0))
}

fn start(p: &Pair, out: &mut Vec<Shift>) {
    let (a, b) = match (&p.a.story, &p.b.story) {
        (Some(a), Some(b)) => (a, b),
        (None, None) => return,
        (a, _) => {
            let words = match a.is_some() {
                true => "what happens when it is plugged in can't be worked out any more",
                false => "what happens when it is plugged in can be worked out now",
            };
            out.push(Shift::new(Kind::Start, "The board", words, ""));
            return;
        }
    };
    let (pairs, ..) = Pair::paired(&a.courses, &b.courses, |c: &Course| p.net(c.net), |c| c.net);
    for (x, y) in pairs {
        let name = Pair::net_name(p.new, y.net);
        match (up(a, x), up(b, y)) {
            (Some(s), Some(t)) => {
                let (was, is) = both(s, t, "s");
                let short = format!("starts {} {}", with((t - s).abs(), "s"), if t > s { "later" } else { "sooner" });
                let shift = Shift::new(Kind::Start, &*name, short, format!("up after {is}, was {was}"));
                out.push(p.at_net(shift.numbers(s, t, "s", Least::SECONDS), x.net, y.net));
            }
            (None, None) => {}
            // That it never does is a mistake with a line of its own.
            (Some(s), None) => {
                let shift = Shift::new(Kind::Start, &*name, "doesn't start any more", format!("was up after {}", with(s, "s")));
                out.push(p.at_net(shift.turn(Turn::Worse), x.net, y.net));
            }
            (None, Some(t)) => {
                let shift = Shift::new(Kind::Start, &*name, "starts now", format!("up after {}, never did before", with(t, "s")));
                out.push(p.at_net(shift.turn(Turn::Better), x.net, y.net));
            }
        }
        // How far it goes past where it rests, and how far it falls, whatever it rests at.
        let past = |c: &Course| (c.peak.abs() - c.rest.abs()).max(0.0);
        let falls = |c: &Course| if c.dip.is_finite() { (c.rest.abs() - c.dip.abs()).max(0.0) } else { 0.0 };
        for (get, value, more, less, from) in [
            (past as fn(&Course) -> f64, (|c| c.peak) as fn(&Course) -> f64, "jumps {} higher", "jumps {} less high", "up to"),
            (falls, |c| c.dip, "falls {} further when all chips take their most", "falls {} less when all chips take their most", "down to"),
        ] {
            let (s, t) = (get(x), get(y));
            let (was, is) = both(value(x), value(y), "V");
            let least = Least { by: Least::PEAK.by.max(Least::PEAK.share * y.rest.abs()), share: 0.0 };
            let short = if t > s { more } else { less }.replace("{}", &with((t - s).abs(), "V"));
            let shift = Shift::new(Kind::Start, &*name, short, format!("{from} {is}, was {was}"));
            let shift = shift.numbers(s, t, "V", least);
            out.push(p.at_net(Shift { before: Some(value(x)), after: Some(value(y)), ..shift }, x.net, y.net));
        }
    }
    let (pairs, ..) = Pair::paired(&a.plugged, &b.plugged, |c| p.net(c.net), |c| c.net);
    for (x, y) in pairs {
        let (was, is) = both(x.peak, y.peak, "A");
        let far = with((y.peak - x.peak).abs(), "A");
        let short = format!("takes {far} {} at first", if y.peak > x.peak { "more" } else { "less" });
        let shift = Shift::new(Kind::Start, Pair::net_name(p.new, y.net), short, format!("up to {is}, was {was}"));
        out.push(p.at_net(shift.numbers(x.peak, y.peak, "A", Least::RUSH), x.net, y.net));
    }
}

fn pace(p: &Pair, all: bool, out: &mut Vec<Shift>) {
    let (a, b) = match (&p.old.pace, &p.new.pace) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(_), Err(_)) => return,
        (_, new) => {
            let is = if new.is_ok() { "can be worked out now" } else { "can't be worked out any more" };
            out.push(Shift::new(Kind::Pace, "The board", format!("what shines and swings {is}"), ""));
            return;
        }
    };
    // As often as an eye can count, or in hertz.
    let often = |hertz: f64| match hertz {
        h if h < STEADY && (three(h) == "1") => "once a second".to_owned(),
        h if h < STEADY => format!("{} times a second", three(h)),
        h => with(h, "Hz"),
    };
    let faster = |a: f64, b: f64| format!("{} % {}", three(100.0 * (b / a - 1.0).abs()), if b > a { "faster" } else { "slower" });
    let mut blinks = Vec::new();
    let (pairs, gone, fresh) = Pair::paired(&a.shines, &b.shines, |s| p.part(s.part), |s| s.part);
    for (x, y) in pairs {
        let name = Pair::part_name(p.new, y.part);
        let (was, is) = both(x.amps, y.amps, "A");
        let short = if y.amps > x.amps { "shines brighter" } else { "shines weaker" };
        let shift = Shift::new(Kind::Pace, &*name, short, format!("{is} through it, was {was}"));
        out.push(p.at_part(shift.numbers(x.amps, y.amps, "A", Least::LIGHT), x.part, y.part));
        let shift = match (x.blinks, y.blinks) {
            (Some(s), Some(t)) => {
                blinks.push((s, t));
                let more = format!("{}, was {}", often(t), often(s));
                Shift::new(Kind::Pace, name, format!("blinks {}", faster(s, t)), more).numbers(s, t, "Hz", Least::HERTZ)
            }
            (None, Some(t)) => Shift::new(Kind::Pace, name, "blinks now", often(t)),
            (Some(s), None) => Shift::new(Kind::Pace, name, "doesn't blink any more", format!("was {}", often(s))),
            (None, None) => continue,
        };
        out.push(p.at_part(shift, x.part, y.part));
    }
    for s in fresh {
        let shift = Shift::new(Kind::Pace, Pair::part_name(p.new, s.part), "shines now", format!("{} through it", with(s.amps, "A")));
        let was_part = p.parts.iter().find(|x| *x.1 == s.part).map(|x| *x.0);
        out.push(Shift { part: Some(s.part), was_part, ..shift });
    }
    for s in gone {
        let part = p.part(s.part);
        let short = if part.is_some() { "stays dark now" } else { "is gone" };
        let shift = Shift::new(Kind::Pace, Pair::part_name(p.old, s.part), short, format!("had {}", with(s.amps, "A")));
        out.push(Shift { part, was_part: Some(s.part), ..shift });
    }

    // All nets of a circuit swing together, so the one that swings the most speaks for them.
    let (pairs, gone, fresh) = Pair::paired(&a.beats, &b.beats, |s| p.net(s.net), |s| s.net);
    let wide = |b: &Beat| b.high - b.low;
    let is_like = |a: f64, b: f64| (a - b).abs() < 0.01 * a.max(b);
    let mut rest: Vec<(&Beat, &Beat)> = pairs;
    // A light that blinks says it for the nets that make it blink.
    rest.retain(|(s, t)| all || !blinks.iter().any(|b| is_like(s.hertz, b.0) && is_like(t.hertz, b.1)));
    rest.sort_by(|a, b| wide(b.1).total_cmp(&wide(a.1)));
    while !rest.is_empty() {
        let (x, y) = rest.remove(0);
        let before = rest.len();
        rest.retain(|(s, t)| !(is_like(s.hertz, x.hertz) && is_like(t.hertz, y.hertz)));
        let others = beside(before - rest.len());
        let more = format!("{}{others}, was {}", often(y.hertz), often(x.hertz));
        let shift = Shift::new(Kind::Pace, Pair::net_name(p.new, y.net), format!("swings {}", faster(x.hertz, y.hertz)), more);
        out.push(p.at_net(shift.numbers(x.hertz, y.hertz, "Hz", Least::HERTZ), x.net, y.net));
    }
    for (list, all, short, was) in [(fresh, p.new, "swings now", ""), (gone, p.old, "doesn't swing any more", "was ")] {
        let mut rest = list;
        rest.sort_by(|a, b| wide(b).total_cmp(&wide(a)));
        while !rest.is_empty() {
            let x = rest.remove(0);
            let before = rest.len();
            rest.retain(|s| !is_like(s.hertz, x.hertz));
            let more = format!("{was}{}{}", often(x.hertz), beside(before - rest.len()));
            let shift = Shift::new(Kind::Pace, Pair::net_name(all, x.net), short, more);
            let is_new = std::ptr::eq(all, p.new);
            let net = if is_new { Some(x.net) } else { p.net(x.net) };
            out.push(Shift { net, was_net: (!is_new).then_some(x.net), ..shift });
        }
    }
}

/// `, and 3 other nets with it`.
fn beside(count: usize) -> String {
    match count {
        0 => String::new(),
        1 => ", and another net with it".to_owned(),
        n => format!(", and {n} other nets with it"),
    }
}

fn heat(p: &Pair, all: bool, out: &mut Vec<Shift>) {
    let around = (p.a.scale.0, p.b.scale.0);
    let (pairs, gone, fresh) = Pair::paired(&p.a.hot, &p.b.hot, |h: &Hot| p.part(h.part), |h| h.part);
    let mut beside: Vec<(Shift, f64)> = Vec::new();
    for (x, y) in pairs {
        let far = y.celsius - x.celsius;
        let way = if far > 0.0 { "warmer" } else { "cooler" };
        let digits = usize::from(far.abs() < 9.5 && (far - far.round()).abs() > 0.05 && far.abs() < 3.0);
        let mut more = format!("{} inside at most, was {}", degrees(y.celsius), degrees(x.celsius));
        let is_own = Least::WATTS.times(x.most, y.most) >= 1.0;
        if is_own {
            let (was, is) = both(x.most, y.most, "W");
            more += &format!(". It makes {is} of heat, was {was}");
        }
        let rise = (x.celsius - around.0).max(y.celsius - around.1);
        let least = Least { by: Least::CELSIUS.by.max(Least::CELSIUS.share * rise), share: 0.0 };
        let short = format!("{:.digits$} °C {way}", far.abs());
        let shift = Shift::new(Kind::Heat, Pair::part_name(p.new, y.part), short, more);
        // What burns has no temperature that means anything.
        let is_real = ecad_bench::degrees(x.celsius) != ecad_bench::degrees(y.celsius) || far.abs() < 1.0;
        let mut shift = p.at_part(shift.numbers(x.celsius, y.celsius, "°C", least), x.part, y.part);
        shift.is_little |= !is_real;
        if is_own || all || shift.is_little { out.push(shift) } else { beside.push((shift, far)) }
    }
    beside.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    // Many that only sit on a warmer board are one difference.
    if beside.len() > BESIDE {
        let far = |s: &(Shift, f64)| s.1.abs();
        for is_up in [true, false] {
            let own: Vec<&(Shift, f64)> = beside.iter().filter(|s| (s.1 > 0.0) == is_up).collect();
            let (Some(most), Some(least)) = (own.first(), own.last()) else { continue };
            if let [(only, _)] = own[..] {
                out.push(only.clone());
                continue;
            }
            let way = if is_up { "warmer" } else { "cooler" };
            let (low, high) = (format!("{:.0}", far(least)), format!("{:.0}", far(most)));
            let range = if low == high { high } else { format!("{low} to {high}") };
            let more = "They make as much heat as before, so it is the board around them".to_owned();
            let shift = Shift::new(Kind::Heat, format!("{} more parts", own.len()), format!("{range} °C {way}"), more);
            let (part, was_part) = (most.0.part, most.0.was_part);
            out.push(Shift { part, was_part, weight: most.0.weight, before: most.0.before, after: most.0.after, unit: "°C", ..shift });
        }
    } else {
        out.extend(beside.into_iter().map(|b| b.0));
    }
    for h in fresh.into_iter().filter(|h| h.celsius > around.1 + WARM) {
        // One that was there and made no heat is no new part.
        let was = p.parts.iter().find(|x| *x.1 == h.part).map(|x| *x.0);
        let short = if was.is_some() { "gets warm now" } else { "new, and gets warm" };
        let more = format!("{} inside at most, with {}", degrees(h.celsius), with(h.most, "W"));
        out.push(Shift { part: Some(h.part), was_part: was, ..Shift::new(Kind::Heat, Pair::part_name(p.new, h.part), short, more) });
    }
    for h in gone.into_iter().filter(|h| h.celsius > around.0 + WARM) {
        let is = p.part(h.part);
        let short = if is.is_some() { "makes no heat any more" } else { "is gone" };
        let more = format!("had {} inside at most, with {}", degrees(h.celsius), with(h.most, "W"));
        out.push(Shift { part: is, was_part: Some(h.part), ..Shift::new(Kind::Heat, Pair::part_name(p.old, h.part), short, more) });
    }
}

fn limits(p: &Pair, out: &mut Vec<Shift>) {
    // Pins and contacts are named by their place on a board, so each part has one line for each kind of thing.
    let kind = |w: What| match w {
        What::Volts => 0,
        What::Turned => 1,
        What::Gate => 2,
        What::Supply => 3,
        What::Pin(_) => 4,
        What::Amps => 5,
        What::Contact => 6,
        What::Watts => 7,
    };
    let (pairs, ..) =
        Pair::paired(&p.a.strains, &p.b.strains, |s: &Strain| Some((p.part(s.part)?, kind(s.what))), |s| (s.part, kind(s.what)));
    for (x, y) in pairs {
        let (s, t) = (x.share(), y.share());
        if !s.is_finite() || !t.is_finite() || s.max(t) < NEAR {
            continue;
        }
        let short = if t > s { "closer to its limit" } else { "further from its limit" };
        let more = format!("{} {}, was {}", y.shown().english(), y.about().english(), x.shown().english());
        let shift = Shift::new(Kind::Limits, Pair::part_name(p.new, y.part), short, more);
        out.push(p.at_part(shift.numbers(s, t, "", Least { by: NEARER, share: 0.0 }), x.part, y.part));
    }
}

fn noise(p: &Pair, out: &mut Vec<Shift>) {
    let chips = |r: &Report| r.noise.supplies.iter().flat_map(|h| h.chips.iter().cloned()).collect::<Vec<_>>();
    let (a, b) = (chips(p.a), chips(p.b));
    let (pairs, ..) = Pair::paired(&a, &b, |q| Some((p.part(q.part)?, p.net(q.net)?)), |q| (q.part, q.net));
    for (x, y) in pairs {
        let (s, t) = (x.volts(), y.volts());
        let (was, is) = both(s, t, "V");
        let short = format!("shakes its supply by {} {}", with((t - s).abs(), "V"), if t > s { "more" } else { "less" });
        let more = format!("{is} on {}, was {was}", Pair::net_name(p.new, y.net));
        let shift = Shift::new(Kind::Noise, Pair::part_name(p.new, y.part), short, more);
        let shift = p.at_part(shift.numbers(s, t, "V", Least::NOISE), x.part, y.part);
        out.push(Shift { net: Some(y.net), was_net: Some(x.net), is_guess: shift.is_guess || x.is_guess || y.is_guess, ..shift });
    }
    let ripples = |r: &Report| {
        r.noise.supplies.iter().flat_map(|h| h.ripples.iter().map(|r| (h.net, r.clone()))).collect::<Vec<_>>()
    };
    let (a, b) = (ripples(p.a), ripples(p.b));
    let (pairs, ..) = Pair::paired(
        &a,
        &b,
        |(n, r)| Some((p.part(r.part)?, p.net(*n)?, r.is_input)),
        |(n, r)| (r.part, *n, r.is_input),
    );
    for ((n, x), (m, y)) in pairs {
        let (was, is) = both(x.volts, y.volts, "V");
        let far = with((y.volts - x.volts).abs(), "V");
        let short = format!("ripple {far} {}", if y.volts > x.volts { "larger" } else { "smaller" });
        let side = if y.is_input { "input" } else { "output" };
        let more = format!("{is} at its {side} {}, was {was}", Pair::net_name(p.new, *m));
        let shift = Shift::new(Kind::Noise, Pair::part_name(p.new, y.part), short, more);
        let shift = p.at_part(shift.numbers(x.volts, y.volts, "V", Least::NOISE), x.part, y.part);
        out.push(Shift { net: Some(*m), was_net: Some(*n), is_guess: shift.is_guess || x.is_guess || y.is_guess, ..shift });
    }
}

fn signals(p: &Behaviours, out: &mut Vec<Shift>) {
    let part = |all: &Behaviour, x: u32| all.parts.get(x as usize).map_or(String::new(), |n| n.0.clone());
    let (pairs, ..) = Pair::paired(
        &p.old.ways,
        &p.new.ways,
        |w| Some((*p.nets.get(&w.net)?, *p.parts.get(&w.from)?, *p.parts.get(&w.to)?)),
        |w| (w.net, w.from, w.to),
    );
    for (x, y) in pairs {
        let open = |w: &crate::Way| w.limit.map(|l| w.height >= l);
        let (was, is) = both(x.height, y.height, "V");
        let far = with((y.height - x.height).abs(), "V");
        let mut more = format!("{is} arrive at {}, was {was}", part(p.new, y.to));
        if let Some(l) = y.limit {
            more += &format!(", {} are needed", with(l, "V"));
        }
        let (short, turn) = match (open(x), open(y)) {
            (Some(true), Some(false)) => ("not enough arrives any more".to_owned(), Turn::Worse),
            (Some(false), Some(true)) => ("enough arrives now".to_owned(), Turn::Better),
            _ => (format!("{far} {} arrives", if y.height > x.height { "more" } else { "less" }), Turn::Other),
        };
        let name = Pair::net_name(p.new, y.net);
        let shift = Shift::new(Kind::Signals, name, short, more).numbers(x.height, y.height, "V", Least::EYE).turn(turn);
        out.push(Shift { net: Some(y.net), was_net: Some(x.net), is_little: shift.is_little && turn == Turn::Other, ..shift });
    }
    let (pairs, ..) = Pair::paired(&p.old.edges, &p.new.edges, |e| p.nets.get(&e.net).copied(), |e| e.net);
    for (x, y) in pairs {
        let far = 100.0 * (y.over - x.over);
        let turn = match (x.is_wild, y.is_wild) {
            (false, true) => Turn::Worse,
            (true, false) => Turn::Better,
            _ => Turn::Other,
        };
        let short = match turn {
            Turn::Worse => "rings now".to_owned(),
            Turn::Better => "doesn't ring any more".to_owned(),
            Turn::Other => format!("goes {:.0} % {} past its end", far.abs(), if far > 0.0 { "further" } else { "less far" }),
        };
        let more = format!("{:.0} % of the step too far at {}, was {:.0} %", 100.0 * y.over, part(p.new, y.to), 100.0 * x.over);
        let shift = Shift::new(Kind::Signals, Pair::net_name(p.new, y.net), short, more);
        let shift = shift.numbers(x.over, y.over, "", Least::OVER).turn(turn);
        out.push(Shift { net: Some(y.net), was_net: Some(x.net), is_little: shift.is_little && turn == Turn::Other, ..shift });
    }
}

/// The same without anything of the power, which may be missing.
struct Behaviours<'a> {
    old: &'a Behaviour,
    new: &'a Behaviour,
    parts: &'a HashMap<u32, u32>,
    nets: &'a HashMap<NetId, NetId>,
}

/// What `new` does differently, seen from `old`, the most important of each kind first. `all` also gives what is so
/// small that the calculation itself could make it, and names each part that is only warmed by others.
pub fn shifts(old: &Behaviour, new: &Behaviour, same: &Same, all: bool) -> Vec<Shift> {
    let mut out = Vec::new();
    let parts: HashMap<u32, u32> = same.parts.iter().map(|&(a, b)| (a as u32, b as u32)).collect();
    let places: HashMap<&str, u32> = new.nets.iter().enumerate().map(|(i, n)| (n.as_str(), i as u32)).collect();
    let net = |(i, n): (usize, &String)| {
        let now = same.nets.get(n).unwrap_or(n);
        Some((NetId(i as u32), NetId(*places.get(now.as_str())?)))
    };
    let nets: HashMap<NetId, NetId> = old.nets.iter().enumerate().filter(|n| !n.1.is_empty()).filter_map(net).collect();
    signals(&Behaviours { old, new, parts: &parts, nets: &nets }, &mut out);
    match (&old.report, &new.report) {
        (Ok(a), Ok(b)) => {
            let p = Pair { old, new, a, b, parts, nets };
            troubles(&p, &mut out);
            supplies(&p, &mut out);
            start(&p, &mut out);
            pace(&p, all, &mut out);
            heat(&p, all, &mut out);
            limits(&p, &mut out);
            noise(&p, &mut out);
        }
        (Err(_), Err(_)) => {}
        (Ok(_), Err(why)) => {
            out.push(Shift::new(Kind::Troubles, "The board", "can't be powered up any more", why.clone()).turn(Turn::Worse));
        }
        (Err(why), Ok(_)) => {
            let more = format!("before: {why}");
            out.push(Shift::new(Kind::Troubles, "The board", "can be powered up now", more).turn(Turn::Better));
        }
    }
    let is_other = |s: &Shift| match (s.before, s.after) {
        (Some(a), Some(b)) => !is_same(a, b),
        _ => true,
    };
    out.retain(|s| is_other(s) && (all || !s.is_little));
    let rank = |s: &Shift| match s.turn {
        Turn::Worse => 0,
        Turn::Better => 1,
        Turn::Other => 2,
    };
    out.sort_by(|a, b| a.kind.cmp(&b.kind).then(rank(a).cmp(&rank(b))).then(b.weight.total_cmp(&a.weight)));
    out
}

/// The whole in a line or two: `1 new mistake. U1 is 8 °C cooler. +3V3 starts 2 ms later.`
pub fn headline(all: &[Shift]) -> String {
    let shown: Vec<&Shift> = all.iter().filter(|s| !s.is_little).collect();
    if shown.is_empty() {
        return "Does the same as before.".to_owned();
    }
    let mut out: Vec<String> = Vec::new();
    let count = |turn: Turn| shown.iter().filter(|s| s.kind == Kind::Troubles && s.turn == turn).count();
    let words = |n: usize| if n == 1 { "mistake" } else { "mistakes" };
    let (new, gone) = (count(Turn::Worse), count(Turn::Better));
    match (new, gone) {
        (0, 0) => {}
        (n, 0) => out.push(format!("{n} new {} in simulation.", words(n))),
        (0, n) => out.push(format!("{n} {} less in simulation.", words(n))),
        (n, m) => out.push(format!("{n} new {} in simulation, {m} gone.", words(n))),
    }
    let mut said = out.len();
    let mut last = "";
    for kind in [Kind::Pace, Kind::Heat, Kind::Start, Kind::Supplies, Kind::Signals, Kind::Noise] {
        if said == 3 {
            break;
        }
        // Without its value, as one says it.
        let Some(s) = shown.iter().find(|s| s.kind == kind) else { continue };
        let name = s.name.split(" (").next().unwrap_or_default();
        let starts_with_number = s.short.starts_with(|c: char| c.is_ascii_digit());
        let is = match () {
            () if !starts_with_number => "",
            () if name.ends_with(" more parts") => "are ",
            () => "is ",
        };
        said += 1;
        match out.last_mut().filter(|_| last == name) {
            Some(line) => *line = format!("{} and {is}{}.", line.trim_end_matches('.'), s.short),
            None => out.push(format!("{name} {is}{}.", s.short)),
        }
        last = name;
    }
    if out.is_empty() {
        out.push(format!("{} {}.", three(shown.len() as f64), if shown.len() == 1 { "difference" } else { "differences" }));
    }
    out.join(" ")
}
