//! Gates, flip-flops, counters and other logic chips, made of digital parts of PSpice. What each chip does and
//! how its family sees and drives its pins is what the simulation of boards has.

use ecad_say::say;
use super::{About, StandIn, made};
use ecad_bench::logic::{Does, Family, Out, Pin, Unit, chip};
use ecad_schematic::{LibSymbol, PinKind};
use std::collections::BTreeSet;
use std::fmt::Write;

/// The volts of a supply that isn't drawn.
const OWN_SUPPLY: f64 = 5.0;

/// A logic chip, if its pins are those of the chip that its name says.
pub(super) fn logic(about: &About, lib: &LibSymbol, is_drawn: &dyn Fn(&str) -> bool) -> Option<StandIn> {
    let symbol = about.name.split([' ', ':']).nth(1).unwrap_or("");
    let plain = |name: &str| name.chars().filter(char::is_ascii_alphanumeric).collect::<String>();
    let name = [plain(&about.value), plain(symbol)].into_iter().find(|n| chip(n).is_some())?;
    let (units, _) = chip(&name)?;
    let supply = |names: [&str; 3]| {
        lib.pins.iter().find(|p| names.contains(&&*super::plain(&p.name))).map(|p| p.number.as_str())
    };
    let (high, low) = (supply(["VCC", "VDD", "V+"])?, supply(["GND", "VSS", "V-"])?);
    // In another package the pins would have other numbers.
    let used = used(units);
    let inputs: BTreeSet<Pin> = units.iter().flat_map(|u| &u.inputs).copied().collect();
    let outputs: BTreeSet<u32> = used.iter().copied().filter(|n| !inputs.contains(&Pin::Number(*n))).collect();
    let kinds: Vec<PinKind> = used.iter().filter_map(|n| {
        let number = n.to_string();
        let pin = lib.pins.iter().find(|p| p.number == number && number != high && number != low)?;
        Some(pin.kind)
    }).collect();
    // Some symbols have single pins of the wrong kind.
    let odd = used.iter().zip(&kinds).filter(|(n, kind)| match kind {
        PinKind::NoConnect | PinKind::PowerIn | PinKind::PowerOut => true,
        PinKind::Input => outputs.contains(n),
        PinKind::Output | PinKind::OpenCollector => !outputs.contains(n),
        _ => false,
    });
    if kinds.len() < used.len() || 4 * odd.count() > used.len() {
        return None;
    }
    let mut pins: Vec<String> = used.iter().map(|n| format!("{n}=p{n}")).collect();
    let mut says = say!("the logic chip {name} with the levels and delays that its family usually has");
    let ends = if is_drawn(high) && is_drawn(low) {
        pins.push(format!("{high}=vcc {low}=vss"));
        "drawn"
    } else {
        says = say!("{says}, on {OWN_SUPPLY} V of its own because its supply isn't drawn");
        "own"
    };
    Some(made(&format!("logic/{name}/{ends}"), pins.join(" "), says))
}

/// The numbers of the pins that units have.
fn used(units: &[Unit]) -> BTreeSet<u32> {
    let outputs = units.iter().flat_map(|u| &u.outputs).flat_map(|o| match *o {
        Out::Pin(p) => [p, p],
        Out::Way(a, b) => [a, b],
    });
    let all = units.iter().flat_map(|u| &u.inputs).copied().chain(outputs);
    all.filter_map(|p| if let Pin::Number(n) = p { Some(n) } else { None }).collect()
}

/// The pins and the lines of the subcircuit of a chip.
pub(super) fn body(name: &str, ends: &str) -> Option<(String, String)> {
    let (units, family) = chip(name)?;
    let mut pins: Vec<String> = used(units).iter().map(|n| format!("p{n}")).collect();
    let mut text = String::new();
    if ends == "own" {
        let _ = writeln!(text, "Vown vcc vss {OWN_SUPPLY}\nVlow vss 0 0");
    } else {
        pins.extend(["vcc".to_owned(), "vss".to_owned()]);
    }
    let mut own = Writer { text, family, inputs: BTreeSet::new(), count: 0 };
    own.models(units);
    units.iter().for_each(|unit| own.unit(unit));
    Some((pins.join(" "), own.text))
}

struct Writer {
    text: String,
    family: Family,
    /// The inputs that are read already.
    inputs: BTreeSet<u32>,
    count: usize,
}

