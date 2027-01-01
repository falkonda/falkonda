//! Finds coils for what was asked, and puts two or three side by side.

use crate::ask::{Ask, Kind, Purpose};
use crate::pair::{Link, METALS, link, over_metal, sheet};
use crate::{Coil, Form, Stack, Values, Work, draw, guess};
use rayon::prelude::*;
use std::f64::consts::PI;

/// Where the coil is going to be: what the factory can do, and the board.
#[derive(Clone, PartialEq, Debug)]
pub struct Place {
    pub stack: Stack,
    /// The thinnest track and the smallest gap.
    pub track: f64,
    pub gap: f64,
    /// The smallest hole with its copper.
    pub hole: [f64; 2],
    /// From copper to the edge of the board and to slots.
    pub away: f64,
    /// The edge of the board against the clock, already as far inside as copper has to stay.
    pub edge: Option<Vec<[f64; 2]>>,
}

impl Default for Place {
    fn default() -> Place {
        Place { stack: Stack::usual(2), track: 0.15, gap: 0.15, hole: [0.6, 0.3], away: 0.3, edge: None }
    }
}

#[derive(Clone, Debug)]
pub struct Offer {
    /// In a few words, such as `Round, 2 layers`.
    pub kind: String,
    /// What it is better at than the others here.
    pub best: Vec<&'static str>,
    pub coil: Coil,
    pub work: Work,
    pub values: Values,
    /// For two coils that carry power: how well.
    pub link: Option<Link>,
    /// For one that feels metal: by which part its inductance falls with copper so far away, in millimetres.
    pub feels: Vec<(f64, f64)>,
    /// What one has to know before building it.
    pub notes: Vec<String>,
}

/// Warmer than this by itself, and the search looks for a larger one.
const WARM: f64 = 30.0;
/// Too warm to build.
const HOT: f64 = 80.0;
/// Around a board turns take at most this part of its shorter side, on each side.
const RING: f64 = 0.1;
/// Turns on one layer.
const MOST: usize = 60;
/// Sizes that are tried when none is given, in millimetres.
const SIZES: [f64; 2] = [5.0, 200.0];

/// The coils that do this, the one to take first. The error says what does not fit, and what would.
pub fn offers(ask: &Ask, place: &Place) -> Result<Vec<Offer>, String> {
    let work = Work { hertz: ask.hertz, amps: ask.amps, alternating: 0.0, ambient: ask.ambient };
    let most = place.stack.layers();
    if let Some(n) = ask.layers.filter(|&n| n > most || n == 0) {
        return Err(format!("This board has {most} copper layers, not {n}."));
    }
    if ask.kind == Some(Kind::Edge) && place.edge.is_none() {
        return Err("There is no board edge to follow. Give a size instead, or open a board with an outline.".into());
    }
    let tag = matches!(ask.purpose, Purpose::Tag(_));
    let kinds: Vec<Kind> = match (ask.kind, tag) {
        (Some(k), _) => vec![k],
        (None, true) if place.edge.is_some() && ask.size.is_none() => vec![Kind::Edge],
        (None, true) => vec![Kind::Square],
        _ => vec![Kind::Round, Kind::Square],
    };
    let on: Vec<usize> = match ask.layers {
        Some(n) => vec![n],
        // A single layer needs a second one only for the way back out.
        None => (1..=most).filter(|n| *n == 1 && most > 1 || n.is_multiple_of(2)).collect(),
    };
    // How many layers, and how many of them one after the other. The rest lies side by side with them.
    let counts: Vec<[usize; 2]> = on.iter().flat_map(|&n| (1..=n).filter(move |m| n.is_multiple_of(*m) && (*m == n || m.is_multiple_of(2))).map(move |m| [n, m])).collect();
    let tries: Vec<(Kind, [usize; 2])> = kinds.iter().flat_map(|&k| counts.iter().map(move |&n| (k, n))).collect();
    let mut all: Vec<Offer> = tries.par_iter().filter_map(|&(kind, layers)| one(ask, place, work, kind, layers)).collect();
    if all.is_empty() {
        return Err(why_not(ask, place, work, &tries));
    }
    // Small ones win only if that is wished for, or if they lose little.
    let least = all.iter().map(|o| lost(o, ask)).fold(f64::MAX, f64::min);
    let tight = all.iter().map(|o| o.coil.form.area()).fold(f64::MAX, f64::min);
    let worth = |o: &Offer| {
        let (loss, area) = (lost(o, ask) / least, o.coil.form.area() / tight);
        let hot = (o.values.warmer / WARM - 1.0).max(0.0);
        if ask.small { area + 0.2 * loss + hot } else { loss + 0.4 * area + 0.15 * o.coil.on_layers() as f64 + hot }
    };
    all.sort_by(|a, b| worth(a).total_cmp(&worth(b)));
    all.truncate(3);
    let mark = |all: &mut Vec<Offer>, name: &'static str, of: &dyn Fn(&Offer) -> f64| {
        let mut by: Vec<(usize, f64)> = all.iter().enumerate().map(|(i, o)| (i, of(o))).collect();
        by.sort_by(|a, b| a.1.total_cmp(&b.1));
        if by.len() > 1 && by[0].1 < 0.97 * by[1].1 {
            all[by[0].0].best.push(name);
        }
    };
    mark(&mut all, "smallest", &|o| o.coil.form.area());
    mark(&mut all, "least loss", &|o| lost(o, ask));
    mark(&mut all, "fewest layers", &|o| o.coil.on_layers() as f64);
    Ok(all)
}

