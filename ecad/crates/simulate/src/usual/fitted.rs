//! Bipolar transistors as their data sheets describe them, for circuits where the speed counts: oscillators,
//! radio amplifiers, fast switches. Without these figures a common transistor is taken, which has no capacitances
//! and no limit to its speed.

use ecad_library::Facts;
use std::f64::consts::TAU;

/// The voltage of heat at 27 °C, at which SPICE takes its models.
const HEAT: f64 = 0.025865;
/// How a junction of silicon loses capacitance under voltage: its own voltage, and the power.
const OWN: f64 = 0.75;
const POWER: f64 = 0.33;
/// How much more a junction has that conducts, as SPICE counts on from the middle of its own voltage.
const OPEN: f64 = 1.67;

/// The parameters of the model of Gummel and Poon.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Bipolar {
    pub is: f64,
    pub bf: f64,
    pub ikf: f64,
    pub rb: f64,
    pub rc: f64,
    pub cje: f64,
    pub cjc: f64,
    pub tf: f64,
}

/// How much the charge in the base holds the current back.
fn crowded(amps: f64, knee: f64) -> f64 {
    (1.0 + (1.0 + 4.0 * amps / knee).sqrt()) / 2.0
}

/// The frequency at which the gain is one, with what is usual where only the least is told.
fn speed(ft: &ecad_library::facts::Fact) -> Option<f64> {
    match (ft.least, ft.usual, ft.most) {
        (_, Some(usual), _) => Some(usual),
        (Some(least), _, Some(most)) => Some((least * most).sqrt()),
        (least, ..) => Some(1.3 * least?),
    }
}

impl Bipolar {
    /// None if the sheet doesn't say how fast it is.
    pub fn of(facts: &Facts) -> Option<Bipolar> {
        let ft = facts.get("ft")?;
        let speed = speed(ft)?;
        let out = facts.get("cob").or(facts.get("cre"))?;
        let volts = out.at("v").or(out.at("a")).unwrap_or(10.0);
        // The most that is allowed is above what most of them have.
        let farads = out.usual.or(out.most.map(|m| 0.8 * m))?;
        let most = facts.most("ic").unwrap_or(0.1);

        // The gain is highest at some current and falls behind it.
        let gain = |f: &ecad_library::facts::Fact| match (f.least, f.usual, f.most) {
            (_, Some(usual), _) => Some(usual),
            (Some(least), _, Some(most)) => Some((least * most).sqrt()),
            (Some(least), ..) => Some(1.5 * least),
            (.., most) => most,
        };
        let points: Vec<(f64, f64, f64)> = (facts.all("hfe").iter())
            .filter_map(|f| Some((f.at("a")?, gain(f)?, f.least.or(f.usual)?)))
            .collect();
        let best = *points.iter().max_by(|a, b| a.2.total_cmp(&b.2))?;
        let amps = ft.at("a").unwrap_or(best.0);
        let last = points.iter().filter(|p| p.0 > best.0).max_by(|a, b| a.0.total_cmp(&b.0));
        let knee = last.map(|l| (l.0, l.2 / best.2)).filter(|l| l.1 < 0.8).map(|(amps, rest)| {
            4.0 * amps / ((2.0 / rest - 1.0).powi(2) - 1.0)
        });
        let ikf = knee.unwrap_or(2.0 * most).max(0.2 * most);
        let bf = points.iter().filter(|p| p.0 == best.0).map(|p| p.1).fold(0.0, f64::max) * crowded(best.0, ikf);

        // What is left between collector and emitter when it is fully on.
        let low = facts.all("vcesat").iter().filter(|f| f.at("a").is_some()).max_by(|a, b| a.at("a").partial_cmp(&b.at("a")).unwrap());
        let rc = low.and_then(|f| {
            let ohms = |volts: f64| ((volts - 0.06) / f.at("a").unwrap()).max(0.0);
            f.usual.map(ohms).or(f.most.map(|m| ohms(0.5 * m).min(0.1 / most)))
        });
        let rc = rc.unwrap_or(0.1 / most).max(0.01);

        // The time that the resistance of the base and the capacitance to the collector have together.
        let rb = facts.get("rbcc").and_then(|f| f.usual.or(f.least.and(f.value())).or(f.most.map(|m| 0.6 * m))).map_or(10.0, |s| s / farads);

        let on = facts.get("vbe").or(facts.get("vbesat"));
        let on = on.and_then(|f| Some((f.at("a")?, f.usual.or((f.least.and(f.most)).and(f.value())).or(f.most.map(|m| 0.87 * m))?)));
        let (at, on) = on.unwrap_or((amps, 0.75));
        let is = at * crowded(at, ikf) / ((on - at / bf * rb) / HEAT).exp();

        let cjc = farads * (1.0 + volts / OWN).powf(POWER);
        let cje = facts.get("cib").and_then(|f| {
            let farads = f.usual.or(f.most.map(|m| 0.8 * m))?;
            Some(farads * (1.0 + f.at("v").or(f.at("a")).unwrap_or(0.5) / OWN).powf(POWER))
        });
        let mut cje = cje.unwrap_or(1.3 * cjc);
        // All the time that the charges take, as the speed says, less that for the two junctions.
        let all = 1.0 / (TAU * speed);
        let root = (1.0 + 4.0 * amps / ikf).sqrt();
        let ohms = HEAT / amps * 2.0 * root / (1.0 + root);
        let behind = farads * (ohms + rc);
        let most_here = (0.7 * all - behind).max(0.1 * all);
        cje = cje.min(most_here / (OPEN * ohms));
        let tf = (all - behind - OPEN * cje * ohms).max(0.1 * all);
        Some(Bipolar { is, bf, ikf, rb, rc, cje, cjc, tf })
    }