/// `(a|b|c)`, or a zero if there is nothing.
fn any(terms: impl IntoIterator<Item = String>) -> String {
    joined(terms, " | ", "$d_lo")
}

fn all(terms: impl IntoIterator<Item = String>) -> String {
    joined(terms, " & ", "$d_hi")
}

fn joined(terms: impl IntoIterator<Item = String>, by: &str, none: &str) -> String {
    let terms: Vec<String> = terms.into_iter().collect();
    if terms.is_empty() { none.to_owned() } else { format!("({})", terms.join(by)) }
}

/// Whether some bits are a number.
fn is(bits: &[String], number: usize) -> String {
    all(bits.iter().enumerate().map(|(i, b)| if number >> i & 1 == 1 { b.clone() } else { format!("~{b}") }))
}

impl Writer {
    fn line(&mut self, text: &str) {
        self.text.push_str(text);
        self.text.push('\n');
    }

    /// How the inputs see and the outputs drive.
    fn models(&mut self, units: &[Unit]) {
        let Family { plain, steady, in_volts, ohms, way, diodes, delay, .. } = self.family;
        let part = u8::from(!in_volts);
        for (name, (up, down)) in [("sees", plain), ("steady", steady)] {
            let text = format!(
                ".model {name} doutput part={part} s0name=0 s0vlo=-1k s0vhi={up} s1name=1 s1vlo={down} s1vhi=1k"
            );
            self.line(&text);
        }
        let (high, low, swing) = (ohms.0, ohms.1, delay.min(1e-8) / 2.0);
        for (name, up) in [("gives", high), ("pulls", 1e9)] {
            let text = format!(
                ".model {name} dinput s0name=0 s0tsw={swing} s0rlo={low} s0rhi=1g s1name=1 s1tsw={swing} s1rlo=1g s1rhi={up}\n\
                 + s2name=x s2tsw={swing} s2rlo={} s2rhi={} s3name=z s3tsw={swing} s3rlo=1g s3rhi=1g",
                2.0 * low,
                2.0 * up
            );
            self.line(&text);
        }
        self.line(&format!(
            ".model opens dinput s0name=0 s0tsw=1n s0rlo=1 s0rhi=1g s1name=1 s1tsw=1n s1rlo=1g s1rhi=1\n\
             + s2name=x s2tsw=1n s2rlo=1 s2rhi=1g s3name=z s3tsw=1n s3rlo=1 s3rhi=1g\n\
             .model way vswitch ron={way} roff=1g von=0.9 voff=0.1"
        ));
        // Inside, everything is quick. The delay is in front of the outputs.
        self.line(&format!(
            ".model quick ugate\n.model io uio\n\
             .model late ugate tplhty={delay} tphlty={delay}\n\
             .model late3 utgate tplhty={delay} tphlty={delay} tplzty={delay} tphzty={delay} tpzlty={delay} tpzhty={delay}\n\
             .model takes ueff starts=0 tpclkqlhty=1n tpclkqhlty=1n tppcqlhty=1n tppcqhlty=1n\n\
             .model holds ugff starts=0 tpdqlhty=1n tpdqhlty=1n tpgqlhty=1n tpgqhlty=1n"
        ));
        // The outputs of bipolar chips stay below the supply.
        if diodes > 0 {
            let _ = writeln!(self.text, "Dup vcc up below\nRup up vss 1meg\n.model below d is=1e-14 n={diodes}");
        } else {
            let _ = writeln!(self.text, "Vup vcc up 0");
        }
        if units.iter().any(|u| u.outputs.iter().any(|o| matches!(o, Out::Way(..)))) {
            self.line("Vone one vss 1");
        }
    }

    fn new(&mut self, stem: &str) -> String {
        self.count += 1;
        format!("{stem}{}", self.count)
    }

    /// The digital node of an input.
    fn input(&mut self, pin: Pin, is_steady: bool) -> String {
        let number = match pin {
            Pin::Always(true) => return "$d_hi".to_owned(),
            Pin::Always(false) => return "$d_lo".to_owned(),
            Pin::Number(number) => number,
        };
        if self.inputs.insert(number) {
            let model = if is_steady { "steady" } else { "sees" };
            let supply = if self.family.in_volts { "" } else { " supply=vcc" };
            let (to, ohms) = self.family.pull.map_or(("vss", 1e8), |ohms| ("vcc", ohms));
            let _ = writeln!(
                self.text,
                "O{number} p{number} vss {model} dgtlnet=i{number}{supply}\n\
                 C{number} p{number} vss 4p\nR{number} p{number} {to} {ohms}"
            );
        }
        format!("i{number}")
    }