/// What is to be small: resistance where a current flows, else one over the quality.
fn lost(o: &Offer, ask: &Ask) -> f64 {
    if let Some(link) = &o.link {
        return 1.0 - link.efficiency;
    }
    if ask.amps > 0.0 { o.values.ohms } else { 1.0 / o.values.quality }
}

fn form(kind: Kind, size: [f64; 2], place: &Place) -> Option<Form> {
    match kind {
        Kind::Round => Some(Form::Round(size[0].min(size[1]))),
        Kind::Square => Some(Form::rectangle(size)),
        Kind::Edge => place.edge.clone().map(Form::Sides),
    }
}

/// The best coil of this form on so many layers.
fn one(ask: &Ask, place: &Place, work: Work, kind: Kind, layers: [usize; 2]) -> Option<Offer> {
    let at = |size: [f64; 2]| -> Option<Offer> {
        let form = form(kind, size, place)?;
        let blank = blank(form, layers, place, ask)?;
        let mut offer = match ask.purpose {
            Purpose::Inductor => plain(&blank, ask.henries?, work, place)?,
            Purpose::Tag(farads) => tuned(&blank, farads, work, place)?,
            Purpose::Metal => feeler(&blank, ask.henries, work, place)?,
            Purpose::Charge { watts, volts, away } => carrier(&blank, [watts, volts, away], ask.henries, work, place)?,
        };
        offer.kind = named(kind, layers);
        Some(offer)
    };
    let fine = |o: &Offer| o.values.warmer <= WARM && o.values.resonance > 4.0 * work.hertz;
    let given = ask.size.or((kind == Kind::Edge).then_some([0.0; 2]));
    let found = match (given, ask.purpose) {
        (Some(size), _) if !ask.small || kind == Kind::Edge => at(size),
        (_, Purpose::Tag(_)) => at([50.0, 30.0]),
        (_, Purpose::Charge { .. }) => at([40.0; 2]),
        (_, Purpose::Metal) => at([14.0; 2]),
        (most, Purpose::Inductor) => {
            // The smallest one that stays cool.
            let most = most.unwrap_or([SIZES[1]; 2]);
            let scale = |s: f64| most.map(|v| v * s);
            let (mut low, mut high) = (SIZES[0] / most[0].max(most[1]), 1.0);
                        // By the first guess alone, as warmth has no need for more.
            let cool = |size: [f64; 2]| {
                let blank = form(kind, size, place).and_then(|f| blank(f, layers, place, ask))?;
                let ohms = rough(&blank, ask.henries?, place).iter().map(Coil::ohms).fold(f64::MAX, f64::min);
                (blank.warmth(|_| ohms * work.amps.powi(2)) < WARM).then_some(())
            };
            for _ in 0..12 {
                let middle = (low * high as f64).sqrt();
                if cool(scale(middle)).is_some() { high = middle } else { low = middle }
            }
            // Whole numbers look better and lose nothing.
            let round = scale(high).map(|v| (2.0 * v).ceil() * 0.5);
            (0..8).find_map(|i| at(round.map(|v| v * 1.06f64.powi(i))).filter(fine))
        }
    };
    found.map(|mut o| {
        if ask.purpose == Purpose::Metal {
            finish(&mut o, ask.purpose);
        }
        remarks(&mut o, place);
        o
    })
}

fn named(kind: Kind, [layers, _]: [usize; 2]) -> String {
    let kind = match kind {
        Kind::Round => "Round",
        Kind::Square => "Square",
        Kind::Edge => "Along the edge",
    };
    format!("{kind}, {layers} layer{}", if layers == 1 { "" } else { "s" })
}

