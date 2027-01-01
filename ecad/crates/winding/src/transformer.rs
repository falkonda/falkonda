//! A flat transformer: its windings are tracks, and a core that can be bought goes through slots in the board.
//!
//! Inside the core the field runs straight across the window, so the formulas of P. L. Dowell (1966) hold for what high
//! frequencies add to the resistance, and the energy between the layers gives the leakage. What lies outside of the core
//! is counted as if it lay inside.

use crate::offers::Place;
use crate::{Coil, Form, Values, draw};
use ecad_fields::{WARMER, depth};
use std::f64::consts::PI;

/// Half a core, by the letters that all makers use, in millimetres.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Half {
    pub name: &'static str,
    /// A: width. B: height. C: depth. D: height of the window. E: between the outer legs. F: the middle leg.
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

const fn half(name: &'static str, [a, b, c, d, e, f]: [f64; 6]) -> Half {
    Half { name, a, b, c, d, e, f }
}

/// Flat E cores. Middle of their tolerances, from the open data of OpenMagnetics MAS (Apache 2.0), which has them from the makers.
pub const HALVES: [Half; 8] = [
    half("E14/3.5/5", [14.0, 3.5, 5.0, 2.0, 11.0, 3.0]),
    half("E18/4/10", [18.0, 4.0, 10.0, 2.0, 14.0, 4.0]),
    half("E22/6/16", [21.8, 5.7, 15.8, 3.2, 16.8, 5.0]),
    half("E32/6/20", [31.75, 6.35, 20.33, 3.18, 25.5, 6.35]),
    half("E38/8/25", [38.1, 8.25, 25.4, 4.45, 30.8, 7.6]),
    half("E43/10/28", [43.2, 9.5, 27.9, 5.4, 35.5, 8.1]),
    half("E58/11/38", [58.4, 10.55, 38.1, 6.5, 51.1, 8.1]),
    half("E64/10/50", [64.0, 10.2, 50.8, 5.1, 53.6, 10.2]),
];

/// A ferrite and its losses by Steinmetz: W/m³ from hertz and tesla, for each range up to a frequency.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Material {
    pub name: &'static str,
    pub permeability: f64,
    /// Where it saturates at 100 °C, in tesla.
    pub saturation: f64,
    /// Up to this frequency: factor, its powers of frequency and field, and three numbers for the temperature.
    losses: [[f64; 7]; 2],
}

/// The same source as [`HALVES`].
pub const MATERIALS: [Material; 4] = [
    Material { name: "3C95", permeability: 3000.0, saturation: 0.41, losses: [[150e3, 1.935_967, 1.477_098, 2.859_039, 1.260_423, 0.012_140_64, 6.894_846e-5], [1e6, 4.165_452e-4, 2.073_549, 2.364_236, 1.133_722, 0.006_665_22, 5.265_414e-5]] },
    Material { name: "N87", permeability: 2200.0, saturation: 0.39, losses: [[150e3, 3.033_588, 1.522_43, 2.887_871, 1.492_784, 0.022_452_89, 1.096_612e-4], [1e6, 1.190_999e-4, 2.187_913, 2.335_359, 1.250_467, 0.011_870_52, 7.407_392e-5]] },
    Material { name: "3F36", permeability: 1600.0, saturation: 0.42, losses: [[150e3, 72.920_92, 1.215_143, 3.167_251, 1.166_373, 0.008_346_708, 6.767_17e-5], [1e6, 2.901_005e-4, 2.189_644, 3.007_079, 1.194_271, 0.009_966_984, 8.784_6e-5]] },
    Material { name: "N49", permeability: 1500.0, saturation: 0.4, losses: [[150e3, 168.316_3, 1.141_04, 2.959_128, 1.406_896, 0.020_042_48, 1.506_656e-4], [1e6, 0.012_256_86, 1.893_027, 2.927_198, 1.379_027, 0.019_432_56, 1.708_594e-4]] },
];

