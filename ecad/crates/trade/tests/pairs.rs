//! Replacements that a maker names itself, each on a small board: what is offered must leave the board alive.

use ecad_bench::Settings;
use ecad_compute::{Compute, Watch};
use ecad_instead::{Shelf, Topic, named_by};
use ecad_library::{Libraries, Places};
use ecad_schematic::{BLANK, Design};
use ecad_trade::{Trade, Weight};
use rayon::prelude::*;
use std::path::Path;
use std::sync::Arc;

/// The old part, the one that SGMicro names in its place, what the board gives it and wants of it in volts, and for
/// those that two resistors set the voltage that they compare with.
const PAIRS: &str = "
TPS76350 SGM2034 7 5
TPS7A0512PDBV SGM2036S 3.3 1.2
TPS7A0518PDBV SGM2036S 3.3 1.8
TPS7A0525PDBV SGM2036S 3.3 2.5
TPS7A0528PDBZ SGM2036S 3.6 2.8
TPS7A0530PDBV SGM2036S 5 3
TPS73601DBV SGM2036S 5 3.3 1.204
TLV73330PDBV SGM2036S 5 3
TPS7A0530PDBZ SGM2036S 5 3
LP5907MFX-1.2 SGM2036S 3.3 1.2
LP5907MFX-3.3 SGM2036S 5 3.3
NCP163ASN180T1G SGM2036S 3.3 1.8
TLV75530PDBV SGM2040 5 3
TLV73318PDBV SGM2040 3.3 1.8
TLV73333PDBV SGM2040 5 3.3
LP5907MFX-1.8 SGM2040 3.3 1.8
NCP163ASN330T1G SGM2040 5 3.3
NCP115AMX120TCG SGM2040 3.3 1.2
TLV75528PDBV SGM2045 3.6 2.8
TLV75530PDBV SGM2045 5 3
TLV75512PDBV SGM2045 3.3 1.2
TLV73318PDBV SGM2045 3.3 1.8
TLV73328PDBV SGM2045 3.6 2.8
TLV73333PDBV SGM2045 5 3.3
LP5907MFX-1.8 SGM2045 3.3 1.8
NCP163ASN180T1G SGM2045 3.3 1.8
NCP115AMX120TCG SGM2045 3.3 1.2
LP5907MFX-1.8 SGM2045LC 3.3 1.8
TLV75510PDBV SGM2053 3.3 1
TPS79328-EP SGM2053 3.6 2.8
SPX3819M5-L SGM2207 5 3.3 1.235
TPS76330 SGM2210 5 3
TPS76333 SGM2210 5 3.3
TPS76350 SGM2210 7 5
ADP7118ACPZN SGM2211 12 5 1.2
MIC5219YM5 SGM2211 5 3.3 1.242
TPS76338 SGM2211 5 3.8
LM1117MP-1.8 SGM2212 5 1.8
LM1117MP-3.3 SGM2212 5 3.3
AMS1117-3.3 SGM2212 5 3.3
AMS1117-5.0 SGM2212 12 5
LD1117S33TR_SOT223 SGM2212 5 3.3
AZ1117-3.3 SGM2212 5 3.3
AZ1117CH2-3.3 SGM2212 5 3.3
NCP1117-3.3_SOT223 SGM2212 5 3.3
TLV1117-33 SGM2212 5 3.3
LM1117MP-3.3 SGM2240xQ 5 3.3
TLV1117-50 SGM2240xQ 12 5
TLV62569DBV SGM61010A 5 3.3 0.6
TLV62569DBV SGM61010B 5 1.8 0.6
TLV62568DBV SGM61020 5 3.3 0.6
TLV62569DBV SGM61020 5 1.2 0.6
TLV62569DRL SGM61020S 5 3.3 0.6
TPS62170DSGR SGM61101 12 3.3 0.8
TPS62160DGK SGM61111 12 3.3 0.8
TPS563208DDCR SGM61131B 12 3.3 0.768
TPS62130 SGM61134 12 3.3 0.8
TPS54202DDC SGM61220 12 5 0.596
TPS54202DDCR SGM61223 24 5 0.596
TPS54302 SGM61230 12 3.3 0.596
TPS54340DDA SGM61433 24 5 0.8
LMR16006YQ SGM61606A 24 5 0.765
TPS5431DDA SGM61232 12 5 1.221
TPS61040DBV SGM6601 3.3 12 1.233
TPS61041DBV SGM6601 3.3 12 1.233
TPS61099DRV SGM66099C 3.3 5 1
TPS60400DBV SGM3206 5 -5
TPS60403DBV SGM3204 5 -5
";