/// A coil without turns yet.
fn blank(form: Form, [layers, after]: [usize; 2], place: &Place, ask: &Ask) -> Option<Coil> {
    let most = place.stack.layers();
    // What is on fewer layers than there are lies on the top ones, except that two lie on the outer ones: their copper is thicker.
    let on: Vec<usize> = match layers {
        2 if most > 2 => vec![0, most - 1],
        _ => (0..layers).collect(),
    };
    let bridge = (layers % 2 == 1).then_some(if layers == 1 { most - 1 } else { layers });
    if bridge.is_some_and(|b| b >= most || on.contains(&b)) {
        return None;
    }
    // One ampere for a hole of 0.3 mm.
    let drill = (0.3 * ask.amps).clamp(place.hole[1], 1.2);
    let hole = [drill + place.hole[0] - place.hole[1], drill].map(|v| (v * 20.0).ceil() / 20.0);
    let on = (0..after).map(|i| on.iter().copied().skip(i).step_by(after).collect()).collect();
    let inside = ask.kind == Some(Kind::Edge) || matches!(ask.purpose, Purpose::Tag(_)) && place.edge.is_some() && ask.size.is_none();
    Some(Coil { form, turns: 1, width: place.track, gap: place.gap, layers: on, bridge, inside, reach: 0.0, turned: false, hole, stack: place.stack.clone(), sheet: None })
}

/// The track that gives this inductance with so many turns, by the first guess: wide tracks reach further in, and that costs inductance.
fn reach(blank: &Coil, turns: usize, henries: f64, place: &Place) -> Option<Coil> {
    let with = |width: f64| Coil { turns, width, ..blank.clone() };
    let (mut low, mut high) = (place.track, 0.5 * blank.form.size().iter().fold(f64::MAX, |a, b| a.min(*b)) / turns as f64);
    if guess(&with(low))? < henries {
        return None;
    }
    for _ in 0..30 {
        let middle = 0.5 * (low + high);
        if guess(&with(middle)).is_some_and(|l| l >= henries) { low = middle } else { high = middle }
    }
    Some(with(low)).filter(|c| draw(c).is_some())
}

/// The same inductance by the field solver: the guess is asked for a little more or less until it fits.
fn exact(blank: &Coil, turns: usize, henries: f64, work: Work, place: &Place) -> Option<(Coil, Values)> {
    let mut asked = henries;
    let mut best: Option<(Coil, Values)> = None;
    for _ in 0..5 {
        let Some(coil) = reach(blank, turns, asked, place) else { break };
        let values = coil.values(work)?;
        let off = values.henries / henries;
        let before = best.as_ref().map_or(f64::MAX, |b| (b.1.henries / henries - 1.0).abs());
        if (off - 1.0).abs() < before {
            best = Some((coil, values));
        }
        if (off - 1.0).abs() < 2e-3 {
            break;
        }
        asked /= off;
    }
    best.filter(|(_, v)| (v.henries / henries - 1.0).abs() < 0.02)
}

/// All coils with about this inductance, one for each number of turns. No field is solved for them.
fn rough(blank: &Coil, henries: f64, place: &Place) -> Vec<Coil> {
    let all: Vec<Coil> = (1..=MOST).filter_map(|n| reach(blank, n, henries, place)).collect();
    if !blank.inside {
        return all;
    }
    // Around a board, the parts need the room within: a narrow ring is worth more there than the best quality.
    let deep = |c: &Coil| c.turns as f64 * c.pitch();
    let least = all.iter().map(deep).fold(f64::MAX, f64::min);
    let most = (RING * blank.form.size().iter().fold(f64::MAX, |a, b| a.min(*b))).max(least);
    all.into_iter().filter(|c| deep(c) <= most).collect()
}

/// The coil with this inductance that loses least: with a steady current the one with the least resistance, else the one
/// with the best quality.
fn least(blank: &Coil, henries: f64, work: Work, place: &Place) -> Option<(Coil, Values)> {
    let mut all = rough(blank, henries, place);
    if work.amps > 0.0 {
        all.sort_by(|a, b| a.ohms().total_cmp(&b.ohms()));
    } else {
        all = by_quality(&all, |c| c.quick_values(work).map_or(0.0, |v| v.quality));
    }
    all.iter().find_map(|c| exact(blank, c.turns, henries, work, place))
}

