//! What the board gives a part: the voltages at its pins and the currents through them, in all states that
//! the simulation knows.

use ecad_bench::{Bench, Does, End, Settings, State, Work, all_pins, is_called};
use ecad_board::{Board, NetId};
use ecad_intent::Intent;
use ecad_roles::{Drawn, Kind, PadRef, Roles};
use ecad_rules::{NoShapes, Rules};
use ecad_schematic::{Design, PinKind};
use std::collections::BTreeMap;

/// What a pin of the old part is on.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pad {
    pub net: String,
    /// In normal use and with all at its most, and then with full and empty batteries.
    pub volts: Vec<f64>,
    /// The most that flows through it.
    pub amps: f64,
    /// A chip whose program or logic sets this net, and what it gives for a 1.
    pub driver: Option<(String, f64)>,
    pub is_ground: bool,
    /// A coil, a motor or a plug is on it, where more can come than the simulation at rest shows.
    pub is_rough: bool,
}

/// Two resistors that set a voltage.
#[derive(Clone, PartialEq, Debug)]
pub struct Divider {
    /// From the output to the pin that compares, and on from there to ground.
    pub upper: (String, f64),
    pub lower: (String, f64),
    /// What the name of the net at its upper end tells, such as `+3V3`.
    pub named: Option<f64>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Given {
    /// By the numbers of the pins.
    pub pads: BTreeMap<String, Pad>,
    /// The voltage that the part makes, the most that is taken from it, and the least that its input has more.
    pub makes: Option<(f64, f64, f64)>,
    pub divider: Option<Divider>,
    /// The most volts between any two nets of the board.
    pub highest: Option<f64>,
    /// Whether one of its pins is on the ground of the board.
    pub had_ground: bool,
}

impl Given {
    /// Powers the board up and looks at one part. `None` in place of a board that can't be powered up, with why.
    pub fn of(board: &Board, design: &Design, reference: &str, settings: &Settings) -> Result<Given, String> {
        let roles = Roles::with_pins(board, &Drawn::default(), &all_pins(board, Some(design)));
        let intent = Intent::of(board, &roles, &Rules::load(board, &NoShapes));
        let bench = Bench::new(board, &roles, &intent, settings);
        let own = roles.parts.iter().position(|p| p.reference == reference);
        let own = own.ok_or_else(|| format!("{reference} is not on the board"))?;
        let states = if bench.inputs.is_empty() { Vec::new() } else { states(&bench)? };
        let is_ground = ground(&roles);
        let volts = |net: NetId| -> Vec<f64> { states.iter().map(|s| s.volts[net.0 as usize]).collect() };
        let amps: Vec<_> = states.iter().map(|s| s.at_pads(&bench)).collect();
        let on = |net: NetId| {
            let all = roles.parts.iter().enumerate().flat_map(|(i, p)| p.pads.iter().enumerate().map(move |(k, q)| (i, k, q)));
            all.filter(move |(i, _, q)| net != NetId::NONE && q.net == net && *i != own)
        };
        let supply_of = |part: usize| {
            let pads = roles.parts[part].pads.iter().filter(|p| p.pin == Some(PinKind::PowerIn) && !is_ground(p.net));
            let least = |net: NetId| volts(net).into_iter().take(2).fold(f64::INFINITY, f64::min);
            pads.map(|p| least(p.net)).filter(|v| v.is_finite() && *v > 0.5).fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))))
        };
        let mut out = Given::default();
        for (k, pad) in roles.parts[own].pads.iter().enumerate().filter(|(_, p)| !p.number.is_empty()) {
            let r = PadRef { part: own as u32, pad: k as u32 };
            let through = amps.iter().filter_map(|a| a.get(&r)).fold(0.0f64, |a, b| a.max(b.abs()));
            if let Some(known) = out.pads.get_mut(&pad.number) {
                known.amps += through;
                continue;
            }
            let gives = |kind| matches!(kind, PinKind::Output | PinKind::Bidirectional | PinKind::TriState);
            let driver = on(pad.net).filter(|(i, _, q)| roles.parts[*i].kind == Kind::Chip && q.pin.is_some_and(gives));
            let driver = driver.filter_map(|(i, ..)| Some((roles.parts[i].reference.clone(), supply_of(i)?)));
            // The ground is on every plug.
            let is_rough = !is_ground(pad.net) && on(pad.net).any(|(i, ..)| matches!(roles.parts[i].kind, Kind::Inductor | Kind::Transformer | Kind::Relay | Kind::Connector));
            let one = Pad {
                net: board.nets[pad.net.0 as usize].clone(),
                volts: volts(pad.net),
                amps: through,
                driver: driver.min_by(|a, b| a.1.total_cmp(&b.1)),
                is_ground: is_ground(pad.net),
                is_rough,
            };
            out.pads.insert(pad.number.clone(), one);
        }
        let net_of = |end: End| match end {
            End::Pad(r) => Some(roles.parts[r.part as usize].pads[r.pad as usize].net),
            End::Net(n) => Some(n),
            _ => None,
        };
        // The voltage at the coil of a converter is not what it makes, but that behind it.
        for (e, element) in bench.elements.iter().enumerate().filter(|(_, e)| e.part == own as u32) {
            let (Does::Linear { .. } | Does::Switching { .. }) = element.does else { continue };
            let (Some(from), Some(to)) = (net_of(element.ends[0]), net_of(element.ends[3])) else { continue };
            let (inputs, outputs) = (volts(from), volts(to));
            let gives = states.iter().map(|s| s.amps[e].get(1).copied().unwrap_or(0.0).abs()).fold(0.0, f64::max);
            let above = inputs.iter().zip(&outputs).map(|(i, o)| i.abs() - o.abs()).fold(f64::INFINITY, f64::min);
            if out.makes.is_none() && let Some(first) = outputs.first() {
                out.makes = Some((*first, gives, above));
            }
        }
        let range = |s: &State| {
            let all = s.volts.iter().filter(|v| v.is_finite());
            all.clone().copied().fold(0.0, f64::max) - all.copied().fold(0.0, f64::min)
        };
        out.highest = states.iter().map(range).reduce(f64::max);
        out.had_ground = out.pads.values().any(|p| p.is_ground);
        out.divider = divider(&roles, own, &is_ground, &|net| ecad_intent::volts(&board.nets[net.0 as usize]));
        Ok(out)
    }

    /// Whether the simulation tells anything.
    pub fn is_powered(&self) -> bool {
        self.pads.values().any(|p| !p.volts.is_empty())
    }
}