/// A part with all that its data sheet wants around it, a load and a plug.
fn circuit(shelf: &Shelf, name: &str, [vin, vout, compares, load]: [f64; 4]) -> Option<String> {
    let part = shelf.original(name).ok()?;
    let rail = |v: f64| format!("{}{}", if v < 0.0 { '-' } else { '+' }, v.abs().to_string().replace('.', "V") + if v.fract() == 0.0 { "V" } else { "" });
    let (from, to) = (rail(vin), rail(vout));
    let (resistor, capacitor) = ("Resistor_SMD:R_0603_1608Metric", "Capacitor_SMD:C_0805_2012Metric");
    let mut s = format!("u=add(\"{}\",\"U?\",110,85,footprint=\"{}\")\n", part.id, part.package);
    let two = |s: &mut String, kind: &str, x: usize, value: &str, land: &str, ends: [&str; 2]| {
        *s += &format!("p=add(\"Device:{kind}\",\"{}?\",{x},150,value=\"{value}\",footprint=\"{land}\")\n", kind.split('_').next().unwrap());
        for (i, end) in ends.iter().enumerate() {
            *s += &format!("{}\n", if let Some(net) = end.strip_prefix('=') { format!("label(\"{net}\",p.pin({}))", i + 1) } else { format!("power(\"{end}\",p.pin({}))", i + 1) });
        }
    };
    *s_plug(&mut s) += &format!("power(\"{from}\",j.pin(1))\npower(\"GND\",j.pin(2))\npower(\"PWR_FLAG\",j.pin(1),j.pin(2))\n");
    let is_boost = vout > vin;
    let mut known: Vec<String> = Vec::new();
    for (number, means) in part.pins() {
        let on = match &*means {
            "IN" | "VCC" | "EN" => format!("power(\"{from}\",PIN)"),
            "GND" | "EP" | "DEF" | "FSW" | "MODE" | "TRK" => "power(\"GND\",PIN)".to_owned(),
            "OUT" => format!("power(\"{to}\",PIN)"),
            "SNS" if compares == 0.0 || name.starts_with("TPS6") => format!("power(\"{to}\",PIN)"),
            "SNS" | "FB" => "label(\"FB\",PIN)".to_owned(),
            "NC" | "PG" => "nc(PIN)".to_owned(),
            other => format!("label(\"{other}\",PIN)"),
        };
        s += &format!("{}\n", on.replace("PIN", &format!("u.pin(\"{number}\")")));
        known.push(means);
    }
    let has = |what: &str| known.iter().any(|k| k == what);
    two(&mut s, "C", 20, "10uF", capacitor, [&from, "GND"]);
    two(&mut s, "C", 35, "22uF", capacitor, [&to, "GND"]);
    two(&mut s, "R", 50, &format!("{:.1}", vout.abs() / if load > 0.0 { load } else { 0.02 }), "Resistor_SMD:R_2512_6332Metric", [&to, "GND"]);
    if compares > 0.0 {
        two(&mut s, "R", 65, &format!("{:.1}k", 30.0 * (vout / compares - 1.0)), resistor, [&to, "=FB"]);
        two(&mut s, "R", 80, "30k", resistor, ["=FB", "GND"]);
    }
    if has("SW") {
        let ends = if is_boost { [&*from, "=SW"] } else { ["=SW", &*to] };
        two(&mut s, "L", 95, "4.7uH", "Inductor_SMD:L_Bourns-SRN4018", ends);
    }
    if has("BST") {
        two(&mut s, "C", 110, "100nF", capacitor, ["=BST", "=SW"]);
    }
    if is_boost && !has("OUT") {
        two(&mut s, "D_Schottky", 125, "SS14", "Diode_SMD:D_SMA", [&to, "=SW"]);
    }
    // These have one switch only, and the diode does the rest.
    if ["TPS54340DDA", "LMR16006YQ", "TPS5431DDA"].contains(&name) {
        two(&mut s, "D_Schottky", 125, "SS34", "Diode_SMD:D_SMA", ["=SW", "GND"]);
    }
    for (i, pin) in known.iter().filter(|k| ["SS", "BYP", "COMP", "RT/CLK", "C1+"].contains(&&***k)).enumerate() {
        let to = if pin == "C1+" { "=C1-" } else { "GND" };
        two(&mut s, "C", 140 + 15 * i, "100nF", capacitor, [&format!("={pin}"), to]);
    }
    Some(s)
}