impl Material {
    /// Watts in each cubic millimetre.
    pub fn loss(&self, hertz: f64, tesla: f64, warm: f64) -> f64 {
        let [_, k, a, b, c0, c1, c2] = *self.losses.iter().find(|l| hertz <= l[0]).unwrap_or(&self.losses[1]);
        1e-9 * k * hertz.powf(a) * tesla.powf(b) * (c0 - c1 * warm + c2 * warm * warm)
    }
}

/// Two halves, or one and a flat plate.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Core {
    pub half: Half,
    pub plate: bool,
    /// Between the faces of each leg, in millimetres.
    pub gap: f64,
}

/// Even ground faces don't touch everywhere.
const FACES: f64 = 0.005;
const MU0: f64 = 4e-10 * PI;

impl Core {
    pub fn name(&self) -> String {
        if self.plate { format!("{} with a plate", self.half.name) } else { format!("2 x {}", self.half.name) }
    }

    pub fn window(&self) -> f64 {
        self.half.d * if self.plate { 1.0 } else { 2.0 }
    }

    /// Length and area of the way of the field, by IEC 60205.
    pub fn way(&self) -> [f64; 2] {
        let h = self.half;
        let (high, back, outer) = (self.window(), h.b - h.d, 0.5 * (h.a - h.e));
        let (legs, yoke, middle) = (2.0 * outer * h.c, 2.0 * back * h.c, h.f * h.c);
        let parts = [
            (high, legs),
            (h.e - h.f, yoke),
            (high, middle),
            (0.25 * PI * (outer + back), 0.5 * (legs + yoke)),
            (0.25 * PI * (0.5 * h.f + back), 0.5 * (middle + yoke)),
        ];
        let c1: f64 = parts.iter().map(|(l, a)| l / a).sum();
        let c2: f64 = parts.iter().map(|(l, a)| l / (a * a)).sum();
        [c1 * c1 / c2, c1 / c2]
    }

    /// Henries of one turn.
    pub fn one_turn(&self, material: &Material) -> f64 {
        let [length, area] = self.way();
        MU0 * area / (length / material.permeability + 2.0 * (self.gap + FACES))
    }

    /// Degrees above the air for these losses, with air that moves by itself and the winding standing out by this much
    /// on both sides.
    pub fn warmth(&self, watts: f64, out: f64, ambient: f64) -> f64 {
        let h = self.half;
        let high = self.window() + (h.b - h.d) * 2.0;
        let (flat, sides) = (h.a * h.c, 2.0 * high * (h.a + h.c));
        // Of the winding outside one sees its two faces.
        let ends = 4.0 * h.e * out;
        let mut warm = 20.0;
        for _ in 0..80 {
            let each = |factor: f64, long: f64| 1e-6 * (factor * (f64::max(warm, 1.0) / (1e-3 * long)).powf(0.25) + 5.2 * ((546.0 + 2.0 * ambient + warm) / 586.0).powi(3));
            // Lying flat: the face below gives off half of what the one above does.
            let takes = (flat + 0.5 * ends) * (each(1.32, h.a.min(h.c)) + each(0.66, h.a.min(h.c))) + sides * each(1.42, high);
            warm = 0.5 * (warm + (watts / takes).min(Values::HOTTEST));
        }
        warm
    }
}

/// What it has to do. Both windings see a square wave that stays as long on each side, as from a full bridge.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Task {
    pub input: f64,
    pub output: f64,
    /// Out of the second winding.
    pub amps: f64,
    pub hertz: f64,
    pub ambient: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Transformer {
    pub core: Core,
    pub material: Material,
    /// The first winding has its pads below the core, the second one above.
    pub windings: [Coil; 2],
    pub task: Task,
    /// What it is better at than the others here.
    pub best: Vec<&'static str>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Does {
    /// Without a load, in volts.
    pub output: f64,
    /// Highest field in the core, in tesla.
    pub tesla: f64,
    /// Seen from the first winding, in henries.
    pub magnetizing: f64,
    pub leakage: f64,
    /// At 20 °C for steady current, and at the frequency.
    pub ohms: [f64; 2],
    pub ohms_there: [f64; 2],
    /// In watts, once it is warm.
    pub core: f64,
    pub copper: f64,
    pub warmer: f64,
}