/// The best first. Quality has one top over the turns: a few spread out find the hill, then its neighbours the top.
fn by_quality(all: &[Coil], quality: impl Fn(&Coil) -> f64 + Sync) -> Vec<Coil> {
    let Some(last) = all.len().checked_sub(1) else { return Vec::new() };
    let look = |at: Vec<usize>| -> Vec<(usize, f64)> { at.into_par_iter().map(|i| (i, quality(&all[i]))).collect() };
    let mut step = (last / 6).max(1);
    let mut seen = look((0..=last).step_by(step).collect());
    while step > 1 {
        step = step.div_ceil(2);
        seen.sort_by(|a, b| b.1.total_cmp(&a.1));
        let at = seen[0].0;
        let next = [at.saturating_sub(step), (at + step).min(last)].into_iter().filter(|i| seen.iter().all(|s| s.0 != *i));
        seen.extend(look(next.collect()));
    }
    seen.sort_by(|a, b| b.1.total_cmp(&a.1));
    seen.iter().filter(|s| s.1 > 0.0).map(|s| all[s.0].clone()).collect()
}

fn offer(coil: Coil, values: Values, work: Work) -> Offer {
    Offer { kind: String::new(), best: Vec::new(), coil, work, values, link: None, feels: Vec::new(), notes: Vec::new() }
}

fn plain(blank: &Coil, henries: f64, work: Work, place: &Place) -> Option<Offer> {
    least(blank, henries, work, place).map(|(coil, values)| offer(coil, values, work))
}

/// The coil that swings with the chip's capacitor at the frequency. What lies between its own turns helps.
fn tuned(blank: &Coil, farads: f64, work: Work, place: &Place) -> Option<Offer> {
    let whirl = (2.0 * PI * work.hertz).powi(2);
    let mut own = 2e-12;
    let mut found = None;
    for _ in 0..4 {
        let henries = 1.0 / (whirl * (farads + own));
        let (coil, values) = least(blank, henries, work, place)?;
        let miss = (values.farads - own).abs();
        own = values.farads;
        found = Some((coil, values));
        if miss < 0.1e-12 {
            break;
        }
    }
    let (coil, values) = found?;
    Some(offer(coil, values, work))
}

/// The best quality in this size, far enough below its own resonance.
fn feeler(blank: &Coil, henries: Option<f64>, work: Work, place: &Place) -> Option<Offer> {
    if let Some(h) = henries {
        return plain(blank, h, Work { amps: 0.0, ..work }, place);
    }
    let widest = 0.5 * blank.form.size()[0];
    let all: Vec<Coil> = (3..=MOST)
        .map(|turns| {
            // Turns up to a third of the way in: what lies further in feels little.
            let width = (0.66 * widest / turns as f64 - place.gap).max(place.track);
            Coil { turns, width, ..blank.clone() }
        })
        .filter(|c| draw(c).is_some())
        .collect();
    let quality = |c: &Coil| c.quick_values(work).filter(|v| v.resonance > 5.0 * work.hertz).map_or(0.0, |v| v.quality);
    let coil = by_quality(&all, quality).into_iter().next()?;
    let values = coil.values(work)?;
    Some(offer(coil, values, work))
}

/// What it feels of copper close by and further away.
fn felt(coil: &Coil, work: Work) -> Vec<(f64, f64)> {
    let [a, b] = coil.form.size();
    let alone = coil.quick_values(work).map_or(0.0, |v| v.henries);
    let at = |part: f64| {
        let away = (2.0 * part * a.min(b)).round().max(1.0) * 0.5;
        over_metal(coil, METALS[0], away, work.hertz).map(|[l, _]| (away, 1.0 - l / alone))
    };
    [0.1, 0.3].into_iter().filter_map(at).collect()
}

/// What a coil for this purpose has to say besides its values.
pub(crate) fn finish(o: &mut Offer, purpose: Purpose) {
    match purpose {
        Purpose::Metal => o.feels = felt(&o.coil, o.work),
        Purpose::Charge { watts, volts, away } => o.link = link(&o.coil, away, load(watts, volts), o.work),
        _ => {}
    }
}

/// What a bridge of diodes makes of the load, in ohms.
fn load(watts: f64, volts: f64) -> f64 {
    8.0 / (PI * PI) * volts * volts / watts
}

/// Two equal coils, each with the inductance at which the load takes the most out of the air.
fn carrier(blank: &Coil, [watts, volts, away]: [f64; 3], henries: Option<f64>, work: Work, place: &Place) -> Option<Offer> {
    let whirl = 2.0 * PI * work.hertz;
    let load = load(watts, volts);
    let amps = watts / volts * PI / (2.0 * 2f64.sqrt());
    let work = Work { amps: 0.0, alternating: amps, ..work };
    let mut coupling = 0.4;
    let mut best: Option<Offer> = None;
    for _ in 0..3 {
        let wanted = henries.unwrap_or(load / (whirl * coupling));
        let (mut coil, _) = least(blank, wanted, work, place)?;
        if work.hertz < 1e6 {
            coil.sheet = Some(sheet(&coil));
        }
        let found = link(&coil, away, load, work)?;
        let values = coil.values(work)?;
        coupling = found.coupling;
        best = Some(Offer { link: Some(found), ..offer(coil, values, work) });
    }
    best
}

