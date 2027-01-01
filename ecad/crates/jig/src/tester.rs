//! What is measured through the needles, how each of them is wired, and the program for the controller board.

use crate::Frame;
use crate::judge::{self, BEFORE, FEED, HEAD, JUDGED, MAGIC, MOST, NAME, PLACE, ROW, Row};
use ecad_bench::{Act, Ask as Broken, First, GoesOn, Level, Settings, Trial, Trials, three};
use ecad_board::{Board, NetId};
use ecad_roles::NetKind;
use ecad_schematic::Design;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// The program for a Raspberry Pi Pico, made from `firmware/`.
const PROGRAM: &[u8] = include_bytes!("../data/tester.bin");
/// From each needle to its channel, in ohms.
pub const SERIES: f64 = 100e3;
/// Of the Pico, which the channels may not pass.
const FULL: f64 = 3.3;
/// A little current before the power comes, through this and a diode, from a pin of the Pico.
const TRICKLE: f64 = 1e3;
const TRICKLE_AMPS: f64 = 2.6e-3;
/// The resistors of 1 %, and the reference, together.
const ROUGH: f64 = 0.025;
/// What the converter itself is off, in volts at its pin.
const STEPS: f64 = 4e-3;
/// How long a board needs until it is at rest, in milliseconds.
const SETTLES: u32 = 500;
/// More than that is not for bare hands and not for these resistors.
const HIGHEST: f64 = 60.0;

/// What hangs at each channel besides its series resistor: the same for all of a frame.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Divider {
    /// To ground, in ohms.
    pub down: f64,
    /// The same to 3.3 V, for voltages below zero.
    pub is_lifted: bool,
}

impl Divider {
    /// The finest that still bears these voltages.
    fn new(low: f64, high: f64) -> Option<Divider> {
        let is_lifted = low < -0.3;
        [100e3, 33e3, 12e3, 5.6e3].into_iter().map(|down| Divider { down, is_lifted }).find(|d| {
            let (a, b) = d.span();
            low >= a * 0.97 - 0.31 * f64::from(!is_lifted) && high <= b * 0.97
        })
    }

    fn across(&self) -> f64 {
        if self.is_lifted { self.down / 2.0 } else { self.down }
    }

    /// How many times smaller a voltage gets.
    fn gain(&self) -> f64 {
        (SERIES + self.across()) / self.across()
    }

    fn lift(&self) -> f64 {
        if self.is_lifted { FULL / 2.0 * SERIES / (SERIES + self.across()) } else { 0.0 }
    }

    /// The least and the most that can be told.
    pub fn span(&self) -> (f64, f64) {
        (-self.lift() * self.gain(), (FULL - self.lift()) * self.gain())
    }

    /// What the converter sees of a voltage.
    pub fn sees(&self, volts: f64) -> f64 {
        (volts / self.gain() + self.lift()).clamp(-0.05, FULL + 0.05)
    }

    /// What it takes from a net, as a resistor.
    fn loads(&self) -> f64 {
        SERIES + self.across()
    }
}

