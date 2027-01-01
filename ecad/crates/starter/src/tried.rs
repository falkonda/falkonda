//! Every part of `parts.txt` against the same part in the simulation: what the steps read has to be what it feels.

use crate::formula::Formula;
use crate::known::{Part, Step, all};
use ecad_chips::{Act, Change, Drive};
use std::collections::HashMap;

/// Half a period of a clock of 100 kHz.
const HALF: f64 = 5e-6;

/// A chip with somebody who speaks to it.
struct Line {
    chip: Box<dyn Act>,
    now: f64,
    volts: Vec<f64>,
    drives: Vec<Drive>,
    coming: Vec<(f64, usize, Drive)>,
    own_data: bool,
    seen_data: bool,
    pins: [usize; 4],
    /// The first byte that nobody took.
    deaf: Option<u8>,
}

impl Line {
    fn new(name: &str, is_spi: bool) -> Line {
        let model = ecad_chips::find(name).unwrap_or_else(|| panic!("{name} is in the simulation"));
        let of = |names: &[&str]| model.pins.iter().position(|p| p.split('|').any(|w| names.contains(&w))).unwrap_or(usize::MAX);
        // Data to it, its clock, data from it, and what selects it.
        let pins = match is_spi {
            true => [
                of(&["MOSI", "SDI", "DI", "DIN", "SI"]),
                of(&["SCK", "CLK", "SCLK"]),
                of(&["MISO", "SDO", "DO", "DOUT", "SO"]),
                of(&["CS", "CSB", "CS/SHDN", "~{CS}"]),
            ],
            false => [0, 1, 0, usize::MAX],
        };
        let mut line = Line {
            chip: (model.make)(name),
            now: 0.0,
            volts: vec![3.3; model.pins.len() + 1],
            drives: vec![Drive::Off; model.pins.len()],
            coming: Vec::new(),
            own_data: true,
            seen_data: true,
            pins,
            deaf: None,
        };
        line.chip.wires(&vec![true; model.pins.len()]);
        let mut out = Vec::new();
        line.chip.power(0.0, true, &mut out);
        line.note(&out);
        for k in 0..model.pins.len() {
            let is_low = k > 1 && ["A0", "A1", "A2", "ADD", "SA0", "AD0", "SDO"].iter().any(|w| model.pins[k].starts_with(w)) || is_spi && k == pins[1];
            line.edge(k, !is_low);
        }
        line.rests(0.1);
        line
    }

    fn note(&mut self, out: &[Change]) {
        self.coming.extend(out.iter().map(|c| (self.now + c.after, c.pin, c.to)));
    }

    fn edge(&mut self, pin: usize, is_high: bool) {
        if pin != usize::MAX {
            let mut out = Vec::new();
            self.chip.edge(self.now, pin, is_high, &mut out);
            self.note(&out);
        }
    }

    fn rests(&mut self, seconds: f64) {
        let until = self.now + seconds;
        loop {
            let due = self.chip.due().max(self.now);
            let next = self.coming.iter().map(|c| c.0).fold(due, f64::min);
            if next > until {
                self.now = until;
                return;
            }
            self.now = next;
            if let Some(k) = self.coming.iter().position(|c| c.0 <= next) {
                let (_, which, to) = self.coming.remove(k);
                self.drives[which] = to;
                self.look();
            } else {
                let mut out = Vec::new();
                if self.chip.asks() {
                    self.chip.hears(next, &self.volts);
                }
                self.chip.wake(next, &mut out);
                self.note(&out);
            }
        }
    }

    fn look(&mut self) {
        let is_high = self.own_data && (self.pins[0] != self.pins[2] || self.drives[0] != Drive::Low);
        if self.seen_data != is_high {
            self.seen_data = is_high;
            self.edge(self.pins[0], is_high);
        }
    }

    fn data(&mut self, is_high: bool) {
        self.own_data = is_high;
        self.look();
        self.rests(HALF);
    }

    fn clock(&mut self, is_high: bool) {
        self.edge(self.pins[1], is_high);
        self.rests(HALF);
    }

    fn start(&mut self) {
        self.data(true);
        self.clock(true);
        self.data(false);
        self.clock(false);
    }

    fn stop(&mut self) {
        self.data(false);
        self.clock(true);
        self.data(true);
    }

    fn bit(&mut self, bit: bool) -> bool {
        self.data(bit);
        self.clock(true);
        let seen = self.seen_data;
        self.clock(false);
        seen
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            (0..8).for_each(|k| _ = self.bit(byte & 0x80 >> k != 0));
            if self.bit(true) {
                self.deaf = self.deaf.or(Some(*byte));
            }
        }
    }

    fn i2c(&mut self, address: u8, bytes: &[u8], count: usize) -> Vec<u8> {
        if !bytes.is_empty() {
            self.start();
            self.write(&[address << 1]);
            self.write(bytes);
        }
        let mut out = Vec::new();
        if count > 0 {
            self.start();
            self.write(&[address << 1 | 1]);
            for k in 1..=count {
                out.push((0..8).fold(0, |b, _| b << 1 | u8::from(self.bit(true))));
                self.bit(k == count);
            }
        }
        self.stop();
        out
    }

    fn spi(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.edge(self.pins[3], false);
        self.rests(HALF);
        let mut out = Vec::new();
        for byte in bytes {
            out.push((0..8).fold(0, |b, k| {
                self.data(byte & 0x80 >> k != 0);
                self.clock(true);
                let seen = self.drives.get(self.pins[2]).is_some_and(|d| *d != Drive::Low);
                self.clock(false);
                b << 1 | u8::from(seen)
            }));
        }
        self.edge(self.pins[3], true);
        self.rests(HALF);
        out
    }
}