pub(crate) fn remarks(o: &mut Offer, place: &Place) {
    let v = o.values;
    if v.warmer >= HOT {
        let hot = if v.warmer >= Values::HOTTEST { "far too warm".to_owned() } else { format!("{:.0} °C warmer than the air", v.warmer) };
        let size = o.coil.form.size();
        let cool = (1..60).map(|i| 1.06f64.powi(i)).find(|s| {
            let larger = match &o.coil.form {
                Form::Round(wide) => Form::Round(wide * s),
                Form::Sides(_) => Form::rectangle(size.map(|v| v * s)),
            };
            let blank = Coil { form: larger, turns: 1, ..o.coil.clone() };
            let ohms = rough(&blank, v.henries, place).iter().map(Coil::ohms).fold(f64::MAX, f64::min);
            blank.warmth(|_| ohms * (o.work.amps.powi(2) + o.work.alternating.powi(2))) < WARM
        });
        let would = cool.map_or("More layers or thicker copper would help.".into(), |s| format!("With {:.0} mm instead of {:.0} it would stay cool.", (size[0] * s).ceil(), size[0]));
        o.notes.push(format!("It gets {hot}. {would}"));
    } else if v.warmer > WARM {
        o.notes.push(format!("It gets {:.0} °C warmer than the air.", v.warmer));
    }
    if v.resonance < 3.0 * o.work.hertz {
        o.notes.push(format!("Its own resonance at {} is close to where it works.", hertz(v.resonance)));
    }
    if o.coil.sheet.is_none() {
        o.notes.push(format!("Nothing else of metal belongs closer than {:.0} mm above or below it.", 0.5 * o.coil.form.size()[0].min(o.coil.form.size()[1])));
    }
    if o.coil.width < 1.01 * place.track {
        o.notes.push("Its tracks are as thin as this board allows.".into());
    }
}

pub(crate) fn hertz(v: f64) -> String {
    match v {
        v if v >= 1e9 => format!("{:.2} GHz", v / 1e9),
        v if v >= 1e6 => format!("{:.3} MHz", v / 1e6).replace(".000 ", " "),
        v => format!("{:.0} kHz", v / 1e3),
    }
}

/// How much fits at most, and what would do.
fn why_not(ask: &Ask, place: &Place, work: Work, tries: &[(Kind, [usize; 2])]) -> String {
    let Some(henries) = ask.henries else {
        return "No coil of tracks fits there. Give it more room, or thinner tracks and gaps.".into();
    };
    let size = ask.size.unwrap_or([SIZES[1]; 2]);
    let most = |kind: Kind, layers: [usize; 2], size: [f64; 2]| -> f64 {
        let Some(blank) = form(kind, size, place).and_then(|f| blank(f, layers, place, ask)) else { return 0.0 };
        (1..=MOST).filter_map(|turns| guess(&Coil { turns, ..blank.clone() }).filter(|_| draw(&Coil { turns, ..blank.clone() }).is_some())).fold(0.0, f64::max)
    };
    let best = tries.iter().map(|&(k, n)| (most(k, n, size), k, n)).max_by(|a, b| a.0.total_cmp(&b.0));
    let Some((fits, kind, layers)) = best else { return "No coil of tracks fits there.".into() };
    if fits >= henries {
        return format!("A coil with {} would fit there, but it gets too warm with {} A at every size up to {:.0} mm. Ask for less current or more layers.", micro(henries), work.amps, size[0]);
    }
    let larger = (1..60).map(|i| size.map(|v| v * 1.05f64.powi(i))).find(|s| most(kind, layers, *s) >= henries);
    let would = larger.map_or(String::new(), |s| format!(" It would fit in {:.0} x {:.0} mm.", s[0].ceil(), s[1].ceil()));
    format!("At most {} fit in {:.0} x {:.0} mm on {} layers with tracks and gaps of {} and {} mm.{would} More layers or thinner tracks help too.", micro(fits), size[0], size[1], layers[0], place.track, place.gap)
}

pub(crate) fn micro(henries: f64) -> String {
    match henries {
        h if h >= 1e-3 => format!("{:.3} mH", h * 1e3),
        h if h >= 99.95e-6 => format!("{:.0} µH", h * 1e6),
        h if h >= 1e-6 => format!("{:.2} µH", h * 1e6),
        h => format!("{:.0} nH", h * 1e9),
    }
}