    /// As words of a name and back.
    pub fn told(&self) -> String {
        let all = [self.is, self.bf, self.ikf, self.rb, self.rc, self.cje, self.cjc, self.tf];
        // No sign of minus: it parts the pins in such names.
        all.iter().map(|v| format!(",{}", digits(*v))).collect()
    }

    pub fn read(values: &[f64]) -> Option<Bipolar> {
        let &[is, bf, ikf, rb, rc, cje, cjc, tf] = values else { return None };
        Some(Bipolar { is, bf, ikf, rb, rc, cje, cjc, tf })
    }

    pub fn model(&self) -> String {
        let Bipolar { is, bf, ikf, rb, rc, cje, cjc, tf } = self;
        format!(
            "is={is:e} bf={bf} vaf=100 ikf={ikf:e} rb={rb} rc={rc} cje={cje:e} vje={OWN} mje={POWER} \
             cjc={cjc:e} vjc={OWN} mjc={POWER} tf={tf:e} tr={:e}",
            20.0 * tf
        )
    }
}

fn digits(value: f64) -> f64 {
    format!("{value:.3e}").parse().unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_library::facts;
    use ecad_sim::Simulation;
    use ecad_spice::{Dialect, Netlist};

    /// What a circuit around `.model q` has at its probes: at rest, or at one frequency.
    fn at(own: &str, circuit: &str, probes: &[&str]) -> Vec<(f64, f64)> {
        let text = format!("test\n.model q npn({own})\n{circuit}\n");
        let netlist = Netlist::parse(&text, Dialect::LTSPICE_PSPICE).unwrap();
        let simulation = Simulation::new(&netlist).unwrap();
        let of = |p: &&str| match p.strip_prefix("i:") {
            Some(source) => simulation.current(source).unwrap(),
            None => simulation.voltage(p).unwrap(),
        };
        let probes: Vec<_> = probes.iter().map(of).collect();
        let out = simulation.run(&netlist.analyses().unwrap()[0], &probes, &mut |_| true).unwrap();
        (0..probes.len()).map(|k| {
            let small = out.complex(k).first().map(|c| (c.re, c.im));
            small.unwrap_or_else(|| (out.real(k)[0], 0.0))
        }).collect()
    }

    /// The gain at low, and the frequency at which it is one, as the sheets read it at a lower one.
    fn measured(own: &str, amps: f64, hertz: f64) -> (f64, f64) {
        let bias = |base: f64| format!("I1 0 b dc {base} ac 1\nV1 c 0 10\nQ1 c b 0 q\n");
        let mut base = amps / 100.0;
        for _ in 0..30 {
            base *= amps / -at(own, &format!("{}.op", bias(base)), &["i:V1"])[0].0;
        }
        let (re, im) = at(own, &format!("{}.ac lin 1 {hertz} {hertz}", bias(base)), &["i:V1"])[0];
        (amps / base, re.hypot(im) * hertz)
    }

    const FAST: [&str; 17] = [
        "MMBTH10", "S9018", "MMBT9018", "2N918", "2N5179", "CMUT5179", "2N5109", "2N3866", "2N3866A", "BFR93A",
        "BFR92A", "BFR92AW", "BFT93", "BFT92", "BF199", "2SC3356", "2SC3357",
    ];

    #[test]
    fn transistors_are_as_their_sheets_say() {
        for name in FAST {
            let facts = facts(name).unwrap();
            let own = Bipolar::of(facts).unwrap();
            let ft = facts.get("ft").unwrap();
            let amps = ft.at("a").unwrap();
            let hertz = if ft.value() > Some(3e9) { 5e8 } else { 1e8 };
            let (gain, speed) = measured(&own.model(), amps, hertz);
            let hfe = facts.get("hfe").unwrap();
            let is_within = |f: &ecad_library::Fact, v: f64, off: f64| {
                v > f.least.or(f.usual).unwrap() * (1.0 - off) && v < f.most.or(f.usual).unwrap_or(f64::MAX) * (1.0 + off)
            };
            assert!(is_within(hfe, gain, 0.15), "{name}: gain {gain}");
            assert!(is_within(ft, speed, 0.07), "{name}: {speed} Hz");
            if let Some((volts, most)) = facts.get("vcesat").and_then(|f| Some((f.at("a")?, f.most?))) {
                let on = format!("I1 0 b {}\nI2 0 c {volts}\nQ1 c b 0 q\n.op", volts / 10.0);
                let low = at(&own.model(), &on, &["c"])[0].0;
                assert!(low > 0.02 && low < most, "{name}: {low} V");
            }
        }
    }

    /// The model that the sheet of the MPSH10 prints itself.
    const PRINTED: &str = "is=69.28e-18 xti=3 eg=1.11 vaf=100 bf=308.6 ne=1.197 ise=69.28e-18 ikf=22.83m xtb=1.5 br=1.11 \
                           nc=2 rc=4 cjc=1.042p mjc=.2468 vjc=.75 fc=.5 cje=1.52p mje=.3223 vje=.75 tr=1.558n tf=135.8p \
                           itf=.27 vtf=10 xtf=30 rb=10";

    /// A transmitter for FM with one transistor, its base held still and its emitter fed from its collector.
    /// How high it swings, and how often.
    fn oscillates(own: &str) -> (f64, f64) {
        let circuit = "V1 v 0 pwl(0 0 10n 9)\nR1 v b 22k\nR2 b 0 10k\nC1 b 0 1n\nR3 e 0 470\nL1 v x 100n\nR4 x c 1\nC2 v c 15p\n\
                       C3 c e 4.7p\nC4 e 0 10p\nQ1 c b e q\n.tran 50p 6u 5u 50p";
        let text = format!("test\n.model q npn({own})\n{circuit}\n");
        let netlist = Netlist::parse(&text, Dialect::LTSPICE_PSPICE).unwrap();
        let simulation = Simulation::new(&netlist).unwrap();
        let probe = simulation.voltage("c").unwrap();
        let out = simulation.run(&netlist.analyses().unwrap()[0], &[probe], &mut |_| true).unwrap();
        let (times, volts) = (&out.axis, out.real(0));
        let ends = volts.iter().fold((f64::MAX, f64::MIN), |r, v| (r.0.min(*v), r.1.max(*v)));
        let ups: Vec<f64> = (1..volts.len()).filter(|&k| times[k] > 5e-6 && volts[k - 1] < 9.0 && volts[k] >= 9.0)
            .map(|k| times[k] - (times[k] - times[k - 1]) * (volts[k] - 9.0) / (volts[k] - volts[k - 1])).collect();
        let hertz = if ups.len() > 1 { (ups.len() - 1) as f64 / (ups[ups.len() - 1] - ups[0]) } else { 0.0 };
        (ends.1 - ends.0, hertz)
    }

    /// The printed model swings at 116.1 MHz, by 18.8 V. A common one starts too, but it knows nothing of the transistor.
    #[test]
    fn a_transmitter_starts_where_the_printed_model_does() {
        let (high, often) = oscillates(PRINTED);
        let near = |name: &str, off: f64, by: f64| {
            let (own, hertz) = oscillates(&Bipolar::of(facts(name).unwrap()).unwrap().model());
            assert!((hertz / often - 1.0).abs() < off && (own / high - 1.0).abs() < by, "{name}: {own} V, {hertz} Hz");
        };
        assert!((often / 116.1e6 - 1.0).abs() < 0.002, "{often} Hz");
        near("MMBTH10", 0.005, 0.02);
        for name in FAST {
            near(name, 0.1, 0.1);
        }
    }

    /// At 1 GHz the wires of the package count as well, which no figure tells: we are up to 3 dB above the sheet.
    #[test]
    fn a_fast_one_amplifies_at_a_gigahertz() {
        let own = Bipolar::of(facts("2SC3356").unwrap()).unwrap();
        for (base, sheet) in [(40e-6, 3.098_f64), (160e-6, 3.744)] {
            let circuit = format!(
                "I1 0 b dc {base}\nV2 s 0 ac 2\nR1 s i 50\nC1 i b 1\nV1 v 0 10\nL1 v c 1\nC2 c o 1\nR2 o 0 50\n\
                 Q1 c b 0 q\n.ac lin 1 1e9 1e9"
            );
            let (re, im) = at(&own.model(), &circuit, &["o"])[0];
            let off = 20.0 * (re.hypot(im) / sheet).log10();
            assert!((0.0..3.0).contains(&off), "{off} dB");
        }
    }

    /// All transistors of our library whose sheets tell their speed: gain and speed as told at that current.
    #[test]
    fn those_of_the_library_are_as_told() {
        let mut count = 0;
        for line in include_str!("../../../standard/src/symbols/transistor_bjt.txt").lines() {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let [head, .., figures] = cells[..] else { continue };
            let kind = head.split(' ').nth(1).unwrap_or_default();
            if !head.starts_with("@ np") && !head.starts_with("@ pn") || !figures.contains("ft=") || kind.len() > 3 {
                continue;
            }
            let facts = ecad_library::facts::facts_of(Some(&format!("{figures} way={kind}")), "x").unwrap();
            // One sheet tells no capacitance, so that transistor stays the common one.
            let Some(own) = Bipolar::of(&facts) else { continue };
            let ft = facts.get("ft").unwrap();
            let Some(amps) = ft.at("a") else { continue };
            count += 1;
            let hertz = if ft.value() > Some(3e9) { 5e8 } else { ft.value().unwrap() / 10.0 };
            let (gain, speed) = measured(&own.model(), amps, hertz);
            let told = super::speed(ft).unwrap();
            let least = facts.all("hfe").iter().filter_map(|f| f.least.or(f.usual)).fold(f64::MAX, f64::min);
            assert!((speed / told - 1.0).abs() < 0.12 && gain > least, "{figures}: gain {gain}, {speed} Hz");
        }
        assert!(count >= 42, "{count}");
    }
}