impl Transformer {
    pub fn turns(&self) -> [usize; 2] {
        [0, 1].map(|i| self.windings[i].all_turns())
    }

    pub fn does(&self) -> Does {
        let (t, h) = (self.task, self.core.half);
        let turns = self.turns().map(|n| n as f64);
        let [_, area] = self.core.way();
        let tesla = t.input / (4.0 * t.hertz * turns[0] * area * 1e-6);
        let amps = [t.amps * turns[1] / turns[0], t.amps];
        let broad = 0.5 * (h.e - h.f);
        // From the top: where each layer lies, to which winding it belongs, and amperes times turns on it.
        let mut layers: Vec<(f64, f64, usize, f64)> = Vec::new();
        for (i, w) in self.windings.iter().enumerate() {
            for on in &w.layers {
                let share = w.turns as f64 * amps[i] / on.len() as f64 * if i == 0 { 1.0 } else { -1.0 };
                layers.extend(on.iter().map(|&l| (w.stack.heights[l], w.stack.thickness[l], i, share)));
            }
        }
        layers.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mean = |w: &Coil| w.windings().map_or(0.0, |t| t.turns.iter().map(|t| t.outline.length()).sum::<f64>() / t.turns.len() as f64);
        let around = [0, 1].map(|i| mean(&self.windings[i]));
        let both = 0.5 * (around[0] + around[1]);
        let ohms = [0, 1].map(|i| self.windings[i].ohms());
        // The field between the layers, in amperes across the window, when the currents of both windings cancel.
        let (mut field, mut energy, mut more) = (0.0, 0.0, [0.0; 2]);
        for (k, &(height, thick, i, step)) in layers.iter().enumerate() {
            let w = &self.windings[i];
            let (before, after) = (field, field + step);
            energy += thick * (before * before + before * after + after * after) / 3.0;
            if let Some(next) = layers.get(k + 1) {
                energy += (height - 0.5 * thick - next.0 - 0.5 * next.1).max(0.0) * after * after;
            }
            let fill = (w.turns as f64 * w.width / broad).min(1.0);
            let x = thick / depth(t.hertz, 1.0) * fill.sqrt();
            let first = (x.sinh() + x.sin()) / (x.cosh() - x.cos());
            let second = (x.sinh() - x.sin()) / (x.cosh() + x.cos());
            let m = (after + before) / step;
            more[i] += 0.5 * x * (first + m * m * second) / w.on_layers() as f64;
            field = after;
        }
        let ohms_there = [0, 1].map(|i| ohms[i] * more[i].max(1.0));
        let leakage = MU0 * both / broad * energy / (amps[0] * amps[0]);
        let [length, _] = self.core.way();
        let volume = length * area;
        let out = 0.5 * (self.size()[1] - h.c);
        let lost = |warm: f64| {
            let at = t.ambient + warm;
            let core = volume * self.material.loss(t.hertz, tesla, at);
            let copper: f64 = (0..2).map(|i| amps[i].powi(2) * ohms_there[i]).sum::<f64>() * (1.0 + WARMER * (at - 20.0));
            [core, copper]
        };
        let warmer = (0..30).fold(20.0, |warm, _| 0.5 * (warm + self.core.warmth(lost(warm).iter().sum(), out, t.ambient)));
        let [core, copper] = lost(warmer);
        Does { output: t.input * turns[1] / turns[0], tesla, magnetizing: self.core.one_turn(&self.material) * turns[0] * turns[0], leakage, ohms, ohms_there, core, copper, warmer }
    }