    /// Lets a digital node drive a pin.
    fn output(&mut self, pin: Pin, node: &str, is_open: bool) {
        if let Pin::Number(number) = pin {
            let name = self.new("Nout");
            let model = if is_open { "pulls" } else { "gives" };
            let _ = writeln!(self.text, "{name} p{number} vss up {model} dgtlnet={node}");
        }
    }

    /// Makes digital nodes of expressions.
    fn logic(&mut self, inputs: &[String], outputs: &[(String, String)], model: &str) {
        let mut inputs: Vec<&String> = inputs.iter().filter(|i| !i.starts_with('$')).collect();
        inputs.sort();
        inputs.dedup();
        let name = self.new("Ulogic");
        let _ = write!(self.text, "{name} logicexp({},{}) vcc vss", inputs.len(), outputs.len());
        inputs.iter().for_each(|i| self.text.push_str(&format!(" {i}")));
        outputs.iter().for_each(|o| self.text.push_str(&format!(" {}", o.0)));
        let _ = writeln!(self.text, " {model} io logic:");
        for (node, says) in outputs {
            let says = says.replace("~$d_hi", "'0").replace("~$d_lo", "'1").replace("$d_hi", "'1").replace("$d_lo", "'0");
            let _ = writeln!(self.text, "+ {node} = {{{says}}}");
        }
    }

    /// The same for the outputs of a unit.
    fn gives(&mut self, unit: &Unit, inputs: &[String], says: Vec<String>) {
        let nodes: Vec<(String, String)> = says.into_iter().map(|s| (self.new("o"), s)).collect();
        self.logic(inputs, &nodes, "late");
        for (out, (node, _)) in unit.outputs.iter().zip(&nodes) {
            if let Out::Pin(pin) = out {
                self.output(*pin, node, unit.is_open);
            }
        }
    }

    /// Drives a pin with a node while another one is high.
    fn lets(&mut self, node: &str, enable: &str, out: &Out, is_turned: bool) {
        let Out::Pin(pin) = out else { return };
        let (name, after) = (self.new("Ulets"), self.new("o"));
        let kind = if is_turned { "inv3" } else { "buf3" };
        let _ = writeln!(self.text, "{name} {kind} vcc vss {node} {enable} {after} late3 io");
        self.output(*pin, &after, false);
    }

    fn one(&mut self, inputs: &[String], says: String) -> String {
        let node = self.new("m");
        self.logic(inputs, &[(node.clone(), says)], "quick");
        node
    }

    /// Flip-flops with one clock. What they give comes a nanosecond behind it.
    fn flops(&mut self, set: &str, clear: &str, clock: &str, takes: &[String]) -> Vec<String> {
        let given: Vec<String> = takes.iter().map(|_| self.new("q")).collect();
        let name = self.new("Uflop");
        let turned = vec!["$d_nc"; takes.len()].join(" ");
        let _ = writeln!(
            self.text,
            "{name} dff({}) vcc vss {set} {clear} {clock} {} {} {turned} takes io",
            takes.len(),
            takes.join(" "),
            given.join(" ")
        );
        given
    }

    /// A node that is low while another one is `when`.
    fn low(&mut self, node: &String, when: bool) -> String {
        match when {
            true if node == "$d_lo" => "$d_hi".to_owned(),
            true => self.one(std::slice::from_ref(node), format!("~{node}")),
            false => node.clone(),
        }
    }

    /// The outputs of a flip-flop. Set and cleared at once, both are high.
    fn both_ways(&mut self, unit: &Unit, q: String, set: String, clear: String) {
        let says = vec![format!("~{set} | ({q} & {clear})"), format!("~{clear} | (~{q} & {set})")];
        self.gives(unit, &[q, set, clear], says);
    }