fn s_plug(s: &mut String) -> &mut String {
    *s += "j=add(\"Connector_Generic:Conn_01x02\",\"J?\",40,85,mirror=True,value=\"supply\",footprint=\"Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical\")\n";
    s
}

fn shelf() -> Arc<Shelf> {
    Arc::new(Shelf::new(Libraries::with(&Places { built_in: true, ..Default::default() })))
}

fn drawn(script: &str) -> Result<Design, String> {
    let page = ecad_schematic::Page::parse(BLANK).unwrap();
    let mut design = Design::new(Path::new("a.kicad_sch"), page);
    let answer = ecad_script::run_on_sheets(&mut design, script, 0, &[]);
    if answer.ok { Ok(design) } else { Err(answer.text) }
}

fn trade(shelf: &Arc<Shelf>, design: Design) -> Result<Trade, String> {
    Trade::new(shelf.clone(), design, None, &["U1".to_owned()], Settings::default()).map_err(|e| e.to_string())
}

/// The words of a line, and its figures.
fn parts(line: &str) -> (&str, &str, [f64; 4]) {
    let mut words = line.split_whitespace();
    let (old, by) = (words.next().unwrap(), words.next().unwrap());
    let mut volts = [0.0; 4];
    words.zip(&mut volts).for_each(|(w, v)| *v = w.parse().unwrap());
    (old, by, volts)
}

#[test]
fn what_makers_name_keeps_the_board_alive() {
    let (shelf, compute) = (shelf(), Compute::new(Default::default()));
    let one = |line: &str, design: Result<Design, String>| -> (bool, String) {
        let (old, by, volts) = parts(line);
        if named_by(old, by).is_none() {
            return (false, format!("{line}: no maker names it"));
        }
        let before = match design.and_then(|d| trade(&shelf, d)) {
            Ok(t) => t,
            Err(e) => return (false, format!("{line}: {e}")),
        };
        if let Some(why) = before.is_blind() {
            return (false, format!("{line}: blind, {why}"));
        }
        let offer = match before.named(by) {
            Ok(o) => o,
            Err(why) => return (false, format!("{line}: refused, {why}")),
        };
        // A board of its own from the new schematic, which knows nothing of the one before.
        let taken = before.take(&offer, &compute, &Watch::default()).unwrap();
        let after = trade(&shelf, taken.design).unwrap();
        let has = |t: &Trade| t.given().and_then(|g| g.makes).map(|m| m.0);
        let (was, is) = (has(&before), has(&after));
        let looks: Vec<&str> = offer.verdicts.iter().filter(|v| v.weight > Weight::Fine).map(|v| &*v.text).collect();
        // One that the simulation doesn't know has to say so, and its two resistors have to be right.
        let reckoned = || {
            let d = after.given()?.divider.clone()?;
            let b = after.original().limits().least(Topic::Feedback)?;
            Some(b * (1.0 + d.upper.1 / d.lower.1))
        };
        let is = is.or_else(|| if offer.is_tried { None } else { reckoned() });
        let is_right = is.is_some_and(|v| (v / volts[1] - 1.0).abs() < 0.04);
        let strained = after.strained();
        let text = format!("{line}: {:?} {was:?} -> {is:?} tried {} {strained:?} {looks:?} {:?}", offer.part.way, offer.is_tried, offer.changes);
        (is_right && strained.is_empty() && !offer.verdicts.iter().any(|v| v.topic == Topic::Feedback && v.weight > Weight::Fine), text)
    };
    // A script has a thread of its own that waits for the others, so these come one after the other.
    let script = |l: &str| circuit(&shelf, parts(l).0, parts(l).2).ok_or("no library has it".to_owned()).and_then(|s| drawn(&s));
    let all: Vec<_> = PAIRS.lines().filter(|l| !l.is_empty()).map(|l| (l, script(l))).collect();
    let found: Vec<(bool, String)> = all.into_par_iter().map(|(l, d)| one(l, d)).collect();
    for (is_good, text) in &found {
        println!("{} {text}", if *is_good { "ok " } else { "NO " });
    }
    let good = found.iter().filter(|f| f.0).count();
    println!("{good} of {}", found.len());
    // One is refused, as it has a pin for parts that the circuit lacks.
    assert_eq!(good, found.len() - 1);
}