fn states(bench: &Bench) -> Result<Vec<State>, String> {
    let normal = bench.run(Work::Normal)?;
    let most = bench.run(Work::Most)?;
    let others = bench.extremes(&normal)?;
    Ok([normal, most].into_iter().chain(others).collect())
}

fn ground(roles: &Roles) -> impl Fn(NetId) -> bool + '_ {
    |net| roles.nets[net.0 as usize].kind == ecad_roles::NetKind::Ground
}

/// The two resistors at the pin that compares, if there is one of each.
fn divider(roles: &Roles, own: usize, is_ground: &dyn Fn(NetId) -> bool, volts: &dyn Fn(NetId) -> Option<f64>) -> Option<Divider> {
    let called = |words: &[&str]| roles.parts[own].pads.iter().find(|p| is_called(&p.function.to_uppercase(), words));
    let net = called(&["FB", "VFB", "ADJ", "ADJUST"]).or_else(|| called(&["VSENSE", "VSNS"]))?.net;
    let (mut upper, mut lower) = (Vec::new(), Vec::new());
    for part in roles.parts.iter().filter(|p| p.kind == Kind::Resistor && p.pads.len() == 2) {
        let Some(at) = part.pads.iter().position(|p| p.net == net && net != NetId::NONE) else { continue };
        let one = (part.reference.clone(), part.value?);
        let end = part.pads[1 - at].net;
        if is_ground(end) { lower.push(one) } else { upper.push((one, volts(end))) }
    }
    let (Some((u, named)), Some(l)) = (upper.pop(), lower.pop()) else { return None };
    (upper.is_empty() && lower.is_empty()).then_some(Divider { upper: u, lower: l, named })
}