    fn unit(&mut self, unit: &Unit) {
        let i: Vec<String> = unit.inputs.iter().map(|&p| self.input(p, unit.is_steady)).collect();
        let hi = "$d_hi";
        let not = |s: &String| format!("~{s}");
        let xor = || i.join(" ^ ");
        match unit.does {
            Does::And => self.gives(unit, &i, vec![all(i.clone())]),
            Does::Nand => self.gives(unit, &i, vec![format!("~{}", all(i.clone()))]),
            Does::Or => self.gives(unit, &i, vec![any(i.clone())]),
            Does::Nor => self.gives(unit, &i, vec![format!("~{}", any(i.clone()))]),
            Does::Xor => self.gives(unit, &i, vec![xor()]),
            Does::Xnor => self.gives(unit, &i, vec![format!("~({})", xor())]),
            Does::Pass { is_turned, when } => {
                let on = i.iter().enumerate().filter(|(k, _)| *k != 1);
                let on = all(on.map(|(_, n)| if when { n.clone() } else { not(n) }));
                let enable = self.one(&i, on);
                self.lets(&i[1], &enable, &unit.outputs[0], is_turned);
            }
            Does::Both => {
                let to_b = self.one(&i[..2], format!("~{} & {}", i[0], i[1]));
                let to_a = self.one(&i[..2], format!("~{} & ~{}", i[0], i[1]));
                self.lets(&i[3], &to_a, &unit.outputs[0], false);
                self.lets(&i[2], &to_b, &unit.outputs[1], false);
            }
            Does::Flip { when } => {
                let (set, clear) = (self.low(&i[2], when), self.low(&i[3], when));
                let q = self.flops(&set, &clear, &i[1], &i[..1]).remove(0);
                self.both_ways(unit, q, set, clear);
            }
            Does::Keep { follows } => {
                let held = if follows {
                    let (name, q) = (self.new("Uhold"), self.new("q"));
                    let _ = writeln!(self.text, "{name} dltch(1) vcc vss {hi} {hi} {} {} {q} $d_nc holds io", i[1], i[2]);
                    q
                } else {
                    self.flops(hi, hi, &i[1], &i[2..3]).remove(0)
                };
                let enable = self.one(&i[..1], not(&i[0]));
                self.lets(&held, &enable, &unit.outputs[0], false);
            }
            Does::Decode => {
                let on = format!("{} & ~{} & ~{}", i[0], i[1], i[2]);
                let says = (0..unit.outputs.len()).map(|k| format!("~({on} & {})", is(&i[3..], k))).collect();
                self.gives(unit, &i, says);
            }
            Does::Choose => {
                let bits = (1..i.len()).find(|n| i.len() == 1 + n + (1 << n)).unwrap_or(1);
                let ways = (0..1 << bits).map(|k| format!("({} & {})", is(&i[1..=bits], k), i[1 + bits + k]));
                let value = format!("(~{} & {})", i[0], any(ways));
                self.gives(unit, &i, vec![value.clone(), format!("~{value}")]);
            }
            Does::Count { to, clears_at_once } => {
                let takes: Vec<String> = (0..4).map(|_| self.new("d")).collect();
                let (clear, clears) = if clears_at_once { (i[0].clone(), hi.to_owned()) } else { (hi.to_owned(), i[0].clone()) };
                let q = self.flops(hi, &clear, &i[1], &takes);
                let steps = match to {
                    10 => ["$d_hi".to_owned(), format!("{} & ~{}", q[0], q[3]), format!("{} & {}", q[0], q[1]),
                        format!("({0} & {1} & {2}) | ({0} & {3})", q[0], q[1], q[2], q[3])],
                    _ => std::array::from_fn(|k| all(q[..k].iter().cloned())),
                };
                let next = (0..4).map(|k| {
                    let counts = format!("{} ^ ({} & {} & ({}))", q[k], i[3], i[4], steps[k]);
                    (takes[k].clone(), format!("{clears} & ((~{0} & {1}) | ({0} & ({counts})))", i[2], i[5 + k]))
                });
                let next: Vec<_> = next.collect();
                self.logic(&[&i[..], &q].concat(), &next, "quick");
                let carry = format!("{} & {}", is(&q, usize::from(to) - 1), i[4]);
                self.gives(unit, &[&q[..], &i[4..5]].concat(), q.iter().cloned().chain([carry]).collect());
            }
            Does::Shift => {
                let first = self.one(&i[..2], format!("{} & {}", i[0], i[1]));
                let q = self.row(hi, &i[3], &i[2], first, 8);
                self.gives(unit, &q, q.clone());
            }
            Does::Load => {
                let clock = self.one(&i[1..3], format!("{} | {}", i[1], i[2]));
                let mut before = i[3].clone();
                for bit in &i[4..12] {
                    let inputs = [i[0].clone(), bit.clone()];
                    let set = self.one(&inputs, format!("{} | ~{bit}", i[0]));
                    let clear = self.one(&inputs, format!("{} | {bit}", i[0]));
                    before = self.flops(&set, &clear, &clock, &[before]).remove(0);
                }
                self.gives(unit, &[before.clone()], vec![before.clone(), not(&before)]);
            }
            Does::Store { clears } => {
                let inner = self.row(hi, &i[2], &i[1], i[0].clone(), 8);
                let (clear, enable) = match clears {
                    true => (i[4].clone(), hi.to_owned()),
                    false => (hi.to_owned(), self.one(&i[4..5], not(&i[4]))),
                };
                let outer = self.flops(hi, &clear, &i[3], &inner);
                for (node, out) in outer.iter().zip(&unit.outputs) {
                    self.lets(node, &enable, out, false);
                }
                self.lets(&inner[7], hi, &unit.outputs[8], false);
            }
            Does::Ripple | Does::Swing => {
                let extra = if unit.does == Does::Swing { 2 } else { 0 };
                let clear = self.one(&i[1..2], not(&i[1]));
                let mut clock = i[0].clone();
                let mut given = Vec::new();
                for _ in extra..unit.outputs.len() {
                    let (name, q) = (self.new("Uhalf"), self.new("q"));
                    let _ = writeln!(self.text, "{name} jkff(1) vcc vss {hi} {clear} {clock} {hi} {hi} {q} $d_nc takes io");
                    clock.clone_from(&q);
                    given.push(q);
                }
                let mut says = given.clone();
                if extra > 0 {
                    // While it is reset, it stands still.
                    let on = format!("{} & ~{}", i[0], i[1]);
                    says.splice(0..0, [format!("~({on})"), on]);
                }
                self.gives(unit, &[&given[..], &i].concat(), says);
            }
            Does::Ring => {
                let clock = self.one(&i[..2], format!("{} & ~{}", i[0], i[1]));
                let clear = self.one(&i[2..3], not(&i[2]));
                // The first is kept the other way round, so that all begin at zero.
                let (first, second) = (self.new("d"), self.new("d"));
                let mut takes = vec![first.clone(), second.clone()];
                let q: Vec<String> = (0..10).map(|_| self.new("q")).collect();
                takes.extend(q[1..9].iter().cloned());
                self.logic(&[q[0].clone(), q[9].clone()], &[(first, not(&q[9])), (second, not(&q[0]))], "quick");
                let (name, turned) = (self.new("Uflop"), ["$d_nc"; 10].join(" "));
                let _ = writeln!(
                    self.text,
                    "{name} dff(10) vcc vss {hi} {clear} {clock} {} {} {turned} takes io",
                    takes.join(" "),
                    q.join(" ")
                );
                let mut says = q.clone();
                says[0] = not(&q[0]);
                says.push(any(says[..5].iter().cloned()));
                self.gives(unit, &q, says);
            }
            Does::Same => {
                let other = i[1..].chunks(2).map(|pair| format!("({} ^ {})", pair[0], pair[1]));
                let says = any([i[0].clone()].into_iter().chain(other));
                self.gives(unit, &i, vec![says]);
            }
            Does::Seven { is_turned } => {
                let gate = self.one(&i[6..7], not(&i[6]));
                let held: Vec<String> = (0..4).map(|_| self.new("q")).collect();
                let name = self.new("Uhold");
                let _ = writeln!(
                    self.text,
                    "{name} dltch(4) vcc vss {hi} {hi} {gate} {} {} $d_nc $d_nc $d_nc $d_nc holds io",
                    i[..4].join(" "),
                    held.join(" ")
                );
                let says = (0..7).map(|k| {
                    let lit = (0..10).filter(|d| ecad_bench::logic::DIGITS[*d] >> k & 1 == 1).map(|d| is(&held, d));
                    let shown = format!("(~{} | ({} & {}))", i[4], i[5], any(lit));
                    if is_turned { format!("~{shown}") } else { shown }
                });
                let says = says.collect();
                self.gives(unit, &[&held[..], &i[4..6]].concat(), says);
            }
            Does::Way => {
                for (k, out) in unit.outputs.iter().enumerate() {
                    let Out::Way(Pin::Number(a), Pin::Number(b)) = *out else { continue };
                    let node = self.new("o");
                    self.logic(&i, &[(node.clone(), format!("~{} & {}", i[0], is(&i[1..], k)))], "late");
                    let at = self.count;
                    let _ = writeln!(self.text, "Nway{at} w{at} vss one opens dgtlnet={node}\nSway{at} p{a} p{b} w{at} vss way");
                }
            }
            Does::Rule((_, rule)) => {
                let nodes: Vec<String> = unit.outputs.iter().map(|_| self.new("o")).collect();
                let name = self.new("Urule");
                let _ = write!(self.text, "{name} rule({},{}) vcc vss {}", i.len(), nodes.len(), i.join(" "));
                let _ = writeln!(self.text, " {} late io rule: {rule}", nodes.join(" "));
                for (out, node) in unit.outputs.iter().zip(&nodes) {
                    if let Out::Pin(pin) = out {
                        self.output(*pin, node, false);
                    }
                }
            }
            // The others are no logic chips: they drive motors and lamps.
            _ => {}
        }
    }