/// Boards on which a part that fits on paper would not do, and a word of the reason.
const TRAPS: &str = "
LM1117MP-3.3 SGM2212 24 3.3 0 0.02 24 V
TLV75533PDBV SGM2036S 5 3.3 0 0.4 402 mA
TPS7A0533PDBV SGM2036S 7 3.3 0 0.02 7 V
AP2112K-3.3 LM1117MP-3.3 3.6 3.3 0 0.3 2.5 V
AP7361C-33E AMS1117-3.3 4 3.3 0 0.5 V
LM1117MP-3.3 AMS1117-5.0 9 3.3 0 0.02 5 V
TLV62569DBV SGM61020 12 3.3 0.6 0.02 12 V
";

#[test]
fn what_would_kill_the_board_is_refused() {
    let shelf = shelf();
    for line in TRAPS.lines().filter(|l| !l.is_empty()) {
        let words: Vec<&str> = line.splitn(7, ' ').collect();
        let (old, by, volts) = parts(line);
        let design = drawn(&circuit(&shelf, old, volts).expect(line)).unwrap();
        let why = trade(&shelf, design).unwrap().named(by).map(|o| o.verdicts).expect_err(line);
        println!("{line}: {why}");
        assert!(why.contains(words[6]), "{line}: {why}");
    }
}

/// All that is found, and not only what makers name.
#[test]
fn nothing_that_is_offered_changes_a_supply() {
    let (shelf, compute) = (shelf(), Compute::new(Default::default()));
    for line in ["AMS1117-3.3 - 5 3.3 0 0.3", "AP2112K-3.3 - 5 3.3 0 0.2", "AMS1117-5.0 - 12 5 0 0.1", "TLV62569DBV - 5 1.8 0.6 0.5", "TPS54302 - 24 5 0.596 1"] {
        let (old, _, volts) = parts(line);
        let before = trade(&shelf, drawn(&circuit(&shelf, old, volts).expect(line)).unwrap()).unwrap();
        let offers = before.offers(24).unwrap();
        println!("{line}: {} good, {} refused, {} more", offers.good.len(), offers.refused.len(), offers.more);
        offers.refused.iter().for_each(|(part, why)| println!("    {}: {why}", part.name));
        assert!(!offers.good.is_empty(), "{line}");
        let wrong: Vec<String> = offers.good.into_par_iter().filter_map(|offer| {
            let taken = before.take(&offer, &compute, &Watch::default()).unwrap();
            let after = trade(&shelf, taken.design).unwrap();
            let is = after.given().and_then(|g| g.makes).map(|m| m.0);
            let is_off = is.is_some_and(|v| (v / volts[1] - 1.0).abs() > 0.05);
            // The load itself is none of its business.
            let new: Vec<String> = after.strained().into_iter().filter(|s| !s.starts_with("R1 ") && !before.strained().contains(s)).collect();
            (is_off || !new.is_empty()).then(|| format!("{}: {is:?} {new:?}", offer.part.id))
        }).collect();
        assert!(wrong.is_empty(), "{line}: {wrong:#?}");
    }
}