/// What a person can change.
#[derive(Clone, Default, Debug)]
pub struct Wants {
    /// The chips have their programs already, so what is at their pins is told and not judged.
    pub has_program: bool,
    /// Nets that are not measured.
    pub without: BTreeSet<NetId>,
    pub settles: Option<u32>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Channel {
    pub net: NetId,
    pub name: String,
    pub channel: u16,
    /// On a good board: what it has, and the least and the most.
    pub good: f64,
    pub range: (f64, f64),
    pub is_judged: bool,
    /// The board gets its power here, with so many volts.
    pub feed: Option<f64>,
    /// The least that is there before the power, if nothing is shorted, in volts.
    pub before: Option<f64>,
}

pub struct Tester {
    pub name: String,
    pub divider: Divider,
    pub channels: Vec<Channel>,
    pub settles: u32,
    pub trials: Trials,
    pub cautions: Vec<String>,
}

/// What becomes of a fault in this frame.
#[derive(Clone, PartialEq, Debug)]
pub enum Seen {
    /// The board gets no power at all.
    Before(NetId),
    /// The supply is switched off again at once.
    Falls(NetId),
    /// This net is the first that is wrong.
    Wrong(NetId),
    No,
}

impl Tester {
    /// Works out what the nets under the needles have on a good board and with each fault. Takes as long as `ecad broken`.
    pub fn new(board: &Board, design: Option<&Design>, know: &Settings, frame: &Frame, wants: &Wants, goes_on: &GoesOn) -> Result<Tester, String> {
        let first = First::of(board.clone(), design, know)?;
        if first.is_stopped {
            return Err("this board is made for the mains. A frame that somebody printed at home is no place to put mains on it".into());
        }
        let kind = |n: NetId| NetKind::of_name(&board.nets[n.0 as usize]).unwrap_or(NetKind::Signal);
        let nets: BTreeSet<NetId> = frame.needles.iter().map(|n| n.net).filter(|n| kind(*n) != NetKind::Ground && !wants.without.contains(n)).collect();
        let (low, high) = first.cases.volts.iter().fold((0.0, 0.0), |r: (f64, f64), v| (r.0.min(*v), r.1.max(*v)));
        if high.max(-low) > HIGHEST {
            return Err(format!("this board has {} V, and a frame like this one ends at {HIGHEST:.0} V", three(high.max(-low))));
        }
        let divider = Divider::new(low, high * 1.02).ok_or("no divider fits the voltages of this board")?;
        let nets: Vec<NetId> = nets.into_iter().collect();
        if nets.is_empty() {
            return Err("the needles reach nothing but ground".into());
        }
        if nets.len() + 2 > MOST {
            return Err(format!("the needles reach {} nets, and one Pico measures {}. Leave some out with --without", nets.len(), MOST - 2));
        }
        let ask = Broken { test: nets.clone(), loads: nets.iter().map(|n| (*n, divider.loads())).collect(), ..Broken::default() };
        let trials = Trials::of(board.clone(), design, know, &ask, goes_on)?;
        let mut cautions = Vec::new();
        let steps = |act: Act| first.steps.iter().filter(move |s| s.act == act);
        let feeds: BTreeSet<NetId> = steps(Act::Feed).filter_map(|s| s.net).collect();
        let least: BTreeMap<NetId, f64> = steps(Act::Ohms).filter_map(|s| Some((s.net?, s.range?.0))).collect();
        let channels: Vec<Channel> = nets.iter().enumerate().filter_map(|(i, &net)| {
            let (good, (a, b)) = trials.good[trials.places.iter().position(|p| *p == net)?];
            let more = ROUGH * good.abs() + STEPS * divider.gain();
            // Through a diode and a resistor comes so much that a short of 10 Ω is told from a good board.
            let before = least.get(&net).map(|ohms| (0.5 * ohms).min(5.0) * TRICKLE_AMPS).filter(|v| v / divider.gain() > 2e-3);
            Some(Channel {
                net, name: trials.name(net).to_owned(), channel: i as u16 + 2, good, range: (a - more, b + more),
                is_judged: !trials.loose.contains(&net) && !(wants.has_program && trials.programmed.contains(&net)),
                feed: feeds.contains(&net).then_some(good), before,
            })
        }).collect();
        for net in feeds.iter().filter(|n| !nets.contains(n)) {
            cautions.push(format!("No needle reaches {}, where the board gets its power. Plug its supply in by hand, through the switch.", trials.name(*net)));
        }
        if feeds.is_empty() {
            cautions.push("Nothing says where this board gets its power. Plug it in by hand, through the switch.".into());
        }
        let few: Vec<&Channel> = channels.iter().filter(|c| c.feed.is_some() && frame.needles.iter().filter(|n| n.net == c.net).count() < 2).collect();
        if !few.is_empty() {
            cautions.push(format!("Only one needle feeds {}. It bears 1 A at the most.", few.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ")));
        }
        let name = board.path.file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        Ok(Tester { name, divider, channels, settles: wants.settles.unwrap_or(SETTLES), trials, cautions })
    }

    pub fn muxes(&self) -> usize {
        (self.channels.len() + 2).div_ceil(16)
    }

    fn row(&self, c: &Channel) -> Row {
        let d = &self.divider;
        let uv = |v: f64| (v * 1e6).round() as i32;
        let mut name = [0; NAME];
        // Cut between letters.
        let mut end = c.name.len().min(NAME - 1);
        while !c.name.is_char_boundary(end) {
            end -= 1;
        }
        name[..end].copy_from_slice(&c.name.as_bytes()[..end]);
        Row {
            channel: c.channel,
            flags: if c.is_judged { JUDGED } else { 0 } | if c.before.is_some() { BEFORE } else { 0 } | if c.feed.is_some() { FEED } else { 0 },
            low: uv(d.sees(c.range.0)), high: uv(d.sees(c.range.1)),
            scale: (d.gain() * 1000.0).round() as i32, shift: uv(-d.lift() * d.gain()),
            open: c.before.map_or(0, |v| uv(d.sees(v))),
            name,
        }
    }

    /// What the program reads from the flash.
    fn table(&self) -> Vec<u8> {
        let mut out = vec![0; HEAD];
        out[..4].copy_from_slice(&MAGIC);
        out[4..6].copy_from_slice(&(self.channels.len() as u16).to_le_bytes());
        out[6] = self.muxes() as u8;
        out[8..12].copy_from_slice(&self.settles.to_le_bytes());
        let name: Vec<u8> = self.name.bytes().filter(u8::is_ascii_graphic).take(HEAD - 17).collect();
        out[16..16 + name.len()].copy_from_slice(&name);
        self.channels.iter().for_each(|c| out.extend(self.row(c).write()));
        out
    }

    /// The file that is dropped on a Pico: the program, and the table for this board behind it.
    pub fn uf2(&self) -> Vec<u8> {
        let table = self.table();
        let pieces = PROGRAM.chunks(256).enumerate().map(|(k, c)| (256 * k as u32, c));
        let pieces: Vec<(u32, &[u8])> = pieces.chain(table.chunks(256).enumerate().map(|(k, c)| (PLACE + 256 * k as u32, c))).collect();
        let mut out = Vec::new();
        for (k, (at, piece)) in pieces.iter().enumerate() {
            for word in [0x0A32_4655, 0x9E5D_5157, 0x2000, 0x1000_0000 + at, 256, k as u32, pieces.len() as u32, 0xE48B_FF56] {
                out.extend(word.to_le_bytes());
            }
            out.extend(*piece);
            out.resize(512 * (k + 1) - 4, 0);
            out.extend(0x0AB1_6F30u32.to_le_bytes());
        }
        out
    }

    /// What this net has with a fault.
    pub fn reads(&self, trial: &Trial, net: NetId) -> f64 {
        self.trials.places.iter().position(|p| *p == net).and_then(|i| trial.reads.get(i)).copied().unwrap_or(0.0)
    }

    /// Whether a fault shorts this supply before there is any power: what feeds it gives all it can and it still has nothing.
    pub fn is_shorted(&self, trial: &Trial, c: &Channel) -> bool {
        c.before.is_some() && trial.takes.is_some_and(|(now, usual)| now > 2.0 * usual) && self.reads(trial, c.net).abs() < 0.05 * c.good.abs()
    }

    /// What the frame says of a fault, by the same rules as its program.
    pub fn sees(&self, trial: &Trial) -> Seen {
        if trial.reads.is_empty() {
            return Seen::No;
        }
        if let Some(c) = self.channels.iter().find(|c| c.feed.is_some() && self.is_shorted(trial, c)) {
            return Seen::Before(c.net);
        }
        let at = |c: &Channel| (self.divider.sees(self.reads(trial, c.net)) * 1e6) as i32;
        let falls = |c: &&Channel| c.feed.is_some() && self.reads(trial, c.net).abs() * 2.0 < c.range.0.abs();
        if let Some(c) = self.channels.iter().find(falls) {
            return Seen::Falls(c.net);
        }
        match self.channels.iter().find(|c| c.is_judged && !self.row(c).is_right(at(c))) {
            Some(c) => Seen::Wrong(c.net),
            None => Seen::No,
        }
    }

    /// Of the faults that change something: those that are found, and all.
    pub fn found(&self) -> (usize, usize) {
        let all = self.trials.all.iter().filter(|t| t.level <= Level::Wrong);
        (all.clone().filter(|t| self.sees(t) != Seen::No).count(), all.count())
    }

    /// Faults that change something and that the frame doesn't see, the worst first.
    pub fn missed(&self) -> Vec<&Trial> {
        self.trials.all.iter().filter(|t| t.level <= Level::Wrong && self.sees(t) == Seen::No).collect()
    }

    /// Supplies that are so close to zero ohms, or so high, that a short is only seen once there is power.
    pub fn late(&self) -> Vec<&str> {
        self.channels.iter().filter(|c| c.feed.is_some() && c.before.is_none()).map(|c| c.name.as_str()).collect()
    }

    /// `1 C5`: the multiplexer and its input.
    pub fn place(&self, c: &Channel) -> String {
        format!("{} C{}", c.channel / 16 + 1, c.channel % 16)
    }

    /// Each needle with its wire, as a table (CSV).
    pub fn wires(&self, frame: &Frame) -> String {
        let quoted = |s: &str| if s.contains([',', '"']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_owned() };
        let mut out = "Needle,Net,Right from above (mm),Up (mm),Needle type,Goes to,Should be (V)\n".to_owned();
        let mut wired = BTreeSet::new();
        for (i, n) in frame.needles.iter().enumerate() {
            let own = self.channels.iter().find(|c| c.net == n.net);
            let (to, should) = match own {
                None => ("ground of the Pico and minus of the supply".to_owned(), "0".to_owned()),
                Some(c) => {
                    let mut all = Vec::new();
                    if wired.insert(c.net) {
                        all.push(format!("through 100 kΩ to multiplexer {}", self.place(c)));
                        if c.before.is_some() {
                            all.push("through 1 kΩ and a 1N4148 (its stripe here) to GP28".to_owned());
                        }
                    }
                    if c.feed.is_some() {
                        all.push(format!("to the switched supply, {} V", three(c.good)));
                    }
                    if all.is_empty() {
                        all.push(format!("to the other needle of {}", c.name));
                    }
                    (all.join("; "), format!("{} to {}", three(c.range.0), three(c.range.1)))
                }
            };
            let name = own.map_or_else(|| self.trials.name(n.net), |c| &c.name);
            let (x, y) = (f64::from(n.at.x) * 1e-6, f64::from(n.at.y) * 1e-6);
            let _ = writeln!(out, "{},{},{x:.2},{y:.2},{},{},{}", i + 1, quoted(name), n.needle.name, quoted(&to), quoted(&should));
        }
        out
    }

    /// What to buy and what to do, in few words.
    pub fn guide(&self, frame: &Frame) -> String {
        let mut out = format!("# Test frame for {}\n\n", self.name);
        let _ = writeln!(out, "**Falkonda works this out and nobody has checked it. Use a supply that limits its current.**\n\n## Buy\n");
        let mut kinds: BTreeMap<(&str, &str), (usize, f64)> = BTreeMap::new();
        frame.needles.iter().for_each(|n| kinds.entry((n.needle.name, n.needle.sleeve)).or_insert((0, n.needle.hole)).0 += 1);
        for ((name, sleeve), (count, hole)) in kinds {
            let _ = writeln!(out, "- {count} needles {name} with sleeves {sleeve} (a hole of {hole} mm)");
        }
        let muxes = self.muxes();
        let feeds: Vec<String> = self.channels.iter().filter_map(|c| c.feed.map(|v| format!("{} with {} V", c.name, three(v)))).collect();
        let before = self.channels.iter().filter(|c| c.before.is_some()).count();
        let _ = writeln!(out, "- 4 threaded rods M4, {:.0} mm, with 4 nuts and 4 wing nuts\n- a Raspberry Pi Pico\n- {muxes} × CD74HC4067 on a small board (16 channels each)", frame.rods);
        let twice = if self.divider.is_lifted { 2 } else { 1 };
        let _ = writeln!(out, "- resistors, 1 %: {} × 100 kΩ, {} × {} kΩ", self.channels.len(), self.channels.len() * twice, three(self.divider.down / 1e3));
        let _ = writeln!(out, "- a reference LM4040 with 2.5 V, and 1 kΩ for it\n- {before} × 1N4148 and {before} × 1 kΩ\n- a relay board that switches with 3.3 V\n- a push button, a green and a red lamp with 330 Ω each");
        if frame.needles.iter().any(|n| n.low > 0.1) {
            let _ = writeln!(out, "\nSome needles stand on pins. The gauge takes them as long as in the 3D model, so cut pins to one length.");
        }
        let _ = writeln!(out, "\n## Print\n\n`base.stl`, `plate.stl`, `lid.stl` and `gauge.stl` as they lie, without supports, 0.2 mm layers, four walls. Try a sleeve in the plate first. Too tight? `--wider 0.3`.");
        let hold = match frame.held { crate::Held::Holes => "over the two pins", crate::Held::Edge => "into the rim" };
        let _ = writeln!(out, "\n## Build\n\n1. Push the rods up through the base and the plate. Their nuts sit below in the base.\n2. Lay the gauge {hold} of the plate. Push each sleeve with its needle up from below until the needle touches the gauge. A drop of glue holds it.\n3. Solder the wires as `wires.csv` says. `wires.svg` shows the needles from below with their numbers.");
        let _ = writeln!(out, "4. All multiplexers together: SIG to GP26, S0 to S3 to GP2 to GP5, VCC to 3V3, GND to ground. EN of the first to GP6, of the second to GP7, and so on.");
        let lifted = if self.divider.is_lifted { ", and the same to 3V3" } else { "" };
        let _ = writeln!(out, "5. At each input that wires.csv names: {} kΩ to ground{lifted}. The 100 kΩ sit at the side of the needles.", three(self.divider.down / 1e3));
        let _ = writeln!(out, "6. Multiplexer 1 C0: the LM4040, with 1 kΩ to 3V3. Multiplexer 1 C1: ground.\n7. Relay at GP0, button from GP1 to ground, green lamp at GP22, red lamp at GP27.");
        match feeds.is_empty() {
            true => { let _ = writeln!(out, "8. The supply goes through the relay to the plug of the board."); }
            false => { let _ = writeln!(out, "8. The supply goes through the relay to the needles of {}.", feeds.join(", ")); }
        }
        let _ = writeln!(out, "9. Hold BOOTSEL while you plug the Pico in, and drop `tester.uf2` on it.");
        let _ = writeln!(out, "\n## Test\n\nLay the board in, lid on, wing nuts down until the legs are about to touch. Press the button: green is good, red is bad. A serial terminal on the USB port says which net is wrong, and any letter sent there starts a test too.");
        let (found, all) = self.found();
        let _ = writeln!(out, "\n## What it finds\n\nEach part was broken in the simulation, one at a time. The frame finds {found} of the {all} faults that change a voltage or harm something. It doesn't find:\n");
        for t in self.missed() {
            let _ = writeln!(out, "- {} {}: {}", self.trials.parts[t.part as usize], t.what, t.happens);
        }
        let loose: Vec<&str> = self.channels.iter().filter(|c| !c.is_judged).map(|c| c.name.as_str()).collect();
        if !loose.is_empty() {
            let _ = writeln!(out, "\nTold but not judged, as nothing holds them still: {}.", loose.join(", "));
        }
        let late = self.late();
        if !late.is_empty() {
            let _ = writeln!(out, "\nA short on {} is only seen once the power is on.", late.join(", "));
        }
        for c in frame.cautions.iter().chain(&self.cautions) {
            let _ = writeln!(out, "\n> {c}");
        }
        out
    }

    /// The needles as one sees them from below, where the wires go, each with its number.
    pub fn drawing(&self, frame: &Frame) -> String {
        let [w, h, _] = frame.plate.size();
        let middle = frame.middle();
        let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.0}mm\" height=\"{:.0}mm\" viewBox=\"0 0 {w:.2} {h:.2}\" font-family=\"sans-serif\">\n<rect width=\"{w:.2}\" height=\"{h:.2}\" rx=\"6\" fill=\"#fff\" stroke=\"#333\" stroke-width=\"0.3\"/>\n", 2.0 * w, 2.0 * h);
        let at = |p: ecad_geom::Pt| (w / 2.0 - f64::from(p.x - middle.x) * 1e-6, h / 2.0 - f64::from(p.y - middle.y) * 1e-6);
        for ring in frame.outline().rings() {
            let points: Vec<String> = ring.iter().map(|p| { let (x, y) = at(*p); format!("{x:.2},{y:.2}") }).collect();
            let _ = writeln!(out, "<polygon points=\"{}\" fill=\"#f2f4f6\" stroke=\"#999\" stroke-width=\"0.2\"/>", points.join(" "));
        }
        let all: Vec<(f64, f64)> = frame.needles.iter().map(|n| at(n.at)).collect();
        for (i, n) in frame.needles.iter().enumerate() {
            let (x, y) = all[i];
            // Its number stands where it covers no other needle.
            let sides = [(0.8, 0.45), (-2.1, 0.45), (-0.6, -0.9), (-0.6, 1.9)];
            let is_free = |(a, b): &&(f64, f64)| all.iter().enumerate().all(|(k, o)| k == i || o.0 < x + a - 0.7 || o.0 > x + a + 2.0 || o.1 < y + b - 1.7 || o.1 > y + b + 0.7);
            let (right, down) = *sides.iter().find(is_free).unwrap_or(&sides[0]);
            let own = self.channels.iter().find(|c| c.net == n.net);
            let color = match own { None => "#333", Some(c) if c.feed.is_some() => "#c22", Some(_) => "#26a" };
            let name = own.map_or("ground", |c| &c.name).replace('&', "&amp;").replace('<', "&lt;");
            let _ = writeln!(out, "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"0.6\" fill=\"{color}\"><title>{name}</title></circle><text x=\"{:.2}\" y=\"{:.2}\" font-size=\"1.3\" fill=\"{color}\">{}</text>", x + right, y + down, i + 1);
        }
        let _ = writeln!(out, "<text x=\"3\" y=\"{:.2}\" font-size=\"2\" fill=\"#333\">Seen from below. Red: supply, black: ground.</text>\n</svg>", h - 2.0);
        out
    }
}

/// For who simulates the frame: what stands at its channels.
pub fn reference() -> f64 {
    judge::REFERENCE_UV as f64 * 1e-6
}

const _: () = assert!(PROGRAM.len() <= PLACE as usize && HEAD + MOST * ROW < 1 << 20 && TRICKLE > 0.0);