    /// Flip-flops that hand on what they have.
    fn row(&mut self, set: &str, clear: &str, clock: &str, first: String, count: usize) -> Vec<String> {
        let q: Vec<String> = (0..count).map(|_| self.new("q")).collect();
        let takes: Vec<String> = [first].into_iter().chain(q[..count - 1].iter().cloned()).collect();
        let (name, turned) = (self.new("Uflop"), vec!["$d_nc"; count].join(" "));
        let _ = writeln!(
            self.text,
            "{name} dff({count}) vcc vss {set} {clear} {clock} {} {} {turned} takes io",
            takes.join(" "),
            q.join(" ")
        );
        q
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_bench::logic::{Memory, names};
    use ecad_sim::{Probe, Simulation};
    use ecad_spice::{Dialect, Netlist};
    use rayon::prelude::*;

    /// How long each step lasts, and how many there are.
    const STEP: f64 = 2e-6;
    const STEPS: usize = 60;

    /// Changes inputs one after the other and compares what comes out with what the simulation of boards says.
    fn compare(name: &str) -> Result<usize, String> {
        let (units, _) = chip(name).ok_or("unknown")?;
        let (pins, body) = body(name, "drawn").ok_or("no body")?;
        let mut seed = name.bytes().fold(7_u32, |s, b| s.wrapping_mul(31).wrapping_add(b.into()));
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as usize % below
        };
        let inputs: BTreeSet<u32> = units.iter().flat_map(|u| &u.inputs).filter_map(|p| if let Pin::Number(n) = p { Some(*n) } else { None }).collect();
        let inputs: Vec<u32> = inputs.into_iter().collect();
        // Clears and enables rest most of the time, or nothing would ever count.
        let mut now: Vec<bool> = inputs.iter().map(|_| random(2) == 1).collect();
        let mut history = vec![now.clone()];
        for _ in 1..STEPS {
            let at = random(inputs.len());
            now[at] = !now[at];
            history.push(now.clone());
        }
        let mut text = format!("t\n.subckt it {pins}\n{body}.ends\nX1 {pins} it\nVcc vcc 0 5\nVss vss 0 0\nVmid mid 0 2\n");
        for (at, pin) in inputs.iter().enumerate() {
            let mut wave = String::new();
            for (k, all) in history.iter().enumerate() {
                let (time, volts) = (k as f64 * STEP, if all[at] { 5 } else { 0 });
                let _ = write!(wave, " {:e} {volts} {:e} {volts}", time + 2e-8, time + STEP);
            }
            let _ = writeln!(text, "V{pin} s{pin} 0 PWL(0 {}{wave})\nRs{pin} s{pin} p{pin} 3k", if history[0][at] { 5 } else { 0 });
        }
        let mut pads: BTreeSet<u32> = used(units);
        pads.retain(|p| !inputs.contains(p));
        // The near end of each way has a voltage of its own.
        let ways: Vec<(u32, u32)> = units.iter().flat_map(|u| &u.outputs).filter_map(|o| match o {
            Out::Way(Pin::Number(a), Pin::Number(b)) => Some((*a, *b)),
            _ => None,
        }).collect();
        let commons: BTreeSet<u32> = ways.iter().map(|w| w.0).collect();
        for pad in &pads {
            let ohms = if commons.contains(pad) { "p{} high 100\n" } else { "p{} mid 20k\n" };
            let _ = write!(text, "Rl{pad} {}", ohms.replace("{}", &pad.to_string()));
        }
        text.push_str("Vhigh high 0 4\n");
        let _ = writeln!(text, ".tran 100n {:e}", STEP * STEPS as f64);
        let netlist = Netlist::parse(&text, Dialect::LTSPICE_PSPICE).map_err(|e| e.to_string())?;
        let simulation = Simulation::new(&netlist).map_err(|e| e.to_string())?;
        let all: Vec<u32> = used(units).into_iter().collect();
        let probes: Vec<Probe> = all.iter().filter_map(|p| simulation.voltage(&format!("p{p}"))).collect();
        let analyses = netlist.analyses().map_err(|e| e.to_string())?;
        let results = simulation.run(&analyses[0], &probes, &mut |_| true).map_err(|e| e.to_string())?;
        let volts = |pin: u32, time: f64| {
            let k = results.axis.partition_point(|t| *t < time);
            results.real(all.iter().position(|p| *p == pin).unwrap())[k]
        };
        let mut seen = 0;
        for unit in units {
            let mut memory = Memory::default();
            let is_ruled = matches!(unit.does, Does::Rule(_));
            for (k, all) in history.iter().enumerate() {
                let given: Vec<bool> = unit.inputs.iter().map(|p| match p {
                    Pin::Always(is_high) => *is_high,
                    Pin::Number(n) => all[inputs.iter().position(|i| i == n).unwrap()],
                }).collect();
                let drives = unit.react(&given, &mut memory);
                let time = (k as f64 + 0.9) * STEP;
                // Open both ways at once, such a chip hears itself and holds what it says.
                let drives_inputs = unit.outputs.iter().zip(&drives).filter(|(o, d)| {
                    matches!(o, Out::Pin(p) if unit.inputs.contains(p)) && **d != ecad_bench::logic::Drive::Off
                });
                if is_ruled && 2 * drives_inputs.count() > unit.outputs.len() {
                    break;
                }
                for (out, drive) in unit.outputs.iter().zip(&drives) {
                    use ecad_bench::logic::Drive;
                    let (pin, wanted) = match (*out, drive) {
                        (Out::Pin(Pin::Number(n)), Drive::High) if !unit.is_open => (n, 4.3),
                        (Out::Pin(Pin::Number(n)), Drive::Low) => (n, 0.1),
                        (Out::Pin(Pin::Number(n)), _) => match inputs.iter().position(|i| *i == n) {
                            Some(i) => (n, if all[i] { 4.7 } else { 0.1 }),
                            None => (n, 2.0),
                        },
                        (Out::Way(_, Pin::Number(n)), Drive::High) => (n, 4.0),
                        (Out::Way(_, Pin::Number(n)), _) => (n, 2.0),
                        _ => continue,
                    };
                    let found = volts(pin, time);
                    if (found - wanted).abs() > 0.8 {
                        return Err(format!("step {k}, pin {pin}: {found} V instead of {wanted}, inputs {given:?}"));
                    }
                    seen += 1;
                }
            }
        }
        Ok(seen)
    }

    #[test]
    fn all_chips_do_what_the_board_says() {
        let all: Vec<&str> = names().collect();
        let wrong: Vec<String> = all.par_iter().filter_map(|name| {
            let is_whole = name.starts_with(|c: char| c.is_ascii_alphabetic()) || name.len() >= 4 && name.starts_with('4');
            let name = match is_whole {
                true if name.starts_with('4') => (*name).to_owned(),
                true => format!("74{name}"),
                false => format!("74HC{name}"),
            };
            compare(&name).err().map(|e| format!("{name}: {e}"))
        }).collect();
        assert!(all.len() > 100);
        assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), all.len(), wrong.join("\n"));
        for name in ["74LS00", "74LS47", "74HCT245", "74LVC1G14"] {
            assert!(compare(name).unwrap() > 50, "{name}");
        }
    }
}
