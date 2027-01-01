//! Says what is in files of instruments: `readings FILE...`

use ecad_measured::{Settings, open};
use std::path::Path;

fn main() {
    for file in std::env::args().skip(1) {
        let start = std::time::Instant::now();
        match open(Path::new(&file), &Settings::default()) {
            Err(why) => println!("- {}", why.english()),
            Ok(m) => {
                let (a, b) = m.span();
                println!("+ {file}: {}, {a:.6e} to {b:.6e} s, {:.0?} {}", m.from.english(), start.elapsed(), ecad_say::Said::join(m.remarks.iter().cloned(), " ").english());
                for c in &m.channels {
                    let (low, high) = c.curve.values.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |r, v| (r.0.min(*v), r.1.max(*v)));
                    let kind = match &c.curve.times {
                        ecad_measured::Times::Even { step, .. } => format!("every {step:.5e} s"),
                        ecad_measured::Times::At(_) => "at own times".to_owned(),
                    };
                    println!("    {} {:?} {} values {kind}, {low} to {high}", c.name, c.unit, c.curve.len());
                }
            }
        }
    }
}