    /// Of everything: the core, and the windings that stand out of it.
    pub fn size(&self) -> [f64; 2] {
        let mut high = 0.5 * self.core.half.c;
        for (i, w) in self.windings.iter().enumerate() {
            if let Some(d) = draw(w) {
                let [low, top] = d.bounds();
                high = high.max(if i == 0 { -low[1] } else { top[1] }).max(-low[1]).max(top[1]);
            }
        }
        [self.core.half.a, 2.0 * high]
    }

    /// The slots for the three legs: lower left and upper right corner.
    pub fn slots(&self) -> [[[f64; 2]; 2]; 3] {
        let h = self.core.half;
        let y = 0.5 * h.c + ROOM;
        let outer = [0.5 * h.e - ROOM, 0.5 * h.a + ROOM];
        [[[-0.5 * h.f - ROOM, -y], [0.5 * h.f + ROOM, y]], [[-outer[1], -y], [-outer[0], y]], [[outer[0], -y], [outer[1], y]]]
    }
}

/// Between a leg and its slot: cores are up to 2 % larger than they say.
const ROOM: f64 = 0.35;

/// What one hole can carry.
const AMPS: f64 = 10.0;

/// Which layer belongs to which winding, from the top. The windings take turns, which keeps the field between them low.
const ORDERS: [&[u8]; 9] = [b"PSSP", b"SPPS", b"PPSS", b"PSPPSP", b"SPSSPS", b"PSPSSPSP", b"SPSPPSPS", b"PSSPPSSP", b"SPPSSPPS"];

/// The best of each core for this task, the one to take first.
pub fn transformers(task: Task, place: &Place) -> Result<Vec<Transformer>, String> {
    let layers = place.stack.layers();
    if layers < 4 {
        return Err("A flat transformer needs at least 4 copper layers: two for each winding, as the inner end of each comes back out on the second one.".into());
    }
    if task.amps.max(task.amps * task.output / task.input) > AMPS {
        return Err(format!("More than {AMPS:.0} A need several holes at each end of a winding. That is not there yet."));
    }
    if !(20e3..=1e6).contains(&task.hertz) {
        return Err("Flat transformers are worked out from 20 kHz to 1 MHz.".into());
    }
    let board = place.stack.heights[0] - place.stack.heights[layers - 1] + place.stack.thickness[0];
    let mut all: Vec<(f64, Transformer, Does)> = Vec::new();
    let room = place.edge.as_ref().map(|e| crate::Form::Sides(e.clone()).size());
    let mut large = false;
    for h in HALVES {
        let mut best: Option<(f64, Transformer, Does)> = None;
        for plate in [true, false] {
            let core = Core { half: h, plate, gap: 0.0 };
            if core.window() < board + 0.15 {
                continue;
            }
            for order in ORDERS.iter().filter(|o| o.len() == layers) {
                let on = |who: u8| (0..layers).filter(|&i| order[i] == who).collect::<Vec<_>>();
                let side_by_side = |who: u8| {
                    let on = on(who);
                    (2..=on.len()).step_by(2).filter(|m| on.len().is_multiple_of(*m)).map(|m| (0..m).map(|i| on.iter().copied().skip(i).step_by(m).collect()).collect()).collect::<Vec<Vec<Vec<usize>>>>()
                };
                let second = side_by_side(b'S');
                for lay in side_by_side(b'P').iter().flat_map(|p| second.iter().map(move |s| [p.as_slice(), s.as_slice()])) {
                for each in 1..=20 {
                    let first = each * lay[0].len();
                    let second = (first as f64 * task.output / task.input / lay[1].len() as f64).round().max(1.0) as usize;
                    let got = task.input * (second * lay[1].len()) as f64 / first as f64;
                    if !(0.95..=1.1).contains(&(got / task.output)) {
                        continue;
                    }
                    let amps = [task.amps * task.output / task.input, task.amps];
                    let Some(windings) = wound(h, [each, second], lay, amps, place) else { continue };
                    for material in MATERIALS {
                        let t = Transformer { core, material, windings: windings.clone(), task, best: Vec::new() };
                        if room.is_some_and(|r| (0..2).any(|d| t.size()[d] > r[d])) {
                            large = true;
                            continue;
                        }
                        let does = t.does();
                        let lost = does.core + does.copper;
                        if does.tesla < 0.6 * material.saturation && does.warmer < 60.0 && best.as_ref().is_none_or(|b| lost < 0.98 * b.0) {
                            best = Some((lost, t, does));
                        }
                    }
                }
                }
            }
        }
        all.extend(best);
    }
    // The smallest core that stays cool comes first, then the larger ones as long as they lose clearly less.
    all.sort_by(|a, b| (a.2.warmer > 40.0).cmp(&(b.2.warmer > 40.0)));
    let Some(first) = all.iter().map(|a| a.0).next() else {
        if large {
            return Err("The flat cores that do this are larger than the board.".into());
        }
        return Err(format!("No flat E core up to 64 mm stays cool with {:.0} W on {layers} layers. More layers, thicker copper or another frequency would help.", task.output * task.amps));
    };
    let mut kept = vec![first];
    let mut out: Vec<Transformer> = Vec::new();
    for (lost, t, _) in all {
        if out.is_empty() || lost < 0.85 * kept[kept.len() - 1] - 3e-3 * task.output * task.amps {
            kept.push(lost);
            out.push(t);
        }
    }
    out.truncate(3);
    if out.len() > 1 {
        out[0].best.push("smallest");
        if let Some(last) = out.last_mut() {
            last.best.push("least loss");
        }
    }
    Ok(out)
}