/// Goes through the steps of a part, and gives what they show.
fn shown(line: &mut Line, part: &Part, address: Option<u8>) -> Vec<(String, f64)> {
    let mut names: HashMap<String, f64> = HashMap::new();
    let mut bytes: HashMap<String, Vec<u8>> = HashMap::new();
    let mut out = Vec::new();
    let value = |f: &Formula, names: &HashMap<_, _>, bytes: &HashMap<_, _>| f.value(names, bytes).unwrap_or_else(|| panic!("{f:?}"));
    for step in &part.steps {
        match step {
            Step::Send(b) => match address {
                Some(a) => _ = line.i2c(a, b, 0),
                None => _ = line.spi(&[&[b[0] & !part.over_spi.unwrap()], &b[1..]].concat()),
            },
            Step::Wait(ms) => line.rests(f64::from(*ms) / 1000.0),
            Step::Get { register, count, name } => {
                let got = match address {
                    Some(a) => line.i2c(a, &[*register], *count),
                    None => {
                        let mut all = vec![0; count + 1];
                        all[0] = register | part.over_spi.unwrap();
                        line.spi(&all)[1..].to_vec()
                    }
                };
                bytes.insert(name.clone(), got);
            }
            Step::Take { count, name } => _ = bytes.insert(name.clone(), line.i2c(address.unwrap(), &[], *count)),
            Step::Swap { bytes: b, name } => _ = bytes.insert(name.clone(), line.spi(b)),
            Step::Let(name, f) => _ = names.insert(name.clone(), value(f, &names, &bytes)),
            Step::Show { name, value: f, .. } => out.push((name.clone(), value(f, &names, &bytes))),
        }
    }
    out
}

#[test]
fn parts_are_read_right() {
    let mut wrong = Vec::new();
    let mut count = 0;
    for part in all().iter().filter(|p| p.display.is_none()) {
        for name in &part.names {
            if ecad_chips::find(name).is_none() {
                println!("{name}: not in the simulation");
                continue;
            }
            let is_spi = part.steps.iter().any(|s| matches!(s, Step::Swap { .. }));
            for is_spi in if part.over_spi.is_some() { vec![false, true] } else { vec![is_spi] } {
                let mut line = Line::new(name, is_spi);
                let address = if is_spi { None } else { line.chip.addresses().first().copied() };
                if !is_spi && address.is_none() {
                    wrong.push(format!("{name}: no address"));
                    continue;
                }
                // Something that nobody would guess.
                let feels = line.chip.feels();
                let is_moving = feels.iter().any(|f| f.name.starts_with("Tilt"));
                let want: Vec<(&str, f64)> = (feels.iter())
                    .map(|f| match f.name {
                        "Tilt sideways" => (f.name, 30.0),
                        "Weight" => (f.name, 1.0),
                        _ if is_moving => (f.name, f.value),
                        _ => (f.name, f.least + (f.most - f.least) * 0.33),
                    })
                    .collect();
                want.iter().enumerate().for_each(|(k, w)| line.chip.feel(k, w.1));
                // Clocks measure only once a minute.
                line.rests(70.0);
                let got = shown(&mut line, part, address);
                count += 1;
                wrong.extend(line.deaf.map(|b| format!("{name}: nobody took {b:02X}")));
                println!("{name}{}: {got:.3?} of {want:.3?}", if is_spi { " (SPI)" } else { "" });
                if got.iter().any(|g| g.0 == "Acceleration x") {
                    let size = got.iter().map(|g| g.1 * g.1).sum::<f64>().sqrt();
                    if (size - 1.0).abs() > 0.15 {
                        wrong.push(format!("{name}: {size} g while it lies still"));
                    }
                }
                for (what, value) in &got {
                    let first = what.split(' ').next().unwrap_or("").to_lowercase();
                    let is_same = |f: &str| f.to_lowercase().contains(&first) || first == "brightness" && f.to_lowercase().contains("light") || first == "air" && f == "Pressure";
                    let whole = want.iter().find(|w| w.0.eq_ignore_ascii_case(what));
                    if let Some(w) = whole.or_else(|| want.iter().find(|w| first.len() > 1 && is_same(w.0))) {
                        let near = (w.1.abs() * 0.05).max(1.0);
                        if (w.1 - value).abs() > near {
                            wrong.push(format!("{name}{}: {what} is {value}, not {}", if is_spi { " (SPI)" } else { "" }, w.1));
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {count}:\n{}", wrong.len(), wrong.join("\n"));
}
