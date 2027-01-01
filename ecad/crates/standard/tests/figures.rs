//! The figures beside our parts can be read, and fit together as those of a real part do.

use ecad_library::facts::{FIELD, Facts};
use ecad_sexpr::Doc;

/// Name and figures of each symbol that has some.
fn all() -> Vec<(String, Facts)> {
    let mut out = Vec::new();
    for library in ecad_standard::symbols() {
        for (name, text) in library.symbols {
            let doc = Doc::parse(text).unwrap();
            let symbol = doc.find(doc.root(), "symbol").unwrap();
            for field in doc.find_all(symbol, "property") {
                if doc.arg(field, 0).is_some_and(|n| doc.text(n) == FIELD) {
                    let figures = doc.text(doc.arg(field, 1).unwrap());
                    let figures = figures.parse();
                    out.push((name.clone(), figures.unwrap_or_else(|e| panic!("{name}: {e}"))));
                }
            }
        }
    }
    out
}

const KEYS: &[&str] = &[
    "vr", "if", "ifsm", "vf", "ir", "cj", "vceo", "vcbo", "ic", "hfe", "vcesat", "vbesat", "vbe",
    "ft", "cob", "cib", "cre", "rbcc", "rjc", "r1", "r2", "qc", "trr", "rja", "tj", "vz", "zz",
    "vbr", "vc", "pulse", "p820", "pmax",
];

#[test]
fn figures_fit_together() {
    let mut wrong = Vec::new();
    let all = all();
    for (name, f) in &all {
        let mut say = |what: String| wrong.push(format!("{name}: {what}"));
        // What the name says by itself: the resistors inside a transistor, the volts of a Zener diode.
        let by_name = f.keys().all(|k| ["r1", "r2", "vz"].contains(&k));
        if f.sheet.is_none() && !by_name || f.way.is_none() {
            say("no sheet or no kind".into());
        }
        for key in f.keys() {
            if !KEYS.contains(&key) {
                say(format!("nobody knows {key}"));
            }
            for p in f.all(key) {
                let values: Vec<f64> = [p.least, p.usual, p.most].into_iter().flatten().collect();
                if !values.is_sorted() || values.iter().any(|v| *v <= 0.0) {
                    say(format!("{key} is {values:?}"));
                }
            }
        }
        // More current needs more volts, and a Zener diode gets stiffer.
        for (key, by) in [("vf", "a"), ("ir", "v"), ("vcesat", "a"), ("vbesat", "a")] {
            for w in f.all(key).windows(2) {
                let grows = w[0].at(by) < w[1].at(by);
                let limits = |of: fn(&ecad_library::facts::Fact) -> Option<f64>| match (
                    of(&w[0]),
                    of(&w[1]),
                ) {
                    (Some(a), Some(b)) => a < b,
                    _ => true,
                };
                if !grows || !limits(|p| p.most) || !limits(|p| p.usual) {
                    say(format!("{key} doesn't grow"));
                }
            }
        }
        for w in f.all("zz").windows(2) {
            if w[0].at("a") >= w[1].at("a") || w[0].most < w[1].most {
                say("zz doesn't fall".into());
            }
        }
        for p in f.all("ir") {
            let limit = f.most("vr").or(f.least("vz"));
            if p.at("v").zip(limit).is_none_or(|(at, limit)| at > limit) {
                say("ir is told beyond its voltage".into());
            }
        }
        if f.most("vceo").zip(f.most("vcbo")).is_some_and(|(open, shut)| open > shut) {
            say("holds more with its base open".into());
        }
        let steps = [f.most("vr"), f.least("vbr"), f.most("vc")];
        if !steps.iter().flatten().is_sorted() {
            say(format!("holds, starts, lets through: {steps:?}"));
        }
        // Sheets round them, at high voltages to one digit.
        if let (Some(vc), Some(w)) = (f.get("vc"), f.most("pulse")) {
            let is = vc.most.unwrap_or(0.0) * vc.at("a").unwrap_or(0.0);
            if (is / w - 1.0).abs() > 0.25 {
                say(format!("one surge is {is} W, not {w} W"));
            }
        }
        if f.most("vf").is_some_and(|v| v > 5.0)
            || f.usual("tj").is_some_and(|t| !(100.0..=250.0).contains(&t))
        {
            say("vf or tj can't be".into());
        }
    }
    assert!(all.len() > 200, "{}", all.len());
    assert!(wrong.is_empty(), "{}\n{} are wrong", wrong.join("\n"), wrong.len());
}