/// Both windings around the middle leg, each as wide as the window allows.
fn wound(h: Half, turns: [usize; 2], layers: [&[Vec<usize>]; 2], amps: [f64; 2], place: &Place) -> Option<[Coil; 2]> {
    let broad = 0.5 * (h.e - h.f) - 2.0 * (ROOM + place.away);
    let gap = place.gap.max(0.2);
    let blank = |i: usize| -> Option<Coil> {
        let width = (broad + gap) / turns[i] as f64 - gap;
        let drill = (0.3 * amps[i]).clamp(place.hole[1], 2.0);
        let hole = [drill + place.hole[0] - place.hole[1], drill];
        (width >= place.track).then(|| Coil { form: Form::Round(1.0), turns: turns[i], width, gap, layers: layers[i].to_vec(), bridge: None, inside: false, reach: 0.0, turned: false, hole, stack: place.stack.clone(), sheet: None })
    };
    let coils = [blank(0)?, blank(1)?];
    // Between the middle leg and the turns lie the inner ends and holes, those of the first winding below, of the second above.
    let needs = [0, 1].map(|i| coils[i].gap + 0.5 * coils[i].width + (0.5 * coils[i].width).max(coils[i].beyond() + 0.5 * coils[i].hole[0]));
    let x = 0.5 * h.f + ROOM + place.away + broad;
    let inner = |i: usize| 0.5 * h.c + ROOM + place.away + needs[i];
    let mut out = coils;
    for (i, w) in out.iter_mut().enumerate() {
        let deep = w.turns as f64 * w.pitch() - w.gap;
        // The side with its pads also has the holes outside of the turns.
        // They stand past the turns of the other winding.
        w.reach = (0.5 * w.width + w.gap + 0.5 * w.hole[0] - w.beyond()).max(0.0);
        let more = w.more();
        let (low, high) = (inner(0) + deep + if i == 0 { more } else { 0.0 }, inner(1) + deep + if i == 1 { more } else { 0.0 });
        let mut points = vec![[-x, -low], [x, -low], [x, high], [-x, high]];
        if i == 1 {
            // Its first side is the upper one.
            points.iter_mut().for_each(|p| *p = [-p[0], -p[1]]);
            w.turned = true;
        }
        w.form = Form::Sides(points);
        draw(w)?;
    }
    Some(out)
}
